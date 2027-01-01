//! The stages of Karaoke end to end: a gallery in this computer, with the lists and the sheets of
//! `fixtures/stages`, and `fake-ytdlp` as the program that reads what somebody draws (see
//! `tests/support/karaoke.rs`). In the code they are venues.
#![cfg(feature = "test-support")]

use flate2::write::ZlibEncoder;
use flate2::{Compression, Crc};
use httpmock::prelude::*;
use httpmock::Mock;
use pretty_assertions::assert_eq;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tokio::task::JoinHandle;
use ymd_core::addon::Later;
use ymd_core::deps::karaoke::Karaoke as Program;
use ymd_core::karaoke::characters::Characters;
use ymd_core::karaoke::included::Included;
use ymd_core::karaoke::skins::program::LIMIT;
use ymd_core::karaoke::skins::SkinEnv;
use ymd_core::karaoke::venues::Venues;
use ymd_core::model::{
    CmdResult, ErrorCode, GalleryState as State, GalleryVenue, IncludedArt as Art, KaraokeVenue,
    VenueFault as Fault, VenuePiece as Piece, VenueTrial,
};
use ymd_core::paths::{exe_name, without_home};

#[path = "support/fake.rs"]
mod fake;

#[path = "support/running.rs"]
mod running;
use running::is_running;

const KEY: &str = include_str!("fixtures/stages/key.pub");
const OLDER: &str = include_str!("fixtures/stages/older.json");
const FIRST: &str = include_str!("fixtures/stages/first.json");
const NEWER: &str = include_str!("fixtures/stages/newer.json");
const SENSELESS: &str = include_str!("fixtures/stages/senseless.json");
const STRANGER: &str = include_str!("fixtures/stages/stranger.json");
const ADDRESSES: &str = include_str!("fixtures/stages/addresses.json");
const CHARACTERS: &str = include_str!("fixtures/stages/characters.json");
const PATIO: &[u8] = include_bytes!("fixtures/stages/patio-1.1.png");
const PATIO_SMALL: &[u8] = include_bytes!("fixtures/stages/patio-1.1-small.png");
const PATIO_2: &[u8] = include_bytes!("fixtures/stages/patio-1.2.png");
const PATIO_2_SMALL: &[u8] = include_bytes!("fixtures/stages/patio-1.2-small.png");
const MUELLE: &[u8] = include_bytes!("fixtures/stages/muelle-2.1.png");
const MUELLE_SMALL: &[u8] = include_bytes!("fixtures/stages/muelle-2.1-small.png");
/// Where nobody answers.
const NOBODY: &str = "http://127.0.0.1:9";

const READY: &str = r#"{"type":"ready","protocol":1}"#;
const DONE: &str = r#"{"type":"done"}"#;
/// Only so that what never ends does not hold the tests. Nothing here depends on how fast this
/// computer is: a busy one can take many seconds to start a program, and to close it.
const FOREVER: Duration = Duration::from_secs(20);

struct FakeEnv {
    root: PathBuf,
    program: Mutex<Program>,
    gallery: String,
    key: Option<String>,
    english: Mutex<bool>,
    /// The pages, folders and files that were opened.
    opened: Mutex<Vec<String>>,
    /// Whoever tests it says when the program had its time.
    time: Notify,
}

impl SkinEnv for FakeEnv {
    fn karaoke(&self) -> Later<'_, Program> {
        Box::pin(async { self.program.lock().unwrap().clone() })
    }
    fn english(&self) -> bool {
        *self.english.lock().unwrap()
    }
    fn tmp_dir(&self) -> PathBuf {
        self.root.join("tmp")
    }
    /// The characters are in the same ymd, and in another folder.
    fn characters_dir(&self) -> PathBuf {
        self.root.join("characters")
    }
    fn venues_dir(&self) -> PathBuf {
        self.root.join("venues")
    }
    fn gallery(&self) -> &str {
        &self.gallery
    }
    fn gallery_key(&self) -> Option<&str> {
        self.key.as_deref()
    }
    fn open_page(&self, page: &str) -> CmdResult<()> {
        self.opened.lock().unwrap().push(page.into());
        Ok(())
    }
    fn open_folder(&self, folder: &Path) -> CmdResult<()> {
        self.open_page(&folder.to_string_lossy())
    }
    fn show_file(&self, file: &Path) -> CmdResult<()> {
        self.open_page(&file.to_string_lossy())
    }
    fn time_is_up(&self) -> Later<'_, ()> {
        Box::pin(self.time.notified())
    }
}

struct Harness {
    root: PathBuf,
    env: Arc<FakeEnv>,
    venues: Arc<Venues>,
    included: Arc<Included>,
}

/// ymd on a folder, with the gallery at `gallery`.
fn ymd(root: &Path, gallery: &str, key: Option<&str>) -> Harness {
    for name in ["tmp", "bin", "Dibujos"] {
        std::fs::create_dir_all(root.join(name)).unwrap();
    }
    let program = root.join("bin").join(exe_name("ymd-karaoke"));
    if !program.exists() {
        fake::put(&program);
    }
    let env = Arc::new(FakeEnv {
        root: root.to_owned(),
        program: Mutex::new(Program::Ready(program)),
        gallery: gallery.into(),
        key: key.map(Into::into),
        english: Mutex::default(),
        opened: Mutex::default(),
        time: Notify::new(),
    });
    Harness {
        root: root.to_owned(),
        venues: Venues::new(env.clone()),
        included: Included::new(env.clone()),
        env,
    }
}

fn key() -> &'static str {
    KEY.lines().last().unwrap()
}

/// ymd with the gallery of a server.
fn visitor(root: &tempfile::TempDir, gallery: &str) -> Harness {
    ymd(root.path(), gallery, Some(key()))
}

/// ymd with nobody to ask, for who only draws.
fn painter(root: &tempfile::TempDir) -> Harness {
    visitor(root, NOBODY)
}

fn serve<'a>(server: &'a MockServer, path: &str, body: impl AsRef<[u8]>) -> Mock<'a> {
    server.mock(|when, then| {
        when.path(path);
        then.status(200).body(body);
    })
}

/// The sheets of all the lists.
fn sheets(server: &MockServer) -> [Mock<'_>; 3] {
    [
        serve(server, "/stages/patio-1/1.png", PATIO),
        serve(server, "/stages/patio-1/2.png", PATIO_2),
        serve(server, "/stages/muelle-2/1.png", MUELLE),
    ]
}

/// And the small ones.
fn small_ones(server: &MockServer) -> [Mock<'_>; 3] {
    [
        serve(server, "/stages/patio-1/1-small.png", PATIO_SMALL),
        serve(server, "/stages/patio-1/2-small.png", PATIO_2_SMALL),
        serve(server, "/stages/muelle-2/1-small.png", MUELLE_SMALL),
    ]
}

/// Any other question to the server.
fn anything<'a>(server: &'a MockServer) -> Mock<'a> {
    server.mock(|when, then| {
        when.any_request();
        then.status(404);
    })
}

impl Harness {
    /// What the program does from now on when it is asked for `what`.
    fn does(&self, what: &str, lines: &[&str]) {
        std::fs::write(self.root.join("bin").join(what), lines.join("\n")).unwrap();
    }

    fn does_as_usual(&self, what: &str) {
        std::fs::remove_file(self.root.join("bin").join(what)).unwrap();
    }

