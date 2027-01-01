//! Unit tests of [`super`].

use super::output::{forward_lines, LineSplitter, LINES_WAITING};
use super::run::{panic_error, read_line, truncate};
use super::*;
use crate::model::{AudioFormat, AudioOptions, PostProcess, VideoContainer, VideoOptions};
use crate::tmp::{drop_partial_copies, note_saved, prepare, saved_items, skip_list};
use crate::ytdlp::progress::{self, Event, SavedFile};
use std::path::Path;
use tokio::sync::mpsc;
use tracing_subscriber::layer::SubscriberExt;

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
        album: None,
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

/// A line of `len` bytes that begins with `start`.
fn line(start: &str, len: usize) -> String {
    format!("{start}{}\n", "x".repeat(len - start.len()))
}

#[test]
fn only_the_lines_of_ymd_can_be_long() {
    for (start, longest) in [
        ("YMD_FILE|", MAX_OWN_LINE_BYTES),
        ("YMD_META|", MAX_OWN_LINE_BYTES),
        ("YMD|{", MAX_LINE_BYTES),
        ("WARNING: YMD_FILE|", MAX_LINE_BYTES),
    ] {
        for (len, kept) in [(longest, longest), (MAX_OWN_LINE_BYTES + 5, longest)] {
            let bytes = line(start, len) + "next";
            let lines = split(&[&bytes.as_bytes()[..5], &bytes.as_bytes()[5..]]);
            let lens: Vec<_> = lines.iter().map(String::len).collect();
            assert_eq!(lens, [kept, 4], "{start} {len}");
        }
    }
}

