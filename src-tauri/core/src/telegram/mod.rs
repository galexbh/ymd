//! Telegram: the person's own bot, that takes to their phone what they ask for in its chat, and
//! files of the catalog.
//!
//! - Off, ymd does not connect to Telegram, and nothing here listens on any port. On, it asks for
//!   the messages of the bot, one request at a time: to find out which account is theirs
//!   ([`link`]), and then what it asks for ([`chat`]).
//! - The key of the bot ([`key`]) is in the keychain and in memory. It is never in a file, in a
//!   log or in what the window gets. Without a keychain it lasts until ymd closes.
//! - `auth/telegram.json` has what is no secret: the name of the bot, the account it writes to,
//!   and what that account asked for that is not finished. It is what tells ymd, when it starts,
//!   that Telegram is on, without asking the keychain.
//! - A file is sent ([`sends`]) because its entry of the catalog was chosen in ymd or asked for in
//!   the chat, and only to the linked account.

pub mod api;
mod chat;
pub mod key;
pub mod link;
pub mod media;
mod news;
mod sends;

use crate::addon::runs::Runs;
use crate::addon::{blocking, Gone};
use crate::deps::Tools;
use crate::history::History;
use crate::model::{
    CmdResult, CommandError, EnqueueRequest, ErrorCode, Job, JobId, ProbeResult, Settings,
    TelegramAccount, TelegramSend, TelegramStage, TelegramStatus,
};
use anyhow::Context;
use api::{Api, Failure};
use key::{Key, KeyStore, Print};
use news::News;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::{watch, Semaphore};

/// The bot gets the icon of ymd.
const PICTURE: &[u8] = include_bytes!("bot.jpg");

/// What takes its time.
pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Everything Telegram needs from the outside world; faked in tests.
pub trait TelegramEnv: Send + Sync + 'static {
    fn settings(&self) -> Arc<Settings>;
    fn tools(&self) -> Later<'_, Tools>;
    /// Whether ymd speaks English: the bot does too.
    fn english(&self) -> bool;
    fn tmp_dir(&self) -> PathBuf;
    fn history(&self) -> &History;
    fn keys(&self) -> &dyn KeyStore;
    /// What is remembered between sessions and is no secret.
    fn notes(&self) -> PathBuf;
    /// The text of the clipboard. May block.
    fn clipboard(&self) -> Option<String>;
    fn clear_clipboard(&self);
    fn status(&self, status: &TelegramStatus);
    fn send(&self, send: &TelegramSend);

    /// Puts a link in the queue of downloads. How it goes is told with [`Telegram::heard`].
    fn download(&self, request: EnqueueRequest) -> Later<'_, CmdResult<Job>>;
    /// A download of the list, if it is still there.
    fn job(&self, id: &JobId) -> Option<Job>;
    /// Goes on with a download that was left half way when ymd closed, if nobody did.
    fn resume(&self, id: JobId) -> Later<'_, CmdResult<()>>;
    fn cancel(&self, id: JobId) -> Later<'_, CmdResult<()>>;
    /// What the site says there is at a link.
    fn probe<'a>(&'a self, url: &'a str) -> Later<'a, CmdResult<ProbeResult>>;
}

/// How long it waits for things.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    /// Before trying again: each time twice as long, up to the longest.
    pub first: Duration,
    pub longest: Duration,
    /// How many times it tries again to send a file.
    pub tries: usize,
    /// How long a file may go without moving.
    pub stall: Duration,
    /// How long the address that links an account works.
    pub link: Duration,
    /// Before asking again for a bot that works for another program.
    pub busy: Duration,
    /// Between two changes of the message that says how a request goes.
    pub edit: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            first: Duration::from_secs(1),
            longest: Duration::from_secs(5 * 60),
            tries: 10,
            stall: Duration::from_secs(60),
            link: Duration::from_secs(10 * 60),
            busy: Duration::from_secs(30),
            edit: Duration::from_secs(5),
        }
    }
}

impl Pace {
    fn waits(&self) -> impl Iterator<Item = Duration> {
        let longest = self.longest;
        let twice = move |wait: &Duration| Some((*wait * 2).min(longest));
        std::iter::successors(Some(self.first), twice)
    }
}

#[derive(Serialize, Deserialize)]
struct Notes {
    bot: String,
    account: Option<TelegramAccount>,
    #[serde(default)]
    chat: chat::Memory,
}

