//! The buttons under a file: to ask for the same video in another format, and for what the add-ons
//! make from it ([`errands`](super::errands)).
//!
//! - Every file of the catalog has them in the chat, whoever sent it. A menu takes their place in
//!   the same message: it writes no other.
//! - Only what this computer can do has a button. The text always has one: many videos come with
//!   captions.
//! - A button carries the number ymd gave the file, and what to do with it. Never a path, a link
//!   nor the number of its entry in the catalog.
//! - They work for the last [`FILES_MAX`] files, also after closing ymd.
//! - A site is asked for the qualities of a video when somebody wants to see them, and what it says
//!   is of use for a while ([`FRESH`]).

use super::errands::What;
use super::fit::{self, Fit};
use super::{Action, Chat};
use crate::addon::blocking;
use crate::history::Recording;
use crate::model::{
    CmdResult, CommandError, ErrorCode, MediaKind, Preset, Settings, VideoContainer,
};
use crate::settings;
use crate::telegram::api::Button;
use crate::telegram::Telegram;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::time::Instant;

/// How many files have buttons that work.
const FILES_MAX: usize = 200;
/// How long what a site said of a video is of use.
const FRESH: Duration = Duration::from_secs(10 * 60);
/// The lowest quality that is offered, if there is a better one.
const LOWEST: u32 = 360;
/// How many formats fit in a menu. Telegram takes a hundred.
const CHOICES_MAX: usize = 40;

/// The buttons of a message, by rows.
pub type Rows = Vec<Vec<Button>>;

/// What a button does with its file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act<'a> {
    Home,
    Video,
    Music,
    /// The menu of what is made from it.
    More,
    Make(What),
    /// It has that format already.
    Here,
    /// Asks for it in another: the id of the preset.
    As(&'a str),
    /// From now on, what is asked for comes in the format of this one.
    Always,
}

impl<'a> Act<'a> {
    pub fn parse(text: &'a str) -> Option<Self> {
        Some(match text {
            "home" => Self::Home,
            "video" => Self::Video,
            "music" => Self::Music,
            "more" => Self::More,
            "voiceless" => Self::Make(What::Voiceless),
            "text" => Self::Make(What::Text),
            "translate" => Self::Make(What::Translation),
            "here" => Self::Here,
            "always" => Self::Always,
            other => Self::As(other.strip_prefix("as:")?),
        })
    }

    pub fn text(self) -> String {
        match self {
            Self::Home => "home".into(),
            Self::Video => "video".into(),
            Self::Music => "music".into(),
            Self::More => "more".into(),
            Self::Make(What::Voiceless) => "voiceless".into(),
            Self::Make(What::Text) => "text".into(),
            Self::Make(What::Translation) => "translate".into(),
            Self::Here => "here".into(),
            Self::Always => "always".into(),
            Self::As(preset) => format!("as:{preset}"),
        }
    }
}

/// A file with buttons.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Filed {
    /// What its buttons carry. It is never the one of another file, also after forgetting them all.
    number: u64,
    /// Its entry of the catalog.
    item: i64,
    /// If it was asked for with a button, the preset that always gives the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    usual: Option<String>,
}

/// The files with buttons. The last one that was sent is at the end.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Files(Vec<Filed>);

impl Files {
    /// Writes a file down, unless it was, and returns its number.
    pub(super) fn keep(&mut self, item: i64, usual: Option<&str>) -> u64 {
        let same = |f: &Filed| f.item == item && f.usual.as_deref() == usual;
        let filed = match self.0.iter().position(same) {
            Some(at) => self.0.remove(at),
            None => {
                let last = self.0.iter().map(|f| f.number).max().unwrap_or(0);
                Filed {
                    number: now().max(last + 1),
                    item,
                    usual: usual.map(str::to_owned),
                }
            }
        };
        let number = filed.number;
        self.0.push(filed);
        let old = self.0.len().saturating_sub(FILES_MAX);
        self.0.drain(..old);
        number
    }

    fn find(&self, number: u64) -> Option<Filed> {
        self.0.iter().find(|f| f.number == number).cloned()
    }
}

/// Milliseconds since 1970.
fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(0))
}

