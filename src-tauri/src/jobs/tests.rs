//! Unit tests of [`super`].

use super::output::{forward_lines, LineSplitter};
use super::run::{panic_error, truncate};
use super::*;
use crate::model::{AudioFormat, AudioOptions, PostProcess, VideoContainer, VideoOptions};
use crate::ytdlp::progress::{self, Event};
use tokio::sync::mpsc;

fn preset(kind: MediaKind, dir: Option<&str>) -> Preset {
    Preset {
        id: "p".into(),
        name: "p".into(),
        kind,
        video: VideoOptions {
            max_height: None,
            container: VideoContainer::Any,
        },
        audio: AudioOptions {
            format: AudioFormat::Best,
            quality: "0".into(),
        },
        postprocess: PostProcess {
            embed_thumbnail: false,
            embed_metadata: false,
            embed_subs: false,
            sub_langs: String::new(),
            sponsorblock_remove: vec![],
            split_artist_title: false,
            square_cover: false,
            normalize_volume: false,
        },
        output_dir: dir.map(String::from),
        builtin: false,
    }
}

fn req(dir: Option<&str>) -> EnqueueRequest {
    EnqueueRequest {
        url: "u".into(),
        preset_id: "p".into(),
        playlist_items: None,
        output_dir: dir.map(String::from),
        video_password: None,
        twofactor: None,
        title: None,
        thumbnail: None,
        clip: None,
    }
}

fn split(chunks: &[&[u8]]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut s = LineSplitter::default();
    for c in chunks {
        s.push(c, &mut |l| lines.push(l));
    }
    s.flush(&mut |l| lines.push(l));
    lines
}

#[test]
fn lines_split_on_cr_and_lf() {
    assert_eq!(
        split(&[b"a\r\nb\rc\n\n\rd"]),
        vec!["a", "b", "c", "d"],
        "\\r, \\n and \\r\\n end lines; empty ones are skipped; EOF ends the last"
    );
    // A line split across reads is joined.
    assert_eq!(split(&[b"YMD|{\"a\"", b":1}\r"]), vec!["YMD|{\"a\":1}"]);
    assert!(split(&[b""]).is_empty());
}

#[test]
fn over_long_lines_are_capped() {
    let long = vec![b'x'; MAX_LINE_BYTES * 3 + 5];
    let lines = split(&[&long[..1000], &long[1000..], b"\rnext\n"]);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].len(), MAX_LINE_BYTES);
    assert_eq!(lines[1], "next");
    // Without any separator memory stays bounded and EOF delivers the capped line.
    let lines = split(&[&long]);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].len(), MAX_LINE_BYTES);
}

#[tokio::test]
async fn forwarded_cr_frames_parse_as_progress() {
    let frame = |p: u32| {
        format!("YMD|{{\"status\":\"downloading\",\"downloaded_bytes\":{p},\"total_bytes\":100}}\r")
    };
    let mut stream = format!("{}{}", frame(10), frame(60)).into_bytes();
    stream.extend(vec![b'z'; MAX_LINE_BYTES * 2]);
    stream.extend_from_slice(b"\r\n");
    stream.extend_from_slice(frame(90).as_bytes());
    let (tx, mut rx) = mpsc::unbounded_channel();
    forward_lines(&stream[..], true, tx).await;
    let mut lines = Vec::new();
    while let Some((is_stderr, l)) = rx.recv().await {
        assert!(is_stderr);
        lines.push(l);
    }
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[2].len(), MAX_LINE_BYTES);
    let fractions: Vec<_> = [&lines[0], &lines[1], &lines[3]]
        .iter()
        .map(|l| match progress::parse_line(l) {
            Some(Event::Progress { fraction, .. }) => fraction,
            other => panic!("{l}: {other:?}"),
        })
        .collect();
    assert_eq!(fractions, vec![Some(0.1), Some(0.6), Some(0.9)]);
}

#[test]
fn panic_payloads_become_job_errors() {
    let e = panic_error(&"boom");
    assert_eq!(e.code, ErrorCode::Unknown);
    assert_eq!(e.detail, "internal error: boom");
    assert_eq!(
        panic_error(&String::from("bang")).detail,
        "internal error: bang"
    );
    assert_eq!(panic_error(&42u8).detail, "internal error: unknown panic");
}

#[test]
fn truncate_keeps_short_text() {
    assert_eq!(truncate("abc", 5), "abc");
    assert_eq!(truncate("ñandú", 2), "ña…");
}

#[test]
fn printing_a_request_hides_its_secrets() {
    let mut r = req(None);
    r.video_password = Some("placeholder-video-pw".into());
    let text = format!("{r:?}");
    assert!(!text.contains("placeholder"), "{text}");
    assert!(
        text.contains(r#"video_password: Some("[hidden]"), twofactor: None"#),
        "{text}"
    );
}

#[test]
fn output_dir_precedence() {
    let settings_json = serde_json::json!({
        "language": "system",
        "theme": {"mode": "system", "accent": null, "density": "comfortable", "radius": "soft", "fontScale": 1.0},
        "videoDir": "V", "audioDir": "A", "askEachTime": false, "filenameTemplate": "",
        "concurrency": 2, "binDir": null, "ytdlpChannel": "nightly", "autoUpdate": true,
        "useDownloadArchive": false, "useAria2c": false, "cookies": {"kind": "none"},
        "presets": [], "defaultPresetId": "p", "onboarded": true
    });
    let s: Settings = serde_json::from_value(settings_json).unwrap();
    assert_eq!(
        resolve_output_dir(&req(Some("R")), &preset(MediaKind::Video, Some("P")), &s),
        "R"
    );
    assert_eq!(
        resolve_output_dir(&req(Some(" ")), &preset(MediaKind::Video, Some("P")), &s),
        "P"
    );
    assert_eq!(
        resolve_output_dir(&req(None), &preset(MediaKind::Video, None), &s),
        "V"
    );
    assert_eq!(
        resolve_output_dir(&req(None), &preset(MediaKind::Audio, Some("")), &s),
        "A"
    );
}
