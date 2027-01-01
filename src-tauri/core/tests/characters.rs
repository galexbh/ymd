//! The characters of Karaoke end to end: a gallery in this computer, with the lists and the sheets
//! of `fixtures/gallery`, and `fake-ytdlp` as the program that reads what somebody draws (see
//! `tests/support/karaoke.rs`).
#![cfg(feature = "test-support")]

use flate2::write::ZlibEncoder;
use flate2::{Compression, Crc};
use httpmock::prelude::*;
use httpmock::Mock;
use pretty_assertions::assert_eq;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tokio::task::JoinHandle;
use ymd_core::addon::Later;
use ymd_core::deps::karaoke::Karaoke as Program;
use ymd_core::karaoke::characters::Characters;
use ymd_core::karaoke::skins::program::LIMIT;
use ymd_core::karaoke::skins::SkinEnv;
use ymd_core::model::{
    CharacterFault as Fault, CharacterPiece as Piece, CharacterTrial, CmdResult, ErrorCode,
    GalleryCharacter, GalleryState as State, KaraokeCharacter,
};
use ymd_core::paths::{exe_name, without_home};

#[path = "support/fake.rs"]
mod fake;

#[path = "support/running.rs"]
mod running;
use running::is_running;

const KEY: &str = include_str!("fixtures/gallery/key.pub");
const OLDER: &str = include_str!("fixtures/gallery/older.json");
const FIRST: &str = include_str!("fixtures/gallery/first.json");
const NEWER: &str = include_str!("fixtures/gallery/newer.json");
const SENSELESS: &str = include_str!("fixtures/gallery/senseless.json");
const STRANGER: &str = include_str!("fixtures/gallery/stranger.json");
const XOLO: &[u8] = include_bytes!("fixtures/gallery/xolo-1.1.png");
const XOLO_2: &[u8] = include_bytes!("fixtures/gallery/xolo-1.2.png");
const LUNA: &[u8] = include_bytes!("fixtures/gallery/luna-2.1.png");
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
    characters: Arc<Characters>,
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
        characters: Characters::new(env.clone()),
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
        serve(server, "/xolo-1/1.png", XOLO),
        serve(server, "/xolo-1/2.png", XOLO_2),
        serve(server, "/luna-2/1.png", LUNA),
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
    fn drawing(&self, name: &str, character: &str) -> PathBuf {
        let folder = self.root.join("Dibujos").join(name);
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("sheet.png"), "a drawing").unwrap();
        let written = json!({
            "version": 1, "name": character, "author": "Ana", "license": "CC-BY-4.0",
            "face": { "ink": "#2a1840" },
        });
        let written = serde_json::to_string_pretty(&written).unwrap();
        std::fs::write(folder.join("character.json"), written).unwrap();
        folder
    }

    async fn all(&self) -> Vec<KaraokeCharacter> {
        self.characters.all().await.unwrap()
    }

    /// The id, the version and whether it was withdrawn, of each one there is.
    async fn there(&self) -> Vec<(String, u32, bool)> {
        let all = self.all().await.into_iter();
        all.map(|one| (one.id, one.version, one.withdrawn))
            .collect()
    }

    async fn offered(&self) -> Vec<(String, u32, State)> {
        let shown = self.characters.gallery().await.unwrap().into_iter();
        shown
            .map(|one| (one.character.id, one.character.version, one.state))
            .collect()
    }

    fn opened(&self) -> Vec<String> {
        std::mem::take(&mut self.env.opened.lock().unwrap())
    }

    fn files(&self, folder: &str) -> Vec<String> {
        names(&self.root.join(folder))
    }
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