/// What there is of the qualities while ymd is open.
#[derive(Debug, Default)]
pub struct Qualities {
    /// The ones of each file, and when the site said them.
    said: HashMap<u64, (Instant, Vec<Fit>)>,
    /// The files whose site is being asked.
    asking: HashSet<u64>,
    /// The messages that wait for what it says, each with its file.
    waiting: HashMap<i64, u64>,
}

/// The buttons that some messages are about to have. Each message is changed by one task, which puts
/// the last ones that were asked for: an old change that takes long never comes after a new one.
#[derive(Debug, Default)]
pub struct Changes(HashMap<i64, Option<Rows>>);

impl Changes {
    /// Whether a task has to be started for that message.
    fn ask(&mut self, message: i64, rows: Rows) -> bool {
        self.0.insert(message, Some(rows)).is_none()
    }

    /// What the task has to put now. Nothing if it is done.
    fn next(&mut self, message: i64) -> Option<Rows> {
        let rows = self.0.get_mut(&message)?.take();
        if rows.is_none() {
            self.0.remove(&message);
        }
        rows
    }
}

/// What there is to do to know the qualities of a file.
enum Known {
    Said(Vec<Fit>),
    /// To wait: somebody asks the site already.
    Soon,
    Ask,
}

impl Qualities {
    fn of(&mut self, number: u64, message: i64, now: Instant) -> Known {
        self.said
            .retain(|_, (at, _)| now.duration_since(*at) < FRESH);
        if let Some((_, said)) = self.said.get(&number) {
            return Known::Said(said.clone());
        }
        self.waiting.insert(message, number);
        match self.asking.insert(number) {
            true => Known::Ask,
            false => Known::Soon,
        }
    }

    /// The site answered, or could not. Returns the messages that wait for it.
    fn told(&mut self, number: u64, said: Option<&[Fit]>) -> Vec<i64> {
        self.asking.remove(&number);
        if let Some(said) = said {
            self.said.insert(number, (Instant::now(), said.to_vec()));
        }
        let mut messages = Vec::new();
        self.waiting.retain(|message, file| {
            let waits = *file == number;
            messages.extend(waits.then_some(*message));
            !waits
        });
        messages
    }
}

impl Telegram {
    /// The buttons a file of the catalog gets to the chat with. `usual` is the preset that always
    /// gives the same, if it was asked for with one of them.
    pub(in crate::telegram) async fn buttons_of(
        &self,
        item: &Recording,
        usual: Option<&str>,
    ) -> Rows {
        // The catalog does not say which section it is.
        if item.clip {
            return Rows::new();
        }
        let number = self.note(|chat| chat.files.keep(item.id, usual)).await;
        number.map_or_else(Rows::new, |number| self.home(item, number, usual))
    }

    /// The first buttons of a file.
    fn home(&self, item: &Recording, number: u64, usual: Option<&str>) -> Rows {
        let words = self.words();
        let button = |act, text: &str| Action::File(number, act).button(text.to_owned());
        let more = button(Act::More, words.more()).map(|button| vec![button]);
        // No site has a file of the person in another format.
        if item.url.is_none() {
            return more.into_iter().collect();
        }
        let kinds = [
            button(Act::Video, words.video()),
            button(Act::Music, words.music()),
        ];
        let mut rows: Rows = vec![kinds.into_iter().flatten().collect()];
        rows.extend(more);
        let now = self.usual_preset(&self.env.settings());
        if usual.is_some_and(|usual| usual != now) {
            rows.extend(button(Act::Always, words.always()).map(|button| vec![button]));
        }
        rows
    }

    /// Two buttons in each row, and below them the one to go back.
    fn menu(&self, number: u64, buttons: impl IntoIterator<Item = Button>) -> Rows {
        let mut rows = Rows::new();
        for button in buttons {
            match rows.last_mut().filter(|row| row.len() < 2) {
                Some(row) => row.push(button),
                None => rows.push(vec![button]),
            }
        }
        let back = Action::File(number, Act::Home).button(self.words().back().into());
        rows.extend(back.map(|back| vec![back]));
        rows
    }
}

impl Chat {
    /// Changes the buttons of a message, without waiting for it.
    pub(super) fn put_buttons(&self, message: i64, rows: Rows) {
        let starts = self.telegram.memory(|chat| chat.changes.ask(message, rows));
        if starts != Some(true) {
            return;
        }
        let me = self.clone();
        self.telegram.while_in_use(async move {
            let next = || me.telegram.memory(|chat| chat.changes.next(message));
            while let Some(rows) = next().flatten() {
                me.insist(|api| api.rebutton(&me.key, me.id, message, &rows))
                    .await;
            }
        });
    }

