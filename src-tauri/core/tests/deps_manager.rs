//! DepsManager against a mock GitHub API and a mock nodejs.org (httpmock). No real network,
//! except the `#[ignore]`d smoke tests at the bottom.

use httpmock::prelude::*;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;
use ymd_core::deps::catalog::{self, ArchiveKind, Checksum, DepSpec, Host, Pin, Platform, Source};
use ymd_core::deps::download::{self, Size};
use ymd_core::deps::karaoke::{self, Karaoke};
use ymd_core::deps::known::Known;
use ymd_core::deps::manager::{Canceled, DepsManager, ProgressFn};
use ymd_core::deps::manifest::{self, Manifest};
use ymd_core::deps::nodejs;
use ymd_core::deps::separator::Separator;
use ymd_core::deps::transcriber::Transcriber;
use ymd_core::deps::translator::{self, Translator};
use ymd_core::model::{CommandError, DepId, DepPhase, DepProgress, DepState, UpdateChannel};
use ymd_core::paths::{exe_name, without_home, AppPaths};

#[path = "support/home.rs"]
mod home;

const CHANNEL: UpdateChannel = UpdateChannel::Stable;
/// Path of the fake nodejs.org `dist/` on the mock server.
const NODE_DIST: &str = "/node/dist";

fn source(id: DepId) -> Option<Source> {
    catalog::spec(id, Platform::current(), catalog::channel_repo(CHANNEL)).source
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

struct Env {
    server: MockServer,
    _dir: TempDir,
    bin: PathBuf,
    mgr: DepsManager,
}

fn env() -> Env {
    env_in(tempfile::tempdir().unwrap())
}

fn env_in(dir: tempfile::TempDir) -> Env {
    let server = MockServer::start();
    let bin = dir.path().join("bin");
    let paths = AppPaths::new(
        dir.path().join("data"),
        dir.path().join("config"),
        Some(bin.to_str().unwrap()),
    );
    let mgr = DepsManager::with_endpoints(paths, CHANNEL, server.base_url(), server.url(NODE_DIST));
    Env {
        server,
        _dir: dir,
        bin,
        mgr,
    }
}

#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<DepProgress>>>);

impl Events {
    fn callback(&self) -> ProgressFn {
        let inner = self.0.clone();
        Arc::new(move |p| inner.lock().unwrap().push(p))
    }
    fn phases(&self) -> Vec<DepPhase> {
        let mut out: Vec<DepPhase> = Vec::new();
        for p in self.0.lock().unwrap().iter() {
            if out.last() != Some(&p.phase) {
                out.push(p.phase);
            }
        }
        out
    }
    fn last(&self) -> DepProgress {
        self.0.lock().unwrap().last().cloned().unwrap()
    }
}

/// Serve one release of `source` at `tag`: the asset plus its checksum file (if any).
/// `checksum_override` replaces the digest written in the checksum file. When the author publishes
/// none, it is the one that GitHub gives of the asset, and without it GitHub gives none.
/// Returns the mocks so a test can delete them to publish a newer release.
fn publish<'a>(
    server: &'a MockServer,
    source: &Source,
    tag: &str,
    asset_name: &str,
    body: &[u8],
    checksum_override: Option<&str>,
) -> Vec<httpmock::Mock<'a>> {
    let dl = |name: &str| format!("/dl/{tag}/{name}");
    let digest = checksum_override
        .map(str::to_string)
        .unwrap_or_else(|| sha(body));
    let of_github = match &source.checksum {
        Checksum::GitHub(_) => checksum_override.map(|hex| format!("sha256:{hex}")),
        Checksum::SumsFile { .. } | Checksum::Pinned(_) => None,
    };
    let mut assets = vec![serde_json::json!({
        "name": asset_name,
        "browser_download_url": server.url(dl(asset_name)),
        "size": body.len(),
        "updated_at": format!("{tag}T00:00:00Z"),
        "digest": of_github,
    })];
    let mut mocks = Vec::new();
    let checksum_file = match &source.checksum {
        Checksum::SumsFile { asset } => Some((
            asset.clone(),
            format!(
                "{}  unrelated.bin\n{digest}  {asset_name}\n",
                sha(b"unrelated")
            ),
        )),
        Checksum::Pinned(_) | Checksum::GitHub(_) => None,
    };
    if let Some((name, text)) = checksum_file {
        assets.push(serde_json::json!({
            "name": name,
            "browser_download_url": server.url(dl(&name)),
            "size": text.len(),
        }));
        let path = dl(&name);
        mocks.push(server.mock(|when, then| {
            when.method(GET).path(path);
            then.status(200).body(text);
        }));
    }
    let api_path = match &source.tag {
        Some(t) => format!("/repos/{}/releases/tags/{t}", source.repo),
        None => format!("/repos/{}/releases/latest", source.repo),
    };
    let release = serde_json::json!({
        "tag_name": source.tag.clone().unwrap_or_else(|| tag.to_string()),
        "published_at": format!("{tag}T00:00:00Z"),
        "assets": assets,
    });
    mocks.push(server.mock(|when, then| {
        when.method(GET).path(api_path).header_exists("user-agent");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(release);
    }));
    let path = dl(asset_name);
    let body = body.to_vec();
    mocks.push(server.mock(|when, then| {
        when.method(GET).path(path);
        then.status(200).body(body);
    }));
    mocks
}

fn zip_bytes(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in files {
        z.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn tar_xz_bytes(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let enc = xz2::write::XzEncoder::new(Vec::new(), 6);
    let mut b = tar::Builder::new(enc);
    for (name, data) in files {
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(0o755);
        h.set_cksum();
        b.append_data(&mut h, name, data.as_slice()).unwrap();
    }
    b.into_inner().unwrap().finish().unwrap()
}

fn tar_gz_bytes(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut b = tar::Builder::new(enc);
    for (name, data) in files {
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(0o755);
        h.set_cksum();
        b.append_data(&mut h, name, data.as_slice()).unwrap();
    }
    b.into_inner().unwrap().finish().unwrap()
}

fn archive_bytes(kind: &ArchiveKind, files: &[(String, Vec<u8>)]) -> Vec<u8> {
    match kind {
        ArchiveKind::Zip => zip_bytes(files),
        ArchiveKind::TarXz => tar_xz_bytes(files),
        ArchiveKind::TarGz => tar_gz_bytes(files),
        other => panic!("no test builder for {other:?}"),
    }
}

fn assert_executable(path: &Path) {
    assert!(path.is_file(), "{} missing", path.display());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755, "{}", path.display());
    }
}

fn no_leftovers(bin: &Path) {
    for e in std::fs::read_dir(bin).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        assert!(
            !name.ends_with(".part") && !name.ends_with(".old") && !name.starts_with(".ymd-work"),
            "leftover {name}"
        );
    }
}

#[tokio::test]
async fn installs_raw_ytdlp_with_sums_file() {
    let e = env();
    let src = source(DepId::Ytdlp).unwrap();
    assert_eq!(src.archive, ArchiveKind::Raw);
    publish(&e.server, &src, "2026.01.01", &src.asset, b"ytdlp-v1", None);

    let events = Events::default();
    e.mgr
        .install(DepId::Ytdlp, events.callback())
        .await
        .unwrap();

    let installed = e.bin.join(exe_name("yt-dlp"));
    assert_eq!(std::fs::read(&installed).unwrap(), b"ytdlp-v1");
    assert_executable(&installed);
    no_leftovers(&e.bin);
    assert_eq!(
        events.phases(),
        vec![
            DepPhase::Resolving,
            DepPhase::Downloading,
            DepPhase::Verifying,
            DepPhase::Done
        ]
    );
    let m = Manifest::load(&e.bin);
    let entry = m.get(DepId::Ytdlp).unwrap();
    assert_eq!(entry.tag, "2026.01.01");
    assert!(entry.verified);
    assert_eq!(entry.asset, src.asset);

    let report = e.mgr.report(false).await.unwrap();
    let st = report.deps.iter().find(|d| d.id == DepId::Ytdlp).unwrap();
    assert_eq!(st.state, DepState::Installed);
    assert!(st.verified);
    assert_eq!(st.path.as_deref(), Some(installed.to_str().unwrap()));
    assert_eq!(st.latest, None, "no network without check_latest");
    assert_eq!(report.bin_dir, e.bin.to_string_lossy());
    assert_eq!(report.deps.len(), DepId::ALL.len());
}

