//! Unit tests of [`super`].

use super::*;
use crate::model::{AudioOptions, JsRuntimeInfo, JsRuntimeName, PostProcess, VideoOptions};

fn pp_default() -> PostProcess {
    PostProcess {
        embed_thumbnail: true,
        embed_metadata: true,
        embed_subs: false,
        sub_langs: String::new(),
        sponsorblock_remove: vec![],
        split_artist_title: false,
        square_cover: false,
        normalize_volume: false,
    }
}

fn pp_all() -> PostProcess {
    PostProcess {
        embed_thumbnail: true,
        embed_metadata: true,
        embed_subs: true,
        sub_langs: "es.*,en.*".into(),
        sponsorblock_remove: vec!["sponsor".into(), " selfpromo ".into(), "".into()],
        split_artist_title: true,
        square_cover: true,
        normalize_volume: true,
    }
}

fn pp_off() -> PostProcess {
    PostProcess {
        embed_thumbnail: false,
        embed_metadata: false,
        embed_subs: false,
        sub_langs: String::new(),
        sponsorblock_remove: vec![],
        split_artist_title: false,
        square_cover: false,
        normalize_volume: false,
    }
}

fn video(id: &str, h: Option<u32>, c: VideoContainer) -> Preset {
    Preset {
        id: id.into(),
        name: id.into(),
        kind: MediaKind::Video,
        video: VideoOptions {
            max_height: h,
            container: c,
        },
        audio: AudioOptions {
            format: AudioFormat::Best,
            quality: "0".into(),
        },
        postprocess: pp_default(),
        output_dir: None,
        builtin: true,
    }
}

fn audio(id: &str, f: AudioFormat, q: &str) -> Preset {
    Preset {
        id: id.into(),
        name: id.into(),
        kind: MediaKind::Audio,
        video: VideoOptions {
            max_height: None,
            container: VideoContainer::Any,
        },
        audio: AudioOptions {
            format: f,
            quality: q.into(),
        },
        postprocess: pp_default(),
        output_dir: None,
        builtin: true,
    }
}

fn presets() -> Vec<Preset> {
    vec![
        video("best", None, VideoContainer::Any),
        video("mp4-1080", Some(1080), VideoContainer::Mp4),
        video("mp4-720", Some(720), VideoContainer::Mp4),
        audio("mp3-320", AudioFormat::Mp3, "320K"),
        audio("audio-original", AudioFormat::Best, "0"),
    ]
}

struct Paths {
    out: &'static str,
    tmp: &'static str,
    archive: &'static str,
    tools: Tools,
}

fn windows() -> Paths {
    Paths {
        out: r"C:\Users\user\Videos",
        tmp: r"C:\Users\user\AppData\Roaming\com.ymd.app\tmp\job-1",
        archive: r"C:\Users\user\AppData\Roaming\com.ymd.app\download-archive.txt",
        tools: Tools {
            ytdlp: Some(r"C:\Users\user\AppData\Local\ymd\bin\yt-dlp.exe".into()),
            ffmpeg_dir: Some(r"C:\Users\user\AppData\Local\ymd\bin".into()),
            js_runtime: Some(JsRuntimeInfo {
                name: JsRuntimeName::Node,
                path: r"C:\Users\user\AppData\Local\ymd\bin\node.exe".into(),
                version: Some("24.21.0".into()),
                managed: true,
            }),
            aria2c: Some(r"C:\Users\user\AppData\Local\ymd\bin\aria2c.exe".into()),
            atomicparsley: None,
        },
    }
}

fn unix() -> Paths {
    Paths {
        out: "/home/user/Videos",
        tmp: "/home/user/.local/share/com.ymd.app/tmp/job-1",
        archive: "/home/user/.local/share/com.ymd.app/download-archive.txt",
        tools: Tools {
            ytdlp: Some("/home/user/.local/share/com.ymd.app/bin/yt-dlp".into()),
            ffmpeg_dir: Some("/usr/bin".into()),
            js_runtime: Some(JsRuntimeInfo {
                name: JsRuntimeName::Node,
                path: "/usr/bin/node".into(),
                version: Some("22.0.0".into()),
                managed: false,
            }),
            aria2c: None,
            atomicparsley: None,
        },
    }
}

const URL: &str = "https://www.youtube.com/watch?v=YE7VzlLtp-4";
const TEMPLATE: &str = "%(title)s [%(id)s].%(ext)s";

