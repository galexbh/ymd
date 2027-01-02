//! A whole ymd for somebody of a room: its catalog, its Karaoke with the programs that make believe
//! (`tests/support/karaoke.rs`) and its rooms, in a folder of its own.

use super::folder;
use super::server::{Server, KEY};
use pretty_assertions::assert_eq;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use ymd_core::addon::program::Limits;
use ymd_core::addon::Later;
use ymd_core::deps::karaoke::Karaoke as Program;
use ymd_core::deps::separator::{self, Separator};
use ymd_core::deps::transcriber::Transcriber;
use ymd_core::deps::Tools;
use ymd_core::history::songs::{Lyrics, Song};
use ymd_core::history::History;
use ymd_core::karaoke::{self, Karaoke, KaraokeEnv};
use ymd_core::model::{
    CmdResult, HistoryQuery, Job, JobId, JobStage, KaraokePrep, LyricLine, LyricWord, LyricsMarks,
    LyricsSource, Room, RoomCopy, RoomMe, RoomPhase, RoomSingRequest, RoomTurnState, Settings,
    SingDifficulty, SingOrder, SingPhase, SingState, SingVoice, SoundCheck,
};
use ymd_core::paths::exe_name;
use ymd_core::rooms::invite::ServerName;
use ymd_core::rooms::link::Patience;
use ymd_core::rooms::{Host, Rooms, RoomsEnv};
use ymd_core::ytdlp::progress::SavedFile;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-ytdlp");
/// How long the song of the tests is. Sung [`FAST`], it takes a few seconds.
pub const MS: u64 = 60_000;
pub const FAST: &str = "performs 2000";
pub const SITE: &str = "Youtube";
pub const VIDEO: &str = "SkVqJ1SGeL0";

/// What the window was told, in order.
#[derive(Clone)]
pub enum Told {
    Room(Room),
    Sing(SingState),
    Voice(SingVoice),
}

pub struct Env {
    pub root: PathBuf,
    ffmpeg: PathBuf,
    settings: Arc<Settings>,
    history: History,
    /// Where every server is.
    origin: String,
    pub told: Mutex<Vec<Told>>,
    /// What was asked to be downloaded.
    pub downloads: Mutex<Vec<(JobId, String)>>,
    rooms: OnceLock<std::sync::Weak<Rooms>>,
    /// The real program and what it is told for nothing to sound, in the place of the fake one.
    pub real: OnceLock<Real>,
}

pub struct Real {
    pub karaoke: PathBuf,
    /// What the microphone hears.
    pub voice: PathBuf,
}

impl Env {
    fn rooms(&self) -> Option<Arc<Rooms>> {
        self.rooms.get()?.upgrade()
    }
    fn tell(&self, told: Told) {
        self.told.lock().unwrap().push(told);
    }
}

impl KaraokeEnv for Env {
    fn settings(&self) -> Arc<Settings> {
        Arc::clone(&self.settings)
    }
    fn tools(&self) -> Later<'_, Tools> {
        Box::pin(async {
            Tools {
                ytdlp: Some(FAKE.into()),
                ffmpeg_dir: Some(self.ffmpeg.clone()),
                ..Tools::default()
            }
        })
    }
    fn karaoke(&self) -> Later<'_, Program> {
        let fake = || self.root.join("bin").join(exe_name("ymd-karaoke"));
        let exe = self
            .real
            .get()
            .map_or_else(fake, |real| real.karaoke.clone());
        Box::pin(async { Program::Ready(exe) })
    }
    fn separator(&self) -> Later<'_, Separator> {
        let exe = self.root.join("bin").join(exe_name("ymd-separate"));
        Box::pin(async {
            Separator::Ready(separator::Engine {
                exe,
                fast: "pequeño.onnx".into(),
                best: None,
            })
        })
    }
    /// Nobody has it: the words are those of the host.
    fn transcriber(&self) -> Later<'_, Transcriber> {
        Box::pin(async { Transcriber::Missing })
    }
    fn auth_args(&self) -> Vec<String> {
        vec![]
    }
    fn tmp_dir(&self) -> PathBuf {
        self.root.join("tmp")
    }
    fn songs_dir(&self) -> PathBuf {
        self.root.join("karaoke")
    }
    fn history(&self) -> &History {
        &self.history
    }
    // As `app::Core` does.
    fn prep(&self, prep: &KaraokePrep) {
        if let Some(rooms) = self.rooms() {
            rooms.prep(prep);
        }
    }
    fn songs_changed(&self) {
        if let Some(rooms) = self.rooms() {
            rooms.songs_changed();
        }
    }
    fn sing(&self, state: &SingState) {
        self.tell(Told::Sing(state.clone()));
    }
    fn voice(&self, voice: &SingVoice) {
        self.tell(Told::Voice(*voice));
    }
    fn check(&self, _: &SoundCheck) {}
    fn pretend(&self) -> Vec<OsString> {
        let mut pretend = self.pretend_to_hear();
        if let Some(real) = self.real.get() {
            pretend.extend(["--microphone-file".into(), real.voice.clone().into()]);
        }
        pretend
    }
    fn pretend_to_hear(&self) -> Vec<OsString> {
        let silent = || ["--output", "silent"].map(OsString::from).to_vec();
        self.real.get().map_or_else(Vec::new, |_| silent())
    }
}