/// F3 and P3: only who opens the gallery, or wants a character of it, asks for something.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_gallery_waits_for_a_click() {
    let server = MockServer::start_async().await;
    let (dir, asked) = (tempfile::tempdir().unwrap(), anything(&server));
    let h = visitor(&dir, &server.base_url());
    assert!(h.all().await.is_empty());
    let folder = h.characters.template(h.root.join("Dibujos")).await;
    let trial = h.characters.try_out(folder.unwrap()).await.unwrap();
    assert!(trial.character.is_some());
    h.characters.sheet("mine").await.unwrap();
    h.characters.send().await.unwrap();
    h.characters.report("xolo-1").await.unwrap();
    h.characters.remove("mine").await.unwrap();
    h.characters.remove("xolo-1").await.unwrap();
    h.characters.sweep();
    assert_eq!(asked.calls(), 0);
    drop(h);
    asked.delete_async().await;

    let list = serve(&server, "/gallery.json", FIRST);
    let [sheet, new_sheet, _] = sheets(&server);
    let h = visitor(&dir, &server.base_url());
    let shown = h.characters.gallery().await.unwrap();
    let GalleryCharacter {
        character,
        small,
        bytes,
        state,
    } = &shown[0];
    assert_eq!((character.id.as_str(), *state), ("xolo-1", State::New));
    assert_eq!(character.data.name, "Xolo");
    assert_eq!(*bytes, XOLO.len() as u64);
    assert!(small.starts_with("data:image/png;base64,iVBORw0KGgo"));
    assert_eq!((list.calls(), sheet.calls()), (1, 0));

    // It is downloaded with the list there is.
    let got = h.characters.get("xolo-1").await.unwrap();
    assert_eq!(&got, character);
    assert_eq!(h.all().await, [got]);
    assert_eq!(h.characters.sheet("xolo-1").await.unwrap(), XOLO);
    assert_eq!((list.calls(), sheet.calls()), (1, 1));

    // There is another version of it.
    list.delete_async().await;
    let list = serve(&server, "/gallery.json", NEWER);
    assert_eq!(h.offered().await, [("xolo-1".into(), 2, State::Newer)]);
    assert_eq!(h.there().await, [one("xolo-1", 1, false)]);
    h.characters.get("xolo-1").await.unwrap();
    assert_eq!(h.there().await, [one("xolo-1", 2, false)]);
    assert_eq!(h.characters.sheet("xolo-1").await.unwrap(), XOLO_2);
    assert_eq!(h.offered().await, [("xolo-1".into(), 2, State::Here)]);
    // It is here: nothing is downloaded.
    h.characters.get("xolo-1").await.unwrap();
    assert_eq!((list.calls(), new_sheet.calls()), (2, 1));
    assert_eq!(
        h.files("characters"),
        ["gallery.json", "xolo-1.json", "xolo-1.png"]
    );
}

/// In a room, somebody can have a character that this ymd has not seen in any list.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_character_that_is_not_known_asks_for_the_list() {
    let server = MockServer::start_async().await;
    let list = serve(&server, "/gallery.json", FIRST);
    let _sheets = sheets(&server);
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    let (luna, xolo) = tokio::join!(h.characters.get("luna-2"), h.characters.get("xolo-1"));
    assert_eq!((luna.unwrap().version, xolo.unwrap().version), (1, 1));
    assert_eq!(list.calls(), 1);
    // By their name.
    let there = [one("luna-2", 1, false), one("xolo-1", 1, false)];
    assert_eq!(h.there().await, there);

    let failed = h.characters.get("nadie-9").await;
    assert_eq!(code(failed), ErrorCode::CharacterFailed);
    assert_eq!(list.calls(), 2);
    // What cannot be one is not even looked for.
    for id in ["../../x-1", "mine", "kiri", ""] {
        let failed = h.characters.get(id).await;
        assert_eq!(code(failed), ErrorCode::CharacterFailed, "{id}");
    }
    assert_eq!(list.calls(), 2);

    h.characters.remove("luna-2").await.unwrap();
    assert_eq!(h.there().await, [one("xolo-1", 1, false)]);
    let gone = h.characters.sheet("luna-2").await;
    assert_eq!(code(gone), ErrorCode::CharacterFailed);
}

/// F4
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_withdrawn_character_is_not_offered() {
    let server = MockServer::start_async().await;
    let list = serve(&server, "/gallery.json", FIRST);
    let _sheets = sheets(&server);
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    h.characters.get("luna-2").await.unwrap();
    assert_eq!(h.there().await, [one("luna-2", 1, false)]);

    list.delete_async().await;
    let _list = serve(&server, "/gallery.json", NEWER);
    let offered = h.offered().await;
    assert!(offered.iter().all(|(id, ..)| id != "luna-2"), "{offered:?}");
    // Whoever has it keeps it, also when ymd opens again.
    for h in [h, visitor(&dir, NOBODY)] {
        assert_eq!(h.there().await, [one("luna-2", 1, true)]);
        assert_eq!(h.characters.sheet("luna-2").await.unwrap(), LUNA);
    }
    let h = visitor(&dir, &server.base_url());
    h.characters.remove("luna-2").await.unwrap();
    let failed = h.characters.get("luna-2").await;
    assert_eq!(code(failed), ErrorCode::CharacterFailed);
}

