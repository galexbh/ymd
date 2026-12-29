//! The chat of the bot, where the person asks for downloads from their phone.
//!
//! - Only the linked account is heard, in its own chat with the bot. Anybody else gets no answer,
//!   and nothing is done with what they write.
//! - A link passes the same check as one of the browser ([`valid_open_url`]) and gets in the queue
//!   like any other download ([`orders`]). The chat takes no folder, password nor option: only a
//!   preset, chosen with its button.
//! - Which message is next is written down together with what came of the ones before it, so that
//!   neither a cut nor closing ymd loses one or attends to it twice.
//! - Attending to a message does not wait for Telegram: the answers go on their own.

mod fit;
mod orders;
mod words;

use super::api::{Api, Button, Chat as Place, Failure, Message, Person, Press, Update};
use super::key::Key;
use super::link::{BUSY_MAX, LONG_POLL};
use super::{error, Telegram};
use crate::model::{
    CmdResult, CommandError, ErrorCode, Job, JobId, Preset, Settings, TelegramStatus,
};
use crate::open_url::valid_open_url;
use orders::Order;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::Instant;
use words::Words;

/// The preset until one is chosen: what a phone plays, and Telegram takes for music.
const USUAL_PRESET: &str = "m4a";
/// Goes up when what the profile and the menu of the bot say changes.
const CLOTHES: u32 = 2;
/// The most bytes a button gives back.
const DATA_MAX: usize = 64;

/// What the chat remembers from one session of ymd to the next. No secrets.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    /// The first message that was not attended to.
    next: i64,
    preset: Option<String>,
    /// The texts and the commands the bot has, to change them only when there are others.
    dressed: Option<String>,
    orders: Vec<Order>,
    /// Somebody sees to the orders already.
    #[serde(skip)]
    seen_to: bool,
}

/// What a button of the bot is for. Telegram gives it back as it was, but the program of the
/// person could make up another.
#[derive(Debug, PartialEq)]
enum Action<'a> {
    Cancel(JobId),
    /// The id of a preset.
    Format(&'a str),
    /// The smaller copy of a video: the order it was offered in, and its height.
    Smaller(JobId, u32),
}

impl<'a> Action<'a> {
    fn parse(data: &'a str) -> Option<Self> {
        let (what, which) = data.split_once(':')?;
        match what {
            "cancel" => Some(Self::Cancel(JobId::try_parse(which).ok()?)),
            "format" => Some(Self::Format(which)),
            "smaller" => {
                let (order, height) = which.split_once(':')?;
                let order = JobId::try_parse(order).ok()?;
                Some(Self::Smaller(order, height.parse().ok()?))
            }
            _ => None,
        }
    }

    /// Nothing if it does not fit in a button.
    fn button(&self, text: String) -> Option<Button> {
        let data = match self {
            Self::Cancel(order) => format!("cancel:{order}"),
            Self::Format(preset) => format!("format:{preset}"),
            Self::Smaller(order, height) => format!("smaller:{order}:{height}"),
        };
        (data.len() <= DATA_MAX).then_some(Button { text, data })
    }
}

impl Telegram {
    /// Listens to the chat again, when ymd opens, if there was an account linked.
    pub async fn wake(self: &Arc<Self>) {
        if self.chat().is_none() {
            return;
        }
        if let Err(e) = self.listen().await {
            log::warn!("telegram: cannot listen to the chat: {}", e.detail);
            self.change(|state| {
                if let Some(session) = state.session.as_mut() {
                    session.chat_trouble = Some(e.code);
                }
            });
        }
    }

    /// Listens to the chat, unless it does already.
    pub async fn listen(self: &Arc<Self>) -> CmdResult<TelegramStatus> {
        let key = self.key().await?;
        self.api()?;
        self.attend(&key);
        Ok(self.status())
    }

    /// Attends to the linked account from here on.
    pub(super) fn attend(self: &Arc<Self>, key: &Arc<Key>) {
        let id = self.change(|state| {
            let session = state.session.as_mut()?;
            let account = session.notes.account.as_ref()?.id;
            let deaf = !std::mem::replace(&mut session.listening, true);
            session.chat_trouble = None;
            deaf.then_some(account)
        });
        let Some(id) = id else { return };
        let chat = Chat {
            telegram: Arc::clone(self),
            key: Arc::clone(key),
            id,
        };
        self.while_in_use(chat.listen());
    }

    /// A download changed. It does not wait for anything: it is told with the queue held.
    pub fn heard(&self, job: &Job) {
        self.downloads.tell(&job.id, || job.clone());
    }

    /// Stops all there is under way with the bot, to go on with it the next time ymd opens.
    pub(super) fn hush(&self) {
        if let Some(session) = self.state().session.as_mut() {
            session.alive = watch::Sender::new(());
        }
    }