impl RoomsEnv for Env {
    fn host(&self) -> Later<'_, CmdResult<Host>> {
        let server = ServerName::parse("ymd-rooms.ana.workers.dev").unwrap();
        let key = KEY.to_owned();
        Box::pin(async { Ok(Host { server, key }) })
    }
    fn origin(&self, _: &ServerName) -> String {
        self.origin.clone()
    }
    fn history(&self) -> &History {
        &self.history
    }
    fn songs_dir(&self) -> PathBuf {
        self.root.join("karaoke")
    }
    fn download<'a>(&'a self, url: &'a str) -> Later<'a, CmdResult<JobId>> {
        let id = JobId::new_v4();
        self.downloads.lock().unwrap().push((id, url.to_owned()));
        Box::pin(async move { Ok(id) })
    }
    fn changed(&self, room: &Room) {
        self.tell(Told::Room(room.clone()));
    }
}

pub struct Ymd {
    pub env: Arc<Env>,
    pub karaoke: Arc<Karaoke>,
    pub rooms: Arc<Rooms>,
    pub name: &'static str,
    /// To know when it has a door. Nobody can ask that to the real one.
    server: Option<Server>,
}

/// What a test leaves under way has the database open too.
impl Drop for Ymd {
    fn drop(&mut self) {
        let closed = async {
            self.rooms.shutdown().await;
            self.karaoke.shutdown().await;
            // The rooms have it too.
            while Arc::strong_count(&self.karaoke) > 2 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        let closed = tokio::time::timeout(Duration::from_secs(20), closed);
        let ended =
            tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(closed));
        assert!(ended.is_ok() || std::thread::panicking(), "it does not end");
    }
}

/// Nobody waits as long as with the real server.
pub fn hurry() -> Patience {
    Patience {
        connect: Duration::from_secs(10),
        heartbeat: Duration::from_millis(500),
        // Longer than what Windows takes to look at a program that it had not seen.
        silence: Duration::from_secs(10),
        sung_silence: Duration::from_secs(10),
        sung_quiet: Duration::from_secs(5),
        wait: Duration::from_millis(50),
        longest_wait: Duration::from_millis(200),
        lost: Duration::from_secs(5),
        goodbye: Duration::from_secs(2),
    }
}

/// How loud the music of the song is, ten times a second, when it begins `later` milliseconds after
/// that of the first copy. Another `version` is another song.
pub fn loudness(version: u64, later: usize, ms: u64) -> Vec<f64> {
    let mut dice = version;
    let mut roll = || {
        // SplitMix64.
        dice = dice.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = dice;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    };
    // Each hundredth of a second: hits that fade away.
    let mut hit = 0.0;
    let music = (0..ms / 10).map(|n| {
        if n % 27 == 0 {
            hit = roll();
        }
        hit *= 0.97;
        hit
    });
    let fine: Vec<f64> = std::iter::repeat_n(0.0, later / 10).chain(music).collect();
    let tenths = fine.chunks(10).map(|t| t.iter().sum::<f64>() / 10.0);
    tenths.map(|l| (l * 100.0).round() / 100.0).collect()
}

/// The words of the song: a line every two seconds, one word for each note.
pub fn lines(later: u64) -> Vec<LyricLine> {
    let word = |text: &str, start: u64| LyricWord {
        text: text.into(),
        start: start + later,
        end: start + later + 400,
    };
    let lines = (1000..MS - 2000).step_by(2000).map(|start| {
        let words = vec![
            word("Ya", start),
            word("no", start + 500),
            word("quiero", start + 1000),
        ];
        LyricLine {
            start: words[0].start,
            end: words[2].end,
            words,
            sure: true,
        }
    });
    lines.collect()
}