/// S4: a server that says how long the new sheet is and goes away half way, one that has another
/// sheet and one that does not have it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cut_download_keeps_the_old_one() {
    let server = MockServer::start_async().await;
    let _list = serve(&server, "/gallery.json", FIRST);
    let _sheets = sheets(&server);
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    h.characters.get("xolo-1").await.unwrap();

    let long = XOLO_2.len();
    let mut other = XOLO_2.to_vec();
    other[long / 2] ^= 1;
    for (sheet, why) in [
        (Some((long, &XOLO_2[..long / 2])), "unreachable"),
        (Some((long, other.as_slice())), "untrusted"),
        (Some((LUNA.len(), LUNA)), "unreachable"),
        (None, "unreachable"),
    ] {
        let answer = |path: &str| match path {
            "/gallery.json" => Some((NEWER.len(), NEWER.as_bytes().to_vec())),
            "/xolo-1/2.png" => sheet.map(|(long, sheet)| (long, sheet.to_vec())),
            other => panic!("{other} is not asked for"),
        };
        let gallery = rude_server(["/gallery.json", "/xolo-1/2.png"].map(answer).into());
        let h = visitor(&dir, &gallery);
        let failed = code(h.characters.get("xolo-1").await);
        let expected = match why {
            "untrusted" => ErrorCode::GalleryUntrusted,
            _ => ErrorCode::GalleryUnreachable,
        };
        assert_eq!(failed, expected);
        assert_eq!(h.there().await, [one("xolo-1", 1, false)]);
        assert_eq!(h.characters.sheet("xolo-1").await.unwrap(), XOLO);
        assert_eq!(
            h.files("characters"),
            ["gallery.json", "xolo-1.json", "xolo-1.png"]
        );
    }
}

/// S9: it is what people copy to report it. Where the tests run is in a home folder on Windows.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_detail_of_a_download_does_not_say_whose_it_is() {
    let server = MockServer::start_async().await;
    let _list = serve(&server, "/gallery.json", FIRST);
    let _sheets = sheets(&server);
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    // It can not be written there.
    let coming = h.root.join("characters").join("xolo-1.png.new");
    std::fs::create_dir_all(coming.join("in the way")).unwrap();
    let failed = h.characters.get("xolo-1").await.unwrap_err();
    assert_eq!(failed.code, ErrorCode::Unknown);
    let place = coming.to_string_lossy();
    let shown = format!("create {}: ", without_home(&place));
    assert!(failed.detail.starts_with(&shown), "{}", failed.detail);
    assert!(!cfg!(windows) || !shown.contains(&*place), "{shown}");
}

/// How long it says that something is, and what it sends of it. Nothing if it does not have it.
type Answer = Option<(usize, Vec<u8>)>;

/// Gives those answers in order, one to each question, and ends. Returns where it is.
fn rude_server(answers: Vec<Answer>) -> String {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for answer in answers {
            let (mut to, _) = server.accept().unwrap();
            assert!(to.read(&mut [0; 4096]).unwrap() > 0);
            let (status, (long, body)) = match answer {
                Some(answer) => ("200 OK", answer),
                None => ("404 Not Found", (0, Vec::new())),
            };
            let head =
                format!("HTTP/1.1 {status}\r\nContent-Length: {long}\r\nConnection: close\r\n\r\n");
            // Whoever asked may leave before the end.
            let _ = to.write_all(&[head.as_bytes(), &body].concat());
        }
    });
    url
}

/// S5: who signs the list is who has the key, and nobody else.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unsigned_list_is_refused() {
    let server = MockServer::start_async().await;
    let other = MockServer::start_async().await;
    let elsewhere = serve(&other, "/", FIRST);
    let file: Value = serde_json::from_str(FIRST).unwrap();
    let list = file["list"].as_str().unwrap();
    let altered = json!({
        "list": list.replace("Sakuori", "Mallory"), "signature": file["signature"],
    });
    let bare = json!({ "list": list });
    let empty = json!({ "list": list, "signature": "" });
    // Signed as it is, and with nothing wrong but how long it is.
    let large = format!("{FIRST}{}", " ".repeat(2 * 1024 * 1024));
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    for (what, body) in [
        ("another key", STRANGER.to_owned()),
        ("altered", altered.to_string()),
        ("bare", bare.to_string()),
        ("empty", empty.to_string()),
        ("alone", list.to_owned()),
        ("page", "<html>".to_owned()),
        ("large", large),
    ] {
        let answer = serve(&server, "/gallery.json", body);
        for failed in [
            h.characters.gallery().await.map(drop),
            h.characters.get("xolo-1").await.map(drop),
        ] {
            assert_eq!(code(failed), ErrorCode::GalleryUntrusted, "{what}");
        }
        assert_eq!(answer.calls(), 2, "{what}");
        answer.delete_async().await;
    }
    for (status, place) in [(404, None), (500, None), (302, Some(other.url("/")))] {
        let answer = server.mock(|when, then| {
            when.path("/gallery.json");
            let then = then.status(status);
            if let Some(place) = &place {
                then.header("Location", place);
            }
        });
        let failed = h.characters.gallery().await;
        assert_eq!(code(failed), ErrorCode::GalleryUnreachable, "{status}");
        answer.delete_async().await;
    }
    assert_eq!(elsewhere.calls(), 0);
    let alone = visitor(&dir, NOBODY).characters.gallery().await;
    assert_eq!(code(alone), ErrorCode::GalleryUnreachable);
    // Nothing of all that is remembered.
    assert!(h.files("characters").is_empty());

    // Without a key there is nobody to believe, so nobody is asked.
    let list = serve(&server, "/gallery.json", FIRST);
    let h = ymd(dir.path(), &server.base_url(), None);
    for failed in [
        h.characters.gallery().await.map(drop),
        h.characters.get("xolo-1").await.map(drop),
    ] {
        assert_eq!(code(failed), ErrorCode::GalleryUntrusted);
    }
    assert_eq!(list.calls(), 0);
}