    /// A folder with something painted in it.
    fn drawing(&self, name: &str, stage: &str) -> PathBuf {
        let folder = self.root.join("Dibujos").join(name);
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("sheet.png"), "a drawing").unwrap();
        write(&folder, &written(stage));
        folder
    }

    async fn all(&self) -> Vec<KaraokeVenue> {
        self.venues.all().await.unwrap()
    }

    /// The id, the version and whether it was withdrawn, of each one there is.
    async fn there(&self) -> Vec<(String, u32, bool)> {
        let all = self.all().await.into_iter();
        all.map(|one| (one.id, one.version, one.withdrawn))
            .collect()
    }

    async fn offered(&self) -> Vec<(String, u32, State)> {
        let shown = self.venues.gallery().await.unwrap().into_iter();
        shown
            .map(|one| (one.venue.id, one.venue.version, one.state))
            .collect()
    }

    fn opened(&self) -> Vec<String> {
        std::mem::take(&mut self.env.opened.lock().unwrap())
    }

    fn files(&self, folder: &str) -> Vec<String> {
        names(&self.root.join(folder))
    }
}

fn written(stage: &str) -> Value {
    json!({ "version": 1, "name": stage, "author": "Ana", "license": "CC-BY-4.0" })
}

fn write(folder: &Path, written: &Value) {
    let written = serde_json::to_string_pretty(written).unwrap();
    std::fs::write(folder.join("stage.json"), written).unwrap();
}

fn names(folder: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(folder).into_iter().flatten();
    let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.collect();
    names.sort();
    names
}

fn one(id: &str, version: u32, withdrawn: bool) -> (String, u32, bool) {
    (id.into(), version, withdrawn)
}

fn code<T>(result: CmdResult<T>) -> ErrorCode {
    match result {
        Ok(_) => panic!("it is taken"),
        Err(e) => e.code,
    }
}

async fn wait_for(what: &str, is_so: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < FOREVER, "{what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Waits until the program of `work` has noted that it is there. If `work` ends before, it never will.
async fn begins<T: std::fmt::Debug>(work: &mut JoinHandle<T>, pids: &Path) {
    let noted = async {
        while !std::fs::read_to_string(pids).is_ok_and(|pids| pids.ends_with('\n')) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::select! {
        ended = work => panic!("it ended before it began: {ended:?}"),
        () = noted => {}
    }
}

/// F3 and P6: only who opens the gallery, or wants a stage of it, asks for something.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_stages_wait_for_a_click() {
    let server = MockServer::start_async().await;
    let (dir, asked) = (tempfile::tempdir().unwrap(), anything(&server));
    let h = visitor(&dir, &server.base_url());
    assert!(h.all().await.is_empty());
    let folder = h.venues.template(h.root.join("Dibujos")).await;
    let trial = h.venues.try_out(folder.unwrap()).await.unwrap();
    assert!(trial.venue.is_some());
    h.venues.sheet("mine").await.unwrap();
    h.venues.send().await.unwrap();
    h.venues.report("patio-1").await.unwrap();
    h.venues.remove("mine").await.unwrap();
    h.venues.remove("patio-1").await.unwrap();
    h.venues.sweep();
    assert_eq!(asked.calls(), 0);
    drop(h);
    asked.delete_async().await;

    let list = serve(&server, "/stages.json", FIRST);
    let [sheet, new_sheet, _] = sheets(&server);
    let [small, new_small, _] = small_ones(&server);
    let h = visitor(&dir, &server.base_url());
    let shown = h.venues.gallery().await.unwrap();
    let GalleryVenue {
        venue,
        bytes,
        state,
    } = &shown[0];
    assert_eq!((venue.id.as_str(), *state), ("patio-1", State::New));
    assert_eq!(venue.data.name, "Patio");
    assert_eq!(*bytes, PATIO.len() as u64);
    // Not even the small ones come until somebody looks at them, and each one only once.
    assert_eq!((list.calls(), small.calls(), sheet.calls()), (1, 0, 0));
    for _ in 0..2 {
        assert_eq!(h.venues.small("patio-1").await.unwrap(), PATIO_SMALL);
    }
    assert_eq!((list.calls(), small.calls(), sheet.calls()), (1, 1, 0));
    // That is not to have it.
    assert!(h.all().await.is_empty());

    // It is downloaded with the list there is.
    let got = h.venues.get("patio-1").await.unwrap();
    assert_eq!(&got, venue);
    assert_eq!(h.all().await, [got]);
    assert_eq!(h.venues.sheet("patio-1").await.unwrap(), PATIO);
    assert_eq!((list.calls(), sheet.calls()), (1, 1));

    // There is another version of it, and its small one is another one too.
    list.delete_async().await;
    let list = serve(&server, "/stages.json", NEWER);
    assert_eq!(h.offered().await, [("patio-1".into(), 2, State::Newer)]);
    assert_eq!(h.venues.small("patio-1").await.unwrap(), PATIO_2_SMALL);
    assert_eq!(h.there().await, [one("patio-1", 1, false)]);
    h.venues.get("patio-1").await.unwrap();
    assert_eq!(h.there().await, [one("patio-1", 2, false)]);
    assert_eq!(h.venues.sheet("patio-1").await.unwrap(), PATIO_2);
    assert_eq!(h.offered().await, [("patio-1".into(), 2, State::Here)]);
    // It is here: nothing is downloaded.
    h.venues.get("patio-1").await.unwrap();
    h.venues.small("patio-1").await.unwrap();
    let calls = (list.calls(), new_sheet.calls(), new_small.calls());
    assert_eq!(calls, (2, 1, 1));
    assert_eq!(
        h.files("venues"),
        ["gallery.json", "patio-1.json", "patio-1.png", "small"]
    );
    assert_eq!(h.files("venues/small"), ["patio-1.png"]);
}

/// The one of a list that was not seen yet, such as after opening ymd again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stage_that_is_not_known_asks_for_the_list() {
    let server = MockServer::start_async().await;
    let list = serve(&server, "/stages.json", FIRST);
    let _sheets = sheets(&server);
    let _small_ones = small_ones(&server);
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    let (muelle, patio, small) = tokio::join!(
        h.venues.get("muelle-2"),
        h.venues.get("patio-1"),
        h.venues.small("muelle-2")
    );
    assert_eq!((muelle.unwrap().version, patio.unwrap().version), (1, 1));
    assert_eq!(small.unwrap(), MUELLE_SMALL);
    assert_eq!(list.calls(), 1);
    // By their name.
    let there = [one("muelle-2", 1, false), one("patio-1", 1, false)];
    assert_eq!(h.there().await, there);

    for failed in [
        h.venues.get("nadie-9").await.map(drop),
        h.venues.small("nadie-9").await.map(drop),
    ] {
        assert_eq!(code(failed), ErrorCode::VenueFailed);
    }
    assert_eq!(list.calls(), 3);
    // What cannot be one is not even looked for.
    for id in ["../../x-1", "mine", "patio", "small", ""] {
        for failed in [
            h.venues.get(id).await.map(drop),
            h.venues.small(id).await.map(drop),
        ] {
            assert_eq!(code(failed), ErrorCode::VenueFailed, "{id}");
        }
    }
    assert_eq!(list.calls(), 3);

    h.venues.remove("muelle-2").await.unwrap();
    assert_eq!(h.there().await, [one("patio-1", 1, false)]);
    let gone = h.venues.sheet("muelle-2").await;
    assert_eq!(code(gone), ErrorCode::VenueFailed);
}