/// Real-looking Node archive for `version` (`v24.21.0`): `node.exe` at the root on Windows,
/// `bin/node` on Unix, plus files that must not be extracted.
fn node_archive(src: &Source, version: &str, body: &[u8]) -> Vec<u8> {
    let name = nodejs::asset_name(src, version);
    let root = name
        .trim_end_matches(".zip")
        .trim_end_matches(".tar.gz")
        .trim_end_matches(".tar.xz")
        .to_string();
    let exe = if cfg!(windows) {
        format!("{root}/node.exe")
    } else {
        format!("{root}/bin/node")
    };
    archive_bytes(
        &src.archive,
        &[
            (format!("{root}/README.md"), b"readme".to_vec()),
            (exe, body.to_vec()),
            (format!("{root}/{}", exe_name("npm")), b"npm".to_vec()),
        ],
    )
}

/// Serve a fake nodejs.org: `index.json` listing `index` (version, lts) newest first, and for
/// `version` the archive + `SHASUMS256.txt`. Returns the mocks so a test can replace them.
fn publish_node<'a>(
    server: &'a MockServer,
    src: &Source,
    index: &[(&str, bool)],
    version: &str,
    archive: &[u8],
    checksum_override: Option<&str>,
) -> Vec<httpmock::Mock<'a>> {
    let key = nodejs::files_key(&src.asset).unwrap();
    let entries: Vec<serde_json::Value> = index
        .iter()
        .map(|(v, lts)| {
            let lts = if *lts {
                serde_json::json!("Krypton")
            } else {
                serde_json::json!(false)
            };
            serde_json::json!({
                "version": v,
                "date": "2026-10-01",
                "files": [key, "src", "headers"],
                "lts": lts,
            })
        })
        .collect();
    let name = nodejs::asset_name(src, version);
    let digest = checksum_override
        .map(str::to_string)
        .unwrap_or_else(|| sha(archive));
    let sums = format!(
        "{}  node-{version}.tar.gz\n{digest}  {name}\n{}  win-x64/node.exe\n",
        sha(b"other"),
        sha(b"exe")
    );
    let dir = format!("{NODE_DIST}/{version}");
    let body = archive.to_vec();
    vec![
        server.mock(|when, then| {
            when.method(GET)
                .path(format!("{NODE_DIST}/index.json"))
                .header_exists("user-agent");
            then.status(200)
                .header("content-type", "application/json")
                .json_body(serde_json::Value::Array(entries));
        }),
        server.mock(|when, then| {
            when.method(GET)
                .path(format!("{dir}/{}", nodejs::SUMS_FILE));
            then.status(200).body(sums);
        }),
        server.mock(|when, then| {
            when.method(GET).path(format!("{dir}/{name}"));
            then.status(200).body(body);
        }),
    ]
}

fn node_status(r: &ymd_core::model::DepsReport) -> ymd_core::model::DepStatus {
    r.deps
        .iter()
        .find(|d| d.id == DepId::Node)
        .cloned()
        .unwrap()
}

#[tokio::test]
async fn installs_node_lts_from_nodejs_org() {
    let e = env();
    let src = source(DepId::Node).unwrap();
    assert_eq!(src.host, Host::NodeJs);
    let index = [
        ("v26.11.1", false),
        ("v24.21.0", true),
        ("v22.30.0", true),
        ("v20.19.9", true),
    ];
    let v1 = publish_node(
        &e.server,
        &src,
        &index,
        "v24.21.0",
        &node_archive(&src, "v24.21.0", b"node-24"),
        None,
    );

    let events = Events::default();
    e.mgr.install(DepId::Node, events.callback()).await.unwrap();

    let node = e.bin.join(exe_name("node"));
    assert_eq!(std::fs::read(&node).unwrap(), b"node-24");
    assert_executable(&node);
    assert!(!e.bin.join("README.md").exists());
    assert!(!e.bin.join(exe_name("npm")).exists());
    no_leftovers(&e.bin);
    assert_eq!(
        events.phases(),
        vec![
            DepPhase::Resolving,
            DepPhase::Downloading,
            DepPhase::Verifying,
            DepPhase::Extracting,
            DepPhase::Done
        ]
    );
    let entry = Manifest::load(&e.bin).get(DepId::Node).cloned().unwrap();
    assert_eq!(entry.tag, "v24.21.0");
    assert_eq!(entry.asset, nodejs::asset_name(&src, "v24.21.0"));
    assert_eq!(entry.files, vec![exe_name("node")]);
    assert!(entry.verified);

    let st = node_status(&e.mgr.report(true).await.unwrap());
    assert_eq!(st.state, DepState::Installed);
    assert_eq!(st.latest.as_deref(), Some("v24.21.0"));
    assert!(!st.update_available);
    assert!(st.verified && st.can_install);

    // A newer LTS shows up as an update; a newer non-LTS line never does.
    for mut m in v1 {
        m.delete();
    }
    publish_node(
        &e.server,
        &src,
        &[("v26.12.0", false), ("v24.22.0", true), ("v24.21.0", true)],
        "v24.22.0",
        &node_archive(&src, "v24.22.0", b"node-24.22"),
        None,
    );
    let st = node_status(&e.mgr.report(true).await.unwrap());
    assert_eq!(st.latest.as_deref(), Some("v24.22.0"));
    assert!(st.update_available);
    e.mgr
        .install(DepId::Node, Events::default().callback())
        .await
        .unwrap();
    assert_eq!(std::fs::read(&node).unwrap(), b"node-24.22");
    assert!(!node_status(&e.mgr.report(true).await.unwrap()).update_available);
}

#[tokio::test]
async fn node_checksum_mismatch_or_no_lts_installs_nothing() {
    let e = env();
    let src = source(DepId::Node).unwrap();
    let mocks = publish_node(
        &e.server,
        &src,
        &[("v24.21.0", true)],
        "v24.21.0",
        &node_archive(&src, "v24.21.0", b"tampered"),
        Some(&sha(b"what-was-published")),
    );
    let err = e
        .mgr
        .install(DepId::Node, Events::default().callback())
        .await
        .unwrap_err();
    assert!(format!("{err:#}").contains("checksum mismatch"), "{err:#}");
    assert!(!e.bin.join(exe_name("node")).exists());
    no_leftovers(&e.bin);

    // Only Node < 22 or non-LTS lines: nothing yt-dlp accepts.
    for mut m in mocks {
        m.delete();
    }
    publish_node(
        &e.server,
        &src,
        &[("v26.0.0", false), ("v20.19.9", true)],
        "v20.19.9",
        b"x",
        None,
    );
    let err = e
        .mgr
        .install(DepId::Node, Events::default().callback())
        .await
        .unwrap_err();
    assert!(err.to_string().contains("no Node.js LTS"), "{err:#}");
}

#[tokio::test]
async fn installs_ffmpeg_and_ffprobe_from_archive() {
    let e = env();
    let Some(src) = source(DepId::Ffmpeg) else {
        // macOS: no download source; installing explains how to get it instead.
        let err = e
            .mgr
            .install(DepId::Ffmpeg, Events::default().callback())
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("brew install ffmpeg"), "{err}");
        return;
    };
    let root = "ffmpeg-master-latest-x-gpl";
    let archive = archive_bytes(
        &src.archive,
        &[
            (
                format!("{root}/bin/{}", exe_name("ffmpeg")),
                b"FFMPEG".to_vec(),
            ),
            (
                format!("{root}/bin/{}", exe_name("ffprobe")),
                b"FFPROBE".to_vec(),
            ),
            (format!("{root}/bin/{}", exe_name("ffplay")), b"no".to_vec()),
            (format!("{root}/doc/ffmpeg.html"), b"doc".to_vec()),
        ],
    );
    publish(&e.server, &src, "2026-10-08", &src.asset, &archive, None);

    e.mgr
        .install(DepId::Ffmpeg, Events::default().callback())
        .await
        .unwrap();

    assert_eq!(
        std::fs::read(e.bin.join(exe_name("ffmpeg"))).unwrap(),
        b"FFMPEG"
    );
    assert_eq!(
        std::fs::read(e.bin.join(exe_name("ffprobe"))).unwrap(),
        b"FFPROBE"
    );
    assert_executable(&e.bin.join(exe_name("ffprobe")));
    assert!(!e.bin.join(exe_name("ffplay")).exists());
    no_leftovers(&e.bin);
    let entry = Manifest::load(&e.bin).get(DepId::Ffmpeg).cloned().unwrap();
    assert_eq!(entry.tag, "latest");
    assert_eq!(entry.revision, "latest@2026-10-08T00:00:00Z");
    assert_eq!(entry.files.len(), 2);

    let tools = e.mgr.tools().await;
    assert_eq!(tools.ffmpeg_dir.as_deref(), Some(e.bin.as_path()));
}