/// S5: an old list, signed as it is, would bring back what was withdrawn.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_old_list_is_refused() {
    let server = MockServer::start_async().await;
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    let gallery = async |h: &Harness, list: &str| {
        let answer = serve(&server, "/gallery.json", list);
        let shown = h.characters.gallery().await;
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

/// S6: the limits of each number are in the tests of `list` and `data`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_senseless_list_is_refused() {
    let server = MockServer::start_async().await;
    let list = serve(&server, "/gallery.json", SENSELESS);
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    let Err(e) = h.characters.gallery().await else {
        panic!("it is taken");
    };
    assert_eq!(e.code, ErrorCode::GalleryUntrusted);
    assert!(e.detail.contains("a size"), "{}", e.detail);
    let failed = h.characters.get("xolo-1").await;
    assert_eq!(code(failed), ErrorCode::GalleryUntrusted);
    list.delete_async().await;
    // Its number does not count.
    let _list = serve(&server, "/gallery.json", NEWER);
    assert_eq!(h.offered().await, [("xolo-1".into(), 2, State::New)]);
}

/// S8
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_sheet_is_not_shown() {
    let server = MockServer::start_async().await;
    let _list = serve(&server, "/gallery.json", FIRST);
    let [_, _, sheet] = sheets(&server);
    let dir = tempfile::tempdir().unwrap();
    let h = visitor(&dir, &server.base_url());
    h.characters.get("luna-2").await.unwrap();
    let (sheet_file, data_file) = (
        h.root.join("characters/luna-2.png"),
        h.root.join("characters/luna-2.json"),
    );
    let data = std::fs::read_to_string(&data_file).unwrap();
    let mut altered = LUNA.to_vec();
    altered[LUNA.len() / 2] ^= 1;
    let changes = [
        (&sheet_file, altered),
        (&sheet_file, [LUNA, b"more"].concat()),
        (&sheet_file, vec![0; 3 * 1024 * 1024]),
        // One that is fine, of another character.
        (&sheet_file, XOLO.to_vec()),
        (&sheet_file, Vec::new()),
        (&data_file, b"{".to_vec()),
        (&data_file, data.replace("1130", "3").into_bytes()),
    ];
    for (i, (file, what)) in changes.into_iter().enumerate() {
        std::fs::write(file, what).unwrap();
        let failed = h.characters.sheet("luna-2").await;
        assert_eq!(code(failed), ErrorCode::CharacterFailed, "{i}");
        assert!(h.all().await.is_empty(), "{i}");
        // It can be downloaded again.
        assert_eq!(h.offered().await[1].2, State::New, "{i}");
        h.characters.get("luna-2").await.unwrap();
        assert_eq!(h.characters.sheet("luna-2").await.unwrap(), LUNA, "{i}");
    }
    assert_eq!(sheet.calls(), 1 + 7);
}

/// F5
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wrong_piece_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let h = painter(&dir);
    let folder = h.drawing("luna", "Luna");
    let shown = folder.to_string_lossy().into_owned();
    let error = |fields: Value| {
        let mut error = json!({ "type": "error", "kind": "character", "detail": "x" });
        let error_fields = error.as_object_mut().unwrap();
        error_fields.extend(fields.as_object().unwrap().clone());
        error.to_string()
    };
    for (fields, fault, piece) in [
        (json!({ "why": "missing" }), Fault::Missing, None),
        (json!({ "why": "format" }), Fault::Format, None),
        (json!({ "why": "size" }), Fault::Size, None),
        (
            json!({ "why": "empty", "piece": "head" }),
            Fault::Empty,
            Some(Piece::Head),
        ),
        (
            json!({ "why": "edge", "piece": "foreR" }),
            Fault::Edge,
            Some(Piece::ForeR),
        ),
        (json!({ "why": "outside" }), Fault::Outside, None),
        (json!({ "why": "data" }), Fault::Data, None),
        (json!({ "why": "text" }), Fault::Text, None),
        (
            json!({ "why": "point", "piece": "armL" }),
            Fault::Point,
            Some(Piece::ArmL),
        ),
        // A piece of a later version: what is wrong is known all the same.
        (json!({ "why": "edge", "piece": "tail" }), Fault::Edge, None),
    ] {
        h.does("character", &[READY, &error(fields), "exit 1"]);
        let expected = CharacterTrial {
            folder: shown.clone(),
            character: None,
            fault: Some(fault),
            piece,
        };
        let trial = h.characters.try_out(folder.clone()).await.unwrap();
        assert_eq!(trial, expected);
        // It is said to the window as it is in the protocol.
        let said = serde_json::to_value(&trial).unwrap();
        assert_eq!(said["fault"], serde_json::to_value(fault).unwrap());
        assert!(h.all().await.is_empty());
        // It is corrected and read again without asking which one it is.
        assert_eq!(h.characters.folder().as_ref(), Some(&folder));
    }
    h.does_as_usual("character");
    let trial = h.characters.try_out(folder.clone()).await.unwrap();
    assert_eq!((trial.fault, trial.piece), (None, None));
    let luna = trial.character.unwrap();
    assert_eq!(
        (luna.id.as_str(), luna.data.name.as_str()),
        ("mine", "Luna")
    );

    // What it does wrong is not of who draws, and they do not lose what they had.
    let senseless = error(json!({ "why": "ugly" }));
    let other = error(json!({ "kind": "font", "why": "edge" }));
    for lines in [
        &[READY, &senseless, "exit 1"][..],
        &[READY, &other, "exit 1"],
        &[READY, "exit 3"],
        &[READY, DONE],
        &[DONE],
        &["hello"],
        &[r#"{"type":"ready","protocol":2}"#, DONE],
    ] {
        h.does("character", lines);
        let failed = h.characters.try_out(folder.clone()).await;
        assert_eq!(code(failed), ErrorCode::CharacterFailed, "{lines:?}");
        assert_eq!(h.there().await, [one("mine", 1, false)]);
    }
    assert!(h.files("tmp").is_empty());
}