/// F4
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_withdrawn_stage_is_not_offered() {
    let server = MockServer::start_async().await;
    let list = serve(&server, "/stages.json", FIRST);
    let _sheets = sheets(&server);
    let _small_ones = small_ones(&server);
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    h.venues.get("muelle-2").await.unwrap();
    h.venues.small("muelle-2").await.unwrap();
    assert_eq!(h.there().await, [one("muelle-2", 1, false)]);

    list.delete_async().await;
    let _list = serve(&server, "/stages.json", NEWER);
    let offered = h.offered().await;
    assert!(
        offered.iter().all(|(id, ..)| id != "muelle-2"),
        "{offered:?}"
    );
    assert!(h.files("venues/small").is_empty());
    // Whoever has it keeps it, also when ymd opens again.
    for h in [h, visitor(&dir, NOBODY)] {
        assert_eq!(h.there().await, [one("muelle-2", 1, true)]);
        assert_eq!(h.venues.sheet("muelle-2").await.unwrap(), MUELLE);
    }
    let h = visitor(&dir, &server.base_url());
    h.venues.remove("muelle-2").await.unwrap();
    for failed in [
        h.venues.get("muelle-2").await.map(drop),
        h.venues.small("muelle-2").await.map(drop),
    ] {
        assert_eq!(code(failed), ErrorCode::VenueFailed);
    }
}

/// F3: a server that says how long the new sheet is and goes away half way, one that has another
/// sheet and one that does not have it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cut_download_keeps_the_old_one() {
    let server = MockServer::start_async().await;
    let _list = serve(&server, "/stages.json", FIRST);
    let _sheets = sheets(&server);
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    h.venues.get("patio-1").await.unwrap();

    let long = PATIO_2.len();
    let mut other = PATIO_2.to_vec();
    other[long / 2] ^= 1;
    for (sheet, expected) in [
        (
            Some((long, PATIO_2[..long / 2].to_vec())),
            ErrorCode::GalleryUnreachable,
        ),
        (Some((long, other)), ErrorCode::GalleryUntrusted),
        (
            Some((MUELLE.len(), MUELLE.to_vec())),
            ErrorCode::GalleryUnreachable,
        ),
        (None, ErrorCode::GalleryUnreachable),
    ] {
        let list = Some((NEWER.len(), NEWER.as_bytes().to_vec()));
        let gallery = rude_server(vec![list, sheet]);
        let h = visitor(&dir, &gallery);
        assert_eq!(code(h.venues.get("patio-1").await), expected);
        assert_eq!(h.there().await, [one("patio-1", 1, false)]);
        assert_eq!(h.venues.sheet("patio-1").await.unwrap(), PATIO);
        assert_eq!(
            h.files("venues"),
            ["gallery.json", "patio-1.json", "patio-1.png"]
        );
    }
}

/// It is what people copy to report it. Where the tests run is in a home folder on Windows.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_detail_of_a_download_does_not_say_whose_it_is() {
    let server = MockServer::start_async().await;
    let _list = serve(&server, "/stages.json", FIRST);
    let _sheets = sheets(&server);
    let _small_ones = small_ones(&server);
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    // It can not be written there.
    let coming = h.root.join("venues").join("patio-1.png.new");
    std::fs::create_dir_all(coming.join("in the way")).unwrap();
    let failed = h.venues.get("patio-1").await.unwrap_err();
    assert_eq!(failed.code, ErrorCode::Unknown);
    let place = coming.to_string_lossy();
    let shown = format!("create {}: ", without_home(&place));
    assert!(failed.detail.starts_with(&shown), "{}", failed.detail);
    assert!(!cfg!(windows) || !shown.contains(&*place), "{shown}");
    // A small one that cannot be kept is seen all the same.
    std::fs::write(h.root.join("venues").join("small"), "in the way").unwrap();
    assert_eq!(h.venues.small("patio-1").await.unwrap(), PATIO_SMALL);
}

/// How long it says that something is, and what it sends of it. Nothing if it does not have it.
type Answer = Option<(usize, Vec<u8>)>;

fn answer(mut to: TcpStream, answer: Answer) {
    let (status, (long, body)) = match answer {
        Some(answer) => ("200 OK", answer),
        None => ("404 Not Found", (0, Vec::new())),
    };
    let head = format!("HTTP/1.1 {status}\r\nContent-Length: {long}\r\nConnection: close\r\n\r\n");
    // Whoever asked may leave before the end.
    let _ = to.write_all(&[head.as_bytes(), &body].concat());
}

/// Gives those answers in order, one to each question, and ends. Returns where it is.
fn rude_server(answers: Vec<Answer>) -> String {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for next in answers {
            let (mut to, _) = server.accept().unwrap();
            assert!(to.read(&mut [0; 4096]).unwrap() > 0);
            answer(to, next);
        }
    });
    url
}

/// P5: whoever opens the gallery sees many at once, and they do not take the whole connection.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn four_small_ones_come_at_the_same_time() {
    const MANY: usize = 6;
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.local_addr().unwrap());
    // How many came so far, how many are waiting, and how many did at most.
    let state = Arc::new((Mutex::new((0, 0, 0)), Condvar::new()));
    let seen = Arc::clone(&state);
    std::thread::spawn(move || {
        let (mut list, _) = server.accept().unwrap();
        assert!(list.read(&mut [0; 4096]).unwrap() > 0);
        answer(list, Some((FIRST.len(), FIRST.as_bytes().to_vec())));
        for _ in 0..MANY {
            let (mut to, _) = server.accept().unwrap();
            let state = Arc::clone(&state);
            std::thread::spawn(move || {
                assert!(to.read(&mut [0; 4096]).unwrap() > 0);
                let (count, changed) = &*state;
                let mut count_now = count.lock().unwrap();
                count_now.0 += 1;
                count_now.1 += 1;
                count_now.2 = count_now.2.max(count_now.1);
                changed.notify_all();
                // Nobody is answered until four are here, and then a fifth one would have time to come.
                let waits = |(came, ..): &mut (usize, usize, usize)| *came < 4;
                let four = changed.wait_timeout_while(count_now, FOREVER, waits);
                drop(four.unwrap());
                std::thread::sleep(Duration::from_millis(200));
                count.lock().unwrap().1 -= 1;
                answer(to, Some((PATIO_SMALL.len(), PATIO_SMALL.to_vec())));
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &url);
    h.venues.gallery().await.unwrap();
    let asked = (0..MANY).map(|_| h.venues.small("patio-1"));
    for small in futures_util::future::join_all(asked).await {
        assert_eq!(small.unwrap(), PATIO_SMALL);
    }
    let (came, waiting, most) = *seen.0.lock().unwrap();
    assert_eq!((came, waiting, most), (MANY, 0, 4));
    assert_eq!(h.files("venues/small"), ["patio-1.png"]);
}

/// Who signs the list is who has the key, and nobody else.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unsigned_list_is_refused() {
    let server = MockServer::start_async().await;
    let file: Value = serde_json::from_str(FIRST).unwrap();
    let list = file["list"].as_str().unwrap();
    let altered = json!({
        "list": list.replace("Sakuori", "Mallory"), "signature": file["signature"],
    });
    // Signed as it is, and with nothing wrong but how long it is.
    let large = format!("{FIRST}{}", " ".repeat(1_000_001 - FIRST.len()));
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    for (what, body) in [
        ("another key", STRANGER.to_owned()),
        ("altered", altered.to_string()),
        ("alone", list.to_owned()),
        ("page", "<html>".to_owned()),
        ("large", large),
    ] {
        let answer = serve(&server, "/stages.json", body);
        for failed in [
            h.venues.gallery().await.map(drop),
            h.venues.get("patio-1").await.map(drop),
            h.venues.small("patio-1").await.map(drop),
        ] {
            assert_eq!(code(failed), ErrorCode::GalleryUntrusted, "{what}");
        }
        assert_eq!(answer.calls(), 3, "{what}");
        answer.delete_async().await;
    }
    let nobody = h.venues.gallery().await;
    assert_eq!(code(nobody), ErrorCode::GalleryUnreachable);
    // Nothing of all that is remembered.
    assert!(h.files("venues").is_empty());

    // Without a key there is nobody to believe, so nobody is asked.
    let list = serve(&server, "/stages.json", FIRST);
    let h = ymd(dir.path(), &server.base_url(), None);
    assert_eq!(code(h.venues.gallery().await), ErrorCode::GalleryUntrusted);
    assert_eq!(list.calls(), 0);
}

/// An old list, signed as it is, would bring back what was withdrawn.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_old_list_is_refused() {
    let server = MockServer::start_async().await;
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    let gallery = async |h: &Harness, list: &str| {
        let answer = serve(&server, "/stages.json", list);
        let shown = h.venues.gallery().await;
        answer.delete_async().await;
        shown
    };
    gallery(&h, OLDER).await.unwrap();
    gallery(&h, FIRST).await.unwrap();
    // The same one, again.
    gallery(&h, FIRST).await.unwrap();
    assert_eq!(code(gallery(&h, OLDER).await), ErrorCode::GalleryUntrusted);
    gallery(&h, NEWER).await.unwrap();
    // ymd remembers it when it opens again.
    let h = visitor(&dir, &server.base_url());
    for old in [OLDER, FIRST] {
        assert_eq!(code(gallery(&h, old).await), ErrorCode::GalleryUntrusted);
    }
    gallery(&h, NEWER).await.unwrap();
}

/// S4: both lists have the same signature, and each one is only what it says.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_list_of_something_else_is_refused() {
    let server = MockServer::start_async().await;
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    let characters = Characters::new(h.env.clone());
    // Each one in the place of the other.
    let of_characters = serve(&server, "/stages.json", CHARACTERS);
    let of_stages = serve(&server, "/gallery.json", FIRST);
    for failed in [
        h.venues.gallery().await.map(drop),
        h.venues.get("patio-1").await.map(drop),
        characters.gallery().await.map(drop),
        characters.get("patio-1").await.map(drop),
    ] {
        assert_eq!(code(failed), ErrorCode::GalleryUntrusted);
    }
    assert_eq!((of_characters.calls(), of_stages.calls()), (2, 2));
    assert!(h.files("venues").is_empty() && h.files("characters").is_empty());
    of_characters.delete_async().await;
    of_stages.delete_async().await;

    // There is nothing else wrong with them.
    let _list = serve(&server, "/stages.json", FIRST);
    let _other = serve(&server, "/gallery.json", CHARACTERS);
    assert_eq!(h.venues.gallery().await.unwrap().len(), 2);
    assert!(characters.gallery().await.unwrap().is_empty());
}