#[test]
fn a_line_of_ymd_that_is_lost_is_told_without_what_it_says() {
    let told = |act: &dyn Fn()| {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("log");
        let file = Arc::new(std::fs::File::create(&log).unwrap());
        let layer = crate::diagnostics::logging::json_layer(file);
        // The first thread that comes by a line decides whether somebody hears it, and another test
        // has nobody. Once it is known, whoever comes to hear is asked.
        act();
        let subscriber = tracing_subscriber::registry().with(layer);
        tracing::subscriber::with_default(subscriber, act);
        let log = std::fs::read_to_string(log).unwrap();
        assert!(!log.contains("private"), "{log}");
        log.lines().count()
    };
    let cut = |start: &str, len| told(&|| drop(split(&[line(start, len).as_bytes()])));
    assert_eq!(cut("YMD_FILE|private", MAX_OWN_LINE_BYTES + 1), 1);
    assert_eq!(cut("YMD_FILE|private", MAX_OWN_LINE_BYTES), 0);
    assert_eq!(cut("private", MAX_LINE_BYTES + 1), 0);

    let read = |line: &str| told(&|| drop(read_line(line)));
    assert_eq!(read(r#"YMD_FILE|{"filepath": "private"#), 1);
    assert_eq!(read(r#"YMD_FILE|{"filepath": "private"}"#), 0);
    // What a site does not say, and what is not ymd's.
    for line in ["YMD_META|NA", "YMD_ITEM|NA|NA", "YMD_PP|finished|Merger"] {
        assert_eq!(read(line), 0, "{line}");
    }
    assert_eq!(read("WARNING: private"), 0);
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
    let (tx, mut rx) = mpsc::channel(LINES_WAITING);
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

/// A computer without yt-dlp.
struct Bare;

impl JobEnv for Bare {
    fn settings(&self) -> Arc<Settings> {
        Arc::new(crate::settings::defaults(Path::new("V"), Path::new("A")))
    }
    fn tools(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Tools> + Send + '_>> {
        Box::pin(async { Tools::default() })
    }
    fn auth_args(&self, _req: &EnqueueRequest) -> Vec<String> {
        vec![]
    }
    fn tmp_dir(&self) -> PathBuf {
        std::env::temp_dir().join("ymd-test-without-yt-dlp")
    }
    fn archive_file(&self) -> PathBuf {
        self.tmp_dir().join("archive.txt")
    }
    fn emit(&self, _job: &Job) {}
    fn saved(
        &self,
        _job: &Job,
        _preset: &Preset,
        _file: &SavedFile,
        _album: Option<&AlbumChoice>,
    ) -> anyhow::Result<Placed> {
        Ok(Placed::Nowhere)
    }
    fn is_filed(&self, _path: &str) -> bool {
        false
    }
}

/// A queue with a download that waits.
async fn waiting() -> (Arc<JobManager>, Job) {
    let jobs = JobManager::new(Arc::new(Bare));
    jobs.set_start_at(Some(chrono::Utc::now() + chrono::Duration::hours(1)));
    let mut next = req(None);
    next.preset_id = Bare.settings().default_preset_id.clone();
    let job = jobs.enqueue(next).await.unwrap();
    (jobs, job)
}

#[tokio::test]
async fn a_job_from_before_not_filed_existed_can_be_read() {
    let (_, job) = waiting().await;
    let mut json = serde_json::to_value(job).unwrap();
    assert_eq!(
        json.as_object_mut().unwrap().remove("notFiled"),
        Some(false.into())
    );
    assert!(!serde_json::from_value::<Job>(json).unwrap().not_filed);
}

/// ymd quits just when something is about to look for the next download.
#[tokio::test]
async fn nothing_starts_while_quitting() {
    let (jobs, _) = waiting().await;
    let mut list = jobs.lock();
    list.start_at = None;
    let (me, runtime) = (Arc::clone(&jobs), tokio::runtime::Handle::current());
    let pump = std::thread::spawn(move || {
        let _runtime = runtime.enter();
        me.pump();
    });
    // As far as it gets without the list.
    std::thread::sleep(Duration::from_millis(100));
    list.exiting = true;
    drop(list);
    pump.join().unwrap();
    assert_eq!(jobs.list()[0].stage, JobStage::Queued);
    assert_eq!(jobs.lock().running, 0);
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

// ───────────── What a killed yt-dlp leaves behind ─────────────

/// A job's tmp dir and its output folder.
struct Folders {
    _root: tempfile::TempDir,
    tmp: PathBuf,
    out: PathBuf,
}

fn folders() -> Folders {
    let root = tempfile::tempdir().unwrap();
    let (tmp, out) = (root.path().join("tmp"), root.path().join("out"));
    for dir in [&tmp, &out] {
        std::fs::create_dir_all(dir.join("List")).unwrap();
    }
    Folders {
        _root: root,
        tmp,
        out,
    }
}

fn write(path: PathBuf, bytes: &[u8]) -> PathBuf {
    std::fs::write(&path, bytes).unwrap();
    path
}

/// Not a zero in it, and different in every block.
fn media(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8 + 1).collect()
}

#[test]
fn a_half_copied_file_goes_and_its_original_stays() {
    let whole = media(700_000);
    // Cut short, or with its whole size reserved and holes still to be written.
    let short = whole[..300_000].to_vec();
    let mut zero_tail = whole.clone();
    zero_tail[300_000..].fill(0);
    let mut hole = whole.clone();
    hole[100_000..200_000].fill(0);
    for half in [short, zero_tail, hole, Vec::new()] {
        let f = folders();
        let original = write(f.tmp.join("List").join("a.mp4"), &whole);
        let copy = write(f.out.join("List").join("a.mp4"), &half);
        drop_partial_copies(&f.tmp, &f.out).unwrap();
        assert!(!copy.exists(), "{} bytes", half.len());
        assert_eq!(std::fs::read(original).unwrap(), whole);
    }
}

#[test]
fn a_file_that_is_not_a_half_copy_is_never_touched() {
    let whole = media(700_000);
    let mut other_end = whole.clone();
    other_end[699_999] = 255;
    let mut longer = whole.clone();
    longer.push(0);
    // The same start and then something else: another download of the same video.
    let mut other = whole[..400_000].to_vec();
    other[300_000..].fill(7);
    for kept in [whole.clone(), other_end, longer, other, b"mine".to_vec()] {
        let f = folders();
        write(f.tmp.join("a.mp4"), &whole);
        let file = write(f.out.join("a.mp4"), &kept);
        let unrelated = write(f.out.join("b.mp4"), &whole[..10]);
        drop_partial_copies(&f.tmp, &f.out).unwrap();
        assert_eq!(std::fs::read(file).unwrap(), kept);
        assert!(unrelated.exists());
    }
    // A folder with the name of the file, and folders that are not there.
    let f = folders();
    write(f.tmp.join("a.mp4"), &whole);
    std::fs::create_dir(f.out.join("a.mp4")).unwrap();
    drop_partial_copies(&f.tmp, &f.out).unwrap();
    assert!(f.out.join("a.mp4").is_dir());
    drop_partial_copies(&f.tmp.join("no"), &f.out.join("no")).unwrap();
}

#[test]
fn half_converted_audio_goes_only_while_its_source_is_there() {
    let left = |format, names: &[&str]| {
        let f = folders();
        for name in names {
            write(f.tmp.join("List").join(name), b"x");
        }
        prepare(&f.tmp, &f.out, format, false).unwrap();
        let mut left: Vec<String> = std::fs::read_dir(f.tmp.join("List"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        left
    };
    let mp3 = Some(AudioFormat::Mp3);
    assert_eq!(left(mp3, &["a.mp3", "a.webm"]), ["a.webm"]);
    assert_eq!(left(mp3, &["a.mp3", "a.m4a"]), ["a.m4a"]);
    // Converted already: only its cover is beside it. Another song's source does not count.
    let done = ["a.jpg", "a.mp3", "a.png", "b.webm"];
    assert_eq!(left(mp3, &done), done);
    // A download that has not finished is no source.
    let part = ["a.mp3", "a.webm.part"];
    assert_eq!(left(mp3, &part), part);
    let best = Some(AudioFormat::Best);
    assert_eq!(left(best, &["a.opus", "a.webm"]), ["a.webm"]);
    assert_eq!(left(best, &["a.m4a", "a.mp4"]), ["a.mp4"]);
    assert_eq!(left(Some(AudioFormat::M4a), &["a.m4a", "a.mp4"]), ["a.mp4"]);
    // The streams of a video are not conversions of one another.
    let video = ["a.m4a", "a.mp4"];
    assert_eq!(left(None, &video), video);
}

#[test]
fn aria2c_parts_go_when_another_downloader_takes_over() {
    for (aria2c, kept) in [(false, 1), (true, 3)] {
        let f = folders();
        write(f.tmp.join("a.mp4.part"), b"with holes");
        write(f.tmp.join("a.mp4.part.aria2"), b"where");
        // yt-dlp's own: it knows how to continue this one.
        let own = write(f.tmp.join("b.mp4.part"), b"start");
        prepare(&f.tmp, &f.out, None, aria2c).unwrap();
        let files = std::fs::read_dir(&f.tmp)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().path().is_file());
        assert_eq!(files.count(), kept);
        assert!(own.exists());
    }
}

#[test]
fn saved_playlist_items_are_listed_for_yt_dlp() {
    let f = folders();
    let saved = saved_items(&f.tmp);
    assert_eq!(skip_list(&f.tmp, &saved).unwrap(), None);
    note_saved(&saved, Some("Youtube"), Some("dQw4w9WgXcQ")).unwrap();
    note_saved(&saved, None, Some("x")).unwrap();
    note_saved(&saved, Some("Vimeo"), Some("76979871")).unwrap();
    let list = skip_list(&f.tmp, &saved).unwrap().unwrap();
    let expected = "youtube dQw4w9WgXcQ\nvimeo 76979871\n";
    assert_eq!(std::fs::read_to_string(&list).unwrap(), expected);
    // What yt-dlp adds to its copy does not count until ymd has recorded the file.
    std::fs::write(&list, "youtube dQw4w9WgXcQ\nyoutube other\n").unwrap();
    let list = skip_list(&f.tmp, &saved).unwrap().unwrap();
    assert_eq!(std::fs::read_to_string(list).unwrap(), expected);
}