/// S2: whatever is in the folder, the program has a while and no more.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cleaning_that_hangs_ends() {
    let halfway = [READY, r#"{"type":"progress"}"#, "hang"];
    // Without a word, half way, and when it says that it is over.
    tokio::join!(
        it_ends("character", &["hang"]),
        it_ends("character", &halfway),
        it_ends("character", &[READY, "drawn", DONE, "hang"]),
        it_ends("template", &[READY, "paper", "hang"]),
    );
}

async fn it_ends(what: &str, lines: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    let h = painter(&dir);
    let folder = h.drawing("luna", "Luna");
    let pids = h.root.join("pids");
    let pid = format!("pid {}", pids.to_string_lossy());
    h.does(what, &[&[pid.as_str()], lines].concat());
    let (characters, place) = (Arc::clone(&h.characters), h.root.join("Dibujos"));
    let is_template = what == "template";
    let mut work = tokio::spawn(async move {
        match is_template {
            true => characters.template(place).await.err(),
            false => characters.try_out(folder).await.err(),
        }
    });
    begins(&mut work, &pids).await;
    h.env.time.notify_one();
    let failed = tokio::time::timeout(FOREVER, work).await;
    let failed = failed.expect("it goes on").unwrap().unwrap();
    assert_eq!(failed.code, ErrorCode::CharacterFailed, "{lines:?}");
    wait_for("it is closed", || !is_running(&pids)).await;
    // Nothing is left half done.
    assert!(h.files("tmp").is_empty() && h.opened().is_empty());
    assert_eq!(h.files("Dibujos"), ["luna"]);
    assert!(!h.characters.needs_karaoke());
}

