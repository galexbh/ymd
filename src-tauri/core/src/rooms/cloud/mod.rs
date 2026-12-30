//! The server of the rooms, in the free Cloudflare account of the person: ymd puts it there,
//! brings it up to date and takes it away, without anything to do by hand but to give permission.
//!
//! - It asks for nothing by itself. It connects to Cloudflare from when the person asks for one of
//!   the three things until it is done, and the clipboard is only looked at while it waits for a
//!   permission that is made by hand ([`by_hand`]).
//! - The permission ([`permission`]) is used once and given back, also when something fails or the
//!   person cancels. What is left for the person to delete is told, and its page opened.
//! - Of the account it only touches a server called `ymd-rooms` with the mark of ymd ([`api`]).
//! - Where the server is, its key and which one it is are in the keychain ([`kept`]), once it has
//!   answered. That is how ymd knows, without connecting, that it brings a newer one.
//! - No log has an address, a name nor what Cloudflare said.

mod api;
mod by_hand;
mod door;
mod kept;
pub mod limit;
mod permission;
mod sign_in;

pub use kept::{HostKey, HostServer, ServerStore, SystemStore};
pub use sign_in::Client;

use crate::addon::{blocking, Gone, SHUTDOWN_LIMIT};
use crate::model::{
    CmdResult, CommandError, ErrorCode, JobError, RoomAccount, RoomServer, RoomServerState,
    RoomServerStep,
};
use api::{Api, Failure, Found};
use by_hand::ByHand;
use permission::{Permission, Way};
use sign_in::SignIn;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use tokio::sync::{oneshot, watch};
use tokio::time::Instant;

/// Which server this ymd brings: what `rooms/server.js` answers in `/v1`. A change there that
/// matters to who has it already goes with another number.
pub const VERSION: u32 = 1;

/// How many names it tries for an account that has none.
const NAMES_MAX: usize = 5;
/// Letters of one of them, after `ymd-`.
const NAME_LETTERS: usize = 8;
/// Times it puts the server there before it gives up.
const UPLOADS_MAX: u32 = 3;

/// Everything it needs from the outside world but Cloudflare; faked in tests.
pub trait CloudEnv: Send + Sync + 'static {
    /// Whether ymd speaks English: the page the browser ends in does too.
    fn english(&self) -> bool;
    fn store(&self) -> &dyn ServerStore;
    /// The text of the clipboard. May block.
    fn clipboard(&self) -> Option<String>;
    fn clear_clipboard(&self);
    /// Opens a web page in the browser. May block.
    fn open_page(&self, page: &str) -> anyhow::Result<()>;
    /// Something of the server changed. It must not call back nor wait.
    fn changed(&self, server: &RoomServer);
}

/// Where Cloudflare is. A released ymd only knows the real one.
#[derive(Debug, Clone)]
pub struct Places {
    pub api: String,
    /// Where the person gives a permission, and ymd gives it back.
    pub dash: String,
    /// For tests: where every server is, under its name.
    pub servers: Option<String>,
}

impl Places {
    fn real() -> Self {
        Self {
            api: "https://api.cloudflare.com/client/v4".into(),
            dash: "https://dash.cloudflare.com".into(),
            servers: None,
        }
    }

    fn server(&self, host: &str) -> String {
        match &self.servers {
            Some(place) => format!("{place}/{host}"),
            None => format!("https://{host}"),
        }
    }
}

/// How long it waits for things.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    /// For the browser to bring the answer.
    pub sign_in: Duration,
    /// For a permission that the person makes and copies.
    pub by_hand: Duration,
    /// For the person to choose an account.
    pub choice: Duration,
    /// For each thing Cloudflare is asked for.
    pub request: Duration,
    /// For the name that an account has just got to be known, before anybody looks for it. Who does
    /// it too soon may be told for half an hour that it does not exist: that is how long
    /// `workers.dev` lets that answer be remembered.
    pub settle: Duration,
    /// For the server to answer for the first time.
    pub start: Duration,
    /// Between two looks at the clipboard or at the server, and before asking again.
    pub poll: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            sign_in: Duration::from_secs(5 * 60),
            by_hand: Duration::from_secs(10 * 60),
            choice: Duration::from_secs(5 * 60),
            request: Duration::from_secs(30),
            settle: Duration::from_secs(15),
            start: Duration::from_secs(3 * 60),
            poll: Duration::from_secs(1),
        }
    }
}