#[tokio::test]
async fn checksum_mismatch_keeps_installed_binary() {
    let e = env();
    let src = source(DepId::Ytdlp).unwrap();
    let v1 = publish(&e.server, &src, "2026.01.01", &src.asset, b"ytdlp-v1", None);
    e.mgr
        .install(DepId::Ytdlp, Events::default().callback())
        .await
        .unwrap();
    for mut m in v1 {
        m.delete();
    }

    publish(
        &e.server,
        &src,
        "2026.02.02",
        &src.asset,
        b"tampered",
        Some(&sha(b"what-was-published")),
    );
    let events = Events::default();
    let err = e
        .mgr
        .install(DepId::Ytdlp, events.callback())
        .await
        .unwrap_err();
    assert!(format!("{err:#}").contains("checksum mismatch"), "{err:#}");

    let installed = e.bin.join(exe_name("yt-dlp"));
    assert_eq!(std::fs::read(&installed).unwrap(), b"ytdlp-v1");
    assert_eq!(
        Manifest::load(&e.bin).get(DepId::Ytdlp).unwrap().tag,
        "2026.01.01"
    );
    no_leftovers(&e.bin);
    let last = events.last();
    assert_eq!(last.phase, DepPhase::Error);
    assert!(last.message.unwrap().contains("checksum mismatch"));
}

/// It is what people copy to report it.
#[tokio::test]
async fn the_error_of_an_install_does_not_say_whose_it_is() {
    let e = env_in(home::folder());
    std::fs::write(&e.bin, "not a folder").unwrap();
    let events = Events::default();
    let failed = e.mgr.install(DepId::Ytdlp, events.callback()).await;
    let place = e.bin.to_string_lossy();
    let shown = format!("create {}: ", without_home(&place));
    let detail = CommandError::from(failed.unwrap_err()).detail;
    assert!(detail.starts_with(&shown), "{detail}");
    assert_eq!(events.last().message.unwrap(), detail);
    assert!(!cfg!(windows) || !shown.contains(&*place), "{shown}");

    // Nor that of one that is there and does not run.
    std::fs::remove_file(&e.bin).unwrap();
    std::fs::create_dir(&e.bin).unwrap();
    let broken = e.bin.join(exe_name("yt-dlp"));
    std::fs::write(&broken, "not a program").unwrap();
    let report = e.mgr.report(false).await.unwrap();
    let mut deps = report.deps.into_iter();
    let status = deps.find(|one| one.id == DepId::Ytdlp).unwrap();
    let detail = status.error.unwrap();
    let shown = format!(
        "could not run {}: ",
        without_home(&broken.to_string_lossy())
    );
    assert!(detail.starts_with(&shown), "{detail}");
}

#[tokio::test]
async fn a_tool_that_came_into_use_meanwhile_is_not_replaced() {
    let e = env();
    let src = source(DepId::Ytdlp).unwrap();
    let v1 = publish(&e.server, &src, "2026.01.01", &src.asset, b"ytdlp-v1", None);
    let install = |free: bool| {
        let free = move || {
            anyhow::ensure!(free, "in use");
            Ok(())
        };
        let progress = Events::default().callback();
        e.mgr.install_if(DepId::Ytdlp, progress, free)
    };
    install(true).await.unwrap();
    for mut m in v1 {
        m.delete();
    }
    publish(&e.server, &src, "2026.02.02", &src.asset, b"ytdlp-v2", None);
    let busy = install(false).await.unwrap_err();
    assert_eq!(busy.to_string(), "in use");
    let installed = e.bin.join(exe_name("yt-dlp"));
    assert_eq!(std::fs::read(&installed).unwrap(), b"ytdlp-v1");
    let entry = Manifest::load(&e.bin).get(DepId::Ytdlp).cloned().unwrap();
    assert_eq!(entry.tag, "2026.01.01");
    no_leftovers(&e.bin);
}

#[tokio::test]
async fn update_replaces_previous_version() {
    let e = env();
    let src = source(DepId::Ytdlp).unwrap();
    let v1 = publish(&e.server, &src, "2026.01.01", &src.asset, b"ytdlp-v1", None);
    e.mgr
        .install(DepId::Ytdlp, Events::default().callback())
        .await
        .unwrap();

    let st = |r: &ymd_core::model::DepsReport| {
        r.deps
            .iter()
            .find(|d| d.id == DepId::Ytdlp)
            .cloned()
            .unwrap()
    };
    let before = st(&e.mgr.report(true).await.unwrap());
    assert_eq!(before.latest.as_deref(), Some("2026.01.01"));
    assert!(!before.update_available);

    for mut m in v1 {
        m.delete();
    }
    publish(&e.server, &src, "2026.02.02", &src.asset, b"ytdlp-v2", None);
    let outdated = st(&e.mgr.report(true).await.unwrap());
    assert_eq!(outdated.latest.as_deref(), Some("2026.02.02"));
    assert!(outdated.update_available);

    e.mgr
        .install(DepId::Ytdlp, Events::default().callback())
        .await
        .unwrap();
    assert_eq!(
        std::fs::read(e.bin.join(exe_name("yt-dlp"))).unwrap(),
        b"ytdlp-v2"
    );
    no_leftovers(&e.bin);
    let after = st(&e.mgr.report(true).await.unwrap());
    assert!(!after.update_available);
    assert_eq!(
        Manifest::load(&e.bin).get(DepId::Ytdlp).unwrap().tag,
        "2026.02.02"
    );
}

#[tokio::test]
async fn remove_deletes_only_managed_files() {
    let e = env();
    let src = source(DepId::Node).unwrap();
    let archive = node_archive(&src, "v24.21.0", b"node-bin");
    publish_node(
        &e.server,
        &src,
        &[("v24.21.0", true)],
        "v24.21.0",
        &archive,
        None,
    );
    e.mgr
        .install(DepId::Node, Events::default().callback())
        .await
        .unwrap();
    std::fs::write(e.bin.join("unrelated.txt"), b"keep").unwrap();

    e.mgr.remove(DepId::Node).await.unwrap();
    assert!(!e.bin.join(exe_name("node")).exists());
    assert!(e.bin.join("unrelated.txt").exists());
    assert!(Manifest::load(&e.bin).get(DepId::Node).is_none());
    let report = e.mgr.report(false).await.unwrap();
    assert_ne!(node_status(&report).state, DepState::Installed);
    assert!(report.js_runtimes_found.iter().all(|r| !r.managed));

    // Removing something that is not installed is a no-op.
    e.mgr.remove(DepId::Atomicparsley).await.unwrap();
}

#[tokio::test]
async fn without_any_sum_it_is_installed_and_not_verified() {
    let e = env();
    let Some((id, src)) = [DepId::Atomicparsley, DepId::Aria2c]
        .into_iter()
        .find_map(|id| source(id).map(|s| (id, s)))
    else {
        return; // neither can be downloaded on this platform (Linux arm64)
    };
    assert!(matches!(src.checksum, Checksum::GitHub(_)));
    let asset_name = if src.asset_is_prefix {
        "aria2-1.37.0-win-64bit-build1.zip".to_string()
    } else {
        src.asset.clone()
    };
    let bin_name = exe_name(&src.binaries[0]);
    let zip = zip_bytes(&[(format!("pkg/{bin_name}"), b"tool".to_vec())]);
    publish(&e.server, &src, "20240608", &asset_name, &zip, None);

    let events = Events::default();
    e.mgr.install(id, events.callback()).await.unwrap();
    assert!(!events.phases().contains(&DepPhase::Verifying));
    assert_eq!(std::fs::read(e.bin.join(&bin_name)).unwrap(), b"tool");
    let report = e.mgr.report(false).await.unwrap();
    let st = report.deps.iter().find(|d| d.id == id).unwrap();
    assert_eq!(st.state, DepState::Installed);
    assert!(!st.verified);
    assert!(st.can_install);
}

/// AtomicParsley with a release of the test as the one that ymd knows, and its archive. It is the entry
/// of Linux, so that it is the same on every system.
fn known_tool(tag: &'static str, program: &[u8]) -> (DepSpec, Vec<u8>) {
    let linux = Platform {
        os: catalog::Os::Linux,
        arch: catalog::Arch::X86_64,
    };
    let repo = catalog::channel_repo(CHANNEL);
    let mut spec = catalog::spec(DepId::Atomicparsley, linux, repo);
    let archive = tool_zip(program);
    let source = spec.source.as_mut().unwrap();
    source.checksum = Checksum::GitHub(Known {
        tag,
        asset: TOOL_ASSET,
        sha256: sha(&archive).leak(),
        program: sha(program).leak(),
    });
    (spec, archive)
}