/// S7: what somebody draws has the same limits, and nobody else sees it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_local_character_stays_here() {
    let server = MockServer::start_async().await;
    let (dir, asked) = (tempfile::tempdir().unwrap(), anything(&server));
    let h = visitor(&dir, &server.base_url());
    let folder = h.drawing("luna", "Luna");
    let trial = h.characters.try_out(folder.clone()).await.unwrap();
    let luna = trial.character.unwrap();
    assert_eq!((luna.author.as_str(), luna.version), ("Ana", 1));
    assert_eq!(h.all().await, [luna]);
    // The new sheet, and not the file of who draws.
    assert_eq!(h.characters.sheet("mine").await.unwrap(), XOLO);
    // Each time it is read it is another one, for the window to ask for its sheet again.
    h.characters.try_out(folder.clone()).await.unwrap();
    assert_eq!(h.there().await, [one("mine", 2, false)]);

    // It is only in memory.
    assert!(h.files("tmp").is_empty() && h.files("characters").is_empty());
    assert_eq!(names(&folder), ["character.json", "sheet.png"]);
    let sheet = std::fs::read_to_string(folder.join("sheet.png")).unwrap();
    assert_eq!(sheet, "a drawing");
    let report = h.characters.report("mine").await;
    assert_eq!(code(report), ErrorCode::CharacterFailed);
    assert!(h.opened().is_empty());

    // Not even sending it takes it out: a form is opened, with its data, and its sheet is shown.
    h.characters.send().await.unwrap();
    let opened = h.opened();
    let [page, file] = opened.as_slice() else {
        panic!("{opened:?}");
    };
    let form = "https://github.com/Sakuori/ymd-skins/issues/new?template=character.yml&";
    assert!(page.starts_with(form), "{page}");
    assert!(page.contains("&name=Luna&author=Ana&data=%7B"), "{page}");
    assert_eq!(Path::new(file), folder.join("sheet.png"));
    assert_eq!(asked.calls(), 0);

    // With the limits of the gallery. The program may not be the one that ymd knows, so what it leaves
    // is looked at too.
    let made = h.root.join("made");
    std::fs::create_dir(&made).unwrap();
    let copies = format!("copy {}", made.to_string_lossy());
    h.does("character", &[READY, &copies, DONE]);
    let data = include_str!("fixtures/gallery/character.json");
    let mut data: Value = serde_json::from_str(data).unwrap();
    (data["author"], data["license"]) = ("Ana".into(), "CC-BY-4.0".into());
    let mut short = data.clone();
    short["tall"] = 3.into();
    let (data, short) = (data.to_string(), short.to_string());
    let long = data.clone() + &" ".repeat(64 * 1024);
    let huge = vec![0; 1024 * 1024 + 1];
    let failed = Err(ErrorCode::CharacterFailed);
    for (what, data, sheet, expected) in [
        ("as it should be", &data, XOLO, Ok(None)),
        ("too short", &short, XOLO, failed),
        ("too much to read", &long, XOLO, failed),
        ("not a picture", &data, b"<svg onload=\"a\"/>", failed),
        ("too large", &data, &huge, Ok(Some(Fault::Size))),
    ] {
        std::fs::write(made.join("character.json"), data).unwrap();
        std::fs::write(made.join("sheet.png"), sheet).unwrap();
        let trial = h.characters.try_out(folder.clone()).await;
        let got = trial.map(|trial| trial.fault).map_err(|e| e.code);
        assert_eq!(got, expected, "{what}");
    }

    h.characters.remove("mine").await.unwrap();
    assert!(h.all().await.is_empty() && h.characters.folder().is_none());
    assert_eq!(names(&folder), ["character.json", "sheet.png"]);
    assert!(visitor(&dir, NOBODY).all().await.is_empty());
}

/// One that is wrong does not get to the form, not even if it was fine a moment ago.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_what_is_right_is_sent() {
    let dir = tempfile::tempdir().unwrap();
    let h = painter(&dir);
    assert_eq!(code(h.characters.send().await), ErrorCode::CharacterFailed);
    let folder = h.drawing("luna", "Luna");
    h.characters.try_out(folder.clone()).await.unwrap();
    std::fs::remove_file(folder.join("sheet.png")).unwrap();
    assert_eq!(code(h.characters.send().await), ErrorCode::CharacterFailed);
    assert!(h.all().await.is_empty());
    // Somebody changed it after the program read it, and now there is too much to read.
    std::fs::write(folder.join("sheet.png"), "a drawing").unwrap();
    let written = std::fs::read_to_string(folder.join("character.json")).unwrap();
    std::fs::write(
        folder.join("character.json"),
        written + &" ".repeat(8 * 1024),
    )
    .unwrap();
    assert_eq!(code(h.characters.send().await), ErrorCode::CharacterFailed);
    assert!(h.opened().is_empty());
    // Its data do not fit in an address.
    let written = json!({
        "name": "Luna", "author": "Ana", "license": "CC-BY-4.0", "notes": "ñ".repeat(1500),
    });
    std::fs::write(folder.join("character.json"), written.to_string()).unwrap();
    let Err(e) = h.characters.send().await else {
        panic!("it is sent");
    };
    assert!(e.detail.contains("too long"), "{}", e.detail);
    assert!(h.opened().is_empty());
    h.characters.report("xolo-1").await.unwrap();
    assert_eq!(
        h.opened(),
        ["https://github.com/Sakuori/ymd-skins/issues/new?template=report.yml&character=xolo-1"]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn who_draws_gets_a_folder_of_their_own() {
    let dir = tempfile::tempdir().unwrap();
    let h = painter(&dir);
    let place = h.root.join("Dibujos");
    let first = h.characters.template(place.clone()).await.unwrap();
    assert_eq!(first, place.join("Mi personaje"));
    let files = ["README.txt", "character.json", "guide.png", "sheet.png"];
    assert_eq!(names(&first), files);
    assert_eq!(h.opened(), [first.to_string_lossy()]);
    // It can be tried without looking for it.
    assert_eq!(h.characters.folder().as_ref(), Some(&first));
    h.characters.try_out(first.clone()).await.unwrap();

    // Another one never takes its place, nor that of the one that is being tried.
    *h.env.english.lock().unwrap() = true;
    let english = h.characters.template(place.clone()).await.unwrap();
    assert_eq!(english, place.join("My character"));
    let second = h.characters.template(place.clone()).await.unwrap();
    assert_eq!(second, place.join("My character 2"));
    assert_eq!(h.characters.folder().as_ref(), Some(&first));
    let [spanish, english] =
        [&first, &second].map(|folder| std::fs::read_to_string(folder.join("README.txt")).unwrap());
    assert!(spanish.contains("Pinta") && english.contains("Paint"));

    // Nothing is left of one that could not be made.
    let before = h.files("Dibujos");
    let disk = r#"{"type":"error","kind":"disk","detail":"x"}"#;
    h.does("template", &[READY, "paper", disk, "exit 1"]);
    let failed = h.characters.template(place.clone()).await;
    assert_eq!(code(failed), ErrorCode::DiskFull);
    let nowhere = h.characters.template(h.root.join("gone")).await;
    assert_eq!(code(nowhere), ErrorCode::CharacterFailed);
    *h.env.program.lock().unwrap() = Program::Missing;
    let failed = h.characters.template(place).await;
    assert_eq!(code(failed), ErrorCode::KaraokeMissing);
    let failed = h.characters.try_out(first).await;
    assert_eq!(code(failed), ErrorCode::KaraokeMissing);
    assert_eq!(h.files("Dibujos"), before);
}

/// The program is at work: nobody waits for it when ymd closes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_does_not_wait_for_who_draws() {
    let dir = tempfile::tempdir().unwrap();
    let h = painter(&dir);
    let folder = h.drawing("luna", "Luna");
    let pids = h.root.join("pids");
    let pid = format!("pid {}", pids.to_string_lossy());
    h.does("character", &[&pid, READY, "hang"]);
    let characters = Arc::clone(&h.characters);
    let mut trial = tokio::spawn(async move { characters.try_out(folder).await });
    begins(&mut trial, &pids).await;
    assert!(h.characters.needs_karaoke());
    assert_eq!(h.files("tmp").len(), 1);
    let work = h.characters.ids().into_iter().next().unwrap();
    assert_eq!(h.files("tmp"), [work.to_string()]);
    // Its time is never up, and it never ends by itself.
    h.characters.shutdown().await;
    let ended = tokio::time::timeout(FOREVER, trial).await;
    assert!(ended.expect("it goes on").unwrap().is_err());
    wait_for("it is closed", || !is_running(&pids)).await;
    assert!(h.files("tmp").is_empty() && h.characters.ids().is_empty());
}

