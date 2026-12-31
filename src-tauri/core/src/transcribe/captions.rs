//! The captions a site already has for a video of the catalog, through yt-dlp.
//!
//! Only what says **what is spoken** counts: a track somebody wrote in the spoken language, or
//! the site's own recognition of the original audio (`es-orig`). YouTube lists over a hundred
//! more under `automatic_captions`, and they are machine translations. A dubbed video has one
//! `-orig` for each dub, so more than one means asking which language is spoken.
//!
//! yt-dlp runs twice, without retries: the first says which tracks there are and the second
//! downloads one. A third downloads the translation somebody wrote, if there is one and it was
//! asked for. What goes from one to the other on disk is only that track: the whole answer can
//! carry the session's cookies.

use super::cues::{self, Cue};
use super::engine::Words;
use super::sentences;
use crate::deps::Tools;
use crate::model::{CmdResult, CommandError, ErrorCode, NetworkSettings, TranscriptSource};
use crate::process::run;
use crate::ytdlp::args::{self, CaptionSpec, CAPTION_FORMATS, CAPTION_MAX_BYTES, CAPTION_NAME};
use crate::ytdlp::probe;
use serde_json::{json, Value};
use std::future::Future;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

/// Each of the times yt-dlp runs.
const LIMIT: Duration = Duration::from_secs(60);
/// How far the file may be from the video of the site (milliseconds). Past it something was cut
/// out and every caption after it would be late. YouTube rounds its durations to a second.
const MAX_DRIFT_MS: u64 = 1_000;
/// Marks the site's own recognition of the original audio.
const ORIGINAL: &str = "-orig";

const TOO_LARGE: &str = "the captions are too large";

pub struct Captions {
    pub cues: Vec<Cue>,
    pub source: TranscriptSource,
    pub language: Option<String>,
    /// Whether they say where sentences end ([`sentences::are_punctuated`]).
    pub punctuated: bool,
}

/// What a site has for a video.
pub struct Found {
    pub spoken: Result<Captions, Miss>,
    /// What a person wrote in the language to translate to.
    pub translated: Option<Vec<Cue>>,
}

/// Why there are none.
pub struct Miss {
    pub error: CommandError,
    /// What the site says is spoken: it helps to transcribe the file.
    pub language: Option<String>,
}

impl From<CommandError> for Miss {
    fn from(error: CommandError) -> Self {
        Self {
            error,
            language: None,
        }
    }
}

pub struct Request<'a> {
    /// The page of the video.
    pub url: &'a str,
    /// The id the site gave it, if it was written down.
    pub video_id: Option<&'a str>,
    /// The language the person says is spoken.
    pub spoken: Option<&'a str>,
    /// The language to translate to.
    pub translate_to: Option<&'a str>,
    /// How long the file is, in milliseconds.
    pub duration: u64,
    /// Folder of this run, already there.
    pub dir: &'a Path,
    pub tools: &'a Tools,
    pub network: &'a NetworkSettings,
    pub auth_args: &'a [String],
}

fn none(why: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::NoCaptions, why)
}

/// Downloads and reads the captions of a video. `cancel` makes a future that ends when they
/// are no longer wanted.
pub async fn fetch<F>(req: &Request<'_>, cancel: impl Fn() -> F) -> Result<Found, Miss>
where
    F: Future<Output = ()>,
{
    let (ytdlp, info) = about(req, cancel()).await?;
    let track = choose(&info, req.spoken);
    // What the person says goes before what the site does.
    let language = req.spoken.map(primary).or_else(|| spoken_in(&info));
    let language = language.or_else(|| track.as_ref().ok().map(|t| t.language.clone()));
    let written = req
        .translate_to
        .filter(|to| language.as_deref() != Some(to) && !mixes_machines(&info))
        .and_then(|to| written_in(&info, to, None));
    let translated = match written {
        // Without it, what there is can still be translated.
        Some(track) => captions(req, ytdlp, &info, track, &cancel).await.ok(),
        None => None,
    };
    let spoken = match track {
        Ok(track) => captions(req, ytdlp, &info, track, &cancel).await,
        Err(why) => Err(none(why)),
    };
    Ok(Found {
        spoken: spoken.map_err(|error| Miss { error, language }),
        translated: translated.map(|captions| captions.cues),
    })
}

/// What a site has for a song.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Lyrics {
    /// Language of what a person wrote.
    pub written: Option<String>,
    /// Whether the site recognized what is sung.
    pub heard: bool,
}