    /// Does what a button of a file says. Returns what there is to tell about it, if anything.
    pub(super) async fn act(&self, message: i64, number: u64, act: Act<'_>) -> Option<String> {
        let (telegram, words) = (&self.telegram, self.words());
        let filed = telegram.memory(|chat| {
            // The menu it was waiting for would take the place of this one.
            chat.qualities.waiting.remove(&message);
            chat.files.find(number)
        });
        let Some(filed) = filed.flatten() else {
            // They go by the clock.
            let made_up = number > now();
            return Some(if made_up { words.over() } else { words.again() }.into());
        };
        let me = self.clone();
        let item = blocking(move || Ok(me.telegram.env.history().recording(filed.item)?)).await;
        let Ok(Some(item)) = item else {
            return Some(words.again().into());
        };
        let usual = filed.usual.as_deref();
        match act {
            Act::Home => self.put_buttons(message, telegram.home(&item, number, usual)),
            Act::More => {
                let more = self.more(number, item.kind).await;
                self.put_buttons(message, more);
            }
            Act::Make(what) => {
                // It chose already. The one that translates is under another message.
                if what != What::Translation {
                    self.put_buttons(message, telegram.home(&item, number, usual));
                }
                return self.make(item.id, what).await;
            }
            // The rest is about its other formats, and those are of its site.
            _ if item.url.is_none() => return Some(words.over().into()),
            Act::Music => self.put_buttons(message, self.music(number, &item)),
            Act::Video => return self.video(message, number, item),
            Act::Here => return Some(words.here().into()),
            Act::Always => return Some(self.always(message, number, usual, &item)),
            Act::As(id) => return self.ask_as(message, number, usual, item, id).await,
        }
        None
    }

    /// What the add-ons make from it.
    async fn more(&self, number: u64, kind: MediaKind) -> Rows {
        let words = self.words();
        let separates = match self.telegram.env.separations() {
            Ok(separations) => separations.is_ready().await,
            Err(_) => false,
        };
        let voiceless = separates.then_some((What::Voiceless, words.voiceless()));
        let text = (What::Text, words.text(kind));
        let made = voiceless.into_iter().chain([text]);
        let buttons = made
            .filter_map(|(what, name)| Action::File(number, Act::Make(what)).button(name.into()));
        self.telegram.menu(number, buttons)
    }

    /// The formats of sound: the presets of the person.
    fn music(&self, number: u64, item: &Recording) -> Rows {
        let (words, settings) = (self.words(), self.telegram.env.settings());
        // One of the person's may have been another when it made the file.
        let has = |preset: &Preset| {
            let other = settings::other_id(&settings, &preset.id);
            let id = item.preset_id.as_deref().filter(|_| preset.builtin);
            id.is_some_and(|id| id == preset.id || other.as_deref() == Some(id))
        };
        let songs = settings.presets.iter();
        let songs = songs.filter(|p| p.kind == MediaKind::Audio);
        let buttons = songs.take(CHOICES_MAX).filter_map(|preset| {
            let act = match has(preset) {
                true => Act::Here,
                false => Act::As(&preset.id),
            };
            Action::File(number, act).button(words.preset(preset).to_owned())
        });
        self.telegram.menu(number, buttons)
    }

    /// Shows the qualities of a video, now or when its site says them.
    fn video(&self, message: i64, number: u64, item: Recording) -> Option<String> {
        let words = self.words();
        let known = |chat: &mut super::Memory| chat.qualities.of(number, message, Instant::now());
        match self.telegram.memory(known)? {
            Known::Said(said) => return self.offer_qualities(message, number, &item, &said),
            Known::Soon => {}
            Known::Ask => {
                let me = self.clone();
                self.telegram.while_in_use(async move {
                    let said = me.qualities_of(&item).await;
                    let told = |chat: &mut super::Memory| {
                        let said = said.as_deref().ok();
                        chat.qualities.told(number, said)
                    };
                    let messages = me.telegram.memory(told).unwrap_or_default();
                    let mut why = None;
                    for message in messages {
                        why = match &said {
                            Ok(said) => me.offer_qualities(message, number, &item, said),
                            Err(e) => Some(me.words().failed(e.code)),
                        };
                    }
                    // The button was answered already.
                    if let Some(why) = why {
                        let text = me.words().under(Some(&item.title), &why);
                        me.say(text, Vec::new());
                    }
                });
            }
        }
        Some(words.looking().into())
    }

