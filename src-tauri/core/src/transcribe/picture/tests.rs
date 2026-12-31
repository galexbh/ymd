use super::*;
use pretty_assertions::assert_eq;

fn name(media: &str, language: Option<&str>, english: bool) -> String {
    let file = place(&Path::new("/v").join(media), language, english);
    assert_eq!(file.parent(), Some(Path::new("/v")));
    file.file_name().unwrap().to_string_lossy().into_owned()
}

/// `video.es.mp4` would get the captions of `video.es.srt` on top of the ones it has.
#[test]
fn no_player_takes_its_captions_for_those_of_the_text() {
    let es = Some("es");
    assert_eq!(
        name("Conferencia.mp4", es, false),
        "Conferencia (subtítulos es).mp4"
    );
    assert_eq!(
        name("Conference.webm", Some("en"), true),
        "Conference (captions en).mp4"
    );
    assert_eq!(
        name("A. b [id].mkv", None, false),
        "A. b [id] (subtítulos).mp4"
    );
    assert_eq!(name("a.mp4", None, true), "a (captions).mp4");
    let long = name(&format!("{}.mp4", "ñ".repeat(250)), es, false);
    assert!(long.ends_with("ñ (subtítulos es).mp4"), "{long}");
}

#[test]
fn finds_what_was_made_in_either_language() {
    let dir = tempfile::tempdir().unwrap();
    let media = dir.path().join("a.mp4");
    assert_eq!(made(&media, Some("es")), None);
    let english = place(&media, Some("es"), true);
    std::fs::write(&english, "x").unwrap();
    assert_eq!(made(&media, Some("es")), Some(english));
    assert_eq!(made(&media, Some("en")), None);
    assert_eq!(made(&media, None), None);
}

const COVER: &str = r#"{"codec_type":"video","codec_name":"mjpeg","width":640,"height":640,
    "disposition":{"attached_pic":1}}"#;