/// Looks for the words of a song, without downloading them.
pub async fn lyrics(req: &Request<'_>, cancel: impl Future<Output = ()>) -> CmdResult<Lyrics> {
    let (_, info) = about(req, cancel).await?;
    same_length(&info, req.duration).map_err(none)?;
    Ok(Lyrics {
        written: sung_in(&info).map(|track| track.language),
        heard: recognized(&info, spoken_in(&info).as_deref()).is_ok(),
    })
}

/// Downloads what a person wrote of a song.
pub async fn written<F>(req: &Request<'_>, cancel: impl Fn() -> F) -> CmdResult<Captions>
where
    F: Future<Output = ()>,
{
    let (ytdlp, info) = about(req, cancel()).await?;
    let track = sung_in(&info).ok_or_else(|| none("nobody wrote the captions of the song"))?;
    captions(req, ytdlp, &info, track, &cancel).await
}

/// Downloads the words that the site recognized in a song, each one with its time.
pub async fn heard<F>(req: &Request<'_>, cancel: impl Fn() -> F) -> CmdResult<Words>
where
    F: Future<Output = ()>,
{
    let (ytdlp, info) = about(req, cancel()).await?;
    let track = recognized(&info, spoken_in(&info).as_deref()).map_err(none)?;
    download(req, ytdlp, &info, &track, &cancel, cues::timed).await
}

/// What the site says of the video, and the yt-dlp that asked.
async fn about<'a>(
    req: &Request<'a>,
    cancel: impl Future<Output = ()>,
) -> CmdResult<(&'a Path, Value)> {
    let missing = || CommandError::new(ErrorCode::BinaryMissing, "yt-dlp is not installed");
    let ytdlp = req.tools.ytdlp.as_deref().ok_or_else(missing)?;
    let args = args::info_args(req.url, req.tools, req.network, req.auth_args);
    let answer = ask(ytdlp, req.tools, &args, cancel).await?;
    let info = crate::addon::blocking(move || probe::json_of(&answer.stdout)).await?;
    same_video(&info, req.video_id).map_err(none)?;
    Ok((ytdlp, info))
}

/// Downloads one track of the video `info` describes, as captions.
async fn captions<F>(
    req: &Request<'_>,
    ytdlp: &Path,
    info: &Value,
    track: Track,
    cancel: &impl Fn() -> F,
) -> CmdResult<Captions>
where
    F: Future<Output = ()>,
{
    let parse = |ext: &str, body: &str, total| {
        let cues = cues::parse(ext, body, total)?;
        let punctuated = sentences::are_punctuated(&cues);
        Some((cues, punctuated))
    };
    let (cues, punctuated) = download(req, ytdlp, info, &track, cancel, parse).await?;
    Ok(Captions {
        cues,
        source: if track.auto {
            TranscriptSource::AutoCaptions
        } else {
            TranscriptSource::Captions
        },
        language: Some(track.language),
        punctuated,
    })
}

/// Downloads one track of the video `info` describes. `parse` gets its extension, what it has and
/// how long the file is.
async fn download<F, T>(
    req: &Request<'_>,
    ytdlp: &Path,
    info: &Value,
    track: &Track,
    cancel: &impl Fn() -> F,
    parse: impl FnOnce(&str, &str, u64) -> Option<T> + Send + 'static,
) -> CmdResult<T>
where
    F: Future<Output = ()>,
    T: Send + 'static,
{
    same_length(info, req.duration).map_err(none)?;
    let file = req.dir.join("info.json");
    tokio::fs::write(&file, only(info, track).to_string())
        .await
        .map_err(CommandError::unknown)?;
    let spec = CaptionSpec {
        info: &file,
        dir: req.dir,
        key: &track.key,
        auto: track.auto,
    };
    let args = args::caption_args(&spec, req.tools, req.network, req.auth_args);
    let mut too_large = false;
    let stop = async {
        tokio::select! {
            () = cancel() => {}
            () = passes(req.dir, CAPTION_MAX_BYTES) => too_large = true,
        }
    };
    let done = ask(ytdlp, req.tools, &args, stop).await;
    if too_large {
        return Err(none(TOO_LARGE));
    }
    let done = done?;
    let (dir, key, total) = (req.dir.to_path_buf(), track.key.clone(), req.duration);
    let found = crate::addon::blocking(move || {
        let found = read(&dir, &key)?;
        Ok(found.map(|(ext, body)| (ext, parse(ext, &body, total))))
    });
    let Some((ext, parsed)) = found.await? else {
        // yt-dlp can fail to download them and still end well: it says why in a warning.
        let failed = probe::failure(&done);
        return Err(match failed.code {
            ErrorCode::Unknown => none(format!("yt-dlp saved no captions for {}", track.key)),
            _ => failed,
        });
    };
    parsed.ok_or_else(|| none(format!("the {ext} captions could not be read")))
}

/// Runs yt-dlp once; a failure is told by what it printed.
async fn ask(
    ytdlp: &Path,
    tools: &Tools,
    args: &[String],
    cancel: impl Future<Output = ()>,
) -> CmdResult<run::Output> {
    let done = run::output(ytdlp, args, args::child_env(tools), LIMIT, cancel).await?;
    if done.status.success() {
        Ok(done)
    } else {
        Err(probe::failure(&done))
    }
}

/// Ends when the captions in `dir` take more than `limit` bytes. yt-dlp has its own limit, but it
/// only looks at the size the site declares, and a site can send without end and not say it.
async fn passes(dir: &Path, limit: u64) {
    loop {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
            continue;
        };
        let mut total = 0;
        while let Ok(Some(entry)) = entries.next_entry().await {
            if !entry
                .file_name()
                .to_string_lossy()
                .starts_with(CAPTION_NAME)
            {
                continue;
            }
            // By its path: Windows does not keep the size in the folder up to date.
            total += tokio::fs::metadata(entry.path())
                .await
                .map_or(0, |meta| meta.len());
        }
        if total > limit {
            return;
        }
    }
}

