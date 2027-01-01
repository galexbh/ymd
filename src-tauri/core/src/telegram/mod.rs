//! Telegram: the person's own bot, that takes to their phone what they ask for in its chat, and
//! files of the catalog.
//!
//! - Off, ymd does not connect to Telegram, and nothing here listens on any port. On, it asks for
//!   the messages of the bot, one request at a time: to find out which account is theirs
//!   ([`link`]), and then what it asks for ([`chat`]).
//! - The key of the bot ([`key`]) is in the keychain and in memory. It is never in a file, in a
//!   log or in what the window gets. Without a keychain it lasts until ymd closes. The same goes
//!   for the data of the person's own Telegram app ([`app`]), if they gave them.
//! - `auth/telegram.json` has what is no secret: the name of the bot, the account it writes to,
//!   what that account asked for that is not finished, and which files have buttons in the chat. It
//!   is what tells ymd, when it starts, that Telegram is on, without asking the keychain.
//! - Everything goes through the Bot API ([`api`]). Only a file that is too large for it, and only
//!   with those data, goes straight to Telegram's servers ([`direct`]).
//! - A file is sent ([`sends`]) because its entry of the catalog was chosen in ymd or asked for in
//!   the chat, and only to the linked account. With it goes what was made from it for the chat, by
//!   the add-ons or by FFmpeg ([`captions`]).

pub mod api;
mod app;
mod captions;
mod chat;
pub mod direct;
pub mod key;
pub mod link;
pub mod media;
mod news;
mod parcel;
mod sends;

use crate::addon::runs::Runs;
use crate::addon::{blocking, Gone};
use crate::auth::vault::Vault;
use crate::deps::Tools;
use crate::history::History;
use crate::model::{
    CmdResult, CommandError, EnqueueRequest, ErrorCode, Job, JobId, ProbeResult, SeparationJob,
    Settings, TelegramAccount, TelegramApi, TelegramSend, TelegramStage, TelegramStatus,
    TranscriptJob,
};
use crate::separate::Separations;
use crate::transcribe::Transcripts;
use anyhow::Context;
use api::{Api, Failure};
use app::App;
use direct::Login;
use key::{Key, Print, Secret};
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

/// How many sites are asked at once for the qualities of a video.
const ASKS_MAX: usize = 2;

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
    fn vault(&self) -> &dyn Vault;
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

    /// What takes the voice out of a file. How it goes is told with [`Telegram::heard_separation`].
    fn separations(&self) -> CmdResult<Arc<Separations>>;
    /// What writes down what a file says, and translates it. [`Telegram::heard_transcript`].
    fn transcripts(&self) -> CmdResult<Arc<Transcripts>>;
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
    /// Whether there are data of an app.
    #[serde(default)]
    api: TelegramApi,
}

/// The bot in use.
struct Session {
    notes: Notes,
    /// Nothing until it is needed, if it was saved in another session.
    key: Option<Arc<Key>>,
    /// The same, if `notes.api` says that there are.
    app: Option<InUse>,
    /// What is secret is in the keychain.
    kept: bool,
    /// It asks for the messages of the chat.
    listening: bool,
    /// Why it does not get them.
    chat_trouble: Option<ErrorCode>,
    /// Dropped with it, which stops what is done with the bot. Nothing once ymd is closing, so
    /// that nothing else begins.
    alive: Option<watch::Sender<()>>,
}

impl Session {
    fn new(notes: Notes, key: Option<Arc<Key>>, kept: bool) -> Self {
        Self {
            notes,
            key,
            app: None,
            kept,
            listening: false,
            chat_trouble: None,
            alive: Some(watch::Sender::new(())),
        }
    }

    fn alive(&self) -> Option<watch::Receiver<()>> {
        self.alive.as_ref().map(watch::Sender::subscribe)
    }
}

/// The data of the person's app, from when they are given until they are taken away.
struct InUse {
    app: Arc<App>,
    /// The bot, logged in with them. Nothing until a file needs it.
    login: Option<Arc<Login>>,
    /// Dropped with them, which stops what is done with them.
    alive: watch::Sender<()>,
}

impl InUse {
    fn new(app: App, login: Option<Login>) -> Self {
        Self {
            app: Arc::new(app),
            login: login.map(Arc::new),
            alive: watch::Sender::new(()),
        }
    }

    fn lease(&self) -> Lease {
        Lease {
            app: Arc::clone(&self.app),
            gone: Gone::new(self.alive.subscribe()),
        }
    }

    /// Stops everything that is done with them. What is left is to say it.
    fn leave(self) -> Option<Farewell> {
        Some(Farewell {
            login: self.login?,
            app: self.app,
        })
    }
}