#[derive(Default)]
struct State {
    /// The keychain was asked.
    known: bool,
    server: Option<Arc<HostServer>>,
    work: Option<Work>,
    failed: Option<JobError>,
    leftover: bool,
}

/// What is being done, from when it is asked for until the permission is given back.
struct Work {
    step: RoomServerStep,
    accounts: Vec<RoomAccount>,
    /// Who waits for one of them.
    choice: Option<oneshot::Sender<String>>,
    /// Dropped to stop it.
    alive: Option<watch::Sender<()>>,
}

enum Task {
    /// Puts the server in an account, or this one in the place of the one there was.
    Make {
        account: Option<String>,
    },
    Remove(Arc<HostServer>),
}

/// How a task left the account.
enum Done {
    There(HostServer),
    Gone,
}

pub struct Cloud {
    env: Arc<dyn CloudEnv>,
    places: Places,
    pace: Pace,
    client: Option<Client>,
    /// Made the first time it is needed.
    reach: OnceLock<Result<Reach, String>>,
    state: Mutex<State>,
    /// Whether there is a [`Work`], for who waits for its end.
    busy: watch::Sender<bool>,
}

/// Cloudflare, and how to get a permission from there.
struct Reach {
    api: Arc<Api>,
    way: Box<dyn Way>,
}

/// What is wrong, for the window.
fn error(failure: Failure) -> CommandError {
    let (code, why) = match failure {
        Failure::Unreachable(why) | Failure::Refused { why, .. } => {
            (ErrorCode::CloudflareFailed, why)
        }
        Failure::Denied(why) => (ErrorCode::CloudflareDenied, why),
        Failure::Email => {
            let why = "the email of the account was not confirmed";
            (ErrorCode::CloudflareEmail, why.into())
        }
        Failure::NameTaken => {
            let why = format!("there is another `{}` in the account", api::NAME);
            (ErrorCode::CloudflareNameTaken, why)
        }
    };
    CommandError::new(code, format!("Cloudflare: {why}"))
}

/// Nobody gave the permission in time.
fn nobody() -> Failure {
    Failure::Denied("nobody gave the permission in time".into())
}

async fn open(env: &Arc<dyn CloudEnv>, page: String) -> Result<(), Failure> {
    let env = Arc::clone(env);
    let opened = blocking(move || Ok(env.open_page(&page)?)).await;
    // What failed can have the page in it, and with it the number of this request.
    opened.map_err(|_| Failure::refused("the browser could not be opened"))
}

impl Cloud {
    /// It does not connect, nor ask the keychain.
    pub fn new(env: Arc<dyn CloudEnv>) -> Arc<Self> {
        Self::at(env, Places::real(), Pace::default(), Client::ymd())
    }