/// A caption track that says what is spoken.
#[derive(Debug, PartialEq, Eq)]
struct Track {
    /// Its name in `subtitles` or `automatic_captions`.
    key: String,
    auto: bool,
    /// Without region or script: `es`.
    language: String,
}

/// Whether `info` still talks about the video of the file.
fn same_video(info: &Value, video_id: Option<&str>) -> Result<(), &'static str> {
    if probe::is_playlist(info) {
        return Err("the link is a playlist, not a video");
    }
    let id = probe::str_of(info, "id");
    if video_id.is_some() && video_id != id.as_deref() {
        return Err("the link now leads to a different video");
    }
    Ok(())
}

/// The best track a person wrote in `language`. `site` is how the site calls the language of the
/// video.
fn written_in(info: &Value, language: &str, site: Option<&str>) -> Option<Track> {
    let mut same = readable(info, "subtitles");
    same.retain(|key| primary(key) == language);
    // `es` before `es-419`, and the site's own variant before any other.
    let exact = same.iter().find(|key| key.eq_ignore_ascii_case(language));
    let own = || same.iter().find(|key| Some(**key) == site);
    let key = exact.or_else(own).or(same.first())?;
    Some(Track {
        key: key.to_string(),
        auto: false,
        language: language.to_string(),
    })
}