fn spec<'a>(
    preset: &'a Preset,
    paths: &'a Paths,
    playlist: Option<&'a [u32]>,
    archive: bool,
    aria2c: bool,
    auth: Vec<String>,
) -> DownloadSpec<'a> {
    DownloadSpec {
        url: URL,
        preset,
        tools: &paths.tools,
        output_dir: paths.out.into(),
        tmp_dir: paths.tmp.into(),
        filename_template: TEMPLATE,
        playlist_items: playlist,
        archive_file: archive.then(|| paths.archive.into()),
        use_aria2c: aria2c,
        limit_rate_mbps: None,
        clip: None,
        network: &NO_NETWORK,
        auth_args: auth,
    }
}

/// Network defaults: no flags at all.
static NO_NETWORK: NetworkSettings = NetworkSettings {
    proxy: None,
    ip_version: IpVersion::Auto,
    socket_timeout_s: None,
    retries: None,
};

fn net_all() -> NetworkSettings {
    NetworkSettings {
        proxy: Some("socks5h://127.0.0.1:1080".into()),
        ip_version: IpVersion::V4,
        socket_timeout_s: Some(30),
        retries: Some(10),
    }
}

#[test]
fn network_args_each_option() {
    assert!(network_args(&NO_NETWORK).is_empty());
    assert!(network_args(&NetworkSettings::default()).is_empty());
    let only = |n: NetworkSettings| network_args(&n);
    let cases: Vec<(&str, Vec<String>)> = vec![
        (
            "proxy",
            only(NetworkSettings {
                proxy: Some("http://127.0.0.1:8080".into()),
                ..NetworkSettings::default()
            }),
        ),
        (
            "ipv4",
            only(NetworkSettings {
                ip_version: IpVersion::V4,
                ..NetworkSettings::default()
            }),
        ),
        (
            "ipv6",
            only(NetworkSettings {
                ip_version: IpVersion::V6,
                ..NetworkSettings::default()
            }),
        ),
        (
            "timeout",
            only(NetworkSettings {
                socket_timeout_s: Some(20),
                ..NetworkSettings::default()
            }),
        ),
        (
            "retries",
            only(NetworkSettings {
                retries: Some(0),
                ..NetworkSettings::default()
            }),
        ),
        ("all", network_args(&net_all())),
    ];
    for (name, args) in cases {
        insta::assert_yaml_snapshot!(format!("network_{name}"), args);
    }
    // An empty proxy string never becomes a bare `--proxy`.
    let empty = NetworkSettings {
        proxy: Some(String::new()),
        ..NetworkSettings::default()
    };
    assert!(network_args(&empty).is_empty());
}

#[test]
fn snapshot_network_download_and_probe() {
    let w = windows();
    let presets = presets();
    let net = net_all();
    let mut s = spec(&presets[1], &w, None, false, false, vec![]);
    s.network = &net;
    insta::assert_yaml_snapshot!("download_combo_network_all", download_args(&s));
    insta::assert_yaml_snapshot!("probe_network_all", probe_args(URL, &w.tools, &net, &[]));
}

/// No argv ymd builds ever turns TLS certificate checks off.
#[test]
fn never_relaxes_tls() {
    let insecure = |args: &[String]| {
        args.iter().any(|x| {
            x.starts_with("--no-check-certificate") || x.starts_with("--legacy-server-connect")
        })
    };
    let w = windows();
    let net = net_all();
    for preset in presets() {
        for n in [&NO_NETWORK, &net] {
            for aria in [false, true] {
                let mut s = spec(&preset, &w, Some(&[]), true, aria, vec![]);
                s.network = n;
                assert!(!insecure(&download_args(&s)), "{}", preset.id);
                s.clip = Some(Clip {
                    start: 1.0,
                    end: 2.0,
                });
                assert!(!insecure(&download_args(&s)), "{}", preset.id);
            }
            assert!(!insecure(&probe_args(URL, &w.tools, n, &[])));
        }
    }
    assert!(!insecure(&network_args(&net)));
}

#[test]
fn snapshot_each_preset_windows() {
    let w = windows();
    for preset in presets() {
        let args = download_args(&spec(&preset, &w, None, false, false, vec![]));
        insta::assert_yaml_snapshot!(format!("download_{}_windows", preset.id), args);
    }
}