/// With the program itself: what it leaves is what ymd takes, up to its own limits.
///
/// `YMD_TEST_KARAOKE=/path/to/ymd-karaoke cargo test -p ymd-core --features test-support --test characters -- --ignored`
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs YMD_TEST_KARAOKE"]
async fn the_real_program_and_ymd_agree() {
    let Some(program) = std::env::var_os("YMD_TEST_KARAOKE").map(PathBuf::from) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let h = ymd(dir.path(), NOBODY, None);
    *h.env.program.lock().unwrap() = Program::Ready(program);
    let folder = h.characters.template(h.root.join("Dibujos")).await;
    let folder = folder.unwrap();
    let files = ["README.txt", "character.json", "guide.png", "sheet.png"];
    assert_eq!(names(&folder), files);
    // It has no name yet.
    let trial = h.characters.try_out(folder.clone()).await.unwrap();
    assert_eq!((trial.fault, trial.piece), (Some(Fault::Text), None));

    let blank: Value =
        serde_json::from_slice(&std::fs::read(folder.join("character.json")).unwrap()).unwrap();
    let long = "ñ".repeat(40);
    let write = |name: &str, eye: Value, points: Value| {
        let mut data = blank.clone();
        (data["name"], data["author"]) = (name.into(), "Ana".into());
        (data["face"]["eye"], data["points"]) = (eye, points);
        std::fs::write(folder.join("character.json"), data.to_string()).unwrap();
    };
    let paint = |cells: &[Cell]| {
        let sheet = painted(cells);
        // Otherwise it is refused for what it weighs.
        assert!(sheet.len() <= 4 * 1024 * 1024, "{}", sheet.len());
        std::fs::write(folder.join("sheet.png"), sheet).unwrap();
    };
    let small = CELLS.map(|(x, y, w, h)| (x + 100, y + 50, w - 200, h - 100));
    let whole = CELLS.map(|(x, y, w, h)| (x + 1, y + 1, w - 2, h - 2));
    let shortest = json!({
        "eyes": [[0, 0], [639, 0]], "mouth": [0, 639], "neck": [640, 0],
        "shoulderL": [640, 0], "shoulderR": [1151, 639], "hipL": [640, 639], "hipR": [1151, 0],
        "elbow": [140, 835], "floor": [1152, 309], "mic": [1000, 1024],
    });
    let longest = json!({
        "eyes": [[639, 639], [0, 639]], "mouth": [639, 0], "neck": [1151, 639],
        "elbow": [260, 975], "floor": [1599, 601], "mic": [1000, 802],
    });
    for (cells, eye, points) in [
        (&small[..6], json!([19, 27]), json!({})),
        (&small[..], json!([8, 8]), shortest),
        (&whole[..], json!([40, 50]), longest),
    ] {
        write(&long, eye.clone(), points);
        paint(cells);
        let started = Instant::now();
        let trial = h.characters.try_out(folder.clone()).await.unwrap();
        let took = started.elapsed();
        assert!(took < LIMIT, "{took:?}");
        assert_eq!((trial.fault, trial.piece), (None, None), "{eye}");
        let character = trial.character.unwrap();
        assert_eq!(character.license, "CC-BY-4.0");
        assert_eq!(character.data.name, long);
        assert_eq!(
            json!(character.data.face.eye),
            json!({ "w": eye[0].as_f64(), "h": eye[1].as_f64() })
        );
        assert_eq!(character.data.pieces.arm_l.flip, cells.len() == 6);
        let sheet = h.characters.sheet("mine").await.unwrap();
        eprintln!("{eye}: {took:?}, a sheet of {} bytes", sheet.len());
        h.characters.send().await.unwrap();
    }
    let opened = h.opened();
    assert!(opened.iter().all(|one| one.len() <= 6000), "{opened:?}");

    // They agree on what a name is.
    paint(&small);
    for (name, is_fine) in [
        (" Ana  López ", true),
        ("می\u{200c}خواهم", true),
        ("葛\u{e0100}城", true),
        ("👩🏽\u{200d}🎤 ❤\u{fe0f}", true),
        ("Ana\u{3164}", false),
        ("\u{2800}", false),
        ("Ana\u{e0041}", false),
        ("Ana\u{200d}", false),
        ("歌\u{180b}", false),
    ] {
        write(name, json!([19, 27]), json!({}));
        let trial = h.characters.try_out(folder.clone()).await.unwrap();
        assert_eq!(trial.fault.is_none(), is_fine, "{name:?}");
        let shown = trial.character.map(|one| one.data.name);
        assert_eq!(shown.as_deref(), is_fine.then(|| name.trim()));
    }

    write("Ana", json!([19, 27]), json!({}));
    let mut wrong = small;
    wrong[0].0 = 0;
    paint(&wrong);
    let trial = h.characters.try_out(folder.clone()).await.unwrap();
    let head = (Some(Fault::Edge), Some(Piece::Head));
    assert_eq!((trial.fault, trial.piece), head);
    paint(&small[..5]);
    let trial = h.characters.try_out(folder.clone()).await.unwrap();
    let forearm = (Some(Fault::Empty), Some(Piece::ForeL));
    assert_eq!((trial.fault, trial.piece), forearm);
    assert!(h.files("tmp").is_empty());
}