    pub(super) fn words(&self) -> Words {
        let english = self.env.english();
        Words { english }
    }

    /// What the chat remembers, to look at it or to change it. Nothing if the bot is off.
    fn memory<T>(&self, look: impl FnOnce(&mut Memory) -> T) -> Option<T> {
        let mut state = self.state();
        Some(look(&mut state.session.as_mut()?.notes.chat))
    }

    /// Changes what the chat remembers, and writes it down.
    async fn note<T>(&self, change: impl FnOnce(&mut Memory) -> T) -> Option<T> {
        let changed = self.memory(change)?;
        if let Err(e) = self.write_down().await {
            log::warn!("telegram: the chat lasts until ymd closes: {}", e.detail);
        }
        Some(changed)
    }
}

/// The linked account and its bot.
#[derive(Clone)]
struct Chat {
    telegram: Arc<Telegram>,
    key: Arc<Key>,
    /// Of the account, and of its chat with the bot.
    id: i64,
}

impl Chat {
    fn words(&self) -> Words {
        self.telegram.words()
    }

    async fn listen(self) {
        let me = self.clone();
        self.telegram.while_in_use(async move { me.dress().await });
        self.go_on();
        // In a task of its own, so that a panic ends like any other failure, and is told.
        let (me, mut ears) = (self.clone(), JoinSet::new());
        ears.spawn(async move { me.hear().await });
        let e = match ears.join_next().await {
            Some(Ok(e)) => e,
            Some(Err(e)) => CommandError::unknown(e),
            None => return,
        };
        log::warn!("telegram: it stopped listening to the chat: {}", e.detail);
        self.telegram.change(|state| {
            if let Some(session) = state.session.as_mut() {
                session.listening = false;
                session.chat_trouble = Some(e.code);
            }
        });
    }

    /// Attends to what is written to the bot, until it can't be done any more.
    async fn hear(&self) -> CommandError {
        let api = match self.telegram.api() {
            Ok(api) => api,
            Err(e) => return e,
        };
        let pace = &self.telegram.pace;
        let mut waits = pace.waits();
        let (mut cuts, mut busy, mut refused) = (0, 0, 0);
        let mut patience = LONG_POLL;
        loop {
            let next = self.telegram.memory(|chat| chat.next).unwrap_or_default();
            let failure = match api.updates(&self.key, next, patience).await {
                Ok(updates) => {
                    patience = LONG_POLL;
                    waits = pace.waits();
                    (cuts, busy, refused) = (0, 0, 0);
                    self.trouble(None);
                    for update in updates {
                        self.attend_to(update).await;
                    }
                    continue;
                }
                Err(failure) => failure,
            };
            let pause = match &failure {
                Failure::Wait(asked) => {
                    if *asked > pace.longest {
                        self.trouble(Some(ErrorCode::TelegramUnreachable));
                    }
                    *asked
                }
                Failure::Unreachable { .. } => {
                    cuts += 1;
                    // Coming back from sleep there is always one.
                    if cuts > 1 {
                        self.trouble(Some(ErrorCode::TelegramUnreachable));
                    }
                    waits.next().unwrap_or(pace.longest)
                }
                Failure::Busy if busy + 1 < BUSY_MAX => {
                    busy += 1;
                    pace.first
                }
                Failure::Refused(_) if refused < pace.tries => {
                    refused += 1;
                    waits.next().unwrap_or(pace.longest)
                }
                _ => return error(failure),
            };
            tokio::time::sleep(pause).await;
            // To know at once whether it is back, and not when somebody writes.
            patience = Duration::ZERO;
        }
    }

    /// Tells the window why nothing arrives from the chat, or that it does again.
    fn trouble(&self, why: Option<ErrorCode>) {
        let session = |s: &super::Session| s.chat_trouble != why;
        if !self.telegram.state().session.as_ref().is_some_and(session) {
            return;
        }
        self.telegram.change(|state| {
            if let Some(session) = state.session.as_mut() {
                session.chat_trouble = why;
            }
        });
    }

    async fn attend_to(&self, update: Update) {
        let next = update.id.saturating_add(1);
        let mine = match (update.press, update.message) {
            (Some(press), _) => self.pressed(press).await,
            (None, Some(message)) => self.told(message).await,
            (None, None) => false,
        };
        // Asking for the next one is what makes Telegram forget it. The rest are not worth a file.
        match mine {
            true => self.telegram.note(|chat| chat.next = next).await,
            false => self.telegram.memory(|chat| chat.next = next),
        };
    }

    fn is_mine(&self, from: &Person, place: &Place) -> bool {
        from.id == self.id && !from.is_bot && place.kind == "private" && place.id == self.id
    }