    async fn qualities_of(&self, item: &Recording) -> CmdResult<Vec<Fit>> {
        let no_link = || CommandError::new(ErrorCode::UnsupportedUrl, "it has no link");
        let url = item.url.as_deref().ok_or_else(no_link)?;
        // Each one is a yt-dlp: with many buttons at once, they wait for each other.
        let _turn = self.telegram.asks.acquire().await;
        let probe = self.telegram.env.probe(url).await?;
        Ok(fit::all(&probe))
    }

    /// Opens the menu of the qualities, with the presets of video of the person after them. Without
    /// any to choose, says why.
    fn offer_qualities(
        &self,
        message: i64,
        number: u64,
        item: &Recording,
        said: &[Fit],
    ) -> Option<String> {
        let words = self.words();
        let limit = self.telegram.limits().file;
        let settings = self.telegram.env.settings();
        let has = height_of(item, &settings, said);
        let mut fits = said.iter().filter(|q| q.goes_in(limit)).peekable();
        let best = fits.peek().copied();
        let mut shown: Vec<_> = fits.filter(|q| q.height >= LOWEST).collect();
        if shown.is_empty() {
            shown.extend(best);
        }
        // The built-in ones are those qualities.
        let own = settings.presets.iter();
        let own = own.filter(|p| p.kind == MediaKind::Video && !p.builtin);
        let own: Vec<_> = own
            .filter(|p| fit::gives(said, p.video.max_height, limit))
            .collect();
        if shown.is_empty() && own.is_empty() {
            return Some(match said.is_empty() {
                true => words.no_qualities().into(),
                false => words.none_fits(limit),
            });
        }
        let qualities = shown.into_iter().filter_map(|quality| {
            let id = settings::fit_id(quality.height);
            let act = match has == Some(quality.height) {
                true => Act::Here,
                false => Act::As(&id),
            };
            Action::File(number, act).button(words.quality(quality.real, quality.size))
        });
        let own = own.into_iter().filter_map(|preset| {
            let act = Act::As(&preset.id);
            Action::File(number, act).button(words.preset(preset).to_owned())
        });
        let buttons = qualities.chain(own).take(CHOICES_MAX);
        self.put_buttons(message, self.telegram.menu(number, buttons));
        None
    }

    /// Asks for the video of a file in another format.
    async fn ask_as(
        &self,
        message: i64,
        number: u64,
        usual: Option<&str>,
        item: Recording,
        id: &str,
    ) -> Option<String> {
        let (words, settings) = (self.words(), self.telegram.env.settings());
        let Some((other, url)) = settings::other_id(&settings, id).zip(item.site()) else {
            return Some(words.over().into());
        };
        // It chose already.
        self.put_buttons(message, self.telegram.home(&item, number, usual));
        if self.is_at(url, &other) {
            return Some(words.at_it().into());
        }
        match self
            .made(item.id, settings::same_as(&settings, &other))
            .await
        {
            Some((made, _)) if made == item.id => return Some(words.here().into()),
            Some((made, seq)) => self.order_made(url.to_owned(), other, made, seq).await,
            None => {
                self.order(url.to_owned(), other, None).await;
            }
        }
        None
    }

    /// The entry of the catalog that has it already with one of these presets, and its number.
    async fn made(&self, item: i64, presets: Option<[String; 2]>) -> Option<(i64, u64)> {
        let [one, other] = presets?;
        let me = self.clone();
        let made = blocking(move || {
            let history = me.telegram.env.history();
            Ok(history.made_as(item, [&one, &other])?)
        });
        // Without the answer, it is downloaded.
        made.await.ok().flatten()
    }