/// The same, for a file on its way.
struct Lease {
    app: Arc<App>,
    /// They were taken away, or there are others.
    gone: Gone,
}

/// A login that nobody needs any more, which Telegram is still to be told of.
struct Farewell {
    login: Arc<Login>,
    app: Arc<App>,
}

impl Farewell {
    async fn say(self) {
        self.login.end(&self.app).await;
    }

    /// Without anybody waiting for it.
    fn say_later(goodbye: Option<Self>) {
        if let Some(goodbye) = goodbye {
            tokio::spawn(goodbye.say());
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
    places: Places,
    pace: Pace,
    /// Made the first time it is needed: loading the certificates takes a moment.
    api: OnceLock<Result<Api, String>>,
    state: Mutex<State>,
    /// Held while the bot changes.
    changing: Arc<tokio::sync::Mutex<()>>,
    /// Each one with how far it got.
    runs: Runs<sends::Sending, Option<sends::Sent>>,
    /// Held by the file on its way: they go one at a time.
    turn: Arc<Semaphore>,
    /// How the downloads that were asked for in the chat go.
    downloads: News<Job>,
    /// And their files, once they are on their way.
    files: Arc<News<TelegramSend>>,
    /// The same of what is made from them.
    separations: News<SeparationJob>,
    transcripts: News<TranscriptJob>,
    /// Held while a site is asked for the qualities of a video of the chat.
    asks: Semaphore,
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
        Failure::App => {
            let why = "it does not accept the api_id and the api_hash";
            (ErrorCode::TelegramApi, why.into())
        }
        Failure::Wait(time) => {
            let why = format!("it asks to wait {} s", time.as_secs());
            (ErrorCode::TelegramFailed, why)
        }
        Failure::File(why) => (ErrorCode::FileChanged, why),
        Failure::Refused(why) => (ErrorCode::TelegramFailed, why),
    };
    CommandError::new(code, format!("Telegram: {why}"))
}

/// Where Telegram is. A released ymd only knows the real one.
pub struct Places {
    pub api: String,
    pub direct: direct::Stage,
}

impl Places {
    fn real() -> Self {
        Self {
            api: api::SERVICE.to_owned(),
            direct: None,
        }
    }

    /// For tests. There is nobody at the other.
    pub fn only(api: &str) -> Self {
        Self {
            api: api.to_owned(),
            direct: Some(direct::NOWHERE),
        }
    }

    /// The ones a build for tests was told. With one of them, nothing goes to the real other.
    fn told() -> Option<Self> {
        if !cfg!(any(debug_assertions, feature = "test-support")) {
            return None;
        }
        let mut places = Self::only(&std::env::var("YMD_TELEGRAM_API").ok()?);
        if let Ok(direct) = std::env::var("YMD_TELEGRAM_DIRECT") {
            places.direct = Some(direct.parse().unwrap_or(direct::NOWHERE));
        }
        Some(places)
    }
}

fn no_bot() -> CommandError {
    CommandError::new(ErrorCode::TelegramKey, "there is no bot")
}

/// How large a file can be.
fn limits(api: TelegramApi) -> media::Limits {
    match api {
        TelegramApi::On => media::DIRECT,
        TelegramApi::Off | TelegramApi::Refused => media::BOT,
    }
}

impl Telegram {
    /// Reads what was remembered. It does not connect, nor ask the keychain.
    pub fn new(env: Arc<dyn TelegramEnv>) -> Arc<Self> {
        let places = Places::told().unwrap_or_else(Places::real);
        Self::at(env, places, Pace::default())
    }

