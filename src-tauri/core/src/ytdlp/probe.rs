//! `yt-dlp -J` → `ProbeResult`. Owner: B.

use super::{args, errors};
use crate::deps::Tools;
use crate::model::{
    CmdResult, CommandError, ErrorCode, FormatInfo, NetworkSettings, PlaylistEntry, ProbeKind,
    ProbeResult,
};
use crate::process::run;
use serde_json::Value;
use std::time::Duration;

pub const PROBE_TIMEOUT: Duration = Duration::from_secs(60);

/// Run yt-dlp and parse. Errors are classified with `errors::classify`.
pub async fn probe(
    url: &str,
    tools: &Tools,
    network: &NetworkSettings,
    auth_args: &[String],
) -> CmdResult<ProbeResult> {
    probe_with_timeout(url, tools, network, auth_args, PROBE_TIMEOUT).await
}

pub async fn probe_with_timeout(
    url: &str,
    tools: &Tools,
    network: &NetworkSettings,
    auth_args: &[String],
    timeout: Duration,
) -> CmdResult<ProbeResult> {
    let url = url.trim();
    if url.is_empty() {
        return Err(CommandError::new(ErrorCode::UnsupportedUrl, "empty URL"));
    }
    let Some(ytdlp) = tools.ytdlp.as_ref() else {
        return Err(CommandError::new(
            ErrorCode::BinaryMissing,
            "yt-dlp is not installed",
        ));
    };
    let done = run::output(
        ytdlp,
        &args::probe_args(url, tools, network, auth_args),
        args::child_env(tools),
        timeout,
        std::future::pending(),
    )
    .await?;
    if !done.status.success() {
        return Err(failure(&done));
    }
    read(done.stdout, url.to_string()).await
}

/// Reads what `-J` printed, in a thread of its own: of a long playlist it is tens of megabytes.
async fn read(answer: Vec<u8>, url: String) -> CmdResult<ProbeResult> {
    let read = move || {
        let json = json_of(&answer)?;
        parse(&json, &url).map_err(|e| CommandError::unknown(format!("{e:#}")))
    };
    tokio::task::spawn_blocking(read)
        .await
        .map_err(CommandError::unknown)?
}

/// What yt-dlp says went wrong.
pub fn failure(done: &run::Output) -> CommandError {
    let e = errors::to_job_error(&done.stderr);
    let detail = if e.detail.is_empty() {
        format!("yt-dlp exited with {}", done.status)
    } else {
        e.detail
    };
    CommandError::new(e.code, detail)
}

/// The JSON document `-J` prints; lenient about stray lines around it.
pub fn json_of(stdout: &[u8]) -> CmdResult<Value> {
    let stdout = String::from_utf8_lossy(stdout);
    serde_json::from_str(stdout.trim())
        .or_else(|_| {
            stdout
                .lines()
                .rev()
                .find(|l| l.trim_start().starts_with('{'))
                .map(serde_json::from_str)
                .unwrap_or_else(|| serde_json::from_str(""))
        })
        .map_err(|e| CommandError::unknown(format!("invalid yt-dlp JSON: {e}")))
}

pub(crate) fn str_of(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "none" && *s != "NA")
        .map(str::to_string)
}

pub(crate) fn f64_of(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|n| n.is_finite())
}

fn u64_of(v: &Value, key: &str) -> Option<u64> {
    v.get(key)
        .and_then(|n| n.as_u64().or_else(|| n.as_f64().map(|f| f.max(0.0) as u64)))
}

/// `None` as well for a number that does not fit, rather than a different one.
fn u32_of(v: &Value, key: &str) -> Option<u32> {
    u32::try_from(u64_of(v, key)?).ok()
}

/// Codec field: `None` when absent, `null` or `"none"`.
fn codec(v: &Value, key: &str) -> Option<String> {
    str_of(v, key)
}

/// `thumbnail` if set, else the largest of `thumbnails` (yt-dlp sorts them ascending by preference).
fn best_thumbnail(v: &Value) -> Option<String> {
    if let Some(t) = str_of(v, "thumbnail") {
        return Some(t);
    }
    let list = v.get("thumbnails")?.as_array()?;
    list.iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let url = str_of(t, "url")?;
            let side = |name| u64_of(t, name).unwrap_or(0);
            let area = side("width").saturating_mul(side("height"));
            let pref = t.get("preference").and_then(Value::as_i64).unwrap_or(0);
            Some(((pref, area, i), url))
        })
        .max_by_key(|(k, _)| *k)
        .map(|(_, u)| u)
}

/// Keeps formats a person would choose between: drops storyboards and entries without any
/// known stream (no video and no audio codec).
fn is_meaningful(f: &Value) -> bool {
    let ext = str_of(f, "ext").unwrap_or_default();
    let note = str_of(f, "format_note").unwrap_or_default();
    if ext == "mhtml" || note.contains("storyboard") {
        return false;
    }
    codec(f, "vcodec").is_some() || codec(f, "acodec").is_some()
}

fn format_info(f: &Value) -> Option<FormatInfo> {
    let has_video = codec(f, "vcodec").is_some();
    Some(FormatInfo {
        format_id: str_of(f, "format_id")?,
        ext: str_of(f, "ext").unwrap_or_default(),
        height: if has_video { u32_of(f, "height") } else { None },
        fps: f64_of(f, "fps").filter(|_| has_video),
        vcodec: codec(f, "vcodec"),
        acodec: codec(f, "acodec"),
        abr: f64_of(f, "abr").filter(|a| *a > 0.0),
        filesize: u64_of(f, "filesize").or_else(|| u64_of(f, "filesize_approx")),
        note: str_of(f, "format_note"),
        channels: u32_of(f, "audio_channels"),
    })
}