/// What the original voice sings.
pub fn notes(later: u64) -> Vec<(u64, u64, f64)> {
    let starts = (1000..MS - 500).step_by(500);
    let notes = starts.map(|at| (at + later, at + later + 400, 57.1));
    notes.collect()
}

impl Ymd {
    pub fn new(name: &'static str, server: &Server) -> Self {
        Self::with_patience(name, server, hurry())
    }

    pub fn with_patience(name: &'static str, server: &Server, patience: Patience) -> Self {
        Self::at(name, server.origin(), Some(server.clone()), patience)
    }

    pub fn at(
        name: &'static str,
        origin: String,
        server: Option<Server>,
        patience: Patience,
    ) -> Self {
        let root = folder::new();
        for name in ["tmp", "Música", "bin", "karaoke"] {
            std::fs::create_dir(root.join(name)).unwrap();
        }
        for name in ["ymd-separate", "ymd-karaoke", "ffmpeg", "ffprobe"] {
            let exe = root.join("bin").join(exe_name(name));
            // Windows looks at every program that is new, and a copy is a new one.
            if std::fs::hard_link(FAKE, &exe).is_err() {
                std::fs::copy(FAKE, &exe).unwrap();
            }
        }
        let env = Arc::new(Env {
            ffmpeg: root.join("bin"),
            settings: Arc::new(ymd_core::settings::defaults(&root, &root)),
            history: History::open(&root.join("history.sqlite3")).unwrap(),
            root,
            origin,
            told: Mutex::default(),
            downloads: Mutex::default(),
            rooms: OnceLock::new(),
            real: OnceLock::new(),
        });
        let calm = Limits {
            ready: Duration::from_secs(20),
            quiet: Duration::from_secs(20),
        };
        let programs = karaoke::Patience {
            prepare: calm,
            sing: calm,
        };
        let turn = Arc::new(Semaphore::new(1));
        let karaoke = Karaoke::with_patience(env.clone(), turn, programs);
        let rooms = Rooms::with_patience(env.clone(), Arc::clone(&karaoke), patience);
        assert!(env.rooms.set(Arc::downgrade(&rooms)).is_ok());
        let ymd = Self {
            env,
            karaoke,
            rooms,
            name,
            server,
        };
        ymd.does("sing", FAST);
        ymd
    }

    /// What one of the programs does from now on.
    pub fn does(&self, name: &str, script: &str) {
        std::fs::write(self.env.root.join("bin").join(name), script).unwrap();
    }