#[test]
fn snapshot_each_preset_unix() {
    let u = unix();
    for preset in presets() {
        let args = download_args(&spec(&preset, &u, None, false, false, vec![]));
        insta::assert_yaml_snapshot!(format!("download_{}_unix", preset.id), args);
    }
}

#[test]
fn snapshot_combos() {
    let w = windows();
    let presets = presets();
    let mp4 = &presets[1];
    let mp3 = &presets[3];
    let auth = vec![
        "--cookies-from-browser".to_string(),
        "brave:Default".to_string(),
        "--video-password".to_string(),
        "hunter2".to_string(),
    ];
    let items: &[u32] = &[1, 3, 7];
    let cases: Vec<(&str, DownloadSpec)> = vec![
        (
            "playlist_all",
            spec(mp4, &w, Some(&[]), false, false, vec![]),
        ),
        (
            "playlist_some",
            spec(mp4, &w, Some(items), false, false, vec![]),
        ),
        ("archive_on", spec(mp4, &w, None, true, false, vec![])),
        ("aria2c_on", spec(mp4, &w, None, false, true, vec![])),
        ("auth", spec(mp4, &w, None, false, false, auth.clone())),
        (
            "everything_mp3",
            spec(mp3, &w, Some(items), true, true, auth),
        ),
    ];
    let mut rate = spec(mp4, &w, None, false, false, vec![]);
    rate.limit_rate_mbps = Some(5);
    let mut rate_aria = spec(mp4, &w, None, false, true, vec![]);
    rate_aria.limit_rate_mbps = Some(20);
    let cases = cases
        .into_iter()
        .chain([("rate_on", rate), ("rate_aria2c", rate_aria)]);
    for (name, s) in cases {
        insta::assert_yaml_snapshot!(format!("download_combo_{name}"), download_args(&s));
    }
}

#[test]
fn snapshot_clip() {
    let w = windows();
    let presets = presets();
    let clip = Clip {
        start: 3.0,
        end: 10.0,
    };
    for preset in [&presets[1], &presets[3]] {
        // aria2c is on in settings: a section never goes through it.
        let mut s = spec(preset, &w, None, false, true, vec![]);
        s.clip = Some(clip);
        insta::assert_yaml_snapshot!(format!("download_clip_{}", preset.id), download_args(&s));
    }
}

#[test]
fn snapshot_clip_suffix() {
    let cases: Vec<(f64, f64)> = vec![
        (0.0, 7.0),
        (90.0, 165.0),
        (3.999, 10.5),
        (59.0, 600.0),
        (3599.0, 3723.0),
        (36000.0, 36061.25),
    ];
    let out: Vec<String> = cases
        .into_iter()
        .map(|(start, end)| {
            let clip = Clip { start, end };
            format!(
                "{start}-{end} => {:?} {}",
                clip_suffix(clip),
                clip_args(clip)[1]
            )
        })
        .collect();
    insta::assert_yaml_snapshot!("clip_suffix", out);
}

#[test]
fn clip_suffix_goes_before_the_extension() {
    let clip = Clip {
        start: 90.0,
        end: 165.0,
    };
    assert_eq!(
        with_clip_suffix(TEMPLATE, clip),
        "%(title)s [%(id)s] [1.30-2.45].%(ext)s"
    );
    assert_eq!(
        with_clip_suffix("%(uploader)s/%(title)s", clip),
        "%(uploader)s/%(title)s [1.30-2.45]"
    );
    assert_eq!(
        with_clip_suffix("%(title)s.%(ext)s.bak", clip),
        "%(title)s.%(ext)s.bak [1.30-2.45]"
    );
    let w = windows();
    let preset = video("best", None, VideoContainer::Any);
    let mut s = spec(&preset, &w, None, false, false, vec![]);
    s.filename_template = " ";
    s.clip = Some(clip);
    let args = download_args(&s);
    let o = args.iter().position(|x| x == "-o").unwrap();
    assert_eq!(args[o + 1], "%(title).180B [%(id)s] [1.30-2.45].%(ext)s");
    assert!(!clip_suffix(clip).contains(':'));
}