/// S8: each list has a number of its own, and none begins again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_number_of_the_characters_is_kept() {
    const SINGERS: &str = include_str!("fixtures/gallery/first.json");
    const OLD_SINGERS: &str = include_str!("fixtures/gallery/older.json");
    let key_of_singers = include_str!("fixtures/gallery/key.pub").lines().last();
    let server = MockServer::start_async().await;
    let dir = tempfile::tempdir().unwrap();
    // What the ymd of before left there.
    let seen = dir.path().join("characters").join("gallery.json");
    let before = r#"{"number":7,"withdrawn":["otro-3"]}"#;
    std::fs::create_dir(seen.parent().unwrap()).unwrap();
    std::fs::write(&seen, before).unwrap();

    let h = visitor(&dir, &server.base_url());
    for list in [OLDER, FIRST, NEWER] {
        let answer = serve(&server, "/stages.json", list);
        h.venues.gallery().await.unwrap();
        answer.delete_async().await;
    }
    assert_eq!(std::fs::read_to_string(&seen).unwrap(), before);

    let characters = || Characters::new(ymd(dir.path(), &server.base_url(), key_of_singers).env);
    let old = serve(&server, "/gallery.json", OLD_SINGERS);
    let refused = characters().gallery().await;
    assert_eq!(code(refused), ErrorCode::GalleryUntrusted);
    old.delete_async().await;
    // The 7 of the characters comes after the 8 of the stages.
    let _list = serve(&server, "/gallery.json", SINGERS);
    assert_eq!(characters().gallery().await.unwrap().len(), 2);
    assert_eq!(std::fs::read_to_string(&seen).unwrap(), before);
    let of_stages = std::fs::read(h.root.join("venues").join("gallery.json")).unwrap();
    let of_stages: Value = serde_json::from_slice(&of_stages).unwrap();
    assert_eq!(of_stages["number"], 8);
    let _old = serve(&server, "/stages.json", FIRST);
    let h = visitor(&dir, &server.base_url());
    assert_eq!(code(h.venues.gallery().await), ErrorCode::GalleryUntrusted);
}

/// S6: the limits of each number are in the tests of `list` and `data`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_senseless_list_is_refused() {
    let server = MockServer::start_async().await;
    let list = serve(&server, "/stages.json", SENSELESS);
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    let Err(e) = h.venues.gallery().await else {
        panic!("it is taken");
    };
    assert_eq!(e.code, ErrorCode::GalleryUntrusted);
    assert!(e.detail.contains("a size"), "{}", e.detail);
    let failed = h.venues.get("patio-1").await;
    assert_eq!(code(failed), ErrorCode::GalleryUntrusted);
    list.delete_async().await;
    // Its number does not count.
    let _list = serve(&server, "/stages.json", NEWER);
    assert_eq!(h.offered().await, [("patio-1".into(), 2, State::New)]);
}

/// S7: ymd makes them with the id and the version, whatever else the list says.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_address_is_never_read_from_the_list() {
    let server = MockServer::start_async().await;
    let list = serve(&server, "/stages.json", ADDRESSES);
    let [sheet, ..] = sheets(&server);
    let [small, ..] = small_ones(&server);
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    let shown = h.venues.gallery().await.unwrap();
    let shown = serde_json::to_string(&shown).unwrap();
    for word in ["http", "127.0.0.1", "a.png"] {
        assert!(ADDRESSES.contains(word) && !shown.contains(word), "{shown}");
    }
    assert_eq!(h.venues.small("patio-1").await.unwrap(), PATIO_SMALL);
    h.venues.get("patio-1").await.unwrap();
    assert_eq!(h.venues.sheet("patio-1").await.unwrap(), PATIO);
    assert_eq!((list.calls(), small.calls(), sheet.calls()), (1, 1, 1));
}

