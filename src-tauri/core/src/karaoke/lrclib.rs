//! Lyrics that other people wrote, out of [LRCLIB](https://lrclib.net): an open database that needs
//! no account.
//!
//! - It is asked only when somebody looks for something, with the words they see, and for the lyrics
//!   they choose. Nothing else of the song goes: no link, no file and no name of the person.
//! - What it answers is from strangers. It has a limit of size and of time, it is only a text, and
//!   somebody looks at it before it is used.
//! - It is asked once each time. LRCLIB wants to know which program asks, and that it is left alone
//!   when it says that it is busy.

use super::lyrics;
use super::timing::letters;
use crate::model::{CmdResult, CommandError, ErrorCode, KaraokeFound};
use reqwest::redirect::Policy;
use reqwest::{RequestBuilder, StatusCode, Url};
use serde::Deserialize;
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::time::Duration;

pub const LRCLIB: &str = "https://lrclib.net";

const CONNECT: Duration = Duration::from_secs(10);
const LIMIT: Duration = Duration::from_secs(20);
/// Bytes of an answer: twenty lyrics take about 300 KB.
const ANSWER_MAX: usize = 4 * 1024 * 1024;
/// Characters of what is looked for, and of a title.
const WORDS_MAX: usize = 200;
/// How many are shown, and how much of each one.
const SHOWN: usize = 5;
const PREVIEW_LINES: usize = 2;
const PREVIEW_CHARS: usize = 120;
/// Two songs that differ in less than this, in milliseconds, last the same.
pub const SAME_LENGTH: u64 = 3_000;

/// What is used of each of the lyrics there are. The rest is not even read.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    id: u64,
    #[serde(default)]
    track_name: Option<String>,
    #[serde(default)]
    artist_name: Option<String>,
    /// In seconds.
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    plain_lyrics: Option<String>,
    #[serde(default)]
    synced_lyrics: Option<String>,
}

/// Lyrics that somebody chose.
pub struct Chosen {
    pub words: Words,
    /// How long the song they are of is.
    pub ms: u64,
}

pub enum Words {
    /// Each line, and when it is sung.
    Timed(Vec<(String, u64, u64)>),
    Plain(Vec<String>),
}

fn unreachable(e: &reqwest::Error) -> CommandError {
    // Without the address, that has what was looked for.
    let why = if e.is_timeout() {
        "LRCLIB takes too long to answer"
    } else {
        "there is no way to LRCLIB"
    };
    CommandError::new(ErrorCode::Network, why)
}

fn odd(why: &str) -> CommandError {
    CommandError::new(ErrorCode::KaraokeFailed, why)
}

fn request(address: Url) -> CmdResult<RequestBuilder> {
    let http = reqwest::Client::builder()
        .user_agent(concat!(
            "ymd v",
            env!("CARGO_PKG_VERSION"),
            " (https://github.com/Sakuori/ymd)"
        ))
        // Tests serve plain HTTP from this computer.
        .https_only(address.scheme() == "https")
        .redirect(Policy::none())
        .connect_timeout(CONNECT)
        .timeout(LIMIT)
        .build()
        .map_err(CommandError::unknown)?;
    Ok(http.get(address))
}