#[test]
fn a_template_without_the_id_gets_it() {
    let w = windows();
    let preset = video("best", None, VideoContainer::Any);
    let name = |template: &str, playlist: Option<&[u32]>| {
        let mut s = spec(&preset, &w, playlist, false, false, vec![]);
        s.filename_template = template;
        let args = download_args(&s);
        let o = args.iter().position(|x| x == "-o").unwrap();
        args[o + 1].clone()
    };
    for (template, marked, want) in [
        ("%(title)s.%(ext)s", true, "%(title)s [%(id)s].%(ext)s"),
        ("%(id)s.%(ext)s", false, "%(id)s.%(ext)s"),
        (
            "%(title)s-%(id).8s.%(ext)s",
            false,
            "%(title)s-%(id).8s.%(ext)s",
        ),
        // No place for it.
        ("%(title)s.%(ext)s.bak", false, "%(title)s.%(ext)s.bak"),
    ] {
        assert_eq!(marks_id(template), marked, "{template}");
        assert_eq!(name(template, None), want);
    }
    assert!(marks_id(""));
    assert_eq!(
        name("%(title)s.%(ext)s", Some(&[])),
        format!("{PLAYLIST_TEMPLATE_PREFIX}%(title)s [%(id)s].%(ext)s")
    );
}

/// With the name of the video, yt-dlp would say that it is there already.
#[test]
fn a_smaller_copy_has_a_name_of_its_own() {
    let w = windows();
    let settings = crate::settings::defaults(Path::new("v"), Path::new("a"));
    let preset = crate::settings::preset(&settings, "fit-480").unwrap();
    let args = |clip| {
        let mut s = spec(&preset, &w, None, false, false, vec![]);
        s.filename_template = "%(title)s.%(ext)s";
        s.clip = clip;
        download_args(&s)
    };
    let value = |args: &[String], flag: &str| {
        let at = args.iter().position(|x| x == flag).unwrap();
        args[at + 1].clone()
    };
    let whole = args(None);
    assert_eq!(value(&whole, "-o"), "%(title)s [%(id)s] (480p).%(ext)s");
    // First as tall as it says it is, and with its size, whether it is exact or not.
    let sized = |what: &str| format!("{what}[filesize>0]/{what}[filesize_approx>0]");
    let sound = sized("ba[audio_channels<=?2]");
    let of = |tall: &str| {
        let (video, whole) = (sized(&format!("bv*{tall}")), sized(&format!("b{tall}")));
        format!("({video})+({sound})/{whole}")
    };
    let (as_tall, lower) = (of("[height<=480][height>360]"), of("[height<=480]"));
    let any = "bv*[height<=480]+ba/b[height<=480]";
    assert_eq!(value(&whole, "-f"), format!("{as_tall}/{lower}/{any}"));
    let (start, end) = (90.0, 165.0);
    let part = value(&args(Some(Clip { start, end })), "-o");
    assert!(
        part.contains("(480p)") && part.contains("[1.30-2.45]"),
        "{part}"
    );
}

/// Of two MP3 of the same song, the second one would be the first.
#[test]
fn each_format_has_a_name_of_its_own() {
    let w = windows();
    let mut settings = crate::settings::defaults(Path::new("v"), Path::new("a"));
    let mut own = video("custom-1", Some(480), VideoContainer::Mkv);
    own.builtin = false;
    own.name = "Para la tele".into();
    settings.presets.push(own);
    let argv = |id: &str| {
        let preset = crate::settings::preset(&settings, id).unwrap();
        let mut s = spec(&preset, &w, None, false, false, vec![]);
        s.filename_template = "%(title)s.%(ext)s";
        download_args(&s)
    };
    for (id, mark) in [("mp3-320", "MP3 320k"), ("custom-1", "Para la tele, 480p")] {
        let (usual, other) = (argv(id), argv(&format!("other-{id}")));
        let name = format!("%(title)s [%(id)s] ({mark}).%(ext)s");
        assert!(other.contains(&name), "{other:?}");
        // It is the same otherwise.
        let rest = |argv: Vec<String>| -> Vec<String> {
            let is_name = |arg: &String| arg.starts_with("%(title)s [");
            argv.into_iter().filter(|arg| !is_name(arg)).collect()
        };
        assert_eq!(rest(usual), rest(other));
    }
}

/// Most disks take names of 255 bytes, and a site takes longer ones for a playlist.
#[test]
fn the_folder_of_a_playlist_has_a_limit() {
    let w = windows();
    let preset = video("best", None, VideoContainer::Any);
    let args = download_args(&spec(&preset, &w, Some(&[]), false, false, vec![]));
    let o = args.iter().position(|x| x == "-o").unwrap();
    let (folder, _) = args[o + 1].split_once('/').unwrap();
    assert_eq!(folder, "%(playlist,playlist_id|playlist).200B");
}