    /// Whether it is for ymd to attend to.
    async fn told(&self, message: Message) -> bool {
        let from = message.from.as_ref();
        if !from.is_some_and(|from| self.is_mine(from, &message.chat)) {
            return false;
        }
        let words = self.words();
        // A forwarded one counts too: it was this person who sent it here.
        let Some(text) = message.text.or(message.caption) else {
            // Of an album only one has the text, and the rest need no answer.
            if message.media_group_id.is_none() {
                self.say(words.help(), Vec::new());
            }
            return true;
        };
        if asks_for_format(&text) {
            self.offer_formats();
            return true;
        }
        let links = links_in(&text);
        if links.is_empty() {
            let answer = match text.contains("://") {
                true => words.reason(ErrorCode::UnsupportedUrl),
                false => words.help(),
            };
            self.say(answer, Vec::new());
        }
        // ymd could have closed half way through this message, that comes again then.
        let queued = self.asked_in(message.id);
        let preset = self.preset(&self.telegram.env.settings());
        for link in links.into_iter().filter(|link| !queued.contains(link)) {
            if !self.order(link, preset.clone(), Some(message.id)).await {
                break;
            }
        }
        true
    }

    async fn pressed(&self, press: Press) -> bool {
        let message = press.message.as_ref();
        let Some(message) = message.filter(|m| self.is_mine(&press.from, &m.chat)) else {
            return false;
        };
        let done = match press.data.as_deref().and_then(Action::parse) {
            Some(Action::Cancel(order)) => self.cancel(&order).await,
            Some(Action::Format(id)) => self.choose(id, message.id),
            Some(Action::Smaller(order, height)) => {
                let copied = self.order_smaller(&order, height).await;
                if copied {
                    self.take_buttons(message.id);
                }
                copied
            }
            None => false,
        };
        let me = self.clone();
        self.telegram.while_in_use(async move {
            let note = (!done).then(|| me.words().over());
            let Ok(api) = me.telegram.api() else { return };
            // It only stops the button from turning: later on it is of no use.
            if let Err(failure) = api.heard(&me.key, &press.id, note).await {
                log::warn!("telegram: a button: {}", error(failure).detail);
            }
        });
        true
    }

    /// The preset of what is asked for. The person may have deleted the one they chose.
    fn preset(&self, settings: &Settings) -> String {
        let chosen = self.telegram.memory(|chat| chat.preset.clone()).flatten();
        let there_is = |id: &String| settings.presets.iter().any(|p| p.id == *id);
        let usual = || USUAL_PRESET.to_owned();
        chosen.filter(there_is).unwrap_or_else(usual)
    }

    fn offer_formats(&self) {
        let (words, settings) = (self.words(), self.telegram.env.settings());
        let button = |p: &Preset| Action::Format(&p.id).button(words.preset(p).to_owned());
        let buttons = settings.presets.iter().filter_map(button).collect();
        let now = self.preset(&settings);
        let now = settings.presets.iter().find(|p| p.id == now);
        let now = now.map_or(USUAL_PRESET, |p| words.preset(p));
        self.say(words.which_format(now), buttons);
    }

    fn choose(&self, id: &str, message: i64) -> bool {
        let (words, settings) = (self.words(), self.telegram.env.settings());
        let Some(preset) = settings.presets.iter().find(|p| p.id == id) else {
            return false;
        };
        // Written down with the number of this message.
        self.telegram
            .memory(|chat| chat.preset = Some(id.to_owned()));
        let (me, text) = (self.clone(), words.format_chosen(words.preset(preset)));
        self.telegram.while_in_use(async move {
            me.insist(|api| api.rewrite(&me.key, me.id, message, &text, &[]))
                .await;
        });
        true
    }

    fn take_buttons(&self, message: i64) {
        let me = self.clone();
        self.telegram.while_in_use(async move {
            me.insist(|api| api.unbutton(&me.key, me.id, message)).await;
        });
    }

    /// Writes to the person, without waiting for it.
    fn say(&self, text: impl Into<String>, buttons: Vec<Button>) {
        let (me, text) = (self.clone(), text.into());
        self.telegram.while_in_use(async move {
            me.write(&text, &buttons).await;
        });
    }

    async fn write(&self, text: &str, buttons: &[Button]) -> Option<i64> {
        self.insist(|api| api.write(&self.key, self.id, text, buttons))
            .await
    }