/// The bot in use.
struct Session {
    notes: Notes,
    /// Nothing until it is needed, if it was saved in another session.
    key: Option<Arc<Key>>,
    /// It is in the keychain.
    kept: bool,
    /// It asks for the messages of the chat.
    listening: bool,
    /// Why it does not get them.
    chat_trouble: Option<ErrorCode>,
    /// Dropped with it, which stops what is done with the bot.
    alive: watch::Sender<()>,
}

impl Session {
    fn new(notes: Notes, key: Option<Arc<Key>>, kept: bool) -> Self {
        Self {
            notes,
            key,
            kept,
            listening: false,
            chat_trouble: None,
            alive: watch::Sender::new(()),
        }
    }
}

/// The wait for the account.
struct Waiting {
    address: String,
    /// Dropped with it, which stops the wait.
    _alive: watch::Sender<()>,
}

#[derive(Default)]
struct State {
    session: Option<Session>,
    waiting: Option<Waiting>,
    trouble: Option<ErrorCode>,
    useless: Option<Useless>,
}

/// The last key that was of no use, not to ask Telegram once and again while it is in the
/// clipboard.
struct Useless {
    print: Print,
    why: Uselessness,
}

enum Uselessness {
    Wrong,
    /// Another program has the bot, and it was asked then. It can let go of it.
    Busy(Instant),
}

impl Useless {
    /// Nothing if what failed says nothing of the key.
    fn new(key: &Key, failure: &Failure) -> Option<Self> {
        let why = match failure {
            Failure::Key => Uselessness::Wrong,
            Failure::Busy => Uselessness::Busy(Instant::now()),
            _ => return None,
        };
        let print = key.print();
        Some(Self { print, why })
    }

    /// Why `key` is not worth asking for yet.
    fn of(&self, key: &Key, busy: Duration) -> Option<Failure> {
        if self.print != key.print() {
            return None;
        }
        match self.why {
            Uselessness::Wrong => Some(Failure::Key),
            Uselessness::Busy(asked) => (asked.elapsed() < busy).then_some(Failure::Busy),
        }
    }
}

pub struct Telegram {
    env: Arc<dyn TelegramEnv>,
    service: String,
    pace: Pace,
    /// Made the first time it is needed: loading the certificates takes a moment.
    api: OnceLock<Result<Api, String>>,
    state: Mutex<State>,
    /// Held while the bot changes.
    changing: Arc<tokio::sync::Mutex<()>>,
    /// Each one with how far it got.
    runs: Runs<TelegramSend, Option<sends::Sent>>,
    /// Held by the file on its way: they go one at a time.
    turn: Arc<Semaphore>,
    /// How the downloads that were asked for in the chat go.
    downloads: News<Job>,
    /// And their files, once they are on their way.
    files: Arc<News<TelegramSend>>,
    /// Until when Telegram asked not to write.
    quiet: Mutex<Option<tokio::time::Instant>>,
}

/// What is wrong, for the window.
fn error(failure: Failure) -> CommandError {
    let (code, why) = match failure {
        Failure::Unreachable { why, .. } => (ErrorCode::TelegramUnreachable, why),
        Failure::Key => (ErrorCode::TelegramKey, "it does not accept the key".into()),
        Failure::Busy => (ErrorCode::TelegramBusy, "another program uses it".into()),
        Failure::Blocked => (ErrorCode::TelegramBlocked, "it may not write to you".into()),
        Failure::TooLarge => (ErrorCode::TelegramTooLarge, "it is too large".into()),
        Failure::Wait(time) => {
            let why = format!("it asks to wait {} s", time.as_secs());
            (ErrorCode::TelegramFailed, why)
        }
        Failure::File(why) => (ErrorCode::FileChanged, why),
        Failure::Refused(why) => (ErrorCode::TelegramFailed, why),
    };
    CommandError::new(code, format!("Telegram: {why}"))
}

/// Another service, for tests. A released ymd only knows the real one.
fn service() -> String {
    if cfg!(any(debug_assertions, feature = "test-support")) {
        if let Ok(other) = std::env::var("YMD_TELEGRAM_API") {
            return other;
        }
    }
    api::SERVICE.to_owned()
}

impl Telegram {
    /// Reads what was remembered. It does not connect, nor ask the keychain.
    pub fn new(env: Arc<dyn TelegramEnv>) -> Arc<Self> {
        Self::with_service(env, &service(), Pace::default())
    }