#[test]
fn seconds_arg_trims() {
    assert_eq!(seconds_arg(0.0), "0");
    assert_eq!(seconds_arg(3.0), "3");
    assert_eq!(seconds_arg(90.5), "90.5");
    assert_eq!(seconds_arg(1.23456), "1.235");
    assert_eq!(seconds_arg(10.0004), "10");
    assert_eq!(seconds_arg(-1.0), "0");
}

#[test]
fn snapshot_postprocess_on_off() {
    let w = windows();
    for (pp_name, pp) in [("all", pp_all()), ("off", pp_off())] {
        for mut preset in [
            video("mp4-1080", Some(1080), VideoContainer::Mp4),
            audio("mp3-320", AudioFormat::Mp3, "320K"),
        ] {
            preset.postprocess = pp.clone();
            let args = download_args(&spec(&preset, &w, None, false, false, vec![]));
            insta::assert_yaml_snapshot!(format!("download_pp_{pp_name}_{}", preset.id), args);
        }
    }
}

fn tidy(split: bool, square: bool, normalize: bool) -> PostProcess {
    PostProcess {
        split_artist_title: split,
        square_cover: square,
        normalize_volume: normalize,
        ..pp_default()
    }
}

#[test]
fn snapshot_audio_tidy_combinations() {
    let w = windows();
    let cases = [
        ("split", AudioFormat::Mp3, tidy(true, false, false)),
        ("square", AudioFormat::Mp3, tidy(false, true, false)),
        ("normalize", AudioFormat::Mp3, tidy(false, false, true)),
        ("all_mp3", AudioFormat::Mp3, tidy(true, true, true)),
        ("all_m4a", AudioFormat::M4a, tidy(true, true, true)),
        ("all_original", AudioFormat::Best, tidy(true, true, true)),
        (
            "all_no_embeds",
            AudioFormat::Mp3,
            PostProcess {
                embed_thumbnail: false,
                embed_metadata: false,
                ..tidy(true, true, true)
            },
        ),
    ];
    for (name, format, pp) in cases {
        let mut preset = audio("tidy", format, "0");
        preset.postprocess = pp;
        let args = download_args(&spec(&preset, &w, None, false, false, vec![]));
        insta::assert_yaml_snapshot!(format!("download_tidy_{name}"), args);
    }
}

#[test]
fn audio_tidy_rules() {
    let flag = |a: &[String], f: &str| a.iter().filter(|x| *x == f).count();
    // Video presets ignore all three options.
    let mut v = video("best", None, VideoContainer::Mp4);
    v.postprocess = tidy(true, true, true);
    v.postprocess.sponsorblock_remove = vec!["sponsor".into()];
    let a = postprocess_args(&v);
    assert_eq!(
        a,
        [
            "--embed-thumbnail",
            "--embed-metadata",
            "--sponsorblock-remove",
            "sponsor"
        ]
    );

    // Each option needs its prerequisite.
    let mut p = audio("x", AudioFormat::Mp3, "0");
    p.postprocess = tidy(true, true, true);
    p.postprocess.sponsorblock_remove = vec!["sponsor".into()];
    let a = postprocess_args(&p);
    assert_eq!(flag(&a, "--parse-metadata"), 2);
    let split = a.iter().position(|x| x == SPLIT_ARTIST_TITLE).unwrap();
    let artist = a.iter().position(|x| x == ARTIST_WITHOUT_UPLOADER).unwrap();
    assert!(split < artist, "the split artist must reach meta_artist");

    // Without splitting, the channel is still kept out of the artist tag.
    p.postprocess.split_artist_title = false;
    let a = postprocess_args(&p);
    assert_eq!(flag(&a, "--parse-metadata"), 1);
    assert!(a.contains(&ARTIST_WITHOUT_UPLOADER.to_string()));
    p.postprocess.split_artist_title = true;
    assert_eq!(flag(&a, "--convert-thumbnails"), 1);
    assert_eq!(flag(&a, "--ppa"), 2);
    assert!(a.contains(&SQUARE_COVER_PPA.to_string()));
    assert!(a.contains(&normalize_volume_ppa(&p.audio).unwrap()));
    assert!(a.contains(&"--sponsorblock-remove".to_string()));

    p.postprocess.embed_metadata = false;
    assert_eq!(flag(&postprocess_args(&p), "--parse-metadata"), 0);
    p.postprocess.embed_thumbnail = false;
    let a = postprocess_args(&p);
    assert_eq!(flag(&a, "--convert-thumbnails"), 0);
    assert_eq!(
        a.iter()
            .filter(|x| x.starts_with("ThumbnailsConvertor"))
            .count(),
        0
    );
    assert_eq!(flag(&a, "--ppa"), 1);

    // Original keeps the stream as is: nothing to normalize.
    p.audio.format = AudioFormat::Best;
    assert_eq!(flag(&postprocess_args(&p), "--ppa"), 0);
    for f in [AudioFormat::M4a, AudioFormat::Opus, AudioFormat::Flac] {
        p.audio.format = f;
        assert_eq!(flag(&postprocess_args(&p), "--ppa"), 1, "{f:?}");
    }

    // Off by default: existing presets only gain the artist rule.
    let a = postprocess_args(&audio("x", AudioFormat::Mp3, "0"));
    assert_eq!(
        a,
        [
            "--embed-thumbnail",
            "--embed-metadata",
            "--parse-metadata",
            ARTIST_WITHOUT_UPLOADER
        ]
    );
}

