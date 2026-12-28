use super::*;
use pretty_assertions::assert_eq;

/// Info JSON of a video with these tracks, each in a format ymd reads.
fn info(language: Option<&str>, written: &[&str], automatic: &[&str]) -> Value {
    let list = |keys: &[&str]| -> Value {
        keys.iter()
            .map(|k| {
                (
                    k.to_string(),
                    json!([{"ext": "json3", "url": format!("https://x/{k}")}]),
                )
            })
            .collect::<serde_json::Map<_, _>>()
            .into()
    };
    json!({"_type": "video", "id": "v", "language": language, "duration": 190,
        "subtitles": list(written), "automatic_captions": list(automatic)})
}

fn key(found: Result<Track, &'static str>) -> Option<(String, bool)> {
    found.ok().map(|t| (t.key, t.auto))
}

fn some(key: &str, auto: bool) -> Option<(String, bool)> {
    Some((key.into(), auto))
}

#[test]
fn a_written_track_in_the_spoken_language_goes_first() {
    let v = info(
        Some("es-US"),
        &["en", "es-419", "es"],
        &["es-orig", "en", "ab"],
    );
    assert_eq!(key(choose(&v, None)), some("es", false));
    let v = info(Some("es-419"), &["es-ES", "es-419"], &["es-orig"]);
    assert_eq!(key(choose(&v, None)), some("es-419", false));
    // YouTube names some after the person: `en-<name>`.
    let v = info(Some("en"), &["en-nP7-2PuUl7o"], &["en-orig"]);
    assert_eq!(key(choose(&v, None)), some("en-nP7-2PuUl7o", false));
}

/// Most of `automatic_captions` are translations: only the `-orig` one says what is spoken.
#[test]
fn a_translation_is_never_taken() {
    let v = info(Some("es"), &["en"], &["aa", "en", "es", "es-orig"]);
    assert_eq!(key(choose(&v, None)), some("es-orig", true));
    let v = info(Some("es"), &["en"], &["aa", "en", "es"]);
    assert_eq!(key(choose(&v, None)), None);
}

/// A dubbed video has one `-orig` per dub (seen on YouTube with ar, en, es, id, pt and ru).
#[test]
fn in_a_dubbed_video_the_spoken_language_decides() {
    let dubs = ["ar-orig", "en-orig", "es-orig", "pt-orig"];
    let v = info(Some("es-US"), &[], &dubs);
    assert_eq!(key(choose(&v, None)), some("es-orig", true));
    // What the person says wins over what the site says.
    assert_eq!(key(choose(&v, Some("pt"))), some("pt-orig", true));
    assert_eq!(key(choose(&v, Some("fr"))), None);
    let v = info(None, &[], &dubs);
    assert_eq!(key(choose(&v, None)), None);
}

#[test]
fn without_a_language_only_the_original_counts() {
    let v = info(None, &["es"], &["es-orig", "en"]);
    let track = choose(&v, None).unwrap();
    assert_eq!((track.key.as_str(), track.auto), ("es-orig", true));
    assert_eq!(track.language, "es");
    // It could be in any language: nothing says that `es` is the spoken one.
    assert_eq!(key(choose(&info(None, &["es"], &[]), None)), None);
}

#[test]
fn old_language_codes_are_the_same_language() {
    // The two ways of writing Norwegian are one language for everybody else.
    let v = info(Some("nb-NO"), &["nn"], &[]);
    assert_eq!(key(choose(&v, None)), some("nn", false));
    assert_eq!(spoken_in(&v).as_deref(), Some("no"));
    let v = info(Some("iw"), &["he"], &["iw-orig"]);
    assert_eq!(key(choose(&v, None)), some("he", false));
    let v = info(None, &[], &["iw-orig"]);
    assert_eq!(choose(&v, Some("he")).unwrap().language, "he");
    // The ones of streams have three letters.
    let v = info(Some("spa"), &["eng", "spa"], &[]);
    assert_eq!(key(choose(&v, None)), some("spa", false));
    assert_eq!(choose(&v, None).unwrap().language, "es");
}

#[test]
fn a_site_that_does_not_know_the_language_says_nothing() {
    for (tag, spoken) in [
        ("es-419", Some("es")),
        ("ger", Some("de")),
        ("tlh", Some("tlh")),
    ] {
        assert_eq!(spoken_in(&info(Some(tag), &[], &[])).as_deref(), spoken);
    }
    for tag in ["und", "mul", "mis", "zxx"] {
        assert_eq!(spoken_in(&info(Some(tag), &[], &[])), None, "{tag}");
    }
    assert_eq!(spoken_in(&info(None, &[], &[])), None);
}

#[test]
fn another_video_or_a_playlist_has_none() {
    let v = info(Some("es"), &["es"], &[]);
    assert_eq!(same_video(&v, Some("v")), Ok(()));
    assert_eq!(same_video(&v, None), Ok(()));
    assert!(same_video(&v, Some("other")).is_err());
    let list = json!({"_type": "playlist", "id": "v", "entries": []});
    assert!(same_video(&list, Some("v")).is_err());
}

/// The name of a track goes to the command line and to a file name.
#[test]
fn odd_track_names_and_unknown_formats_are_left_out() {
    let odd = ["../es", "es,en", "-es", "es orig", "live_chat", "es/x"];
    assert_eq!(readable(&info(None, &odd, &[]), "subtitles"), [""; 0]);
    let v = json!({"subtitles": {"es": [{"ext": "ttml"}], "en": [{"ext": "ttml"}, {"ext": "vtt"}],
        "fr": null, "de": "x"}});
    assert_eq!(readable(&v, "subtitles"), ["en"]);
}

#[test]
fn a_file_that_was_cut_does_not_match() {
    let v = info(None, &[], &[]);
    // YouTube says 190 for 189.56 s.
    assert_eq!(same_length(&v, 189_560), Ok(()));
    assert_eq!(same_length(&v, 191_000), Ok(()));
    assert!(same_length(&v, 188_999).is_err());
    assert!(same_length(&json!({"id": "v"}), 190_000).is_err());
    assert!(same_length(&json!({"duration": -5.0}), 190_000).is_err());
}

/// The answer of a site can carry the session's cookies, and this goes to the disk.
#[test]
fn only_the_track_goes_to_the_disk() {
    let mut v = info(Some("es"), &["es", "en"], &["es-orig"]);
    v["cookies"] = json!("SID=top-secret");
    v["http_headers"] = json!({"Cookie": "SID=top-secret", "Referer": "https://site/"});
    v["formats"] = json!([{"url": "https://x", "cookies": "SID=top-secret"}]);
    v["subtitles"]["es"][0]["cookies"] = json!("SID=top-secret");
    v["subtitles"]["es"][0]["http_headers"] = json!({"authorization": "top-secret"});
    let track = choose(&v, None).unwrap();
    assert_eq!(
        only(&v, &track),
        json!({
            "_type": "video", "id": "v", "title": "captions", "ext": "mp4",
            "http_headers": {"Referer": "https://site/"},
            "subtitles": {"es": [{"ext": "json3", "url": "https://x/es", "http_headers": {}}]},
        })
    );
}