    /// For tests.
    pub fn with_service(env: Arc<dyn TelegramEnv>, service: &str, pace: Pace) -> Arc<Self> {
        let state = State {
            session: remembered(env.as_ref()),
            ..State::default()
        };
        let announce = Arc::clone(&env);
        let files = Arc::<News<TelegramSend>>::default();
        let news = Arc::clone(&files);
        Arc::new(Self {
            env,
            service: service.to_owned(),
            pace,
            api: OnceLock::new(),
            state: Mutex::new(state),
            changing: Arc::default(),
            runs: Runs::new(move |send| {
                announce.send(send);
                news.tell(&send.run_id, || send.clone());
            }),
            turn: Arc::new(Semaphore::new(1)),
            downloads: News::default(),
            files,
            quiet: Mutex::default(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn api(&self) -> CmdResult<&Api> {
        let api = self
            .api
            .get_or_init(|| Api::new(&self.service, self.pace.stall));
        let failed = |why: &String| CommandError::new(ErrorCode::TelegramFailed, why);
        api.as_ref().map_err(failed)
    }

    pub fn status(&self) -> TelegramStatus {
        status(&self.state())
    }

    /// Who gets the files, if it is on.
    fn chat(&self) -> Option<i64> {
        let state = self.state();
        Some(state.session.as_ref()?.notes.account.as_ref()?.id)
    }

    /// Does `work` for as long as the bot in use is.
    fn while_in_use(&self, work: impl Future<Output = ()> + Send + 'static) {
        let alive = self.state().session.as_ref().map(|s| s.alive.subscribe());
        let Some(alive) = alive else { return };
        tokio::spawn(async move {
            tokio::select! {
                biased;
                () = Gone::new(alive).wait() => {}
                () = work => {}
            }
        });
    }

    /// Changes something and announces it.
    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.state();
        let result = change(&mut state);
        // With the state held, so that they are announced in order.
        self.env.status(&status(&state));
        result
    }

    /// Looks at the clipboard once, and uses the key of a bot if that is all it has. The window
    /// asks for it while it says so on the screen.
    pub async fn look_for_key(self: &Arc<Self>) -> CmdResult<TelegramStatus> {
        if self.state().session.is_some() {
            return Ok(self.status());
        }
        let env = Arc::clone(&self.env);
        let text = blocking(move || Ok(env.clipboard())).await?;
        let Some(key) = text.as_deref().and_then(Key::parse) else {
            return Ok(self.status());
        };
        let known = |useless: &Useless| useless.of(&key, self.pace.busy);
        if let Some(failure) = self.state().useless.as_ref().and_then(known) {
            return Err(error(failure));
        }
        self.use_key(key).await
    }

    /// The key as the person wrote it.
    pub async fn set_key(self: &Arc<Self>, text: &str) -> CmdResult<TelegramStatus> {
        let wrong = || CommandError::new(ErrorCode::TelegramKey, "it is not the key of a bot");
        self.use_key(Key::parse(text).ok_or_else(wrong)?).await
    }

    /// Starts to use a bot, if it works and nobody else does. Its key leaves the clipboard.
    async fn use_key(self: &Arc<Self>, key: Key) -> CmdResult<TelegramStatus> {
        let _one = self.changing.lock().await;
        if self.state().session.is_some() {
            return Ok(self.status());
        }
        let bot = match self.check(&key).await {
            Ok(bot) => bot,
            Err(failure) => {
                if let Some(useless) = Useless::new(&key, &failure) {
                    self.state().useless = Some(useless);
                }
                return Err(error(failure));
            }
        };
        let notes = Notes {
            bot,
            account: None,
            chat: chat::Memory::default(),
        };
        let key = Arc::new(key);
        let (env, saved) = (Arc::clone(&self.env), Arc::clone(&key));
        let (notes, kept) = blocking(move || {
            let kept = remember(env.as_ref(), &saved, &notes);
            if let Err(e) = &kept {
                log::warn!("telegram: the key lasts until ymd closes: {e:#}");
            }
            // Something else may have been copied meanwhile.
            let copied = env.clipboard();
            if copied.as_deref().and_then(Key::parse).as_ref() == Some(saved.as_ref()) {
                env.clear_clipboard();
            }
            Ok((notes, kept.is_ok()))
        })
        .await?;
        self.change(|state| {
            state.trouble = None;
            state.useless = None;
            state.session = Some(Session::new(notes, Some(key), kept));
        });
        Ok(self.status())
    }

    async fn check(&self, key: &Key) -> Result<String, Failure> {
        let api = self.api().map_err(|e| Failure::Refused(e.detail))?;
        let bot = api.bot(key).await?;
        if api.has_webhook(key).await? {
            return Err(Failure::Busy);
        }
        Ok(bot.username)
    }

    /// The key of the bot in use.
    async fn key(self: &Arc<Self>) -> CmdResult<Arc<Key>> {
        let nothing = || CommandError::new(ErrorCode::TelegramKey, "there is no key");
        if let Some(key) = &self.state().session.as_ref().ok_or_else(nothing)?.key {
            return Ok(Arc::clone(key));
        }
        let env = Arc::clone(&self.env);
        let found = blocking(move || {
            let locked = |e| CommandError::new(ErrorCode::TelegramFailed, format!("{e:#}"));
            env.keys().get().map_err(locked)
        });
        let key = found.await?.as_deref().and_then(Key::parse);
        let key = Arc::new(key.ok_or_else(nothing)?);
        // It may be off by now.
        let mut state = self.state();
        let session = state.session.as_mut().ok_or_else(nothing)?;
        // Or be another bot, that has its own.
        Ok(Arc::clone(session.key.get_or_insert(key)))
    }

    /// Makes an address that links an account, and waits until it is used. An earlier one stops
    /// working.
    pub async fn link(self: &Arc<Self>) -> CmdResult<TelegramStatus> {
        let key = self.key().await?;
        self.api()?;
        let code = uuid::Uuid::new_v4().simple().to_string();
        let (alive, gone) = watch::channel(());
        // Without a session `alive` goes, and the task ends before it asks for anything.
        self.change(|state| {
            state.trouble = None;
            state.waiting = state.session.as_ref().map(|session| Waiting {
                address: link::address(&session.notes.bot, &code),
                _alive: alive,
            });
        });
        let me = Arc::clone(self);
        tokio::spawn(async move {
            tokio::select! {
                biased;
                () = Gone::new(gone).wait() => {}
                () = me.wait_for_person(&key, &code) => {}
            }
        });
        Ok(self.status())
    }

    /// Stops waiting for the account. The bot stays, to go on later.
    pub fn stop_linking(&self) {
        self.change(|state| {
            // Why there is no bot any more is still to be read.
            if state.waiting.take().is_some() {
                state.trouble = None;
            }
        });
    }

    async fn wait_for_person(self: &Arc<Self>, key: &Arc<Key>, code: &str) {
        let Ok(api) = self.api() else { return };
        let tell = |trouble| {
            if self.state().trouble != trouble {
                self.change(|state| state.trouble = trouble);
            }
        };
        let failure = match link::wait(api, key, code, &self.pace, tell).await {
            link::Outcome::Linked(account) => return self.linked(key, code, account),
            link::Outcome::Spoiled => None,
            link::Outcome::Failed(failure) => Some(failure),
        };
        let useless = failure.as_ref().and_then(|f| Useless::new(key, f));
        let code = failure.map(|failure| error(failure).code);
        if useless.is_some() {
            // The person starts again with another bot. Turning this one off ends the wait, and
            // with it the task this runs in.
            self.state().useless = useless;
            let me = Arc::clone(self);
            tokio::spawn(async move {
                if let Err(e) = me.off().await {
                    log::warn!("telegram: the key could not be deleted: {}", e.detail);
                }
                me.change(|state| state.trouble = code);
            });
            return;
        }
        self.change(|state| {
            state.waiting = None;
            state.trouble = code;
        });
    }

    /// Somebody used the address: from now on, the files go to them.
    fn linked(self: &Arc<Self>, key: &Arc<Key>, code: &str, account: TelegramAccount) {
        let chat = account.id;
        let gone = self.change(|state| {
            // Only for the last address there was.
            let last = &state.waiting.as_ref()?.address;
            if !last.ends_with(code) {
                return None;
            }
            let session = state.session.as_mut()?;
            session.notes.account = Some(account);
            state.waiting = None;
            state.trouble = None;
            Some(session.alive.subscribe())
        });
        let Some(gone) = gone else { return };
        self.attend(key);
        // The wait ends here, and with it the task this runs in.
        let (me, key) = (Arc::clone(self), Arc::clone(key));
        tokio::spawn(async move {
            if let Err(e) = me.write_down().await {
                log::warn!("telegram: cannot remember the account: {}", e.detail);
                me.change(|state| {
                    // It may be off by now, or be another bot.
                    let alive = state.session.as_ref().map(|s| s.alive.subscribe());
                    if alive.is_some_and(|alive| alive.same_channel(&gone)) {
                        state.trouble = Some(e.code);
                    }
                });
            }
            tokio::select! {
                biased;
                () = Gone::new(gone).wait() => {}
                () = me.greet(&key, chat) => {}
            }
        });
    }

    /// Writes down whose the bot is and what they asked for, unless it is off by now or nothing of
    /// it is kept.
    async fn write_down(&self) -> CmdResult<()> {
        let one = Arc::clone(&self.changing).lock_owned().await;
        let json = match &self.state().session {
            Some(session) if session.kept => json(&session.notes)?,
            _ => return Ok(()),
        };
        let env = Arc::clone(&self.env);
        blocking(move || {
            // Until it is written, even if nobody waits for it any more: turning it off deletes
            // the file, and it must not come back.
            let _one = one;
            Ok(write_notes(env.as_ref(), &json)?)
        })
        .await
    }

    /// Says hello and gives the bot its picture. It works the same without it.
    async fn greet(&self, key: &Key, chat: i64) {
        let Ok(api) = self.api() else { return };
        let tell = |what: &str, failure: Failure| {
            let e = error(failure);
            log::warn!("telegram: {what} failed: {}", e.detail);
        };
        if let Err(e) = api.write(key, chat, self.words().linked(), &[]).await {
            tell("saying hello", e);
        }
        if let Err(e) = api.portrait(key, PICTURE).await {
            tell("giving the bot its picture", e);
        }
    }

    /// Turns it off: everything stops at once, and the key is deleted. When the keychain does not
    /// let it, it says so and stays as it was, to try again.
    pub async fn off(self: &Arc<Self>) -> CmdResult<TelegramStatus> {
        let mut kept = self.cut();
        let one = self.changing.lock().await;
        // A key that was being checked.
        kept |= self.cut();
        let env = Arc::clone(&self.env);
        let forgotten = blocking(move || {
            if kept {
                forget(env.as_ref()).map_err(|e| CommandError::unknown(format!("{e:#}")))?;
            }
            Ok(())
        });
        if let Err(e) = forgotten.await {
            let env = Arc::clone(&self.env);
            let session = blocking(move || Ok(remembered(env.as_ref()))).await?;
            self.change(|state| state.session = session);
            drop(one);
            self.wake().await;
            return Err(e);
        }
        Ok(self.status())
    }

    /// Stops everything. Tells whether there is something saved to forget.
    fn cut(&self) -> bool {
        let session = self.change(|state| {
            state.waiting = None;
            state.trouble = None;
            state.session.take()
        });
        self.runs.take_out(|_| true);
        // It was that bot which had to wait.
        *self.quiet.lock().unwrap_or_else(|e| e.into_inner()) = None;
        session.is_some_and(|session| session.kept)
    }
}

fn status(state: &State) -> TelegramStatus {
    let session = state.session.as_ref();
    let account = session.and_then(|s| s.notes.account.clone());
    TelegramStatus {
        stage: match (session, &account) {
            (None, _) => TelegramStage::Off,
            (_, None) => TelegramStage::Unlinked,
            _ => TelegramStage::On,
        },
        bot: session.map(|s| s.notes.bot.clone()),
        account,
        link: state.waiting.as_ref().map(|w| w.address.clone()),
        kept: session.is_none_or(|s| s.kept),
        trouble: state.trouble,
        chat_trouble: session.and_then(|s| s.chat_trouble),
        file_limit: media::FILE_LIMIT,
        part_size: media::PART_SIZE,
    }
}

/// The bot of another session.
fn remembered(env: &dyn TelegramEnv) -> Option<Session> {
    let file = env.notes();
    let bytes = match std::fs::read(&file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            log::warn!("telegram: cannot read what it remembers: {}", e.kind());
            return None;
        }
    };
    match serde_json::from_slice(&bytes) {
        Ok(notes) => Some(Session::new(notes, None, true)),
        Err(_) => {
            log::warn!("telegram: what it remembers is damaged");
            None
        }
    }
}

/// Keeps the key in the keychain, and the rest in its file. All of it, or nothing. The file goes
/// first: with it, whatever happens next, the key can be deleted from ymd.
fn remember(env: &dyn TelegramEnv, key: &Key, notes: &Notes) -> anyhow::Result<()> {
    write_notes(env, &json(notes)?)?;
    env.keys().set(key.secret()).inspect_err(|_| {
        if let Err(e) = std::fs::remove_file(env.notes()) {
            log::warn!("telegram: what it remembers stays: {}", e.kind());
        }
    })
}

fn json(notes: &Notes) -> anyhow::Result<Vec<u8>> {
    Ok(serde_json::to_vec_pretty(notes)?)
}

fn write_notes(env: &dyn TelegramEnv, json: &[u8]) -> anyhow::Result<()> {
    Ok(crate::auth::cookies::write_private(&env.notes(), json)?)
}

fn forget(env: &dyn TelegramEnv) -> anyhow::Result<()> {
    env.keys().delete()?;
    match std::fs::remove_file(env.notes()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).context("deleting what it remembers")
        }
        _ => Ok(()),
    }
}