    /// From now on, what is asked for comes in the format of this file.
    fn always(&self, message: i64, number: u64, usual: Option<&str>, item: &Recording) -> String {
        let (telegram, words) = (&self.telegram, self.words());
        let settings = telegram.env.settings();
        let preset = usual.and_then(|id| settings::preset(&settings, id));
        let Some(preset) = preset else {
            return words.over().into();
        };
        // Written down with the number of this message.
        telegram.memory(|chat| chat.preset = Some(preset.id.clone()));
        self.put_buttons(message, telegram.home(item, number, usual));
        words.format_chosen(words.preset(&preset))
    }
}

/// The quality of a file, if one of these is the same.
fn height_of(item: &Recording, settings: &Settings, said: &[Fit]) -> Option<u32> {
    if item.kind != MediaKind::Video {
        return None;
    }
    let preset = settings::preset(settings, item.preset_id.as_deref()?)?;
    let own = !preset.builtin && settings::fit_height(&preset.id).is_none();
    if own || preset.video.container != VideoContainer::Mp4 {
        return None;
    }
    let most = preset.video.max_height.unwrap_or(u32::MAX);
    said.iter().find(|q| q.real <= most).map(|q| q.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_keeps_its_number() {
        let mut files = Files::default();
        let one = files.keep(7, None);
        let other = files.keep(8, None);
        assert!(other > one);
        assert_eq!(files.keep(7, None), one);
        // The same file, with one button more.
        let asked = files.keep(7, Some("m4a"));
        assert!(asked > other);
        let filed = files.find(asked).unwrap();
        assert_eq!((filed.item, filed.usual.as_deref()), (7, Some("m4a")));
        assert_eq!(files.find(asked + 1), None);
    }

    #[test]
    fn only_the_last_files_are_kept() {
        let mut files = Files::default();
        let first = files.keep(0, None);
        let second = files.keep(1, None);
        let most = i64::try_from(FILES_MAX).unwrap();
        // The first one was sent again: it is newer than the second.
        files.keep(0, None);
        for item in 2..=most {
            files.keep(item, None);
        }
        assert_eq!(files.0.len(), FILES_MAX);
        assert_eq!(files.find(second), None);
        assert!(files.find(first).is_some());
    }

    /// It is written each time a file is sent.
    #[test]
    fn what_is_written_down_is_small() {
        let mut files = Files::default();
        for item in 0..i64::try_from(FILES_MAX).unwrap() {
            files.keep(1_000_000 + item, Some("custom-1234"));
        }
        let json = serde_json::to_string(&files).unwrap();
        assert!(json.len() < 18_000, "{}", json.len());
        let again: Files = serde_json::from_str(&json).unwrap();
        assert_eq!(again.0, files.0);
    }

    #[test]
    fn the_last_buttons_are_the_ones_that_stay() {
        let mut changes = Changes::default();
        let rows = |text: &str| {
            let (text, data) = (text.to_owned(), String::new());
            vec![vec![Button { text, data }]]
        };
        assert!(changes.ask(1, rows("Video")));
        assert_eq!(changes.next(1), Some(rows("Video")));
        // While Telegram takes that one, there are two more.
        assert!(!changes.ask(1, rows("Volver")));
        assert!(!changes.ask(1, rows("Música")));
        assert!(changes.ask(2, rows("Video")));
        assert_eq!(changes.next(1), Some(rows("Música")));
        assert_eq!(changes.next(1), None);
        assert!(changes.ask(1, rows("Volver")));
    }

    #[test]
    fn a_site_is_asked_once_for_each_video() {
        let mut qualities = Qualities::default();
        let now = Instant::now();
        let fit = Fit {
            height: 480,
            real: 480,
            size: None,
            least: None,
        };
        assert!(matches!(qualities.of(1, 10, now), Known::Ask));
        assert!(matches!(qualities.of(1, 11, now), Known::Soon));
        assert!(matches!(qualities.of(2, 12, now), Known::Ask));
        let mut waited = qualities.told(1, Some(&[fit]));
        waited.sort_unstable();
        assert_eq!(waited, [10, 11]);
        assert!(matches!(qualities.of(1, 10, now), Known::Said(said) if said == [fit]));
        // It could not answer: it can be asked again.
        assert_eq!(qualities.told(2, None), [12]);
        assert!(matches!(qualities.of(2, 12, now), Known::Ask));
        let later = Instant::now() + FRESH;
        assert!(matches!(qualities.of(1, 10, later), Known::Ask));
    }
}