/// The `--ppa` values are split by yt-dlp with POSIX shlex: the crop filter must reach
/// ffmpeg as one argument with its single quotes intact.
#[test]
fn square_cover_ppa_survives_shlex() {
    let (key, args) = SQUARE_COVER_PPA.split_once(':').unwrap();
    assert_eq!(key, "ThumbnailsConvertor+ffmpeg_o");
    assert_eq!(shlex_split(args), ["-vf", "crop='min(iw,ih)':'min(iw,ih)'"]);
    let ppa = normalize_volume_ppa(&audio("x", AudioFormat::Mp3, "320K").audio).unwrap();
    let (key, args) = ppa.split_once(':').unwrap();
    assert_eq!(key, "ExtractAudio");
    assert_eq!(
        shlex_split(args),
        [
            "-af",
            "loudnorm=I=-14:TP=-1.5:LRA=11",
            "-ar",
            "48000",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "320k"
        ]
    );
}

/// Encoder and quality repeated after the filter, as yt-dlp would pass them on a re-encode
/// (so a stream copy becomes a re-encode with the preset's quality).
#[test]
fn normalize_volume_mirrors_ytdlp_quality() {
    let ppa = |f: AudioFormat, q: &str| normalize_volume_ppa(&audio("x", f, q).audio);
    let tail = |f: AudioFormat, q: &str| {
        ppa(f, q)
            .unwrap()
            .strip_prefix(&format!("ExtractAudio:{NORMALIZE_VOLUME_FILTER} "))
            .unwrap()
            .to_string()
    };
    assert_eq!(ppa(AudioFormat::Best, "0"), None);
    assert_eq!(tail(AudioFormat::Mp3, "320K"), "-c:a libmp3lame -b:a 320k");
    assert_eq!(tail(AudioFormat::Mp3, "0"), "-c:a libmp3lame -q:a 0");
    assert_eq!(tail(AudioFormat::Mp3, "2"), "-c:a libmp3lame -q:a 2");
    assert_eq!(tail(AudioFormat::Mp3, ""), "-c:a libmp3lame -q:a 5");
    assert_eq!(tail(AudioFormat::M4a, "0"), "-c:a aac -q:a 4");
    assert_eq!(tail(AudioFormat::M4a, "10"), "-c:a aac -q:a 0.1");
    assert_eq!(tail(AudioFormat::M4a, "192K"), "-c:a aac -b:a 192k");
    assert_eq!(tail(AudioFormat::Opus, "0"), "-c:a libopus");
    assert_eq!(tail(AudioFormat::Opus, "128K"), "-c:a libopus -b:a 128k");
    assert_eq!(tail(AudioFormat::Flac, "0"), "-c:a flac");
}

/// Minimal POSIX shlex (whitespace, single and double quotes) for the test above.
fn shlex_split(v: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in v.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            (None, c) => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(cur);
    }
    out
}