/// Whether the site lists its machine translations among what people write. yt-dlp doesn't tell
/// them apart in those of TikTok.
fn mixes_machines(info: &Value) -> bool {
    let site = probe::str_of(info, "extractor_key").unwrap_or_default();
    ["TikTok", "Douyin"].iter().any(|s| site.starts_with(s))
}

/// The best track of a video for the language spoken in it. The error says why there is none.
fn choose(info: &Value, spoken: Option<&str>) -> Result<Track, &'static str> {
    let site = probe::str_of(info, "language");
    let spoken = spoken.map(primary).or_else(|| spoken_in(info));
    if let Some(track) = spoken
        .as_deref()
        .and_then(|spoken| written_in(info, spoken, site.as_deref()))
    {
        return Ok(track);
    }
    recognized(info, spoken.as_deref())
}

/// What a person wrote of what is sung. When the site doesn't say in which language it is, it counts
/// if it is in only one.
fn sung_in(info: &Value) -> Option<Track> {
    if mixes_machines(info) {
        return None;
    }
    let language = spoken_in(info).or_else(|| {
        let mut languages = readable(info, "subtitles").into_iter().map(primary);
        let only = languages.next()?;
        languages.all(|other| other == only).then_some(only)
    })?;
    written_in(info, &language, probe::str_of(info, "language").as_deref())
}

/// The site's own recognition of what is spoken. The error says why there is none.
fn recognized(info: &Value, spoken: Option<&str>) -> Result<Track, &'static str> {
    let original: Vec<&str> = readable(info, "automatic_captions")
        .into_iter()
        .filter(|key| key.ends_with(ORIGINAL))
        .collect();
    let track = |key: &str| Track {
        key: key.to_string(),
        auto: true,
        language: primary(key),
    };
    match (spoken, original.as_slice()) {
        (_, []) => Err("the site has no captions in the spoken language"),
        (Some(spoken), all) => all
            .iter()
            .find(|key| primary(key) == spoken)
            .map(|key| track(key))
            .ok_or("the site has no captions in the spoken language"),
        (None, [only]) => Ok(track(only)),
        (None, _) => Err("the site does not say which language is spoken"),
    }
}

/// Names of the tracks in `list` that come in a format ymd reads, in order. A name also ends up
/// in a file name, so only plain ones are taken.
fn readable<'v>(info: &'v Value, list: &str) -> Vec<&'v str> {
    let plain = |key: &str| {
        key.starts_with(|c: char| c.is_ascii_alphabetic())
            && key.len() <= 40
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    };
    let known = |entry: &Value| {
        let ext = entry.get("ext").and_then(Value::as_str);
        ext.is_some_and(|ext| CAPTION_FORMATS.contains(&ext))
    };
    let mut keys: Vec<&str> = info
        .get(list)
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(key, entries)| {
            // A live stream's chat is listed among the captions.
            plain(key)
                && *key != "live_chat"
                && entries.as_array().is_some_and(|all| all.iter().any(known))
        })
        .map(|(key, _)| key.as_str())
        .collect();
    keys.sort_unstable();
    keys
}

/// The language of a video, if the site knows it and it is only one.
fn spoken_in(info: &Value) -> Option<String> {
    let language = primary(&probe::str_of(info, "language")?);
    (!["und", "mul", "mis", "zxx"].contains(&language.as_str())).then_some(language)
}