/// F10 and S5: one that cannot be read is as if it were not there, and it can be downloaded again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_sheet_is_not_shown() {
    let server = MockServer::start_async().await;
    let _list = serve(&server, "/stages.json", FIRST);
    let [_, _, sheet] = sheets(&server);
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    h.venues.get("muelle-2").await.unwrap();
    let (sheet_file, data_file) = (
        h.root.join("venues/muelle-2.png"),
        h.root.join("venues/muelle-2.json"),
    );
    let data = std::fs::read_to_string(&data_file).unwrap();
    let mut altered = MUELLE.to_vec();
    altered[MUELLE.len() / 2] ^= 1;
    let changes = [
        (&sheet_file, altered),
        (&sheet_file, [MUELLE, b"more"].concat()),
        (&sheet_file, vec![0; 3 * 1024 * 1024]),
        // One that is fine, of another stage.
        (&sheet_file, PATIO.to_vec()),
        (&sheet_file, Vec::new()),
        (&data_file, b"{".to_vec()),
        // A piece out of its sheet, and a place where there is none.
        (&data_file, data.replace("1062", "2000").into_bytes()),
        (&data_file, data.replace("petalB", "petalC").into_bytes()),
    ];
    let many = changes.len();
    for (i, (file, what)) in changes.into_iter().enumerate() {
        std::fs::write(file, what).unwrap();
        let failed = h.venues.sheet("muelle-2").await;
        assert_eq!(code(failed), ErrorCode::VenueFailed, "{i}");
        assert!(h.all().await.is_empty(), "{i}");
        assert_eq!(h.offered().await[1].2, State::New, "{i}");
        h.venues.get("muelle-2").await.unwrap();
        assert_eq!(h.venues.sheet("muelle-2").await.unwrap(), MUELLE, "{i}");
    }
    assert_eq!(sheet.calls(), 1 + many);
    // If it was withdrawn, it can be taken out.
    std::fs::write(&sheet_file, "a").unwrap();
    h.venues.remove("muelle-2").await.unwrap();
    assert!(!sheet_file.exists() && !data_file.exists());
}

/// S5: neither what somebody left in this computer nor what another server sends.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_small_one_is_not_shown() {
    let server = MockServer::start_async().await;
    let _list = serve(&server, "/stages.json", FIRST);
    let [small, _, other] = small_ones(&server);
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    h.venues.small("patio-1").await.unwrap();
    let file = h.root.join("venues/small/patio-1.png");
    let mut altered = PATIO_SMALL.to_vec();
    altered[PATIO_SMALL.len() / 2] ^= 1;
    let changes = [
        altered.clone(),
        [PATIO_SMALL, b"more"].concat(),
        vec![0; 3 * 1024 * 1024],
        MUELLE_SMALL.to_vec(),
        PATIO.to_vec(),
        Vec::new(),
    ];
    let many = changes.len();
    for what in changes {
        std::fs::write(&file, what).unwrap();
        // It comes again, and it is right from then on.
        for _ in 0..2 {
            assert_eq!(h.venues.small("patio-1").await.unwrap(), PATIO_SMALL);
        }
        assert_eq!(std::fs::read(&file).unwrap(), PATIO_SMALL);
    }
    assert_eq!(small.calls(), 1 + many);

    other.delete_async().await;
    let long = [MUELLE_SMALL, b"more"].concat();
    for wrong in [&altered[..], PATIO_SMALL, MUELLE, b"<html>", &long, b""] {
        let answer = serve(&server, "/stages/muelle-2/1-small.png", wrong);
        let failed = h.venues.small("muelle-2").await;
        assert_eq!(code(failed), ErrorCode::GalleryUntrusted);
        answer.delete_async().await;
    }
    let gone = h.venues.small("muelle-2").await;
    assert_eq!(code(gone), ErrorCode::GalleryUnreachable);
    assert_eq!(h.files("venues/small"), ["patio-1.png"]);
}

fn error(fields: &Value) -> String {
    let mut error = json!({ "type": "error", "kind": "stage", "detail": "x" });
    let said = error.as_object_mut().unwrap();
    said.extend(fields.as_object().unwrap().clone());
    error.to_string()
}

/// F5
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wrong_piece_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let h = painter(&dir);
    let folder = h.drawing("azotea", "Azotea");
    let shown = folder.to_string_lossy().into_owned();
    for (fields, fault, piece) in [
        (json!({ "why": "missing" }), Fault::Missing, None),
        (json!({ "why": "format" }), Fault::Format, None),
        (json!({ "why": "size" }), Fault::Size, None),
        (
            json!({ "why": "empty", "piece": "petalB" }),
            Fault::Empty,
            Some(Piece::PetalB),
        ),
        (
            json!({ "why": "edge", "piece": "lampA" }),
            Fault::Edge,
            Some(Piece::LampA),
        ),
        (json!({ "why": "outside" }), Fault::Outside, None),
        (json!({ "why": "data" }), Fault::Data, None),
        (json!({ "why": "text" }), Fault::Text, None),
        (
            json!({ "why": "gap", "piece": "sky" }),
            Fault::Gap,
            Some(Piece::Sky),
        ),
        // A piece of a later version: what is wrong is known all the same.
        (json!({ "why": "gap", "piece": "moon" }), Fault::Gap, None),
    ] {
        h.does("stage", &[READY, &error(&fields), "exit 1"]);
        let expected = VenueTrial {
            folder: shown.clone(),
            venue: None,
            fault: Some(fault),
            piece,
        };
        let trial = h.venues.try_out(folder.clone()).await.unwrap();
        assert_eq!(trial, expected);
        // It is said to the window as it is in the protocol.
        let said = serde_json::to_value(&trial).unwrap();
        assert_eq!(said["fault"], fields["why"]);
        assert!(h.all().await.is_empty());
        // It is corrected and read again without asking which one it is.
        assert_eq!(h.venues.folder().as_ref(), Some(&folder));
    }
    h.does_as_usual("stage");
    let trial = h.venues.try_out(folder.clone()).await.unwrap();
    assert_eq!((trial.fault, trial.piece), (None, None));
    let azotea = trial.venue.unwrap();
    assert_eq!(
        (azotea.id.as_str(), azotea.data.name.as_str()),
        ("mine", "Azotea")
    );

    // What it does wrong is not of who draws, and they do not lose what they had.
    let senseless = error(&json!({ "why": "ugly" }));
    let other = error(&json!({ "kind": "character", "why": "edge" }));
    for lines in [
        &[READY, &senseless, "exit 1"][..],
        &[READY, &other, "exit 1"],
        &[READY, "exit 3"],
        &[READY, DONE],
        &[DONE],
        &["hello"],
        &[r#"{"type":"ready","protocol":2}"#, DONE],
    ] {
        h.does("stage", lines);
        let failed = h.venues.try_out(folder.clone()).await;
        assert_eq!(code(failed), ErrorCode::VenueFailed, "{lines:?}");
        assert_eq!(h.there().await, [one("mine", 1, false)]);
    }
    assert!(h.files("tmp").is_empty());
}

/// They come inside the program, and it is asked for them only once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_comes_with_karaoke_is_in_its_program() {
    let dir = tempfile::tempdir().unwrap();
    let h = painter(&dir);
    let argv = h.root.join("argv");
    let noted = format!("argv {}", argv.to_string_lossy());

    // One that leaves nothing, or that fails, is not remembered.
    let wrong = r#"{"type":"error","kind":"internal","detail":"x"}"#;
    for lines in [&[READY, DONE][..], &[READY, wrong, "exit 1"]] {
        h.does("art", lines);
        let failed = h.included.get(Art::Kiri).await;
        assert_eq!(code(failed), ErrorCode::KaraokeFailed, "{lines:?}");
    }

    h.does("art", &[noted.as_str(), READY, "included", DONE]);
    let (kiri, sky, again) = tokio::join!(
        h.included.get(Art::Kiri),
        h.included.get(Art::TheaterSky),
        h.included.get(Art::Kiri),
    );
    let kiri = kiri.unwrap();
    assert!(kiri.starts_with(b"RIFF") && kiri.ends_with(b"kiri"));
    assert!(sky.unwrap().ends_with(b"theater-sky"));
    assert_eq!(again.unwrap(), kiri);
    let asked = std::fs::read_to_string(&argv).unwrap();
    assert_eq!(asked.lines().count(), 1, "{asked}");
    assert!(
        asked.starts_with(r#"["art","--protocol","1","--out","#),
        "{asked}"
    );
    assert!(h.files("tmp").is_empty() && !h.included.needs_karaoke());

    // Without the add-on there is nobody to sing.
    *h.env.program.lock().unwrap() = Program::Missing;
    let missing = h.included.get(Art::Kiri).await;
    assert_eq!(code(missing), ErrorCode::KaraokeMissing);
}