#[test]
fn snapshot_probe_args() {
    let w = windows();
    let auth = vec![
        "--cookies".to_string(),
        r"C:\Users\user\cookies.txt".to_string(),
    ];
    insta::assert_yaml_snapshot!(
        "probe_windows",
        probe_args(URL, &w.tools, &NO_NETWORK, &auth)
    );
    insta::assert_yaml_snapshot!(
        "probe_no_tools",
        probe_args(URL, &Tools::default(), &NO_NETWORK, &[])
    );
}

#[test]
fn snapshot_caption_args() {
    let w = windows();
    let auth = [
        "--cookies".to_string(),
        r"C:\Users\user\cookies.txt".to_string(),
    ];
    let net = net_all();
    insta::assert_yaml_snapshot!("info_windows", info_args(URL, &w.tools, &net, &auth));
    let spec = CaptionSpec {
        info: Path::new(r"C:\Temp\run\info.json"),
        dir: Path::new(r"C:\Temp\run"),
        key: "es-orig",
        auto: true,
    };
    insta::assert_yaml_snapshot!(
        "captions_windows",
        caption_args(&spec, &w.tools, &net, &auth)
    );
}

/// The site is asked once, whatever the network settings say, and a track name is never a pattern.
#[test]
fn captions_ask_once_for_one_track() {
    let spec = CaptionSpec {
        info: Path::new("/tmp/run/info.json"),
        dir: Path::new("/tmp/run"),
        key: "e.*",
        auto: false,
    };
    let captions = caption_args(&spec, &Tools::default(), &net_all(), &[]);
    let info = info_args(URL, &Tools::default(), &net_all(), &[]);
    for args in [&captions, &info] {
        for flag in ["--retries", "--fragment-retries", "--extractor-retries"] {
            // yt-dlp keeps the last one.
            let at = args.iter().rposition(|a| a == flag).unwrap();
            assert_eq!(args[at + 1], "0", "{flag}");
        }
    }
    let langs = captions.iter().position(|a| a == "--sub-langs").unwrap();
    assert_eq!(captions[langs + 1], r"e\.\*");
    assert!(captions.iter().any(|a| a == "--write-subs"));
    assert!(!captions.iter().any(|a| a == "--write-auto-subs"));
    assert_eq!(info[info.len() - 2..], ["--", URL]);
}