/// With a gallery that `Sakuori/ymd-skins` made: its `gallery.json`, `gallery.pub` and `<id>.png`.
///
/// `YMD_TEST_GALLERY=/path/to/it cargo test -p ymd-core --features test-support --test characters -- --ignored`
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs YMD_TEST_GALLERY"]
async fn a_real_gallery_is_understood() {
    let Some(gallery) = std::env::var_os("YMD_TEST_GALLERY").map(PathBuf::from) else {
        return;
    };
    let read = |name: &str| std::fs::read(gallery.join(name)).unwrap();
    let key = String::from_utf8(read("gallery.pub")).unwrap();
    let server = MockServer::start_async().await;
    let _list = serve(&server, "/gallery.json", read("gallery.json"));
    let dir = tempfile::tempdir().unwrap();
    let key = key.lines().nth(1);
    let h = ymd(dir.path(), &server.base_url(), key);
    let offered = h.offered().await;
    assert!(!offered.is_empty());
    for (id, version, _) in &offered {
        let sheet = read(&format!("{id}.png"));
        let _sheet = serve(&server, &format!("/{id}/{version}.png"), &sheet);
        h.characters.get(id).await.unwrap();
        assert_eq!(h.characters.sheet(id).await.unwrap(), sheet);
        eprintln!("{id}, version {version}: {} bytes", sheet.len());
    }
    assert_eq!(h.all().await.len(), offered.len());
    let again = h.offered().await;
    assert!(again.iter().all(|(.., state)| *state == State::Here));
}

/// Where it begins, and how wide and how tall it is.
type Cell = (usize, usize, usize, usize);
/// Those of the template: the head, the torso, the right leg and arm, the forearms, and the two that
/// can be empty.
const CELLS: [Cell; 8] = [
    (0, 0, 640, 640),
    (640, 0, 512, 640),
    (1152, 0, 448, 640),
    (0, 640, 400, 640),
    (800, 640, 400, 640),
    (1200, 640, 400, 640),
    (1600, 0, 448, 640),
    (400, 640, 400, 640),
];

/// A sheet with those places full of dots of any color, which is what weighs the most.
fn painted(places: &[Cell]) -> Vec<u8> {
    let (wide, high) = (2048, 1280);
    let mut rows = vec![0; (wide * 4 + 1) * high];
    let mut dot = 1_u32;
    for &(x, y, w, h) in places {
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
    let sides = [2048_u32, 1280].map(u32::to_be_bytes).concat();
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