const TOOL_ASSET: &str = "AtomicParsleyLinux.zip";

fn tool_zip(program: &[u8]) -> Vec<u8> {
    zip_bytes(&[(exe_name("AtomicParsley"), program.to_vec())])
}

async fn tool_status(mgr: &DepsManager, check_latest: bool) -> ymd_core::model::DepStatus {
    let report = mgr.report(check_latest).await.unwrap();
    let mut deps = report.deps.into_iter();
    deps.find(|d| d.id == DepId::Atomicparsley).unwrap()
}

#[tokio::test]
async fn the_release_that_ymd_knows_is_verified_without_a_sum_of_github() {
    let e = env();
    let (spec, archive) = known_tool("v1", b"tool-v1");
    let source = spec.source.clone().unwrap();
    let mgr = e.mgr.with_spec(spec);
    let other = tool_zip(b"something else");
    // Not even if GitHub says that it is right: somebody changed the file of that release.
    for of_github in [None, Some(sha(&other))] {
        let sum = of_github.as_deref();
        let changed = publish(&e.server, &source, "v1", TOOL_ASSET, &other, sum);
        let install = mgr.install(DepId::Atomicparsley, Events::default().callback());
        let error = format!("{:#}", install.await.unwrap_err());
        assert!(error.contains("checksum mismatch"), "{error}");
        assert!(!e.bin.join(exe_name("AtomicParsley")).exists());
        no_leftovers(&e.bin);
        for mut mock in changed {
            mock.delete();
        }
    }

    publish(&e.server, &source, "v1", TOOL_ASSET, &archive, None);
    let events = Events::default();
    mgr.install(DepId::Atomicparsley, events.callback())
        .await
        .unwrap();
    assert!(events.phases().contains(&DepPhase::Verifying));
    let after = tool_status(&mgr, false).await;
    assert_eq!(after.state, DepState::Installed);
    assert!(after.verified);
}

#[tokio::test]
async fn a_newer_release_is_verified_with_the_sum_of_github() {
    let e = env();
    let (spec, first) = known_tool("v1", b"tool-v1");
    let source = spec.source.clone().unwrap();
    let mgr = e.mgr.with_spec(spec);
    let program = e.bin.join(exe_name("AtomicParsley"));
    let old = publish(&e.server, &source, "v1", TOOL_ASSET, &first, None);
    mgr.install(DepId::Atomicparsley, Events::default().callback())
        .await
        .unwrap();
    for mut mock in old {
        mock.delete();
    }

    // It is offered without a new version of ymd, and what does not match is not installed.
    let second = tool_zip(b"tool-v2");
    let wrong = sha(b"another file");
    let broken = publish(&e.server, &source, "v2", TOOL_ASSET, &second, Some(&wrong));
    assert!(tool_status(&mgr, true).await.update_available);
    let install = mgr.install(DepId::Atomicparsley, Events::default().callback());
    let error = format!("{:#}", install.await.unwrap_err());
    assert!(error.contains("checksum mismatch"), "{error}");
    assert_eq!(std::fs::read(&program).unwrap(), b"tool-v1");
    for mut mock in broken {
        mock.delete();
    }

    let right = sha(&second);
    publish(&e.server, &source, "v2", TOOL_ASSET, &second, Some(&right));
    mgr.install(DepId::Atomicparsley, Events::default().callback())
        .await
        .unwrap();
    assert_eq!(std::fs::read(&program).unwrap(), b"tool-v2");
    let after = tool_status(&mgr, true).await;
    assert!(after.verified && !after.update_available, "{after:?}");
}

/// Before ymd knew any sum, these tools were written down as not verified.
#[tokio::test]
async fn a_copy_from_before_is_verified_without_downloading_it_again() {
    let e = env();
    let (spec, archive) = known_tool("v1", b"tool-v1");
    let source = spec.source.clone().unwrap();
    let mgr = e.mgr.with_spec(spec);
    publish(&e.server, &source, "v1", TOOL_ASSET, &archive, None);
    mgr.install(DepId::Atomicparsley, Events::default().callback())
        .await
        .unwrap();
    let key = manifest::key(DepId::Atomicparsley);
    manifest::update(&e.bin, |m| m.deps.get_mut(key).unwrap().verified = false).unwrap();
    assert!(tool_status(&mgr, false).await.verified);

    // It is what is there that counts.
    std::fs::write(e.bin.join(exe_name("AtomicParsley")), b"tool-v0").unwrap();
    let changed = tool_status(&mgr, false).await;
    assert_eq!(changed.state, DepState::Installed);
    assert!(!changed.verified);
}

// ───────────────────────────── Transcriber ─────────────────────────────

const PROGRAM: &str = "/pinned/program";
const MODEL: &str = "/pinned/model";

/// The transcriber with files of the test instead of the real ones. It is the entry of Linux, so
/// that it is the same on every system.
fn transcriber(
    server: &MockServer,
    version: &str,
    model_name: &str,
) -> (DepSpec, Vec<u8>, Vec<u8>) {
    let linux = Platform {
        os: catalog::Os::Linux,
        arch: catalog::Arch::X86_64,
    };
    let mut spec = catalog::spec(DepId::Transcriber, linux, catalog::channel_repo(CHANNEL));
    let exe = exe_name("ymd-transcribe");
    let license = ("./LICENSE".to_string(), b"MIT".to_vec());
    let archive = tar_gz_bytes(&[license, (format!("./{exe}"), version.as_bytes().to_vec())]);
    let model = b"a speech model".repeat(1000);
    let pin = |name: &str, path: &str, body: &[u8]| Pin {
        name: name.to_string().into(),
        url: server.url(path).into(),
        bytes: body.len() as u64,
        sha256: sha(body).into(),
    };
    let source = spec.source.as_mut().unwrap();
    source.tag = Some(version.into());
    source.checksum = Checksum::Pinned(pin("program.tar.gz", PROGRAM, &archive));
    spec.model = Some(pin(model_name, MODEL, &model));
    (spec, archive, model)
}

fn serve<'a>(server: &'a MockServer, path: &str, body: &[u8]) -> httpmock::Mock<'a> {
    let (path, body) = (path.to_string(), body.to_vec());
    server.mock(|when, then| {
        when.method(GET).path(path);
        then.status(200).body(body);
    })
}

async fn transcriber_status(mgr: &DepsManager) -> ymd_core::model::DepStatus {
    let report = mgr.report(false).await.unwrap();
    let mut deps = report.deps.into_iter();
    deps.find(|d| d.id == DepId::Transcriber).unwrap()
}

#[tokio::test]
async fn installs_the_transcriber_with_its_model_and_removes_both() {
    let e = env();
    let (spec, archive, model) = transcriber(&e.server, "v0.1.0", "speech.gguf");
    let mgr = e.mgr.with_spec(spec);
    serve(&e.server, PROGRAM, &archive);
    serve(&e.server, MODEL, &model);

    let before = transcriber_status(&mgr).await;
    assert_eq!(before.state, DepState::Missing);
    // What is going to be downloaded, known without the network.
    assert_eq!(before.size, Some((archive.len() + model.len()) as u64));
    assert_eq!(mgr.transcriber(), Transcriber::Missing);

    let events = Events::default();
    mgr.install(DepId::Transcriber, events.callback())
        .await
        .unwrap();
    assert_eq!(
        events.phases(),
        [
            DepPhase::Resolving,
            DepPhase::Downloading,
            DepPhase::Verifying,
            DepPhase::Extracting,
            DepPhase::Downloading,
            DepPhase::Verifying,
            DepPhase::Done
        ]
    );
    let exe = e.bin.join(exe_name("ymd-transcribe"));
    assert_executable(&exe);
    assert_eq!(std::fs::read(e.bin.join("speech.gguf")).unwrap(), model);
    assert!(!e.bin.join("LICENSE").exists());
    no_leftovers(&e.bin);
    let Transcriber::Ready(engine) = mgr.transcriber() else {
        panic!("it is installed");
    };
    assert_eq!(
        (engine.exe, engine.model),
        (exe.clone(), e.bin.join("speech.gguf"))
    );
    let after = transcriber_status(&mgr).await;
    assert_eq!(after.state, DepState::Installed);
    assert!(after.verified && !after.update_available);
    assert_eq!(after.size, Some(("v0.1.0".len() + model.len()) as u64));

    // One without the other is of no use, and only what is missing is downloaded.
    std::fs::remove_file(&exe).unwrap();
    let cut = transcriber_status(&mgr).await;
    assert_eq!(cut.state, DepState::Missing);
    assert_eq!(cut.size, Some(archive.len() as u64));
    std::fs::write(&exe, "v0.1.0").unwrap();
    std::fs::write(e.bin.join("speech.gguf"), b"cut").unwrap();
    assert_eq!(mgr.transcriber(), Transcriber::Missing);
    assert_eq!(transcriber_status(&mgr).await.state, DepState::Missing);

    mgr.remove(DepId::Transcriber).await.unwrap();
    assert!(!exe.exists() && !e.bin.join("speech.gguf").exists());
}