/// Invariants over the whole matrix (preset × playlist × archive × aria2c × auth × OS).
#[test]
fn matrix_invariants() {
    let items: &[u32] = &[2, 5];
    let auth = vec!["--cookies-from-browser".to_string(), "firefox".to_string()];
    for paths in [windows(), unix()] {
        for preset in presets() {
            for playlist in [None, Some(&[][..]), Some(items)] {
                for archive in [false, true] {
                    for aria in [false, true] {
                        for a in [vec![], auth.clone()] {
                            let with_auth = !a.is_empty();
                            let args =
                                download_args(&spec(&preset, &paths, playlist, archive, aria, a));
                            let n = args.len();
                            assert_eq!(args[n - 2], "--");
                            assert_eq!(args[n - 1], URL);
                            assert_eq!(args.iter().filter(|x| *x == "--").count(), 1);
                            let has = |f: &str| args.iter().any(|x| x == f);
                            assert_eq!(has("--no-playlist"), playlist.is_none());
                            assert_eq!(has("--download-archive"), archive);
                            assert_eq!(has("--downloader"), aria && paths.tools.aria2c.is_some());
                            let o = args.iter().position(|x| x == "-o").unwrap();
                            assert_eq!(
                                args[o + 1].starts_with(PLAYLIST_TEMPLATE_PREFIX),
                                playlist.is_some()
                            );
                            if with_auth {
                                let i = args
                                    .iter()
                                    .position(|x| x == "--cookies-from-browser")
                                    .unwrap();
                                assert_eq!(args[i + 1], "firefox");
                            }
                            assert_eq!(has("-x"), preset.kind == MediaKind::Audio);
                            assert!(!args.iter().any(|x| x.is_empty()), "{args:?}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn limit_rate_flags() {
    let w = windows();
    let preset = video("best", None, VideoContainer::Any);
    let mut s = spec(&preset, &w, None, false, false, vec![]);
    assert!(!download_args(&s).iter().any(|x| x == "--limit-rate"));
    s.limit_rate_mbps = Some(0);
    assert!(!download_args(&s).iter().any(|x| x == "--limit-rate"));
    s.limit_rate_mbps = Some(7);
    let args = download_args(&s);
    let i = args.iter().position(|x| x == "--limit-rate").unwrap();
    assert_eq!(args[i + 1], "7M");
    assert!(!args.iter().any(|x| x.contains("max-overall")));
    s.use_aria2c = true;
    let args = download_args(&s);
    let i = args.iter().position(|x| x == "--downloader-args").unwrap();
    assert_eq!(
        args[i + 1],
        "aria2c:-x 8 -s 8 -k 1M --max-overall-download-limit=7M"
    );
    assert_eq!(aria2c_args(None), ARIA2C_ARGS);
}

#[test]
fn dash_url_stays_positional() {
    let w = windows();
    let preset = video("best", None, VideoContainer::Any);
    let mut s = spec(&preset, &w, None, false, false, vec![]);
    s.url = "--exec=calc.exe";
    let args = download_args(&s);
    let n = args.len();
    assert_eq!(&args[n - 2..], ["--", "--exec=calc.exe"]);
    let probe = probe_args("-rf", &Tools::default(), &NO_NETWORK, &[]);
    assert_eq!(&probe[probe.len() - 2..], ["--", "-rf"]);
}

#[test]
fn empty_template_falls_back() {
    let w = windows();
    let preset = video("best", None, VideoContainer::Any);
    let mut s = spec(&preset, &w, None, false, false, vec![]);
    s.filename_template = "  ";
    let args = download_args(&s);
    let o = args.iter().position(|x| x == "-o").unwrap();
    assert_eq!(args[o + 1], "%(title).180B [%(id)s].%(ext)s");
}

#[test]
fn containers_and_audio_formats() {
    for (c, sort, merge) in [
        (VideoContainer::Mkv, "res", Some("mkv")),
        (VideoContainer::Webm, "res,ext:webm:webm", Some("webm")),
        (VideoContainer::Any, "res", None),
    ] {
        let a = format_args(&video("x", Some(480), c));
        assert_eq!(a[1], "bv*[height<=480]+ba/b[height<=480]");
        assert_eq!(a[3], sort);
        assert_eq!(a.get(5).map(String::as_str), merge);
    }
    for (f, name) in [
        (AudioFormat::M4a, "m4a"),
        (AudioFormat::Opus, "opus"),
        (AudioFormat::Flac, "flac"),
    ] {
        let a = format_args(&audio("x", f, "0"));
        assert_eq!(
            a,
            [
                "-f",
                "ba/b",
                "-x",
                "--audio-format",
                name,
                "--audio-quality",
                "0"
            ]
        );
    }
    let a = format_args(&audio("x", AudioFormat::Mp3, " "));
    assert_eq!(a, ["-f", "ba/b", "-x", "--audio-format", "mp3"]);
    // Subtitles are never requested for audio.
    let mut p = audio("x", AudioFormat::Mp3, "0");
    p.postprocess = pp_all();
    assert!(!postprocess_args(&p).contains(&"--embed-subs".to_string()));
}

#[test]
fn child_env_forces_utf8_and_prepends_helpers() {
    let env = child_env(&Tools::default());
    assert!(env.iter().any(|(k, v)| k == "PYTHONUTF8" && v == "1"));
    assert!(!env.iter().any(|(k, _)| k == "PATH"));
    let dir = std::env::temp_dir().join("ymd-ap");
    let tools = Tools {
        atomicparsley: Some(dir.join("AtomicParsley")),
        ..Tools::default()
    };
    let env = child_env(&tools);
    let path = &env.iter().find(|(k, _)| k == "PATH").unwrap().1;
    assert_eq!(std::env::split_paths(path).next().unwrap(), dir);
}

#[test]
fn a_link_that_is_only_a_list_gives_one_video() {
    assert_eq!(
        playlist_args(None),
        ["--no-playlist", "--playlist-items", "1"]
    );
    assert!(!playlist_args(Some(&[])).contains(&"--no-playlist".to_owned()));
}

#[test]
fn playlist_items_in_a_row_become_a_range() {
    let items = |list: &[u32]| playlist_args(Some(list)).pop().unwrap();
    assert_eq!(items(&[1, 2, 3, 7, 9, 10]), "1-3,7,9-10");
    // The order they were chosen in, and nothing past the last number there is.
    assert_eq!(items(&[5, 4, u32::MAX]), "5,4,4294967295");
    let all: Vec<u32> = (1..=9000).filter(|n| *n != 5000).collect();
    assert_eq!(items(&all), "1-4999,5001-9000");
}