/// Who sings has nothing to do with who draws, and the program can be in two places.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_included_drawing_does_not_wait_for_a_trial() {
    let dir = tempfile::tempdir().unwrap();
    let h = painter(&dir);
    let folder = h.drawing("azotea", "Azotea");
    let pids = h.root.join("pids");
    let pid = format!("pid {}", pids.to_string_lossy());
    h.does("stage", &[pid.as_str(), READY, "hang"]);
    h.does("art", &[READY, "included", DONE]);
    let venues = Arc::clone(&h.venues);
    let mut trial = tokio::spawn(async move { venues.try_out(folder).await });
    begins(&mut trial, &pids).await;

    let kiri = tokio::time::timeout(FOREVER, h.included.get(Art::Kiri)).await;
    let kiri = kiri.expect("it waits for the trial").unwrap();
    assert!(kiri.ends_with(b"kiri"));
    assert!(h.venues.needs_karaoke() && !h.included.needs_karaoke());

    h.env.time.notify_one();
    let trial = tokio::time::timeout(FOREVER, trial).await;
    let failed = trial.expect("it goes on").unwrap();
    assert_eq!(code(failed), ErrorCode::VenueFailed);
}

/// S2: whatever is in the folder, the program has a while and no more.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cleaning_that_hangs_ends() {
    assert_eq!(LIMIT, Duration::from_secs(10));
    let halfway = [READY, r#"{"type":"progress"}"#, "hang"];
    // Without a word, half way, and when it says that it is over.
    tokio::join!(
        it_ends("stage", &["hang"]),
        it_ends("stage", &halfway),
        it_ends("stage", &[READY, "stage-drawn", DONE, "hang"]),
        it_ends("stage-template", &[READY, "stage-paper", "hang"]),
    );
}

async fn it_ends(what: &str, lines: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    let h = painter(&dir);
    let folder = h.drawing("azotea", "Azotea");
    let pids = h.root.join("pids");
    let pid = format!("pid {}", pids.to_string_lossy());
    h.does(what, &[&[pid.as_str()], lines].concat());
    let (venues, place) = (Arc::clone(&h.venues), h.root.join("Dibujos"));
    let is_template = what == "stage-template";
    let mut work = tokio::spawn(async move {
        match is_template {
            true => venues.template(place).await.err(),
            false => venues.try_out(folder).await.err(),
        }
    });
    begins(&mut work, &pids).await;
    h.env.time.notify_one();
    let failed = tokio::time::timeout(FOREVER, work).await;
    let failed = failed.expect("it goes on").unwrap().unwrap();
    assert_eq!(failed.code, ErrorCode::VenueFailed, "{lines:?}");
    wait_for("it is closed", || !is_running(&pids)).await;
    // Nothing is left half done.
    assert!(h.files("tmp").is_empty() && h.opened().is_empty());
    assert_eq!(h.files("Dibujos"), ["azotea"]);
    assert!(!h.venues.needs_karaoke());
}

/// S1: a name, who made it, eleven places and a picture. Nothing else of the folder gets to ymd.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stage_is_only_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let h = painter(&dir);
    let folder = h.drawing("azotea", "Azotea");
    for name in ["stage.js", "sound.mp3", "character.json"] {
        std::fs::write(folder.join(name), "alert(1)").unwrap();
    }
    let argv = h.root.join("argv");
    let note = format!("argv {}", argv.to_string_lossy());
    h.does("stage", &[&note, READY, "stage-drawn", DONE]);
    let trial = h.venues.try_out(folder.clone()).await.unwrap();
    let azotea = trial.venue.unwrap();
    assert_eq!(azotea.data.pieces.len(), 11);
    let shown = serde_json::to_value(&azotea).unwrap();
    let fields = |value: &Value| {
        let fields = value.as_object().unwrap().keys().cloned();
        fields.collect::<Vec<_>>().join(" ")
    };
    assert_eq!(
        fields(&shown),
        "author data id license version withdrawn",
        "{shown}"
    );
    assert_eq!(fields(&shown["data"]), "name pieces");
    for piece in shown["data"]["pieces"].as_object().unwrap().values() {
        assert_eq!(fields(piece), "h w x y");
    }
    // An argument for each thing: nothing of a path is an order.
    let argv = std::fs::read_to_string(argv).unwrap();
    let argv: Vec<String> = serde_json::from_str(argv.trim()).unwrap();
    let (place, out) = (folder.to_string_lossy(), &argv[6]);
    assert_eq!(
        argv[..6],
        ["stage", "--protocol", "1", "--in", &*place, "--out"]
    );
    assert!(Path::new(out).starts_with(h.root.join("tmp")), "{out}");

    // A field that is not known stops it, both on the way in and on the way out.
    h.does_as_usual("stage");
    let mut more = written("Azotea");
    more["script"] = "alert(1)".into();
    write(&folder, &more);
    let trial = h.venues.try_out(folder.clone()).await.unwrap();
    assert_eq!((trial.venue, trial.fault), (None, Some(Fault::Data)));
}

/// S2: what comes of the program has the limits of the gallery too. It may not be the one that ymd
/// knows, so what it leaves is looked at.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_huge_sheet_is_not_opened() {
    let dir = tempfile::tempdir().unwrap();
    let h = painter(&dir);
    let folder = h.drawing("azotea", "Azotea");
    let made = h.root.join("made");
    std::fs::create_dir(&made).unwrap();
    let copies = format!("copy {}", made.to_string_lossy());
    h.does("stage", &[READY, &copies, DONE]);
    let data = include_str!("fixtures/stages/stage.json");
    let mut data: Value = serde_json::from_str(data).unwrap();
    (data["author"], data["license"]) = ("Ana".into(), "CC-BY-4.0".into());
    let with = |place: &str, what: Value| {
        let mut data = data.clone();
        data[place] = what;
        data.to_string()
    };
    let (script, unnamed) = (with("script", "alert(1)".into()), with("name", "".into()));
    let (few, nobody) = (with("pieces", json!({})), with("author", "\u{202e}".into()));
    let fine = data.to_string();
    let long = fine.clone() + &" ".repeat(8 * 1024);
    // What its header says that it takes is what it would take to open it.
    let mut wide = PATIO.to_vec();
    wide[16..24].copy_from_slice(&[0, 0, 0xff, 0xfe, 0, 0, 0xff, 0xfe]);
    let heaviest = vec![0; 1_000_000];
    let heavy = vec![0; 1_000_001];
    let failed = Err(ErrorCode::VenueFailed);
    for (what, data, sheet, expected) in [
        ("as it should be", &fine, PATIO, Ok(None)),
        ("something else in it", &script, PATIO, failed),
        ("no name", &unnamed, PATIO, failed),
        ("no pieces", &few, PATIO, failed),
        ("an author that is not seen", &nobody, PATIO, failed),
        ("too much to read", &long, PATIO, failed),
        ("not a picture", &fine, b"<svg onload=\"a\"/>", failed),
        ("another picture", &fine, MUELLE, failed),
        ("too wide", &fine, &wide, failed),
        ("heavy, and not a picture", &fine, &heaviest, failed),
        ("too heavy", &fine, &heavy, Ok(Some(Fault::Size))),
    ] {
        std::fs::write(made.join("stage.json"), data).unwrap();
        std::fs::write(made.join("sheet.png"), sheet).unwrap();
        let trial = h.venues.try_out(folder.clone()).await;
        let got = trial.map(|trial| trial.fault).map_err(|e| e.code);
        assert_eq!(got, expected, "{what}");
    }
    assert!(h.files("tmp").is_empty());
}