/// Only what ymd put there is run, even if everything seems to be in its place.
#[tokio::test]
async fn a_transcriber_ymd_did_not_install_is_not_run() {
    let e = env();
    let (spec, archive, model) = transcriber(&e.server, "v0.1.0", "speech.gguf");
    let mgr = e.mgr.with_spec(spec);
    let program = serve(&e.server, PROGRAM, &archive);
    let speech = serve(&e.server, MODEL, &model);
    let exe = e.bin.join(exe_name("ymd-transcribe"));
    std::fs::create_dir_all(&e.bin).unwrap();
    std::fs::write(&exe, b"another").unwrap();
    std::fs::write(e.bin.join("speech.gguf"), &model).unwrap();
    assert_eq!(mgr.transcriber(), Transcriber::Missing);
    assert_eq!(transcriber_status(&mgr).await.state, DepState::Missing);

    mgr.install(DepId::Transcriber, Events::default().callback())
        .await
        .unwrap();
    assert_eq!(std::fs::read(&exe).unwrap(), b"v0.1.0");
    assert!(matches!(mgr.transcriber(), Transcriber::Ready(_)));
    // The model was the good one.
    assert_eq!((program.calls(), speech.calls()), (1, 0));
}

/// S4: the same for the program of Karaoke. There is none for every system, so all of its entry is
/// of the test.
#[tokio::test]
async fn a_karaoke_program_ymd_did_not_install_is_not_run() {
    let e = env();
    let expected = match karaoke::program(Platform::current()) {
        Some(_) => Karaoke::Missing,
        None => Karaoke::Unavailable,
    };
    assert_eq!(e.mgr.karaoke(), expected);
    let exe = exe_name(karaoke::EXE);
    let archive = tar_gz_bytes(&[(format!("./{exe}"), b"v0.1.0".to_vec())]);
    let mut spec = catalog::spec(DepId::Karaoke, Platform::current(), "");
    spec.source = Some(Source {
        host: Host::GitHub,
        repo: karaoke::REPO.into(),
        tag: Some(karaoke::VERSION.into()),
        asset: "program.tar.gz".into(),
        asset_is_prefix: false,
        archive: ArchiveKind::TarGz,
        binaries: vec![karaoke::EXE.into()],
        checksum: Checksum::Pinned(Pin {
            name: "program.tar.gz".into(),
            url: e.server.url(PROGRAM).into(),
            bytes: archive.len() as u64,
            sha256: sha(&archive).into(),
        }),
    });
    let mut next = spec.clone();
    let mgr = e.mgr.with_spec(spec);
    let exe = e.bin.join(exe);
    std::fs::create_dir_all(&e.bin).unwrap();
    std::fs::write(&exe, b"another").unwrap();
    assert_eq!(mgr.karaoke(), Karaoke::Missing);

    // One that is not the pinned one is refused, and what there was stays as it was.
    let altered = [&archive[..archive.len() - 1], b"x"].concat();
    let mut program = serve(&e.server, PROGRAM, &altered);
    let failed = mgr
        .install(DepId::Karaoke, Events::default().callback())
        .await;
    assert!(failed.is_err());
    assert_eq!(std::fs::read(&exe).unwrap(), b"another");
    program.delete();

    serve(&e.server, PROGRAM, &archive);
    let installed = mgr
        .install(DepId::Karaoke, Events::default().callback())
        .await;
    installed.unwrap();
    assert_eq!(std::fs::read(&exe).unwrap(), b"v0.1.0");
    assert_eq!(mgr.karaoke(), Karaoke::Ready(exe.clone()));

    // The next ymd goes with another one: this one is not run until it is updated, and it says so.
    if let Some(source) = &mut next.source {
        source.tag = Some("v9.9.9".into());
    }
    let mgr = mgr.with_spec(next);
    assert_eq!(mgr.karaoke(), Karaoke::Missing);
    let report = mgr.report(false).await.unwrap();
    let karaoke = report.deps.iter().find(|dep| dep.id == DepId::Karaoke);
    let karaoke = karaoke.map(|dep| (dep.state, dep.update_available));
    assert_eq!(karaoke, Some((DepState::Installed, true)));
    let updated = mgr
        .install(DepId::Karaoke, Events::default().callback())
        .await;
    updated.unwrap();
    assert_eq!(mgr.karaoke(), Karaoke::Ready(exe.clone()));
    mgr.remove(DepId::Karaoke).await.unwrap();
    assert!(!exe.exists());
}

/// A server that doesn't say how long the file is, and sends more.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_download_that_does_not_end_is_cut() {
    use std::io::{Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/file", server.local_addr().unwrap());
    let sending = std::thread::spawn(move || {
        let (mut to, _) = server.accept().unwrap();
        let _ = to.read(&mut [0; 4096]).unwrap();
        to.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")
            .unwrap();
        while to.write_all(&[7; 4096]).is_ok() {}
    });
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    let http = reqwest::Client::new();
    let failed = download::to_file(&http, &url, &file, Size::Exactly(100_000), |_, _| {}).await;
    assert!(failed.unwrap_err().to_string().contains("longer"));
    assert!(std::fs::metadata(&file).unwrap().len() <= 100_000);
    drop(http);
    sending.join().unwrap();
}

/// ymd carries the size and the checksum of both files, and takes nothing else.
#[tokio::test]
async fn a_file_that_is_not_the_pinned_one_is_refused() {
    let e = env();
    let (spec, archive, model) = transcriber(&e.server, "v0.1.0", "speech.gguf");
    let mgr = e.mgr.with_spec(spec);
    let altered = |body: &[u8]| {
        let mut body = body.to_vec();
        body[100] ^= 1;
        body
    };
    let longer = |body: &[u8]| [body, b"more"].concat();
    for (program, speech) in [
        (altered(&archive), model.clone()),
        (longer(&archive), model.clone()),
        (archive.clone(), altered(&model)),
        (archive.clone(), longer(&model)),
        (archive.clone(), model[..100].to_vec()),
    ] {
        let mut program = serve(&e.server, PROGRAM, &program);
        let mut speech = serve(&e.server, MODEL, &speech);
        let events = Events::default();
        let failed = mgr.install(DepId::Transcriber, events.callback()).await;
        assert!(failed.is_err());
        assert_eq!(events.last().phase, DepPhase::Error);
        assert_eq!(std::fs::read_dir(&e.bin).unwrap().count(), 0);
        program.delete();
        speech.delete();
    }
}