    /// For tests. Without a `client` the permission is made by hand.
    pub fn at(
        env: Arc<dyn CloudEnv>,
        places: Places,
        pace: Pace,
        client: Option<Client>,
    ) -> Arc<Self> {
        Arc::new(Self {
            env,
            places,
            pace,
            client,
            reach: OnceLock::new(),
            state: Mutex::default(),
            busy: watch::Sender::new(false),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Changes something and announces it.
    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.state();
        let result = change(&mut state);
        // With the state held, so that they are announced in order.
        self.env.changed(&self.show(&state));
        result
    }

    fn show(&self, state: &State) -> RoomServer {
        let work = state.work.as_ref();
        RoomServer {
            state: match (work, &state.failed, &state.server) {
                (Some(work), ..) => RoomServerState::Making { step: work.step },
                (None, Some(error), _) => RoomServerState::Failed {
                    error: error.clone(),
                },
                (None, None, Some(server)) => RoomServerState::Ready {
                    name: server.host.clone(),
                    outdated: server.version < VERSION,
                },
                (None, None, None) => RoomServerState::None,
            },
            signs_in: self.client.is_some(),
            accounts: work.map(|work| work.accounts.clone()).unwrap_or_default(),
            leftover: state.leftover,
        }
    }

    /// Asks the keychain, the first time.
    async fn look(&self) -> CmdResult<()> {
        if self.state().known {
            return Ok(());
        }
        let env = Arc::clone(&self.env);
        let found = blocking(move || Ok(env.store().get())).await?;
        let found = match found {
            Ok(text) => text.as_deref().and_then(HostServer::from_keychain),
            Err(_) => {
                // It may be open the next time. If not, putting the server there again mends it.
                log::warn!("rooms: the keychain does not say whether there is a server");
                return Ok(());
            }
        };
        let mut state = self.state();
        // Something else may have been learnt meanwhile.
        if !state.known {
            state.known = true;
            state.server = found.map(Arc::new);
        }
        Ok(())
    }

    pub async fn status(&self) -> CmdResult<RoomServer> {
        self.look().await?;
        Ok(self.show(&self.state()))
    }

    /// The server to open rooms in, for whoever connects to it.
    pub async fn server(&self) -> CmdResult<Arc<HostServer>> {
        self.look().await?;
        self.state().server.clone().ok_or_else(no_server)
    }

    /// Puts the server in the account of the person, or brings the one there is up to date. If it
    /// is waiting to know in which account, `account` is the answer. How it goes is announced.
    pub async fn make(self: &Arc<Self>, account: Option<String>) -> CmdResult<()> {
        self.look().await?;
        if let Some(work) = self.state().work.as_mut() {
            let Some(account) = account else {
                return Ok(());
            };
            if !work.accounts.iter().any(|a| a.id == account) {
                return Err(CommandError::unknown("it is not one of the accounts"));
            }
            if let Some(choice) = work.choice.take() {
                // Whoever waited for it may have just been stopped.
                let _ = choice.send(account);
            }
            return Ok(());
        }
        self.begin(Task::Make { account })
    }

    /// Takes the server out of the account it is in, and forgets it.
    pub async fn remove(self: &Arc<Self>) -> CmdResult<()> {
        let server = self.server().await?;
        self.begin(Task::Remove(server))
    }

    /// Stops what is being done; the permission is given back all the same. With nothing to stop,
    /// forgets what went wrong and what was left to delete.
    pub fn cancel(&self) {
        let mut state = self.state();
        if let Some(work) = state.work.as_mut() {
            work.alive = None;
            return;
        }
        drop(state);
        self.change(|state| {
            state.failed = None;
            state.leftover = false;
        });
    }

    /// Stops, and waits a little for the permission to be given back.
    pub async fn shutdown(&self) {
        if let Some(work) = self.state().work.as_mut() {
            work.alive = None;
        }
        let mut busy = self.busy.subscribe();
        // It is as good if it takes longer: ymd closes.
        let _ = tokio::time::timeout(SHUTDOWN_LIMIT, busy.wait_for(|busy| !busy)).await;
    }

    /// One thing at a time: with something under way, this is left out.
    fn begin(self: &Arc<Self>, task: Task) -> CmdResult<()> {
        self.reach()?;
        let (alive, gone) = watch::channel(());
        let mut state = self.state();
        if state.work.is_some() {
            return Ok(());
        }
        state.failed = None;
        state.leftover = false;
        state.work = Some(Work {
            step: RoomServerStep::Permission,
            accounts: Vec::new(),
            choice: None,
            alive: Some(alive),
        });
        self.busy.send_replace(true);
        self.env.changed(&self.show(&state));
        drop(state);
        let me = Arc::clone(self);
        tokio::spawn(async move { me.run(task, Gone::new(gone)).await });
        Ok(())
    }

    fn reach(&self) -> CmdResult<&Reach> {
        let reach = self.reach.get_or_init(|| {
            let api = Arc::new(Api::new(self.places.clone(), self.pace)?);
            let (env, pace) = (Arc::clone(&self.env), self.pace);
            let shared = Arc::clone(&api);
            let way: Box<dyn Way> = match self.client.clone() {
                Some(client) => Box::new(SignIn {
                    client,
                    dash: self.places.dash.clone(),
                    env,
                    api: shared,
                    pace,
                }),
                None => Box::new(ByHand {
                    env,
                    api: shared,
                    pace,
                }),
            };
            Ok(Reach { api, way })
        });
        let failed = |why: &String| CommandError::new(ErrorCode::CloudflareFailed, why);
        reach.as_ref().map_err(failed)
    }

    fn step(&self, step: RoomServerStep) {
        self.change(|state| {
            if let Some(work) = state.work.as_mut() {
                work.step = step;
                work.accounts.clear();
                work.choice = None;
            }
        });
    }

    async fn run(&self, task: Task, gone: Gone) {
        let (result, leftover) = match self.reach() {
            Ok(reach) => self.with_permission(reach, task, gone).await,
            Err(e) => (Err(e), false),
        };
        self.change(|state| {
            state.work = None;
            state.leftover = leftover;
            if let Err(CommandError { code, detail }) = result {
                state.failed = Some(JobError { code, detail });
            }
        });
        self.busy.send_replace(false);
    }

    /// Does it from beginning to end. Also says whether the person has a permission to delete.
    async fn with_permission(
        &self,
        reach: &Reach,
        task: Task,
        gone: Gone,
    ) -> (CmdResult<()>, bool) {
        let permission = match reach.way.ask(gone.clone()).await {
            Ok(Some(permission)) => permission,
            Ok(None) => return (Ok(()), false),
            Err(failure) => return (Err(told(failure)), false),
        };
        let done = tokio::select! {
            biased;
            () = gone.wait() => Ok(None),
            done = self.work(reach, &permission, task) => done.map(Some),
        };
        // What is done already cannot be stopped: ymd has to know what there is.
        let done = match done {
            Ok(Some(Done::There(server))) => {
                self.keep(server).await;
                Ok(())
            }
            Ok(Some(Done::Gone)) => self.forget().await,
            Ok(None) => Ok(()),
            Err(failure) => Err(failure),
        };
        self.step(RoomServerStep::GivingBack);
        let useless = reach.way.give_back(permission).await;
        if !useless {
            if let Err(e) = open(&self.env, reach.way.page().to_owned()).await {
                log::warn!("rooms: the page to delete it did not open: {}", e.kind());
            }
        }
        (done.map_err(told), !useless)
    }

    async fn work(
        &self,
        reach: &Reach,
        permission: &Permission,
        task: Task,
    ) -> Result<Done, Failure> {
        reach.way.check(permission).await?;
        self.step(RoomServerStep::Account);
        match task {
            Task::Make { account } => {
                let server = self.put(&reach.api, permission, account).await?;
                Ok(Done::There(server))
            }
            Task::Remove(server) => {
                // One that the person took out in Cloudflare is not there.
                if reach.api.find(permission, &server.account).await? != Found::Nothing {
                    reach.api.delete(permission, &server.account).await?;
                }
                Ok(Done::Gone)
            }
        }
    }

    async fn put(
        &self,
        api: &Api,
        permission: &Permission,
        chosen: Option<String>,
    ) -> Result<HostServer, Failure> {
        let old = self.state().server.clone();
        let accounts = api.accounts(permission).await?;
        let last = old.as_ref().map(|server| server.account.as_str());
        let account = self.choose(accounts, chosen, last).await?;

        self.step(RoomServerStep::Address);
        let (host, new) = address(api, permission, &account).await?;
        // The time the rest takes counts too.
        let settle = if new {
            self.pace.settle
        } else {
            Duration::ZERO
        };
        let known = Instant::now() + settle;

        self.step(RoomServerStep::Upload);
        // The one there was goes on with its key: whichever of the two servers is left in the
        // account if this is cut, the key ymd has opens it.
        let key = match old.filter(|server| server.account == account) {
            Some(server) => Ok(server.key.again()),
            None => HostKey::new(),
        };
        let key = key.map_err(|e| Failure::refused(e.to_string()))?;
        self.upload(api, permission, &account, &key).await?;

        self.step(RoomServerStep::Starting);
        api.turn_on(permission, &account).await?;
        tokio::time::sleep_until(known).await;
        let answers = async {
            while !api.answers(&host).await {
                tokio::time::sleep(self.pace.poll).await;
            }
        };
        let answered = tokio::time::timeout(self.pace.start, answers).await;
        answered.map_err(|_| Failure::Unreachable("the server does not answer yet".into()))?;

        Ok(HostServer {
            host,
            key,
            account,
            version: VERSION,
        })
    }

    /// The account the server goes in: the one asked for, the one it was in, the only one there
    /// is, or the one the person says.
    async fn choose(
        &self,
        accounts: Vec<RoomAccount>,
        chosen: Option<String>,
        last: Option<&str>,
    ) -> Result<String, Failure> {
        let has = |id: &str| accounts.iter().any(|account| account.id == id);
        if let Some(chosen) = chosen {
            let other = || Failure::Denied("the permission is for another account".into());
            return has(&chosen).then_some(chosen).ok_or_else(other);
        }
        if let Some(last) = last.filter(|last| has(last)) {
            return Ok(last.to_owned());
        }
        if let [only] = accounts.as_slice() {
            return Ok(only.id.clone());
        }
        if accounts.is_empty() {
            return Err(Failure::Denied("the permission is for no account".into()));
        }
        let (choice, chosen) = oneshot::channel();
        self.change(|state| {
            if let Some(work) = state.work.as_mut() {
                work.accounts = accounts;
                work.choice = Some(choice);
            }
        });
        let answer = tokio::time::timeout(self.pace.choice, chosen).await;
        let nobody = || Failure::refused("no account was chosen in time");
        answer.ok().and_then(Result::ok).ok_or_else(nobody)
    }

    /// Looks at what there is each time: one that was cut may have arrived.
    async fn upload(
        &self,
        api: &Api,
        permission: &Permission,
        account: &str,
        key: &HostKey,
    ) -> Result<(), Failure> {
        let mut tried = 1;
        loop {
            let found = api.find(permission, account).await?;
            match api.upload(permission, account, key.secret(), found).await {
                Err(Failure::Unreachable(_)) if tried < UPLOADS_MAX => {
                    tokio::time::sleep(self.pace.poll * tried).await;
                    tried += 1;
                }
                done => return done,
            }
        }
    }

    /// From now on, rooms open there.
    async fn keep(&self, server: HostServer) {
        let server = Arc::new(server);
        let (env, saved) = (Arc::clone(&self.env), Arc::clone(&server));
        let kept = blocking(move || {
            let text = saved.for_keychain().map_err(CommandError::unknown)?;
            Ok(env.store().set(&text)?)
        });
        if kept.await.is_err() {
            log::warn!("rooms: the key of the server lasts until ymd closes");
        }
        let mut state = self.state();
        state.known = true;
        state.server = Some(server);
    }

    async fn forget(&self) -> Result<(), Failure> {
        let env = Arc::clone(&self.env);
        let forgotten = blocking(move || Ok(env.store().delete()?)).await;
        forgotten.map_err(|e| Failure::refused(e.detail))?;
        self.state().server = None;
        Ok(())
    }
}

fn no_server() -> CommandError {
    CommandError::new(ErrorCode::RoomServerMissing, "there is no server")
}

/// What went wrong, for the window, once the log knows that something did.
fn told(failure: Failure) -> CommandError {
    log::warn!("rooms: the server: {}", failure.kind());
    error(failure)
}

/// The address the server has in an account, which gets a name if it had none. Also says whether
/// it is a new one.
async fn address(
    api: &Api,
    permission: &Permission,
    account: &str,
) -> Result<(String, bool), Failure> {
    let mut name = api.subdomain(permission, account).await?;
    let new = name.is_none();
    let mut tries = 0;
    while name.is_none() && tries < NAMES_MAX {
        tries += 1;
        name = api
            .name_subdomain(permission, account, &new_name()?)
            .await?;
    }
    let host = name.and_then(|name| kept::host(api::NAME, &name));
    let host = host.ok_or_else(|| Failure::refused("the account has no name for its servers"))?;
    Ok((host, new))
}

/// A name for the servers of an account, that says nothing of whose it is.
fn new_name() -> Result<String, Failure> {
    let mut letters = [0; NAME_LETTERS];
    getrandom::fill(&mut letters).map_err(|e| Failure::refused(e.to_string()))?;
    let letters = letters.map(|b: u8| char::from(b'a' + b % 26));
    Ok(format!("ymd-{}", letters.iter().collect::<String>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_name_is_one() {
        let name = new_name().unwrap();
        assert_eq!(name.len(), "ymd-".len() + NAME_LETTERS);
        assert!(kept::host(api::NAME, &name).is_some());
        assert_ne!(name, new_name().unwrap());
    }

    /// The number is in two places: ymd would wait for an answer that never comes.
    #[test]
    fn the_server_says_its_version() {
        let version = regex::Regex::new(r#"(?i)\bversion"?\s*[:=]\s*(\d+)"#).unwrap();
        let said = version.captures_iter(api::SOURCE);
        let said: Vec<u32> = said.map(|it| it[1].parse().unwrap()).collect();
        // Its first lines say it too.
        assert!(!said.is_empty(), "it says none");
        assert!(said.iter().all(|it| *it == VERSION), "{said:?}");
    }

    /// What Cloudflare is told to look for in it.
    #[test]
    fn the_server_has_what_it_is_put_there_with() {
        assert!(api::SOURCE.contains("export class Room"));
        assert!(api::SOURCE.contains("export default"));
    }
}