/// S3: what is seen, and what there would be to publish, is what the program wrote from the pixels.
/// Of the file of who draws there is nothing in ymd, and nobody else sees it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_of_the_file_is_left() {
    let server = MockServer::start_async().await;
    let (dir, asked) = (tempfile::tempdir().unwrap(), anything(&server));
    let h = visitor(&dir, &server.base_url());
    let folder = h.drawing("azotea", "Azotea");
    let trial = h.venues.try_out(folder.clone()).await.unwrap();
    let azotea = trial.venue.unwrap();
    assert_eq!((azotea.author.as_str(), azotea.version), ("Ana", 1));
    assert_eq!(h.all().await, [azotea]);
    assert_eq!(h.venues.sheet("mine").await.unwrap(), PATIO);
    // Each time it is read it is another one, for the window to ask for its sheet again.
    h.venues.try_out(folder.clone()).await.unwrap();
    assert_eq!(h.there().await, [one("mine", 2, false)]);

    // It is only in memory.
    assert!(h.files("tmp").is_empty() && h.files("venues").is_empty());
    assert_eq!(names(&folder), ["sheet.png", "stage.json"]);
    let sheet = std::fs::read_to_string(folder.join("sheet.png")).unwrap();
    assert_eq!(sheet, "a drawing");
    let report = h.venues.report("mine").await;
    assert_eq!(code(report), ErrorCode::VenueFailed);
    assert!(h.opened().is_empty());

    // Not even sending it takes it out: a form is opened, with its name and its author, and its sheet
    // is shown.
    h.venues.send().await.unwrap();
    let opened = h.opened();
    let [page, file] = opened.as_slice() else {
        panic!("{opened:?}");
    };
    assert_eq!(
        page,
        "https://github.com/Sakuori/ymd-skins/issues/new?template=stage.yml&name=Azotea&author=Ana\
         &title=Escenario%3A+Azotea"
    );
    assert_eq!(Path::new(file), folder.join("sheet.png"));
    assert_eq!(asked.calls(), 0);

    h.venues.remove("mine").await.unwrap();
    assert!(h.all().await.is_empty() && h.venues.folder().is_none());
    assert_eq!(names(&folder), ["sheet.png", "stage.json"]);
    assert!(visitor(&dir, NOBODY).all().await.is_empty());
}

/// One that is wrong does not get to the form, not even if it was fine a moment ago.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_what_is_right_is_sent() {
    let dir = tempfile::tempdir().unwrap();
    let h = painter(&dir);
    assert_eq!(code(h.venues.send().await), ErrorCode::VenueFailed);
    let folder = h.drawing("azotea", "Azotea");
    h.venues.try_out(folder.clone()).await.unwrap();
    std::fs::remove_file(folder.join("sheet.png")).unwrap();
    assert_eq!(code(h.venues.send().await), ErrorCode::VenueFailed);
    assert!(h.all().await.is_empty() && h.opened().is_empty());
    h.venues.report("patio-1").await.unwrap();
    assert_eq!(
        h.opened(),
        ["https://github.com/Sakuori/ymd-skins/issues/new?template=report.yml&character=patio-1"]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn who_draws_gets_a_folder_of_their_own() {
    let dir = tempfile::tempdir().unwrap();
    let h = painter(&dir);
    let place = h.root.join("Dibujos");
    let first = h.venues.template(place.clone()).await.unwrap();
    assert_eq!(first, place.join("Mi escenario"));
    let files = ["README.txt", "guide.png", "sheet.png", "stage.json"];
    assert_eq!(names(&first), files);
    assert_eq!(h.opened(), [first.to_string_lossy()]);
    // It can be tried without looking for it.
    assert_eq!(h.venues.folder().as_ref(), Some(&first));
    h.venues.try_out(first.clone()).await.unwrap();

    // Another one never takes its place, nor that of the one that is being tried.
    *h.env.english.lock().unwrap() = true;
    let english = h.venues.template(place.clone()).await.unwrap();
    assert_eq!(english, place.join("My stage"));
    let second = h.venues.template(place.clone()).await.unwrap();
    assert_eq!(second, place.join("My stage 2"));
    assert_eq!(h.venues.folder().as_ref(), Some(&first));
    let [spanish, english] =
        [&first, &second].map(|folder| std::fs::read_to_string(folder.join("README.txt")).unwrap());
    assert!(spanish.contains("Pinta") && english.contains("Paint"));

    // Nothing is left of one that could not be made.
    let before = h.files("Dibujos");
    let disk = r#"{"type":"error","kind":"disk","detail":"x"}"#;
    h.does("stage-template", &[READY, "stage-paper", disk, "exit 1"]);
    let failed = h.venues.template(place.clone()).await;
    assert_eq!(code(failed), ErrorCode::DiskFull);
    let nowhere = h.venues.template(h.root.join("gone")).await;
    assert_eq!(code(nowhere), ErrorCode::VenueFailed);
    *h.env.program.lock().unwrap() = Program::Missing;
    let failed = h.venues.template(place).await;
    assert_eq!(code(failed), ErrorCode::KaraokeMissing);
    let failed = h.venues.try_out(first).await;
    assert_eq!(code(failed), ErrorCode::KaraokeMissing);
    assert_eq!(h.files("Dibujos"), before);
}

/// The program is at work: nobody waits for it when ymd closes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_does_not_wait_for_who_draws() {
    let dir = tempfile::tempdir().unwrap();
    let h = painter(&dir);
    let folder = h.drawing("azotea", "Azotea");
    let pids = h.root.join("pids");
    let pid = format!("pid {}", pids.to_string_lossy());
    h.does("stage", &[&pid, READY, "hang"]);
    let venues = Arc::clone(&h.venues);
    let mut trial = tokio::spawn(async move { venues.try_out(folder).await });
    begins(&mut trial, &pids).await;
    assert!(h.venues.needs_karaoke());
    let work = h.venues.ids().into_iter().next().unwrap();
    assert_eq!(h.files("tmp"), [work.to_string()]);
    // Its time is never up, and it never ends by itself.
    h.venues.shutdown().await;
    let ended = tokio::time::timeout(FOREVER, trial).await;
    assert!(ended.expect("it goes on").unwrap().is_err());
    wait_for("it is closed", || !is_running(&pids)).await;
    assert!(h.files("tmp").is_empty() && h.venues.ids().is_empty());
}