pub(crate) fn is_playlist(json: &Value) -> bool {
    matches!(
        json.get("_type").and_then(Value::as_str),
        Some("playlist") | Some("multi_video")
    ) || json.get("entries").is_some_and(Value::is_array)
}

/// Pure: map yt-dlp's info JSON (single video or playlist) to `ProbeResult`.
pub fn parse(json: &Value, url: &str) -> anyhow::Result<ProbeResult> {
    anyhow::ensure!(json.is_object(), "yt-dlp JSON is not an object");
    let id = str_of(json, "id");
    let title = str_of(json, "title")
        .or_else(|| id.clone())
        .unwrap_or_else(|| url.to_string());
    let uploader = str_of(json, "uploader").or_else(|| str_of(json, "channel"));
    let site = str_of(json, "extractor_key");
    let extractor = str_of(json, "extractor").or_else(|| site.clone());

    if is_playlist(json) {
        let entries: Vec<PlaylistEntry> = json
            .get("entries")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .zip(1u32..)
                    .filter(|(e, _)| e.is_object())
                    .map(|(e, index)| PlaylistEntry {
                        index,
                        id: str_of(e, "id"),
                        site: str_of(e, "ie_key").or_else(|| str_of(e, "extractor_key")),
                        title: str_of(e, "title"),
                        duration: f64_of(e, "duration"),
                        thumbnail: best_thumbnail(e),
                        url: str_of(e, "url").or_else(|| str_of(e, "webpage_url")),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let thumbnail =
            best_thumbnail(json).or_else(|| entries.iter().find_map(|e| e.thumbnail.clone()));
        let duration = {
            let known: Vec<f64> = entries.iter().filter_map(|e| e.duration).collect();
            (!known.is_empty()).then(|| known.iter().sum())
        };
        return Ok(ProbeResult {
            kind: ProbeKind::Playlist,
            url: url.to_string(),
            id,
            site,
            title,
            uploader,
            duration,
            thumbnail,
            extractor,
            formats: vec![],
            max_height: None,
            entries,
        });
    }

    let formats: Vec<FormatInfo> = json
        .get("formats")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter(|f| is_meaningful(f))
                .filter_map(format_info)
                .collect()
        })
        .unwrap_or_default();
    let max_height = formats
        .iter()
        .filter_map(|f| f.height)
        .max()
        .or_else(|| codec(json, "vcodec").and(u32_of(json, "height")));
    Ok(ProbeResult {
        kind: ProbeKind::Video,
        url: url.to_string(),
        id,
        site,
        title,
        uploader,
        duration: f64_of(json, "duration"),
        thumbnail: best_thumbnail(json),
        extractor,
        formats,
        max_height,
        entries: vec![],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn minimal_video() {
        let r = parse(&json!({"id": "x", "formats": []}), "u").unwrap();
        assert_eq!(r.kind, ProbeKind::Video);
        assert_eq!(r.title, "x");
        assert_eq!(r.max_height, None);
    }

    /// The site is the plain name both a video and a playlist entry give, not the variant.
    #[test]
    fn site_of_a_video_and_of_playlist_entries() {
        let v = json!({"id": "v", "extractor": "youtube", "extractor_key": "Youtube"});
        assert_eq!(parse(&v, "u").unwrap().site.as_deref(), Some("Youtube"));
        let list = json!({"id": "l", "extractor": "youtube:tab", "extractor_key": "YoutubeTab",
            "entries": [{"id": "a", "ie_key": "Youtube"}, {"id": "b"}]});
        let r = parse(&list, "u").unwrap();
        let sites: Vec<_> = r.entries.iter().map(|e| e.site.as_deref()).collect();
        assert_eq!(sites, [Some("Youtube"), None]);
    }

    /// A height past `u32` is dropped, not turned into another one.
    #[test]
    fn a_number_that_does_not_fit_is_left_out() {
        let huge = u64::from(u32::MAX) + 721;
        let v = json!({"title": "t", "vcodec": "avc1", "height": huge,
            "formats": [{"format_id": "1", "vcodec": "avc1", "height": huge}]});
        let r = parse(&v, "u").unwrap();
        assert_eq!((r.formats[0].height, r.max_height), (None, None));
    }

    #[test]
    fn thumbnail_picks_largest() {
        let v = json!({"title": "t", "thumbnails": [
            {"url": "a", "width": 120, "height": 90},
            {"url": "b", "width": 1280, "height": 720},
            {"url": "c", "width": 320, "height": 180}
        ]});
        assert_eq!(best_thumbnail(&v).as_deref(), Some("b"));
    }

    /// That of a long playlist takes a while, and the downloads go on meanwhile.
    #[test]
    fn an_answer_is_read_where_it_may_block() {
        let answer = br#"{"id": "x", "formats": []}"#.to_vec();
        let work = read(answer, "u".into());
        assert!(crate::addon::waits_for_a_thread(work));
    }

    #[test]
    fn rejects_non_object() {
        assert!(parse(&json!([1]), "u").is_err());
    }

    #[tokio::test]
    async fn missing_binary() {
        let e = probe(
            "https://x",
            &Tools::default(),
            &NetworkSettings::default(),
            &[],
        )
        .await
        .unwrap_err();
        assert_eq!(e.code, ErrorCode::BinaryMissing);
        let tools = Tools {
            ytdlp: Some(std::env::temp_dir().join("ymd-definitely-missing-yt-dlp.exe")),
            ..Tools::default()
        };
        let e = probe("https://x", &tools, &NetworkSettings::default(), &[])
            .await
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::BinaryMissing);
    }
}