    /// For tests.
    pub fn at(env: Arc<dyn TelegramEnv>, places: Places, pace: Pace) -> Arc<Self> {
        let state = State {
            session: remembered(env.as_ref()),
            ..State::default()
        };
        let announce = Arc::clone(&env);
        let files = Arc::<News<TelegramSend>>::default();
        let news = Arc::clone(&files);
        Arc::new(Self {
            env,
            places,
            pace,
            api: OnceLock::new(),
            state: Mutex::new(state),
            changing: Arc::default(),
            runs: Runs::new(move |run: &sends::Sending| {
                if run.whole {
                    announce.send(&run.send);
                }
                news.tell(&run.send.run_id, || run.send.clone());
            }),
            turn: Arc::new(Semaphore::new(1)),
            downloads: News::default(),
            files,
            separations: News::default(),
            transcripts: News::default(),
            asks: Semaphore::new(ASKS_MAX),
            quiet: Mutex::default(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn api(&self) -> CmdResult<&Api> {
        let api = self
            .api
            .get_or_init(|| Api::new(&self.places.api, self.pace.stall));
        let failed = |why: &String| CommandError::new(ErrorCode::TelegramFailed, why);
        api.as_ref().map_err(failed)
    }

    pub fn status(&self) -> TelegramStatus {
        status(&self.state())
    }

    /// How large a file can be now.
    fn limits(&self) -> media::Limits {
        let state = self.state();
        limits(
            state
                .session
                .as_ref()
                .map_or_else(TelegramApi::default, |s| s.notes.api),
        )
    }

    /// Who gets the files, if it is on.
    fn chat(&self) -> Option<i64> {
        let state = self.state();
        Some(state.session.as_ref()?.notes.account.as_ref()?.id)
    }

    /// Does `work` for as long as the bot in use is.
    fn while_in_use(&self, work: impl Future<Output = ()> + Send + 'static) {
        let alive = self.state().session.as_ref().and_then(Session::alive);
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
            api: TelegramApi::Off,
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
            env.vault().get(Secret::Bot.entry()).map_err(locked)
        });
        let key = found.await?.as_deref().and_then(Key::parse);
        let key = Arc::new(key.ok_or_else(nothing)?);
        // It may be off by now.
        let mut state = self.state();
        let session = state.session.as_mut().ok_or_else(nothing)?;
        // Or be another bot, that has its own.
        Ok(Arc::clone(session.key.get_or_insert(key)))
    }

    /// Uses the data of the person's app, once Telegram takes them: from then on the bot sends large
    /// files too.
    pub async fn set_api(self: &Arc<Self>, id: &str, hash: &str) -> CmdResult<TelegramStatus> {
        let app = App::parse(id, hash).ok_or_else(|| error(Failure::App))?;
        let key = self.key().await?;
        let alive = self.state().session.as_ref().and_then(Session::alive);
        let gone = Gone::new(alive.ok_or_else(no_bot)?);
        // It is also the only way to know that they are good. It can take long, so nothing else
        // waits for it.
        let login = tokio::select! {
            login = Login::new(self.places.direct, &app, &key) => login.map_err(error)?,
            () = gone.wait() => return Err(no_bot()),
        };
        let new = InUse::new(app, Some(login));
        let one = Arc::clone(&self.changing).lock_owned().await;
        if let Err(e) = self.keep_app(&key, &new.app).await {
            Farewell::say_later(new.leave());
            return Err(e);
        }
        let old = self.change(|state| {
            // Turned off by now, whoever did it is waiting to delete what there is.
            let Some(session) = state.session.as_mut() else {
                return Some(new);
            };
            session.notes.api = TelegramApi::On;
            session.app.replace(new)
        });
        Farewell::say_later(old.and_then(InUse::leave));
        drop(one);
        self.write_down().await?;
        Ok(self.status())
    }

    /// Deletes them: from now on there is only the bot. When the keychain does not let it, it says
    /// so and stays as it was.
    pub async fn forget_api(self: &Arc<Self>) -> CmdResult<TelegramStatus> {
        let one = Arc::clone(&self.changing).lock_owned().await;
        self.delete_app().await?;
        let old = self.change(|state| {
            let session = state.session.as_mut()?;
            session.notes.api = TelegramApi::Off;
            session.app.take()
        });
        Farewell::say_later(old.and_then(InUse::leave));
        drop(one);
        self.write_down().await?;
        Ok(self.status())
    }

    /// For the bot they were tried with, which may not be there any more.
    async fn keep_app(&self, key: &Arc<Key>, app: &Arc<App>) -> CmdResult<()> {
        let is_its = |s: &&Session| s.key.as_ref().is_some_and(|its| Arc::ptr_eq(its, key));
        let kept = self.state().session.as_ref().filter(is_its).map(|s| s.kept);
        if !kept.ok_or_else(no_bot)? {
            return Ok(());
        }
        let (env, app) = (Arc::clone(&self.env), Arc::clone(app));
        let locked = |e| CommandError::unknown(format!("{e:#}"));
        blocking(move || {
            let (vault, app) = (env.vault(), app.for_keychain());
            vault.set(Secret::App.entry(), &app).map_err(locked)
        })
        .await
    }

    async fn delete_app(&self) -> CmdResult<()> {
        if !self.state().session.as_ref().is_some_and(|s| s.kept) {
            return Ok(());
        }
        let env = Arc::clone(&self.env);
        let locked = |e| CommandError::unknown(format!("{e:#}"));
        blocking(move || {
            let deleted = env.vault().delete(Secret::App.entry());
            deleted.map_err(locked)
        })
        .await
    }

    /// The data of the app in use. The first time, from the keychain.
    async fn app(self: &Arc<Self>) -> CmdResult<Lease> {
        if let Some(app) = self.state().session.as_ref().and_then(|s| s.app.as_ref()) {
            return Ok(app.lease());
        }
        let env = Arc::clone(&self.env);
        let found = blocking(move || {
            let locked = |e| CommandError::new(ErrorCode::TelegramFailed, format!("{e:#}"));
            env.vault().get(Secret::App.entry()).map_err(locked)
        });
        let Some(app) = found.await?.as_deref().and_then(App::from_keychain) else {
            self.refuse(None);
            return Err(error(Failure::App));
        };
        let mut state = self.state();
        let session = state.session.as_mut();
        // They may have been taken away meanwhile, or be others.
        let session = session.filter(|s| s.notes.api == TelegramApi::On);
        let session = session.ok_or_else(|| error(Failure::App))?;
        let app = session.app.get_or_insert_with(|| InUse::new(app, None));
        Ok(app.lease())
    }

    /// The bot logged in with those data, while they are the ones in use: nobody enters with the ones
    /// that were taken away.
    async fn login(&self, app: &Arc<App>, key: &Key) -> Result<Arc<Login>, Failure> {
        let known = self.with_app(app, |its| its.login.clone());
        if let Some(login) = known.ok_or(Failure::App)?.filter(|login| login.works()) {
            return Ok(login);
        }
        let login = Arc::new(Login::new(self.places.direct, app, key).await?);
        let new = Some(Arc::clone(&login));
        if self.with_app(app, |its| its.login = new).is_some() {
            return Ok(login);
        }
        let app = Arc::clone(app);
        Farewell::say_later(Some(Farewell { login, app }));
        Err(Failure::App)
    }

    /// Nothing if they are not the ones in use.
    fn with_app<T>(&self, app: &Arc<App>, act: impl FnOnce(&mut InUse) -> T) -> Option<T> {
        let mut state = self.state();
        let its = state.session.as_mut()?.app.as_mut()?;
        Arc::ptr_eq(&its.app, app).then(|| act(its))
    }

    /// Telegram does not take the data of the app, or they are nowhere: until there are others, the
    /// bot goes on without them. Only if they are still the ones in use.
    fn refuse(self: &Arc<Self>, app: Option<&Arc<App>>) {
        let refused = self.change(|state| {
            let session = state.session.as_mut()?;
            let its = session.app.as_ref().map(|its| &its.app);
            let same = its.map(Arc::as_ptr) == app.map(Arc::as_ptr);
            if !same || session.notes.api != TelegramApi::On {
                return None;
            }
            session.notes.api = TelegramApi::Refused;
            session.app = None;
            Some(())
        });
        if refused.is_none() {
            return;
        }
        let me = Arc::clone(self);
        tokio::spawn(async move {
            let one = Arc::clone(&me.changing).lock_owned().await;
            // There may be others by now.
            let session = |s: &Session| s.notes.api == TelegramApi::Refused;
            if me.state().session.as_ref().is_some_and(session) {
                if let Err(e) = me.delete_app().await {
                    log::warn!("telegram: the data of the app stay: {}", e.detail);
                }
            }
            drop(one);
            if let Err(e) = me.write_down().await {
                log::warn!(
                    "telegram: cannot remember that they are of no use: {}",
                    e.detail
                );
            }
        });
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
            let alive = session.alive()?;
            session.notes.account = Some(account);
            state.waiting = None;
            state.trouble = None;
            Some(alive)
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
                    let alive = state.session.as_ref().and_then(Session::alive);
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
        let mut session = self.change(|state| {
            state.waiting = None;
            state.trouble = None;
            state.session.take()
        });
        self.runs.take_out(|_| true);
        let app = session.as_mut().and_then(|session| session.app.take());
        Farewell::say_later(app.and_then(InUse::leave));
        // It was that bot which had to wait.
        *self.quiet.lock().unwrap_or_else(|e| e.into_inner()) = None;
        session.is_some_and(|session| session.kept)
    }
}

fn status(state: &State) -> TelegramStatus {
    let session = state.session.as_ref();
    let account = session.and_then(|s| s.notes.account.clone());
    let api = session.map(|s| s.notes.api).unwrap_or_default();
    let limits = limits(api);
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
        api,
        file_limit: limits.file,
        part_size: limits.part,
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
    let kept = env.vault().set(Secret::Bot.entry(), key.secret());
    kept.inspect_err(|_| {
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
    env.vault().delete(Secret::Bot.entry())?;
    env.vault().delete(Secret::App.entry())?;
    match std::fs::remove_file(env.notes()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).context("deleting what it remembers")
        }
        _ => Ok(()),
    }
}