/// With the program itself: what it leaves is what ymd takes, up to its own limits.
///
/// `YMD_TEST_KARAOKE=/path/to/ymd-karaoke cargo test -p ymd-core --features test-support --test venues -- --ignored`
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs YMD_TEST_KARAOKE, from 0.4.0 on"]
async fn the_real_program_and_ymd_agree() {
    let Some(program) = std::env::var_os("YMD_TEST_KARAOKE").map(PathBuf::from) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let h = ymd(dir.path(), NOBODY, None);
    *h.env.program.lock().unwrap() = Program::Ready(program);
    let folder = h.venues.template(h.root.join("Dibujos")).await;
    let folder = folder.unwrap();
    let files = ["README.txt", "guide.png", "sheet.png", "stage.json"];
    assert_eq!(names(&folder), files);
    // It has no name yet.
    let trial = h.venues.try_out(folder.clone()).await.unwrap();
    assert_eq!((trial.fault, trial.piece), (Some(Fault::Text), None));

    // The ones of the browser, without the add-on, are copies of what it carries.
    let copies = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/ipc/mock/art");
    assert_eq!(names(&copies).len(), 11);
    for name in names(&copies) {
        let art = json!(name.trim_end_matches(".webp"));
        let art = h.included.get(serde_json::from_value(art).unwrap()).await;
        assert!(
            art.unwrap() == std::fs::read(copies.join(&name)).unwrap(),
            "{name}"
        );
    }

    let long = "ñ".repeat(40);
    write(&folder, &written(&long));
    let paint = |cells: &[Cell]| {
        let sheet = painted(cells);
        // Otherwise it is refused for what it weighs.
        assert!(sheet.len() <= 8 * 1024 * 1024, "{}", sheet.len());
        std::fs::write(folder.join("sheet.png"), sheet).unwrap();
    };
    // The one that has the most to keep, and one with little in each cell.
    let little = CELLS.map(|(name, (x, y, w, h))| match name {
        "sky" | "curtain" => (name, (x, y, w, h)),
        "side" | "bloom" => (name, (x, y + h - 40, 40, 40)),
        "valance" => (name, (x, y, w, 40)),
        "floor" => (name, (x, y + h - 40, w, 40)),
        _ => (name, (x + w / 2, y + h / 2, 20, 20)),
    });
    for cells in [CELLS, little] {
        paint(&cells);
        let started = Instant::now();
        let trial = h.venues.try_out(folder.clone()).await.unwrap();
        let took = started.elapsed();
        assert!(took < LIMIT, "{took:?}");
        assert_eq!((trial.fault, trial.piece), (None, None));
        let venue = trial.venue.unwrap();
        assert_eq!(venue.license, "CC-BY-4.0");
        assert_eq!(venue.data.name, long);
        let sheet = h.venues.sheet("mine").await.unwrap();
        eprintln!("{took:?}, a sheet of {} bytes", sheet.len());
        h.venues.send().await.unwrap();
    }

    // They agree on what a name is.
    for (name, is_fine) in [
        (" Ana  López ", true),
        ("葛\u{e0100}城", true),
        ("👩🏽\u{200d}🎤 ❤\u{fe0f}", true),
        ("Ana\u{3164}", false),
        ("Ana\u{200d}", false),
    ] {
        write(&folder, &written(name));
        let trial = h.venues.try_out(folder.clone()).await.unwrap();
        assert_eq!(trial.fault.is_none(), is_fine, "{name:?}");
        let shown = trial.venue.map(|one| one.data.name);
        assert_eq!(shown.as_deref(), is_fine.then(|| name.trim()));
    }

    // And on the names of what is wrong.
    write(&folder, &written("Azotea"));
    for (piece, place, expected) in [
        ("sky", (0, 0, 1590, 900), (Fault::Gap, Piece::Sky)),
        ("lampA", (2320, 10, 40, 40), (Fault::Edge, Piece::LampA)),
        ("petalB", (0, 0, 0, 0), (Fault::Empty, Piece::PetalB)),
    ] {
        let wrong = little.map(|(name, cell)| (name, if name == piece { place } else { cell }));
        paint(&wrong);
        let trial = h.venues.try_out(folder.clone()).await.unwrap();
        assert_eq!(
            (trial.fault, trial.piece),
            (Some(expected.0), Some(expected.1))
        );
    }
    assert!(h.files("tmp").is_empty());
}

/// With a gallery that `Sakuori/ymd-skins` made: its `stages.json`, its `gallery.pub` and its
/// `stages/`.
///
/// `YMD_TEST_GALLERY=/path/to/it cargo test -p ymd-core --features test-support --test venues -- --ignored`
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs YMD_TEST_GALLERY"]
async fn a_real_gallery_is_understood() {
    let Some(gallery) = std::env::var_os("YMD_TEST_GALLERY").map(PathBuf::from) else {
        return;
    };
    let read = |name: &str| std::fs::read(gallery.join(name)).unwrap();
    let key = String::from_utf8(read("gallery.pub")).unwrap();
    let server = MockServer::start_async().await;
    let _list = serve(&server, "/stages.json", read("stages.json"));
    let dir = tempfile::tempdir().unwrap();
    let key = key.lines().nth(1);
    let h = ymd(dir.path(), &server.base_url(), key);
    let offered = h.offered().await;
    assert!(!offered.is_empty());
    for (id, version, _) in &offered {
        let place = format!("stages/{id}/{version}");
        let [sheet, small] = [".png", "-small.png"].map(|end| {
            let file = read(&format!("{place}{end}"));
            serve(&server, &format!("/{place}{end}"), &file);
            file
        });
        assert_eq!(h.venues.small(id).await.unwrap(), small);
        h.venues.get(id).await.unwrap();
        assert_eq!(h.venues.sheet(id).await.unwrap(), sheet);
        let (bytes, half) = (sheet.len(), small.len());
        eprintln!("{id}, version {version}: {bytes} bytes, and {half} the small one");
    }
    assert_eq!(h.all().await.len(), offered.len());
    let again = h.offered().await;
    assert!(again.iter().all(|(.., state)| *state == State::Here));
}

/// Where it begins, and how wide and how tall it is.
type Place = (usize, usize, usize, usize);
type Cell = (&'static str, Place);
/// Those of the template, as far as each one can be painted.
const CELLS: [Cell; 11] = [
    ("sky", (0, 0, 1600, 900)),
    ("curtain", (1600, 0, 720, 900)),
    ("lampA", (2324, 4, 232, 442)),
    ("lampB", (2324, 454, 232, 442)),
    ("side", (0, 904, 156, 696)),
    ("bloom", (160, 904, 1036, 696)),
    ("branch", (1204, 904, 792, 392)),
    ("valance", (1200, 1300, 400, 296)),
    ("floor", (1600, 1304, 400, 296)),
    ("petalA", (2004, 904, 272, 342)),
    ("petalB", (2284, 904, 272, 342)),
];

/// A sheet with those places full of dots of many colors, which is what weighs the most.
fn painted(cells: &[Cell]) -> Vec<u8> {
    let (wide, high) = (2560, 1600);
    let mut rows = vec![0; (wide * 4 + 1) * high];
    let mut dot = 1_u32;
    for &(_, (x, y, w, h)) in cells {
        for (x, y) in (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y))) {
            // Xorshift.
            dot ^= dot << 13;
            dot ^= dot >> 17;
            dot ^= dot << 5;
            let at = y * (wide * 4 + 1) + 1 + x * 4;
            let [r, g, b, _] = dot.to_le_bytes();
            // With all their bits it would weigh more than what is taken.
            rows[at..at + 4].copy_from_slice(&[r & 0xe0, g & 0xe0, b & 0xe0, 255]);
        }
    }
    let mut body = ZlibEncoder::new(Vec::new(), Compression::default());
    body.write_all(&rows).unwrap();
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let sides = [2560_u32, 1600].map(u32::to_be_bytes).concat();
    for (name, body) in [
        (b"IHDR", [sides.as_slice(), &[8, 6, 0, 0, 0]].concat()),
        (b"IDAT", body.finish().unwrap()),
        (b"IEND", Vec::new()),
    ] {
        let chunk = [name.as_slice(), &body].concat();
        let mut sum = Crc::new();
        sum.update(&chunk);
        png.extend(u32::try_from(body.len()).unwrap().to_be_bytes());
        png.extend(chunk);
        png.extend(sum.sum().to_be_bytes());
    }
    png
}