/// The language of a tag: `es` for `es-419`, `es-orig` or `spa`. YouTube still uses some old
/// codes, and streams often come with those of three letters.
fn primary(tag: &str) -> String {
    let main = tag.split(['-', '_']).next().unwrap_or(tag);
    match main.to_ascii_lowercase().as_str() {
        "iw" | "heb" => "he",
        "in" | "ind" => "id",
        "ji" => "yi",
        "ara" => "ar",
        "bul" => "bg",
        "cat" => "ca",
        "ces" | "cze" => "cs",
        "dan" => "da",
        "deu" | "ger" => "de",
        "ell" | "gre" => "el",
        "eng" => "en",
        "spa" => "es",
        "est" => "et",
        "fin" => "fi",
        "fra" | "fre" => "fr",
        "hin" => "hi",
        "hrv" => "hr",
        "hun" => "hu",
        "ita" => "it",
        "jpn" => "ja",
        "kor" => "ko",
        "lit" => "lt",
        "lav" => "lv",
        "msa" | "may" => "ms",
        "mlt" => "mt",
        "nld" | "dut" => "nl",
        // The two ways of writing it have a code each.
        "nor" | "nb" | "nob" | "nn" | "nno" => "no",
        "pol" => "pl",
        "por" => "pt",
        "ron" | "rum" => "ro",
        "rus" => "ru",
        "slk" | "slo" => "sk",
        "slv" => "sl",
        "swe" => "sv",
        "tha" => "th",
        "tur" => "tr",
        "ukr" => "uk",
        "vie" => "vi",
        "zho" | "chi" => "zh",
        other => other,
    }
    .into()
}

/// Whether nothing was cut out of the file.
fn same_length(info: &Value, file: u64) -> Result<(), String> {
    let Some(site) = probe::f64_of(info, "duration") else {
        return Err("the site does not say how long the video is".into());
    };
    let site = (site.max(0.0) * 1000.0).round() as u64;
    if site.abs_diff(file) > MAX_DRIFT_MS {
        let secs = |ms: u64| ms as f64 / 1000.0;
        return Err(format!(
            "the file lasts {:.1} s and the video of the site {:.1} s",
            secs(file),
            secs(site)
        ));
    }
    Ok(())
}

/// What yt-dlp needs to download `track`, and nothing else of its answer.
fn only(info: &Value, track: &Track) -> Value {
    let list = if track.auto {
        "automatic_captions"
    } else {
        "subtitles"
    };
    let entries = info[list][&track.key].as_array();
    let entries: Vec<Value> = entries
        .into_iter()
        .flatten()
        .cloned()
        .map(anonymous)
        .collect();
    let mut only = json!({
        "_type": "video",
        "title": CAPTION_NAME,
        "ext": "mp4",
        list: { track.key.as_str(): entries },
    });
    for key in [
        "id",
        "extractor",
        "extractor_key",
        "webpage_url",
        "http_headers",
    ] {
        if let Some(value) = info.get(key).filter(|v| !v.is_null()) {
            only[key] = value.clone();
        }
    }
    anonymous(only)
}

/// Without what identifies the session.
fn anonymous(mut data: Value) -> Value {
    if let Some(fields) = data.as_object_mut() {
        fields.remove("cookies");
        let headers = fields
            .get_mut("http_headers")
            .and_then(Value::as_object_mut);
        if let Some(headers) = headers {
            headers.retain(|name, _| {
                !name.eq_ignore_ascii_case("cookie") && !name.eq_ignore_ascii_case("authorization")
            });
        }
    }
    data
}

/// The file yt-dlp saved and its extension; `None` when it saved none.
fn read(dir: &Path, key: &str) -> CmdResult<Option<(&'static str, String)>> {
    for ext in CAPTION_FORMATS {
        let file = dir.join(format!("{CAPTION_NAME}.{key}.{ext}"));
        let Ok(file) = std::fs::File::open(file) else {
            continue;
        };
        let mut body = Vec::new();
        file.take(CAPTION_MAX_BYTES + 1)
            .read_to_end(&mut body)
            .map_err(CommandError::unknown)?;
        if body.len() as u64 > CAPTION_MAX_BYTES {
            return Err(none(TOO_LARGE));
        }
        return Ok(Some((ext, String::from_utf8_lossy(&body).into_owned())));
    }
    Ok(None)
}

#[cfg(test)]
mod tests;