    /// The lines that a program left next to it.
    pub fn noted(&self, name: &str) -> Vec<Value> {
        let text = std::fs::read_to_string(self.env.root.join("bin").join(name));
        let text = text.unwrap_or_default();
        text.lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    pub fn path(&self, name: &str) -> String {
        self.env.root.join(name).to_string_lossy().into_owned()
    }

    pub fn me(&self) -> RoomMe {
        RoomMe {
            name: self.name.into(),
            character: None,
        }
    }

    // ───────────── The catalog ─────────────

    /// How a download of the song goes.
    pub fn job(&self, id: JobId, seq: u64, stage: JobStage) -> Job {
        let progress = if stage == JobStage::Done { 1.0 } else { 0.5 };
        serde_json::from_value(json!({
            "id": id, "seq": seq, "url": "https://a.example/", "title": "Una canción",
            "thumbnail": null, "presetId": "mp3-320", "kind": "audio", "stage": stage,
            "progress": progress, "downloadedBytes": null, "totalBytes": null, "speed": null,
            "eta": null, "outputDir": self.env.root, "filepath": null, "error": null,
            "playlistIndex": null, "playlistCount": null, "createdAt": "2026-12-29T10:00:00Z",
            "finishedAt": null, "clip": null,
        }))
        .unwrap()
    }

    /// The song is in the catalog, as a download of the site left it.
    pub fn saves(&self, id: JobId, seq: u64) -> i64 {
        let path = self.env.root.join("Música").join("Una canción.mp3");
        std::fs::write(&path, "60.02 s\n").unwrap();
        let job = self.job(id, seq, JobStage::Done);
        let file = SavedFile {
            path: path.to_string_lossy().into_owned(),
            site: Some(SITE.into()),
            video_id: Some(VIDEO.into()),
            title: None,
            url: None,
            thumbnail: None,
        };
        let preset = &self.env.settings.presets[0];
        self.env.history.record(&job, preset, &file).unwrap();
        let all = HistoryQuery {
            search: None,
            kind: None,
            album: None,
            limit: 10,
            offset: 0,
        };
        self.env.history.query(&all).unwrap().items[0].id
    }

    /// The song is prepared too. This copy begins `later` than that of the others.
    pub fn has(&self, version: u64, later: u16) -> i64 {
        let later = u64::from(later);
        let (folder, place) = self.folder();
        for track in ["voice.opus", "instrumental.opus"] {
            std::fs::write(place.join(track), "the sound of the song").unwrap();
        }
        let (ms, notes) = (MS + later, notes(later));
        let sung = |at: u64| {
            notes
                .iter()
                .find(|(from, to, _)| (*from..*to).contains(&at))
        };
        let moments = || (0..ms / 10).map(|n| sung(n * 10));
        let pitch: Vec<_> = moments().map(|note| note.map(|note| note.2)).collect();
        let sure: Vec<_> = moments()
            .map(|n| if n.is_some() { 93 } else { 0 })
            .collect();
        let sheet = json!({
            "version": 1, "ms": ms, "notes": notes, "melody": { "pitch": pitch, "sure": sure },
            "loudness": loudness(version, usize::try_from(later).unwrap(), MS),
        });
        std::fs::write(place.join("song.json"), sheet.to_string()).unwrap();
        self.keeps(folder, ms, lines(later))
    }

    /// Somewhere to put a song.
    pub fn folder(&self) -> (JobId, PathBuf) {
        let folder = JobId::new_v4();
        let place = self.env.root.join("karaoke").join(folder.to_string());
        std::fs::create_dir(&place).unwrap();
        (folder, place)
    }

    /// The song in a folder is that of the catalog, with these words.
    pub fn keeps(&self, folder: JobId, ms: u64, lines: Vec<LyricLine>) -> i64 {
        let item = self.saves(JobId::new_v4(), 1);
        let song = Song {
            folder,
            ms,
            has_voice: true,
            lyrics: Lyrics {
                source: LyricsSource::Pasted,
                marks: LyricsMarks::Words,
                reviewed: true,
                lines,
            },
        };
        assert!(self.env.history.save_song(item, &song).unwrap());
        item
    }

    /// What it prepares from now on is that song.
    pub fn prepares(&self, version: u64, later: usize) {
        let ready = r#"{"type":"ready","protocol":1,"total":10}"#;
        let done = r#"{"type":"done"}"#;
        self.does("separate", &format!("{ready}\ntracks\n{done}"));
        let loudness = serde_json::to_string(&loudness(version, later, MS)).unwrap();
        self.does("loudness", &loudness);
        let ms = MS + later as u64;
        let half = r#"{"type":"progress","done":5,"total":10}"#;
        self.does("prepare", &format!("{ready}\n{half}\nsong {ms}\n{done}"));
    }

    // ───────────── The room ─────────────

    pub fn room(&self) -> Room {
        self.rooms.room().expect("there is a room")
    }

    /// The room as the window has it: what it was given when it came in, and then what it was told.
    fn shown(&self) -> Room {
        let room = self.room();
        let told = self.env.told.lock().unwrap();
        let last = told.iter().rev().find_map(|told| match told {
            Told::Room(told) if told.room_id == room.room_id => Some(told.clone()),
            _ => None,
        });
        last.unwrap_or(room)
    }

    /// Waits for the window to see a room like that, and gives it.
    pub async fn until(&self, what: &str, is: impl Fn(&Room) -> bool) -> Room {
        let started = Instant::now();
        loop {
            let room = self.shown();
            if is(&room) {
                return room;
            }
            let waited = started.elapsed();
            assert!(
                waited < Duration::from_secs(60),
                "{}: {what}, {}\n{:?}",
                self.name,
                serde_json::to_string(&room).unwrap(),
                self.states(|_| true).pop(),
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    pub async fn is_in(&self) -> Room {
        self.until("in", |room| room.phase == RoomPhase::In).await
    }

    /// Until everybody here has the same song as the host.
    pub async fn is_ready(&self, people: usize) -> Room {
        let ready = |room: &Room| {
            let mut copies = room.people.iter().map(|person| person.copy);
            room.people.len() == people && copies.all(|copy| copy == RoomCopy::Ready)
        };
        self.until("everybody has the song", ready).await
    }

    /// Opens a room and gives its invitation.
    pub async fn opens(&self) -> String {
        let doors = || {
            let passed = self.server.as_ref().map(Server::passed);
            let passed = passed.unwrap_or_default().into_iter();
            passed
                .filter_map(|passed| passed.text)
                .filter(|text| text.contains("\"open\""))
                .count()
        };
        let before = doors();
        let room = self.rooms.open(self.me()).await.unwrap();
        // The invitation is good once the server has its door.
        while self.server.is_some() && doors() == before {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        assert_eq!((room.phase, room.me, room.host), (RoomPhase::In, 0, true));
        room.invitation.expect("the host has it")
    }

    // ───────────── Singing ─────────────

    /// Opens the song of its turn, in pause.
    pub async fn begins(&self) -> CmdResult<SingState> {
        self.begins_with(true).await
    }

    /// The same, with the noise taken out of their voice or with it.
    pub async fn begins_with(&self, clean: bool) -> CmdResult<SingState> {
        let request = RoomSingRequest {
            music: 0.8,
            voice: 0.0,
            microphone: None,
            delay: 0,
            clean,
        };
        self.rooms.sing(request).await
    }

    /// Begins its turn, and plays it.
    pub async fn sings(&self) -> SingState {
        let song = self.begins().await.unwrap();
        assert!(!song.remote);
        self.sung(&song, SingPhase::Paused).await;
        self.order(&song, SingOrder::Play { microphone: true });
        song
    }

    pub fn order(&self, song: &SingState, order: SingOrder) -> bool {
        self.karaoke.order(&song.run_id, order).unwrap()
    }

    pub fn told(&self) -> Vec<Told> {
        self.env.told.lock().unwrap().clone()
    }

    pub fn states(&self, of: impl Fn(&SingState) -> bool) -> Vec<SingState> {
        let told = self.told().into_iter().filter_map(|told| match told {
            Told::Sing(state) => Some(state),
            _ => None,
        });
        told.filter(of).collect()
    }

    pub async fn sung(&self, song: &SingState, phase: SingPhase) -> SingState {
        let its = |state: &SingState| state.run_id == song.run_id;
        self.sees(|state| its(state) && state.phase == phase).await
    }

    /// Waits until the window is told that, of what is sung here or somewhere else.
    pub async fn sees(&self, is: impl Fn(&SingState) -> bool) -> SingState {
        let started = Instant::now();
        loop {
            if let Some(state) = self.states(&is).pop() {
                return state;
            }
            let waited = started.elapsed();
            assert!(
                waited < Duration::from_secs(60),
                "{}: {:?}",
                self.name,
                self.states(|_| true).pop()
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    pub async fn hears(&self) -> SingState {
        self.sees(|state| state.remote && state.phase == SingPhase::Playing)
            .await
    }
}

/// Everybody of `all` is in a room of the first one.
pub async fn together(all: &[&Ymd]) {
    let [host, guests @ ..] = all else {
        return;
    };
    let invitation = host.opens().await;
    for (n, guest) in guests.iter().enumerate() {
        let room = guest.rooms.join(&invitation, guest.me()).await.unwrap();
        assert_eq!(room.phase, RoomPhase::Waiting);
        let room = host.until("a knock", |room| !room.knocks.is_empty()).await;
        host.rooms.answer(room.knocks[0].call, true).unwrap();
        guest.is_in().await;
        host.until("they are in", |room| room.people.len() == n + 2)
            .await;
    }
    for ymd in all {
        ymd.until("everybody", |room| room.people.len() == all.len())
            .await;
    }
}

/// They begin, with these turns.
pub async fn plays(all: &[&Ymd], who: &[u8]) {
    all[0].rooms.turns(who, SingDifficulty::Normal).unwrap();
    all[0].rooms.start().unwrap();
    for ymd in all {
        ymd.until("it begins", |room| {
            room.playing && room.turns.len() == who.len()
        })
        .await;
    }
}

/// The host chooses a song that everybody has.
pub async fn chooses(all: &[&Ymd], item: i64) {
    all[0].rooms.song(Some(item)).await.unwrap();
    for ymd in all {
        ymd.is_ready(all.len()).await;
    }
}

/// The points of a turn that ended like that, which are the same for everybody.
pub async fn done(all: &[&Ymd], place: usize, state: RoomTurnState) -> u32 {
    let mut points = Vec::new();
    for ymd in all {
        let is = |room: &Room| room.turns[place].state == state;
        let room = ymd.until("the turn is over", is).await;
        let score = room.turns[place].score.as_ref();
        points.push(score.map_or(0, |score| score.points));
    }
    assert!(points.iter().all(|p| *p == points[0]), "{points:?}");
    points[0]
}