    /// Asks Telegram for something until it does it. Nothing if it says that it won't.
    async fn insist<'a, T, F>(&'a self, ask: impl Fn(&'a Api) -> F) -> Option<T>
    where
        F: Future<Output = Result<T, Failure>>,
    {
        let api = self.telegram.api().ok()?;
        let pace = &self.telegram.pace;
        let mut waits = pace.waits();
        loop {
            if let Some(until) = self.quiet_until() {
                tokio::time::sleep_until(until).await;
            }
            let pause = match ask(api).await {
                Ok(done) => return Some(done),
                Err(Failure::Wait(asked)) => {
                    self.be_quiet(asked);
                    continue;
                }
                Err(Failure::Unreachable { .. }) => waits.next().unwrap_or(pace.longest),
                Err(failure) => {
                    let why = error(failure).detail;
                    log::warn!("telegram: it could not write in the chat: {why}");
                    return None;
                }
            };
            tokio::time::sleep(pause).await;
        }
    }

    /// When Telegram takes messages again, if it asked for some time.
    fn quiet_until(&self) -> Option<Instant> {
        let quiet = self.telegram.quiet.lock();
        let until = *quiet.unwrap_or_else(|e| e.into_inner());
        until.filter(|until| *until > Instant::now())
    }

    fn be_quiet(&self, time: Duration) {
        let quiet = self.telegram.quiet.lock();
        *quiet.unwrap_or_else(|e| e.into_inner()) = Instant::now().checked_add(time);
    }

    /// Gives the bot its texts and its commands, once.
    async fn dress(&self) {
        let words = self.words();
        let language = if words.english { "en" } else { "es" };
        let clothes = format!("{CLOTHES}-{language}");
        let worn = self.telegram.memory(|chat| chat.dressed.clone()).flatten();
        if worn.as_ref() == Some(&clothes) {
            return;
        }
        let (short, long) = words.about();
        let commands = [words.command()];
        let dressed = self.insist(|api| api.commands(&self.key, &commands)).await;
        let described = self
            .insist(|api| api.describe(&self.key, short, long))
            .await;
        if dressed.and(described).is_some() {
            self.telegram
                .note(|chat| chat.dressed = Some(clothes))
                .await;
        }
    }
}

/// `/formato` or `/format`. In a group it would come with the name of the bot.
fn asks_for_format(text: &str) -> bool {
    let command = text.trim().strip_prefix('/').unwrap_or_default();
    let mut names = words::FORMAT.iter();
    names.any(|name| command.eq_ignore_ascii_case(name))
}

/// The links ymd takes, each one once. What a phone shares can have the title next to it.
fn links_in(text: &str) -> Vec<String> {
    let mut links = Vec::new();
    for word in text.split_whitespace() {
        // The end of a sentence is not part of it.
        let word = word.trim_end_matches(['.', ',', ';', '"', '»']);
        if let Some(link) = valid_open_url(word).filter(|link| !links.contains(link)) {
            links.push(link);
        }
    }
    links
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_takes_the_links_of_a_message() {
        let text = "Lluvia en la azotea https://youtu.be/ymdDemo0007?si=x\n(https://no) \
                    https://youtu.be/ymdDemo0007?si=x https://example.com/a. fin";
        assert_eq!(
            links_in(text),
            ["https://youtu.be/ymdDemo0007?si=x", "https://example.com/a"]
        );
    }

    /// The same that the window and the browser refuse.
    #[test]
    fn it_takes_nothing_but_web_pages() {
        for text in [
            "file:///etc/passwd",
            "http://192.168.1.1/video",
            "http://[::1]/video",
            "http://localhost:8080/video",
            "http://router/video",
            "https://ana:clave@example.com/a",
            "--exec=calc",
            "-o /tmp/x",
            "ytsearch:gatos",
            "youtu.be/ymdDemo0007",
            "ftp://example.com/a",
            "hola",
        ] {
            assert!(links_in(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn a_button_comes_back_as_it_went() {
        let order = JobId::new_v4();
        for action in [
            Action::Cancel(order),
            Action::Format("custom-7"),
            Action::Smaller(order, 480),
        ] {
            let button = action.button("x".into()).unwrap();
            assert_eq!(Action::parse(&button.data), Some(action));
        }
        let long = "x".repeat(DATA_MAX);
        assert_eq!(Action::Format(&long).button("x".into()), None);
        for made_up in [
            "",
            "cancel",
            "cancel:7",
            "smaller:7",
            "remove:7",
            "smaller::",
        ] {
            assert_eq!(Action::parse(made_up), None, "{made_up}");
        }
    }

    #[test]
    fn it_knows_its_command() {
        for text in ["/formato", " /format ", "/FORMATO"] {
            assert!(asks_for_format(text), "{text}");
        }
        for text in ["formato", "/start", "/formatos", "/formato mp3", ""] {
            assert!(!asks_for_format(text), "{text}");
        }
    }

    /// What 0.17 wrote has nothing of the chat.
    #[test]
    fn it_begins_with_nothing_to_remember() {
        let notes = r#"{ "bot": "ymd_test_bot", "account": null }"#;
        let notes: super::super::Notes = serde_json::from_str(notes).unwrap();
        assert_eq!((notes.chat.next, notes.chat.orders.len()), (0, 0));
    }
}