async fn answer(request: RequestBuilder) -> CmdResult<Vec<u8>> {
    let mut response = request.send().await.map_err(|e| unreachable(&e))?;
    match response.status() {
        StatusCode::OK => {}
        StatusCode::NOT_FOUND => {
            let why = "LRCLIB no longer has those lyrics";
            return Err(CommandError::new(ErrorCode::NoLyrics, why));
        }
        StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => {
            let why = "LRCLIB is busy: it asks to wait before asking again";
            return Err(CommandError::new(ErrorCode::RateLimited, why));
        }
        other => return Err(odd(&format!("LRCLIB answers {}", other.as_u16()))),
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| unreachable(&e))? {
        if body.len() + chunk.len() > ANSWER_MAX {
            return Err(odd("the answer of LRCLIB is too large"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// A name as it is shown: in a line, and not a long one.
fn name(text: Option<&String>) -> String {
    let text = text.map(String::as_str).unwrap_or_default();
    lyrics::clean(&text.chars().take(WORDS_MAX).collect::<String>())
}

impl Record {
    fn ms(&self) -> u64 {
        let length = Duration::try_from_secs_f64(self.duration.unwrap_or_default());
        let ms = length.unwrap_or_default().as_millis();
        u64::try_from(ms).unwrap_or_default()
    }

    fn words(&self) -> CmdResult<Words> {
        let timed = self.synced_lyrics.as_deref().map(lyrics::synced);
        if let Some(lines) = timed.transpose()?.flatten() {
            return Ok(Words::Timed(lines));
        }
        lyrics::pasted(self.plain_lyrics.as_deref().unwrap_or_default()).map(Words::Plain)
    }
}

/// One of the lyrics that LRCLIB found.
struct Match {
    found: KaraokeFound,
    /// All the words of its title are among those looked for. LRCLIB looks in the albums too.
    named: bool,
    /// How many of the words looked for are in its title or its artist.
    shared: usize,
    /// They say when each line is sung.
    timed: bool,
    /// Those of all its words.
    letters: String,
}

/// The words of a title, however they are written.
fn words(text: &str) -> HashSet<Vec<char>> {
    let words = text.split(|c: char| !c.is_alphanumeric());
    words
        .map(letters::of)
        .filter(|word| !word.is_empty())
        .collect()
}

/// One of them, next to what was looked for and a song that lasts `total`. Nothing if there is
/// nothing to sing in it.
fn found(record: &Record, asked: &HashSet<Vec<char>>, total: u64) -> Option<Match> {
    let (timed, lines) = match record.words().ok()? {
        Words::Timed(lines) => (true, lines.into_iter().map(|(text, ..)| text).collect()),
        Words::Plain(lines) => (false, lines),
    };
    let lines: Vec<String> = lines;
    let preview = lines.iter().take(PREVIEW_LINES);
    let preview: Vec<String> = preview
        .map(|line| line.chars().take(PREVIEW_CHARS).collect())
        .collect();
    let letters = lines.iter().flat_map(|line| line.chars());
    let letters = letters.filter(|c| c.is_alphanumeric());
    let letters = letters.flat_map(char::to_lowercase).collect();
    let (title, artist) = (
        name(record.track_name.as_ref()),
        name(record.artist_name.as_ref()),
    );
    let its = words(&title);
    let named = !its.is_empty() && its.is_subset(asked);
    let its_artist = words(&artist);
    let all = its.union(&its_artist);
    let shared = all.filter(|word| asked.contains(*word)).count();
    let ms = record.ms();
    let longer = i64::try_from(ms).ok()? - i64::try_from(total).ok()?;
    let found = KaraokeFound {
        id: record.id,
        title,
        artist,
        ms,
        longer,
        likely: named && longer.unsigned_abs() <= SAME_LENGTH,
        preview,
    };
    Some(Match {
        found,
        named,
        shared,
        timed,
        letters,
    })
}

/// The lyrics that go best with a song that lasts `total`, out of those that have `words`. `service`
/// is only another one in tests.
pub async fn search(service: &str, words: &str, total: u64) -> CmdResult<Vec<KaraokeFound>> {
    let words = lyrics::clean(&words.chars().take(WORDS_MAX).collect::<String>());
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let asked = self::words(&words);
    let address = Url::parse_with_params(&format!("{service}/api/search"), [("q", words)]);
    let body = answer(request(address.map_err(CommandError::unknown)?)?).await?;
    crate::addon::blocking(move || best(&body, &asked, total)).await
}

fn best(body: &[u8], asked: &HashSet<Vec<char>>, total: u64) -> CmdResult<Vec<KaraokeFound>> {
    let records: Vec<Value> = serde_json::from_slice(body)
        .map_err(|_| odd("the answer of LRCLIB is not what it should be"))?;
    // One that makes no sense must not hide the others.
    let records = records
        .into_iter()
        .filter_map(|record| serde_json::from_value::<Record>(record).ok());
    let mut all: Vec<_> = records
        .filter_map(|record| found(&record, asked, total))
        .collect();
    // Among equals, in the order of LRCLIB.
    all.sort_by_key(|one| {
        let far = one.found.longer.unsigned_abs();
        (
            !one.named,
            Reverse(one.shared),
            far > SAME_LENGTH,
            !one.timed,
            far,
        )
    });
    // The same song is there once for each album it is in.
    let mut seen = HashSet::new();
    all.retain_mut(|one| seen.insert(std::mem::take(&mut one.letters)));
    all.truncate(SHOWN);
    Ok(all.into_iter().map(|one| one.found).collect())
}

/// The lyrics that somebody chose.
pub async fn get(service: &str, id: u64) -> CmdResult<Chosen> {
    let address = Url::parse(&format!("{service}/api/get/{id}"));
    let body = answer(request(address.map_err(CommandError::unknown)?)?).await?;
    let read = move || {
        let record: Record = serde_json::from_slice(&body)
            .map_err(|_| odd("the answer of LRCLIB is not what it should be"))?;
        Ok(Chosen {
            words: record.words()?,
            ms: record.ms(),
        })
    };
    crate::addon::blocking(read).await
}