#[tokio::test]
async fn an_update_keeps_a_good_model_and_drops_an_old_one() {
    let e = env();
    let install = async |version: &str, model_name: &str| {
        let (spec, archive, model) = transcriber(&e.server, version, model_name);
        let paths = AppPaths::new(
            e.bin.join("data"),
            e.bin.join("config"),
            Some(e.bin.to_str().unwrap()),
        );
        let mgr = DepsManager::with_endpoints(paths, CHANNEL, e.server.base_url(), "".into());
        let mgr = mgr.with_spec(spec);
        let update = transcriber_status(&mgr).await.update_available;
        let mut program = serve(&e.server, PROGRAM, &archive);
        let mut speech = serve(&e.server, MODEL, &model);
        mgr.install(DepId::Transcriber, Events::default().callback())
            .await
            .unwrap();
        let downloads = (program.calls(), speech.calls());
        program.delete();
        speech.delete();
        assert!(!transcriber_status(&mgr).await.update_available);
        (update, downloads)
    };
    assert_eq!(install("v0.1.0", "a.gguf").await, (false, (1, 1)));
    // Known without asking anybody whether there is something new.
    assert_eq!(install("v0.2.0", "a.gguf").await, (true, (1, 0)));
    let exe = e.bin.join(exe_name("ymd-transcribe"));
    assert_eq!(std::fs::read(&exe).unwrap(), b"v0.2.0");
    // A model that got damaged is downloaded again.
    let damaged = b"A speech model".repeat(1000);
    std::fs::write(e.bin.join("a.gguf"), damaged).unwrap();
    assert_eq!(install("v0.2.0", "a.gguf").await, (false, (1, 1)));
    install("v0.3.0", "b.gguf").await;
    assert!(e.bin.join("b.gguf").is_file() && !e.bin.join("a.gguf").exists());

    // One that doesn't arrive as it should leaves everything as it was.
    let (spec, archive, model) = transcriber(&e.server, "v0.4.0", "c.gguf");
    let mgr = e.mgr.with_spec(spec);
    serve(&e.server, PROGRAM, &archive);
    serve(&e.server, MODEL, &model[1..]);
    let failed = mgr.install(DepId::Transcriber, Events::default().callback());
    assert!(failed.await.is_err());
    assert_eq!(std::fs::read(&exe).unwrap(), b"v0.3.0");
    assert!(e.bin.join("b.gguf").is_file() && !e.bin.join("c.gguf").exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_install_can_be_canceled() {
    let e = env();
    let (spec, archive, model) = transcriber(&e.server, "v0.1.0", "speech.gguf");
    let mgr = Arc::new(e.mgr.with_spec(spec));
    serve(&e.server, PROGRAM, &archive);
    let mut slow = e.server.mock(|when, then| {
        when.method(GET).path(MODEL);
        then.status(200)
            .delay(std::time::Duration::from_secs(20))
            .body(&model);
    });
    // Nothing to cancel yet: it does not count for the next one.
    mgr.cancel(DepId::Transcriber);
    let events = Events::default();
    let install = {
        let (mgr, progress) = (Arc::clone(&mgr), events.callback());
        tokio::spawn(async move { mgr.install(DepId::Transcriber, progress).await })
    };
    let started = std::time::Instant::now();
    while !events.phases().contains(&DepPhase::Extracting) {
        assert!(started.elapsed().as_secs() < 10);
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    // While it installs there is nothing to transcribe with.
    assert_eq!(mgr.transcriber(), Transcriber::Missing);
    // Another one waits for its turn. Nobody wants that one either.
    let mut second = Box::pin(mgr.install(DepId::Transcriber, Events::default().callback()));
    assert!(futures_util::poll!(&mut second).is_pending());
    // As when the folder of the tools changes.
    mgr.cancel_all();
    let ended = install.await.unwrap().unwrap_err();
    assert!(ended.is::<Canceled>());
    assert!(second.await.unwrap_err().is::<Canceled>());
    assert!(started.elapsed().as_secs() < 10);
    assert_eq!(events.last().phase, DepPhase::Canceled);
    assert_eq!(std::fs::read_dir(&e.bin).unwrap().count(), 0);

    slow.delete();
    serve(&e.server, MODEL, &model);
    mgr.install(DepId::Transcriber, events.callback())
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_install_canceled_while_it_extracts_leaves_nothing() {
    const SIZE: usize = 20_000_000;
    let e = env();
    let (mut spec, _, model) = transcriber(&e.server, "v0.1.0", "speech.gguf");
    let exe = exe_name("ymd-transcribe");
    let archive = tar_gz_bytes(&[(exe.clone(), vec![7; SIZE])]);
    spec.source.as_mut().unwrap().checksum = Checksum::Pinned(Pin {
        name: "program.tar.gz".into(),
        url: e.server.url(PROGRAM).into(),
        bytes: archive.len() as u64,
        sha256: sha(&archive).into(),
    });
    let mgr = Arc::new(e.mgr.with_spec(spec));
    serve(&e.server, PROGRAM, &archive);
    serve(&e.server, MODEL, &model);
    let cancel: ProgressFn = {
        let mgr = Arc::clone(&mgr);
        Arc::new(move |p| {
            if p.phase == DepPhase::Extracting {
                mgr.cancel(DepId::Transcriber);
            }
        })
    };
    let canceled = mgr.install(DepId::Transcriber, cancel).await;
    assert!(canceled.unwrap_err().is::<Canceled>());
    assert_eq!(std::fs::read_dir(&e.bin).unwrap().count(), 0);
    mgr.install(DepId::Transcriber, Events::default().callback())
        .await
        .unwrap();
    let installed = std::fs::metadata(e.bin.join(exe)).unwrap();
    assert_eq!(installed.len(), SIZE as u64);
}

/// Outside the tests, where everything is served from this computer, nothing goes without HTTPS.
#[tokio::test]
async fn plain_http_is_refused() {
    let e = env();
    let (spec, archive, _) = transcriber(&e.server, "v0.1.0", "speech.gguf");
    let program = serve(&e.server, PROGRAM, &archive);
    let mgr = DepsManager::new(e.mgr.paths.clone(), CHANNEL).with_spec(spec);
    let failed = mgr.install(DepId::Transcriber, Events::default().callback());
    assert!(failed.await.is_err());
    assert_eq!(program.calls(), 0);
}

#[tokio::test]
async fn api_failures_surface_as_errors() {
    let e = env();
    let src = source(DepId::Ytdlp).unwrap();
    e.server.mock(|when, then| {
        when.method(GET)
            .path(format!("/repos/{}/releases/latest", src.repo));
        then.status(403).header("x-ratelimit-remaining", "0");
    });
    let events = Events::default();
    let err = e
        .mgr
        .install(DepId::Ytdlp, events.callback())
        .await
        .unwrap_err();
    assert!(err.to_string().contains("rate limit"), "{err:#}");
    assert_eq!(events.last().phase, DepPhase::Error);
    assert!(!e.bin.join(exe_name("yt-dlp")).exists());

    // The report still renders; the failure lands in `error`.
    let report = e.mgr.report(true).await.unwrap();
    let st = report.deps.iter().find(|d| d.id == DepId::Ytdlp).unwrap();
    assert!(st.latest.is_none());
    if st.state == DepState::Missing {
        assert!(st
            .error
            .as_deref()
            .unwrap()
            .contains("could not check for updates"));
    }
}

#[tokio::test]
async fn missing_asset_in_release_is_an_error() {
    let e = env();
    let src = source(DepId::Ytdlp).unwrap();
    publish(&e.server, &src, "2026.01.01", "yt-dlp_x86.exe", b"x", None);
    let err = e
        .mgr
        .install(DepId::Ytdlp, Events::default().callback())
        .await
        .unwrap_err();
    assert!(err.to_string().contains("no asset"), "{err:#}");
}

/// Real network: installs every dep that has a source on this platform into a temp dir.
/// `cargo test -p ymd-core --features test-support --test deps_manager -- --ignored --nocapture`
#[tokio::test]
#[ignore = "downloads ~300 MB from GitHub"]
async fn real_network_smoke() {
    let dir = tempfile::tempdir().unwrap();
    let keep = std::env::var_os("YMD_SMOKE_DIR").map(PathBuf::from);
    let bin = keep.unwrap_or_else(|| dir.path().join("bin"));
    let paths = AppPaths::new(
        dir.path().join("data"),
        dir.path().join("config"),
        Some(bin.to_str().unwrap()),
    );
    let mgr = DepsManager::new(paths, UpdateChannel::Stable);
    for id in DepId::ALL {
        if source(id).is_none() {
            println!("{id:?}: no source on this platform");
            continue;
        }
        let started = std::time::Instant::now();
        mgr.install(id, Events::default().callback())
            .await
            .unwrap_or_else(|e| panic!("{id:?}: {e:#}"));
        println!("{id:?}: installed in {:.1?}", started.elapsed());
    }
    let report = mgr.report(true).await.unwrap();
    for d in &report.deps {
        println!(
            "{:?}: state={:?} version={:?} latest={:?} update={} verified={} path={:?} error={:?}",
            d.id, d.state, d.version, d.latest, d.update_available, d.verified, d.path, d.error
        );
    }
    println!("js_runtime={:?}", report.js_runtime);
    println!("js_runtimes_found={:?}", report.js_runtimes_found);
    for id in DepId::ALL {
        if source(id).is_some() {
            let d = report.deps.iter().find(|d| d.id == id).unwrap();
            assert_eq!(d.state, DepState::Installed);
            assert!(d.version.is_some(), "{d:?}");
            assert!(d.verified, "{d:?}");
            assert!(!d.update_available, "{d:?}");
        }
    }
}

/// Real network: resolves the current Node.js LTS on nodejs.org, downloads it, checks
/// `SHASUMS256.txt`, extracts `node` and runs it. Set `YMD_SMOKE_DIR` to keep the bin dir.
/// `cargo test -p ymd-core --features test-support --test deps_manager real_node_smoke -- --ignored --nocapture`
#[tokio::test]
#[ignore = "downloads ~30 MB from nodejs.org"]
async fn real_node_smoke() {
    let dir = tempfile::tempdir().unwrap();
    let keep = std::env::var_os("YMD_SMOKE_DIR").map(PathBuf::from);
    let bin = keep.unwrap_or_else(|| dir.path().join("bin"));
    let paths = AppPaths::new(
        dir.path().join("data"),
        dir.path().join("config"),
        Some(bin.to_str().unwrap()),
    );
    let mgr = DepsManager::new(paths, UpdateChannel::Stable);
    let started = std::time::Instant::now();
    mgr.install(DepId::Node, Events::default().callback())
        .await
        .unwrap_or_else(|e| panic!("node: {e:#}"));
    println!("node: installed in {:.1?}", started.elapsed());
    let entry = Manifest::load(&bin).get(DepId::Node).cloned().unwrap();
    println!("manifest: {entry:?}");
    assert!(entry.verified);
    let st = node_status(&mgr.report(true).await.unwrap());
    println!("status: {st:?}");
    assert_eq!(st.state, DepState::Installed);
    let major = st
        .version
        .as_deref()
        .and_then(|v| v.split('.').next())
        .and_then(|m| m.parse::<u64>().ok())
        .unwrap();
    assert!(major >= nodejs::MIN_MAJOR, "{st:?}");
    assert_eq!(
        st.latest.as_deref().map(|l| l.trim_start_matches('v')),
        st.version.as_deref()
    );
    assert!(!st.update_available, "{st:?}");
    let rt = mgr.tools().await.js_runtime.unwrap();
    println!("js_runtime={rt:?}");
    assert!(rt.managed);
}

// ───────────────────────────── Translator ─────────────────────────────

const PAIRS: [&str; 3] = ["fr-en", "en-es", "en-ja"];

/// Files of the test instead of the real ones, for the entry of Linux.
struct WithTranslator {
    server: MockServer,
    _dir: TempDir,
    bin: PathBuf,
    mgr: DepsManager,
    archive: Vec<u8>,
    models: HashMap<String, Vec<u8>>,
}

fn with_translator(version: &str) -> WithTranslator {
    let e = env();
    let linux = Platform {
        os: catalog::Os::Linux,
        arch: catalog::Arch::X86_64,
    };
    let mut spec = catalog::spec(DepId::Translator, linux, catalog::channel_repo(CHANNEL));
    let exe = format!("./{}", exe_name("ymd-translate"));
    let archive = tar_gz_bytes(&[(exe, version.as_bytes().to_vec())]);
    let pin = |name: String, path: String, body: &[u8]| Pin {
        name: name.into(),
        url: e.server.url(path).into(),
        bytes: body.len() as u64,
        sha256: sha(body).into(),
    };
    let source = spec.source.as_mut().unwrap();
    source.tag = Some(version.into());
    let program = pin("program.tar.gz".into(), PROGRAM.into(), &archive);
    source.checksum = Checksum::Pinned(program);
    let models: HashMap<String, Vec<u8>> = PAIRS
        .iter()
        .map(|pair| {
            let file = |name: String| (format!("./{name}"), format!("{pair} {name}").into_bytes());
            let files: Vec<_> = translator::files(pair).into_iter().map(file).collect();
            (pair.to_string(), tar_gz_bytes(&files))
        })
        .collect();
    let pins = models
        .iter()
        .map(|(pair, body)| {
            (
                pair.clone(),
                pin(format!("{pair}.tar.gz"), language(pair), body),
            )
        })
        .collect();
    WithTranslator {
        server: e.server,
        _dir: e._dir,
        bin: e.bin,
        mgr: e.mgr.with_spec(spec).with_languages(pins),
        archive,
        models,
    }
}

fn language(pair: &str) -> String {
    format!("/pinned/{pair}")
}

async fn translator_status(mgr: &DepsManager) -> ymd_core::model::DepStatus {
    let report = mgr.report(false).await.unwrap();
    let mut deps = report.deps.into_iter();
    deps.find(|d| d.id == DepId::Translator).unwrap()
}

fn pairs(of: &[&str]) -> Vec<String> {
    of.iter().map(ToString::to_string).collect()
}

#[tokio::test]
async fn languages_are_added_one_by_one_and_leave_with_the_translator() {
    let WithTranslator {
        server,
        _dir,
        bin,
        mgr,
        archive,
        models,
    } = with_translator("v0.1.0");
    let program = serve(&server, PROGRAM, &archive);
    let served: HashMap<&str, _> = PAIRS
        .iter()
        .map(|pair| (*pair, serve(&server, &language(pair), &models[*pair])))
        .collect();

    // From its card only the program is downloaded: nobody needs 72 models.
    assert_eq!(mgr.translator(), Translator::Missing);
    let before = translator_status(&mgr).await;
    assert_eq!(before.size, Some(archive.len() as u64));
    mgr.install(DepId::Translator, Events::default().callback())
        .await
        .unwrap();
    let empty = translator_status(&mgr).await;
    assert_eq!(empty.state, DepState::Installed);
    assert!(empty.verified && empty.languages.is_empty());
    assert_eq!(empty.size, Some("v0.1.0".len() as u64));

    // The program that is there stays.
    let events = Events::default();
    mgr.install_languages(&pairs(&["fr-en", "en-es"]), events.callback())
        .await
        .unwrap();
    assert_eq!(events.last().phase, DepPhase::Done);
    // Also when a run doesn't know yet which ones it needs.
    mgr.install_languages(&[], Events::default().callback())
        .await
        .unwrap();
    assert_eq!(program.calls(), 1);
    let Translator::Ready(engine) = mgr.translator() else {
        panic!("it is installed");
    };
    assert_eq!(engine.exe, bin.join(exe_name("ymd-translate")));
    let model = |pair: &str| engine.models.join(pair).join("model.bin");
    assert_eq!(std::fs::read(model("en-es")).unwrap(), b"en-es model.bin");
    let two = translator_status(&mgr).await;
    assert_eq!(two.languages, ["en-es", "fr-en"]);
    assert!(two.size > empty.size);

    // Only what is missing.
    mgr.install_languages(&pairs(&["fr-en", "en-ja"]), Events::default().callback())
        .await
        .unwrap();
    assert!(engine.models.join("en-ja/target.spm").is_file());
    let calls: Vec<_> = PAIRS.iter().map(|pair| served[pair].calls()).collect();
    assert_eq!((program.calls(), calls), (1, vec![1, 1, 1]));
    no_leftovers(&bin);

    // Something of the person's in that folder stays.
    std::fs::write(engine.models.join("mine.txt"), "mine").unwrap();
    mgr.remove(DepId::Translator).await.unwrap();
    assert!(!engine.exe.exists());
    assert_eq!(mgr.translator(), Translator::Missing);
    let left: Vec<_> = std::fs::read_dir(&engine.models).unwrap().collect();
    assert_eq!(left.len(), 1);
}

/// A run asks for both at once when nothing is installed.
#[tokio::test]
async fn the_translator_arrives_with_the_languages_of_a_run() {
    let e = with_translator("v0.1.0");
    serve(&e.server, PROGRAM, &e.archive);
    serve(&e.server, &language("en-es"), &e.models["en-es"]);
    e.mgr
        .install_languages(&pairs(&["en-es"]), Events::default().callback())
        .await
        .unwrap();
    assert!(matches!(e.mgr.translator(), Translator::Ready(_)));
    assert_eq!(translator_status(&e.mgr).await.languages, ["en-es"]);
    e.mgr.remove(DepId::Translator).await.unwrap();
    assert!(!translator::models_dir(&e.bin).exists());
}

/// Like those of the transcriber: ymd carries the size and the checksum, and takes nothing else.
#[tokio::test]
async fn a_language_that_is_not_the_pinned_one_is_refused() {
    let e = with_translator("v0.1.0");
    let mut program = serve(&e.server, PROGRAM, &e.archive);
    let good = &e.models["en-es"];
    let mut altered = good.clone();
    altered[20] ^= 1;
    for body in [altered, [&good[..], b"more"].concat(), good[..50].to_vec()] {
        let mut model = serve(&e.server, &language("en-es"), &body);
        let events = Events::default();
        let wanted = pairs(&["en-es"]);
        assert!(e
            .mgr
            .install_languages(&wanted, events.callback())
            .await
            .is_err());
        assert_eq!(events.last().phase, DepPhase::Error);
        assert_eq!(std::fs::read_dir(&e.bin).unwrap().count(), 0);
        model.delete();
    }
    // One ymd doesn't carry is not even asked for.
    for unknown in ["en-xx", "../en-es"] {
        let wanted = pairs(&[unknown]);
        let failed = e
            .mgr
            .install_languages(&wanted, Events::default().callback());
        assert!(failed.await.is_err(), "{unknown}");
    }
    program.delete();
}

/// The languages are not run, but the program is: a copy ymd didn't make is not used.
#[tokio::test]
async fn a_translator_ymd_did_not_install_is_not_run() {
    let e = with_translator("v0.1.0");
    std::fs::create_dir_all(&e.bin).unwrap();
    std::fs::write(e.bin.join(exe_name("ymd-translate")), b"another").unwrap();
    assert_eq!(e.mgr.translator(), Translator::Missing);
    serve(&e.server, PROGRAM, &e.archive);
    serve(&e.server, &language("en-es"), &e.models["en-es"]);
    e.mgr
        .install_languages(&pairs(&["en-es"]), Events::default().callback())
        .await
        .unwrap();
    let exe = std::fs::read(e.bin.join(exe_name("ymd-translate"))).unwrap();
    assert_eq!(exe, b"v0.1.0");
}

// ───────────────────────────── Separator ─────────────────────────────

const BEST: &str = "/pinned/best";

/// Files of the test instead of the real ones, for the entry of Linux.
struct WithSeparator {
    server: MockServer,
    _dir: TempDir,
    bin: PathBuf,
    mgr: DepsManager,
    spec: DepSpec,
    archive: Vec<u8>,
    fast: Vec<u8>,
    best: Vec<u8>,
}

fn with_separator(version: &str) -> WithSeparator {
    let e = env();
    let linux = Platform {
        os: catalog::Os::Linux,
        arch: catalog::Arch::X86_64,
    };
    let mut spec = catalog::spec(DepId::Separator, linux, catalog::channel_repo(CHANNEL));
    let file = |name: &str| (format!("./{}", exe_name(name)), version.as_bytes().to_vec());
    let archive = tar_gz_bytes(&[file("ymd-separate"), file("ymd-separate-gpu")]);
    let (fast, best) = (b"small".repeat(1000), b"large".repeat(3000));
    let pin = |name: &str, path: &str, body: &[u8]| Pin {
        name: name.to_string().into(),
        url: e.server.url(path).into(),
        bytes: body.len() as u64,
        sha256: sha(body).into(),
    };
    let source = spec.source.as_mut().unwrap();
    source.tag = Some(version.into());
    source.checksum = Checksum::Pinned(pin("program.tar.gz", PROGRAM, &archive));
    spec.model = Some(pin("small.onnx", MODEL, &fast));
    spec.extra = Some(pin("large.gguf", BEST, &best));
    WithSeparator {
        server: e.server,
        _dir: e._dir,
        bin: e.bin,
        mgr: e.mgr.with_spec(spec.clone()),
        spec,
        archive,
        fast,
        best,
    }
}

async fn separator_status(mgr: &DepsManager) -> ymd_core::model::DepStatus {
    let report = mgr.report(false).await.unwrap();
    let mut deps = report.deps.into_iter();
    deps.find(|d| d.id == DepId::Separator).unwrap()
}

fn best_of(mgr: &DepsManager) -> Option<PathBuf> {
    match mgr.separator() {
        Separator::Ready(engine) => engine.best,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn the_large_model_only_comes_when_it_is_asked_for() {
    let e = with_separator("v0.1.0");
    let program = serve(&e.server, PROGRAM, &e.archive);
    let fast = serve(&e.server, MODEL, &e.fast);
    let best = serve(&e.server, BEST, &e.best);
    let mgr = &e.mgr;

    assert_eq!(mgr.separator(), Separator::Missing);
    let size = (e.archive.len() + e.fast.len()) as u64;
    assert_eq!(separator_status(mgr).await.size, Some(size));
    mgr.install(DepId::Separator, Events::default().callback())
        .await
        .unwrap();
    assert_eq!((best.calls(), best_of(mgr)), (0, None));
    assert!(e.bin.join(exe_name("ymd-separate-gpu")).is_file());
    let before = separator_status(mgr).await;
    assert_eq!(before.state, DepState::Installed);
    assert_eq!(
        before.size,
        Some((2 * "v0.1.0".len() + e.fast.len()) as u64)
    );

    // Nothing is missing for the other quality.
    mgr.install_separator(false, Events::default().callback())
        .await
        .unwrap();
    assert_eq!((program.calls(), fast.calls(), best.calls()), (1, 1, 0));

    let events = Events::default();
    mgr.install_separator(true, events.callback())
        .await
        .unwrap();
    assert_eq!(events.last().phase, DepPhase::Done);
    assert_eq!((program.calls(), fast.calls(), best.calls()), (1, 1, 1));
    let model = e.bin.join("large.gguf");
    assert_eq!(best_of(mgr), Some(model.clone()));
    assert_eq!(std::fs::read(&model).unwrap(), e.best);
    let after = separator_status(mgr).await;
    assert_eq!(after.size, before.size.map(|s| s + e.best.len() as u64));
    assert!(after.verified);
    no_leftovers(&e.bin);

    // Cut short, it is as if it were not there.
    std::fs::write(&model, &e.best[1..]).unwrap();
    assert_eq!(best_of(mgr), None);
    mgr.install_separator(true, Events::default().callback())
        .await
        .unwrap();
    assert_eq!(best_of(mgr), Some(model.clone()));

    // It stays with a new version of the programs, and leaves with them.
    let mut spec = e.spec.clone();
    let newer = tar_gz_bytes(&["ymd-separate", "ymd-separate-gpu"].map(|name| {
        let name = format!("./{}", exe_name(name));
        (name, b"v0.2.0".to_vec())
    }));
    let source = spec.source.as_mut().unwrap();
    source.tag = Some("v0.2.0".into());
    source.checksum = Checksum::Pinned(Pin {
        name: "program.tar.gz".into(),
        url: e.server.url("/pinned/newer").into(),
        bytes: newer.len() as u64,
        sha256: sha(&newer).into(),
    });
    serve(&e.server, "/pinned/newer", &newer);
    let mgr =
        DepsManager::with_api_base(mgr.paths.clone(), CHANNEL, e.server.base_url()).with_spec(spec);
    assert!(separator_status(&mgr).await.update_available);
    mgr.install(DepId::Separator, Events::default().callback())
        .await
        .unwrap();
    assert_eq!(best_of(&mgr), Some(model.clone()));
    let exe = std::fs::read(e.bin.join(exe_name("ymd-separate-gpu"))).unwrap();
    assert_eq!(exe, b"v0.2.0");
    std::fs::write(e.bin.join("mine.gguf"), "mine").unwrap();
    mgr.remove(DepId::Separator).await.unwrap();
    let mut left: Vec<_> = std::fs::read_dir(&e.bin)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|name| !name.starts_with('.'))
        .collect();
    left.sort();
    assert_eq!(left, ["mine.gguf"]);
}

/// A run can ask for everything at once.
#[tokio::test]
async fn the_separator_arrives_with_its_large_model() {
    let e = with_separator("v0.1.0");
    serve(&e.server, PROGRAM, &e.archive);
    serve(&e.server, MODEL, &e.fast);
    let mut altered = e.best.clone();
    altered[20] ^= 1;
    for body in [
        altered,
        [&e.best[..], b"more"].concat(),
        e.best[..50].to_vec(),
    ] {
        let mut best = serve(&e.server, BEST, &body);
        let asked = e.mgr.install_separator(true, Events::default().callback());
        assert!(asked.await.is_err());
        assert_eq!(std::fs::read_dir(&e.bin).unwrap().count(), 0);
        best.delete();
    }
    serve(&e.server, BEST, &e.best);
    e.mgr
        .install_separator(true, Events::default().callback())
        .await
        .unwrap();
    assert_eq!(best_of(&e.mgr), Some(e.bin.join("large.gguf")));

    // An antivirus may take one of the two programs: without it, the other finds no graphics card.
    std::fs::remove_file(e.bin.join(exe_name("ymd-separate-gpu"))).unwrap();
    assert!(matches!(e.mgr.separator(), Separator::Missing));
    assert_eq!(separator_status(&e.mgr).await.state, DepState::Missing);
    let again = e
        .mgr
        .install(DepId::Separator, Events::default().callback());
    again.await.unwrap();
    assert_eq!(best_of(&e.mgr), Some(e.bin.join("large.gguf")));
}