fn film(streams: &str, duration: &str) -> Option<Film> {
    let json = format!(r#"{{"streams":[{COVER},{streams}],"format":{{"duration":"{duration}"}}}}"#);
    Film::of(json.as_bytes())
}

fn args_of(streams: &str) -> Vec<String> {
    let video = Path::new("/v/it's, [a]; b:c=d (1).mp4");
    film(streams, "60.5").unwrap().args(video)
}

#[test]
fn nothing_of_the_video_is_in_the_filter() {
    let args = args_of(r#"{"codec_type":"video","codec_name":"vp9","width":1920,"height":1080}"#);
    assert!(args.starts_with(&source(Path::new("/v/it's, [a]; b:c=d (1).mp4"))));
    assert_eq!(args.last().unwrap(), "video.mp4");
    let at = args.iter().position(|arg| arg == "-vf").unwrap();
    assert_eq!(
        args[at + 1],
        "crop=trunc(iw/2)*2:trunc(ih/2)*2,\
         subtitles=captions.srt:force_style='FontSize=18.0'"
    );
}

/// A phone writes down which way it was held, and the letters are for the picture that is seen.
#[test]
fn a_tall_video_has_letters_of_its_width() {
    let letters = |stream: &str| {
        let args = args_of(stream);
        let filter = args.iter().find(|arg| arg.contains("FontSize")).unwrap();
        filter.split_once("FontSize=").unwrap().1.to_string()
    };
    let lying = r#"{"codec_type":"video","width":1920,"height":1080,"side_data_list":[{}]}"#;
    assert_eq!(letters(lying), "18.0'");
    let tall = r#"{"codec_type":"video","width":1080,"height":1920}"#;
    assert_eq!(letters(tall), "10.1'");
    for turn in ["-90", "90", "270", "-90.0"] {
        let turned = lying.replace("{}", &format!(r#"{{"rotation":{turn}}}"#));
        assert_eq!(letters(&turned), "10.1'", "{turn}");
    }
    let upside_down = lying.replace("{}", r#"{"rotation":180}"#);
    assert_eq!(letters(&upside_down), "18.0'");
}

/// Copied when anything can play it in an MP4, which is not all that an MP4 can hold.
#[test]
fn the_sound_is_only_made_again_when_it_has_to() {
    let sound = |codec: &str| {
        let video = r#"{"codec_type":"video","width":1920,"height":1080}"#;
        let args = args_of(&format!(
            r#"{video},{{"codec_type":"audio","codec_name":"{codec}"}}"#
        ));
        let at = args.iter().position(|arg| arg == "-c:a").unwrap();
        args[at + 1].clone()
    };
    assert_eq!([sound("aac"), sound("mp3")], ["copy", "copy"]);
    for codec in ["opus", "vorbis", "flac", "eac3"] {
        assert_eq!(sound(codec), "aac", "{codec}");
    }
}

#[test]
fn what_is_not_a_video_is_told() {
    let video = r#"{"codec_type":"video","width":1920,"height":1080}"#;
    assert_eq!(film(video, "60.5").unwrap().length(), 60_500);
    for (streams, duration) in [
        (r#"{"codec_type":"audio"}"#, "60"),
        (video, "N/A"),
        (video, "0"),
        (video, "-3"),
        (video, "inf"),
        (r#"{"codec_type":"video"}"#, "60"),
    ] {
        assert_eq!(film(streams, duration), None, "{streams} {duration}");
    }
    assert_eq!(Film::of(b""), None);
    // As long as a file can say it is.
    assert_eq!(film(video, "1e300").unwrap().limit(), Duration::MAX);
}

#[test]
fn a_disk_without_room_is_told_before_working() {
    let dir = tempfile::tempdir().unwrap();
    assert!(room(dir.path(), Film::needed(1024)).is_ok());
    let why = room(dir.path(), 9_000_000_000_000_000_000).unwrap_err();
    assert_eq!(why.code, ErrorCode::DiskFull);
    assert_eq!(Film::needed(u64::MAX), u64::MAX);
}

/// The picture stays as it is but for the captions, and they are there only while they are said. Run
/// with `YMD_TEST_FFMPEG`, the folder it is in.
#[tokio::test]
#[ignore = "needs YMD_TEST_FFMPEG"]
async fn real_ffmpeg_keeps_the_picture_the_sound_and_the_chapters() {
    let Some(ffmpeg) = std::env::var_os("YMD_TEST_FFMPEG").map(PathBuf::from) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let run = |program: &str, args: &[&str]| {
        let out = std::process::Command::new(ffmpeg.join(crate::paths::exe_name(program)))
            .current_dir(dir.path())
            .args(["-v", "error"])
            .args(args)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{args:?}: {said}");
        out.stdout
    };
    let tools = Tools {
        ffmpeg_dir: Some(ffmpeg.clone()),
        ..Tools::default()
    };
    let chapters = ";FFMETADATA1\ntitle=Prueba\n\
                    [CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=2000\ntitle=Uno\n\
                    [CHAPTER]\nTIMEBASE=1/1000\nSTART=2000\nEND=4000\ntitle=Dos\n";
    std::fs::write(dir.path().join("chapters.txt"), chapters).unwrap();
    for (n, (name, size, seen, rate, codecs, turn, sound)) in [
        (
            "it's, [a]; b=c (1) %d.mp4",
            "1920x1080",
            (1920, 1080),
            "60/1",
            ["libx264", "aac"],
            "0",
            "aac",
        ),
        (
            "tall.mkv",
            "360x640",
            (360, 640),
            "24/1",
            ["libx264", "libmp3lame"],
            "0",
            "mp3",
        ),
        (
            "odd.webm",
            "427x241",
            (426, 240),
            "25/1",
            ["libvpx-vp9", "libopus"],
            "0",
            "aac",
        ),
        (
            "turned.mp4",
            "640x360",
            (360, 640),
            "30000/1001",
            ["libx264", "aac"],
            "90",
            "aac",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let black = format!("color=black:s={size}:r={rate}:d=4");
        let source = ["-f", "lavfi", "-i", &black, "-f", "lavfi", "-i", "sine=d=4"];
        let more = [
            "-i",
            "chapters.txt",
            "-map_metadata",
            "2",
            "-map",
            "0",
            "-map",
            "1",
        ];
        // This one can have an odd side, and only with its colors in pairs of pixels it is common.
        let codecs = [
            "-c:v", codecs[0], "-pix_fmt", "yuv420p", "-c:a", codecs[1], "-y",
        ];
        let whole = format!("whole {n}.{}", name.rsplit_once('.').unwrap().1);
        run("ffmpeg", &[&source[..], &more, &codecs, &[&whole]].concat());
        run(
            "ffmpeg",
            &[
                "-display_rotation",
                turn,
                "-i",
                &whole,
                "-c",
                "copy",
                "-y",
                name,
            ],
        );

        let video = dir.path().join(name);
        let never = std::future::pending;
        let look = Film::look(&video, &tools, never()).await;
        let film = look.map_err(|_| "FFprobe failed").unwrap();
        assert_eq!(film.frame, if n == 2 { (427, 241) } else { seen }, "{name}");
        let text = "1\n00:00:01,000 --> 00:00:02,000\n{\\an8}¿Qué, 'no': [a]?\n";
        let work = Work {
            cues: cues::parse("srt", text, film.length()).unwrap(),
            duration: film.duration,
            args: &film.args(&video),
            needed: Film::needed(1_000_000),
            limit: film.limit(),
            failed: ErrorCode::VideoFailed,
            dir: dir.path(),
        };
        let made = put_in(work, &tools, |_| {}, never()).await;
        let made = made.map_err(|_| "FFmpeg failed").unwrap();
        let made = made.to_string_lossy();

        let entries = "stream=codec_name,width,height,pix_fmt,avg_frame_rate:format_tags=title\
                       :chapter_tags=title:format=duration";
        let said = run("ffprobe", &["-show_entries", entries, "-of", "json", &made]);
        let said: serde_json::Value = serde_json::from_slice(&said).unwrap();
        let picture = &said["streams"][0];
        assert_eq!(picture["codec_name"], "h264", "{name}");
        assert_eq!(picture["pix_fmt"], "yuv420p", "{name}");
        assert_eq!(
            (&picture["width"], &picture["height"]),
            (&seen.0.into(), &seen.1.into()),
            "{name}"
        );
        assert_eq!(picture["avg_frame_rate"], rate, "{name}");
        assert_eq!(said["streams"][1]["codec_name"], sound, "{name}");
        assert_eq!(said["format"]["tags"]["title"], "Prueba", "{name}");
        let titles: Vec<_> = said["chapters"].as_array().unwrap().iter().collect();
        assert_eq!(titles.len(), 2, "{name}: {said}");
        assert_eq!(titles[1]["tags"]["title"], "Dos", "{name}");

        let light = |at: &str| {
            // The lower half: what the text says of where to be is not heard.
            let half = "crop=iw:trunc(ih/2):0:trunc(ih/2),format=gray";
            let shot = ["-ss", at, "-i", &made, "-frames:v", "1", "-vf", half];
            let pixels = run("ffmpeg", &[&shot[..], &["-f", "rawvideo", "-"]].concat());
            pixels.iter().filter(|pixel| **pixel > 200).count()
        };
        assert!(light("1.5") > 50, "{name}: {}", light("1.5"));
        assert_eq!((light("0.5"), light("3")), (0, 0), "{name}");
    }
}
