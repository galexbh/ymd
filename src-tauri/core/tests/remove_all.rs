//! Removing ymd (`docs/specs/desinstalar.md`), in folders of its own and with a keychain in memory.
#![cfg(feature = "test-support")]

use pretty_assertions::assert_eq;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ymd_core::app::remove_all::{Kind, Outcome, Patience, Places, Removal};
use ymd_core::auth::vault::{MemoryVault, Vault};
use ymd_core::deps::manifest;
use ymd_core::history::History;
use ymd_core::lock;
use ymd_core::model::DepId;
use ymd_core::paths::exe_name;

#[path = "support/folder.rs"]
mod folder;

const NO_WAIT: Patience = Patience {
    open: Duration::ZERO,
    keychain: Duration::from_secs(30),
    files: Duration::ZERO,
};

const DONE: Outcome = Outcome::Done {
    keys_stay: false,
    something_stays: false,
};
const SOMETHING_STAYS: Outcome = Outcome::Done {
    keys_stay: false,
    something_stays: true,
};

/// A computer with ymd in it.
struct Computer {
    root: PathBuf,
    places: Places,
    vault: Arc<MemoryVault>,
    /// What the browsers were asked to forget.
    forgotten: Mutex<Vec<PathBuf>>,
}

impl Computer {
    fn new() -> Self {
        let root = folder::new();
        let places = Places {
            data: root.join("data").join("com.ymd.app"),
            config: root.join("config").join("com.ymd.app"),
            tools: root.join("local").join("ymd").join("bin"),
            window: vec![root.join("cache").join("com.ymd.app").join("EBWebView")],
            temp: Some(root.join("temp")),
        };
        let me = Self {
            root,
            places,
            vault: Arc::default(),
            forgotten: Mutex::default(),
        };
        for file in [
            "auth/cookies.txt",
            "auth/accounts.json",
            "download-archive.txt",
            "karaoke/1/vocals.ogg",
            "characters/xolo/body.png",
            "venues/beach/back.png",
            "extension/manifest.json",
            "native-messaging/com.ymd.cookies.json",
            "logs/ymd.2027-01-01.jsonl",
            "tmp/skip.txt",
        ] {
            write(&me.places.data.join(file));
        }
        write(
            &me.places
                .config
                .join("settings.json.bak-20270101-101112333"),
        );
        write(&me.places.window[0].join("Default").join("History"));
        write(&me.tools().join(exe_name("yt-dlp")));
        write(
            &me.root
                .join("temp/ymd-0.24.0-updater-abc123/ymd-0.24.0-installer.exe"),
        );
        for entry in [
            "cookie-jar-key",
            "telegram bot",
            "telegram app",
            "room server",
            "twitch.tv",
        ] {
            me.vault.set(entry, "secret").unwrap();
        }
        History::open(&me.places.data.join("history.sqlite3")).unwrap();
        me.choose(&me.root.join("Videos"), None);
        me
    }

    fn tools(&self) -> &Path {
        &self.places.tools
    }

    fn choose(&self, videos: &Path, tools: Option<&Path>) {
        let text = serde_json::json!({ "videoDir": videos, "audioDir": videos, "binDir": tools });
        fs::write(self.places.config.join("settings.json"), text.to_string()).unwrap();
    }

    fn remove_with(&self, keep_keys: bool, patience: Patience) -> Outcome {
        let removal = Removal {
            places: &self.places,
            vault: self.vault.clone(),
            forget_in_browsers: &|data: &Path| {
                self.forgotten.lock().unwrap().push(data.to_path_buf());
                Ok(())
            },
            keep_keys,
            patience,
        };
        removal.run()
    }

    fn remove(&self) -> Outcome {
        self.remove_with(false, NO_WAIT)
    }

    /// Every file there is, by its path from the root.
    fn files(&self) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let mut folders = vec![self.root.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let inside = path.strip_prefix(&self.root).unwrap();
                    found.insert(inside.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        found
    }

    fn there_are(&self, files: &[&str]) {
        let files: BTreeSet<String> = files.iter().map(ToString::to_string).collect();
        let mut found = self.files();
        if files.contains("data/com.ymd.app/history.sqlite3") {
            // With the files that SQLite keeps next to one that was read.
            found.retain(|name| !name.ends_with("-shm") && !name.ends_with("-wal"));
        }
        assert_eq!(found, files);
    }
}

fn write(file: &Path) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, b"x").unwrap();
}

fn note(folder: &Path, id: DepId, file: &str) {
    write(&folder.join(file));
    manifest::update(folder, |m| {
        let entry = m.deps.entry(manifest::key(id).into()).or_default();
        entry.files = vec![file.to_string()];
    })
    .unwrap();
}

#[test]
fn nothing_of_ymd_stays() {
    let pc = Computer::new();
    write(&pc.root.join("Videos/holidays.mp4"));
    assert_eq!(pc.remove(), DONE);
    pc.there_are(&["Videos/holidays.mp4"]);
    for folder in [&pc.places.data, &pc.places.config, &pc.places.tools] {
        assert!(!folder.exists(), "{}", folder.display());
    }
    assert!(!pc.root.join("cache/com.ymd.app").exists());
    assert!(pc.vault.list().unwrap().is_empty());
    let forgotten = pc.forgotten.lock().unwrap();
    assert_eq!(*forgotten, std::slice::from_ref(&pc.places.data));
}

#[test]
fn it_can_be_done_again() {
    let pc = Computer::new();
    assert_eq!(pc.remove(), DONE);
    assert_eq!(pc.remove(), DONE);
    pc.there_are(&[]);
    assert!(!pc.places.data.exists());
}

#[test]
fn downloads_inside_the_data_stay() {
    let pc = Computer::new();
    // Where ymd saves if the system has no folder of videos, and where nobody would think of.
    let videos = pc.places.data.join("karaoke");
    for file in ["Videos/a.mp4", "Music/b.mp3", "karaoke/c.mp4"] {
        write(&pc.places.data.join(file));
    }
    pc.choose(&videos, None);
    // Also the second time: what says that they are downloads stays with them.
    for _ in 0..2 {
        assert_eq!(pc.remove(), SOMETHING_STAYS);
        pc.there_are(&[
            "config/com.ymd.app/settings.json",
            "data/com.ymd.app/Music/b.mp3",
            "data/com.ymd.app/Videos/a.mp4",
            "data/com.ymd.app/history.sqlite3",
            "data/com.ymd.app/karaoke/1/vocals.ogg",
            "data/com.ymd.app/karaoke/c.mp4",
        ]);
    }
    assert!(pc.vault.list().unwrap().is_empty());
}

/// The folder of videos of the person leads to one of ymd.
#[test]
fn a_download_stays_by_any_of_its_names() {
    for to_the_drive in [false, true] {
        let pc = Computer::new();
        let (videos, data) = (pc.root.join("Videos"), &pc.places.data);
        if to_the_drive {
            // All of ymd is somewhere else, and the settings have the name it has there.
            let there = pc.root.join("another drive");
            fs::rename(data, &there).unwrap();
            link(&there, data);
            pc.choose(&there.join("karaoke"), None);
        } else {
            link(&data.join("karaoke"), &videos);
            pc.choose(&videos, None);
        }
        let video = data.join("karaoke/holidays.mp4");
        write(&video);
        for _ in 0..2 {
            assert_eq!(pc.remove(), SOMETHING_STAYS, "{to_the_drive}");
            assert!(video.is_file(), "{to_the_drive}");
        }
        assert!(!data.join("auth").exists());
    }
}

#[test]
fn settings_that_cannot_be_read_now_stop_it() {
    let pc = Computer::new();
    let hold = hold_reading(&pc.places.config.join("settings.json"));
    let before = pc.files();
    assert_eq!(pc.remove(), Outcome::Left(BTreeSet::from([Kind::Data])));
    let mut after = pc.files();
    after.remove("data/com.ymd.app/open.lock");
    assert_eq!(after, before);
    drop(hold);
    assert_eq!(pc.remove(), DONE);
}

#[test]
fn a_file_of_the_catalog_stays_wherever_it_is() {
    let pc = Computer::new();
    let file = pc.places.data.join("venues").join("mine.mp4");
    write(&file);
    let catalog = rusqlite::Connection::open(pc.places.data.join("history.sqlite3")).unwrap();
    catalog
        .execute(
            "INSERT INTO downloads (url, title, filepath, kind, preset_name, completed_at)
             VALUES ('https://example.com/1', 'mine', ?1, 'video', '1080p', '2027-01-01T00:00:00Z')",
            [file.to_str().unwrap()],
        )
        .unwrap();
    drop(catalog);
    assert_eq!(pc.remove(), SOMETHING_STAYS);
    pc.there_are(&[
        "config/com.ymd.app/settings.json",
        "data/com.ymd.app/history.sqlite3",
        "data/com.ymd.app/venues/beach/back.png",
        "data/com.ymd.app/venues/mine.mp4",
    ]);
}

#[test]
fn what_is_not_known_stays_and_is_told() {
    for place in [
        "data/com.ymd.app/notes.txt",
        "config/com.ymd.app/notes.txt",
        "local/ymd/bin/notes.txt",
    ] {
        let pc = Computer::new();
        write(&pc.root.join(place));
        assert_eq!(pc.remove(), SOMETHING_STAYS, "{place}");
        pc.there_are(&[place]);
    }
}

#[test]
fn former_folders_are_cleaned_too() {
    let pc = Computer::new();
    let [now, before] = ["tools", "old tools"].map(|name| pc.root.join(name));
    note(&now, DepId::Ffmpeg, "ffmpeg-of-ymd");
    note(&before, DepId::Node, "node-of-ymd");
    write(&before.join("node-of-mine"));
    pc.choose(&pc.root.join("Videos"), Some(&now));
    ymd_core::deps::former::note(&pc.places.config, &before, &now).unwrap();
    assert_eq!(pc.remove(), DONE);
    pc.there_are(&["old tools/node-of-mine"]);
    assert!(!now.exists());
}

#[test]
fn what_cannot_be_told_apart_or_reached_is_told() {
    let pc = Computer::new();
    let chosen = pc.root.join("tools");
    write(&chosen.join("ffmpeg.exe"));
    pc.choose(&pc.root.join("Videos"), Some(&chosen));
    assert_eq!(pc.remove(), SOMETHING_STAYS);
    pc.there_are(&["tools/ffmpeg.exe"]);

    let pc = Computer::new();
    let away = if cfg!(windows) {
        r"Q:\tools"
    } else {
        "/mnt/ymd-test-drive/tools"
    };
    if !Path::new(away).ancestors().last().unwrap().exists() || !cfg!(windows) {
        pc.choose(&pc.root.join("Videos"), Some(Path::new(away)));
        assert_eq!(pc.remove(), SOMETHING_STAYS);
        pc.there_are(&[]);
    }
}

/// Nobody will ever know what they said.
#[test]
fn damaged_notes_are_told() {
    for note in ["settings.json", "tool-folders.json"] {
        let pc = Computer::new();
        fs::write(pc.places.config.join(note), b"{").unwrap();
        assert_eq!(pc.remove(), SOMETHING_STAYS, "{note}");
        pc.there_are(&[]);
    }
}

/// Where the tools are is only forgotten once they are gone.
#[test]
fn a_tool_that_could_not_go_is_found_again() {
    for held in ["tools/ffmpeg-of-ymd", "old tools/node-of-ymd"] {
        let pc = Computer::new();
        let [now, before] = ["tools", "old tools"].map(|name| pc.root.join(name));
        note(&now, DepId::Ffmpeg, "ffmpeg-of-ymd");
        note(&before, DepId::Node, "node-of-ymd");
        pc.choose(&pc.root.join("Videos"), Some(&now));
        ymd_core::deps::former::note(&pc.places.config, &before, &now).unwrap();
        let file = pc.root.join(held);
        let hold = hold(&file);
        assert_eq!(pc.remove(), Outcome::Left(BTreeSet::from([Kind::Tools])));
        assert!(file.exists() && !pc.places.data.exists());
        drop(hold);
        assert_eq!(pc.remove(), DONE, "{held}");
        pc.there_are(&[]);
    }
}

#[test]
fn where_a_link_leads_only_what_was_written_down_goes() {
    let pc = Computer::new();
    let mine = pc.root.join("my tools");
    let ffmpeg = mine.join(exe_name("ffmpeg"));
    write(&ffmpeg);
    write(&mine.join("models").join("en-es").join("mine.bin"));
    fs::remove_dir_all(pc.tools()).unwrap();
    link(&mine, pc.tools());
    assert_eq!(pc.remove(), SOMETHING_STAYS);
    assert!(ffmpeg.is_file());

    note(&mine, DepId::Ytdlp, "yt-dlp-of-ymd");
    link(&mine.join("models"), &mine.join("ymd-translate-models-1"));
    assert_eq!(pc.remove(), SOMETHING_STAYS);
    pc.there_are(&[
        &format!("local/ymd/bin/{}", exe_name("ffmpeg")),
        "local/ymd/bin/models/en-es/mine.bin",
        &format!("my tools/{}", exe_name("ffmpeg")),
        "my tools/models/en-es/mine.bin",
    ]);
}

#[test]
fn nothing_goes_while_ymd_is_open() {
    let pc = Computer::new();
    let open = lock::enter(&pc.places.data).unwrap().unwrap();
    let before = pc.files();
    assert_eq!(pc.remove(), Outcome::Open);
    assert_eq!(pc.files(), before);
    assert_eq!(pc.vault.list().unwrap().len(), 5);
    assert!(pc.forgotten.lock().unwrap().is_empty());
    drop(open);
    assert_eq!(pc.remove(), DONE);
}

#[test]
fn without_the_keys_the_data_stays() {
    let pc = Computer::new();
    pc.vault.hold();
    let before = pc.files();
    assert_eq!(pc.remove(), Outcome::Keychain);
    let mut after = pc.files();
    after.remove("data/com.ymd.app/open.lock");
    assert_eq!(after, before);

    // The person says that they stay.
    let done = pc.remove_with(true, NO_WAIT);
    assert_eq!(done.code(), 6);
    pc.there_are(&[]);
    assert_eq!(pc.vault.list().unwrap().len(), 5);
}

/// One that asks the person and gets no answer.
struct Silent;

impl Vault for Silent {
    fn get(&self, _: &str) -> anyhow::Result<Option<String>> {
        unreachable!("nobody has to read a key to delete it")
    }
    fn set(&self, _: &str, _: &str) -> anyhow::Result<()> {
        unreachable!("nor to write one")
    }
    fn delete(&self, _: &str) -> anyhow::Result<()> {
        unreachable!("it does not even say which ones there are")
    }
    fn list(&self) -> anyhow::Result<Vec<String>> {
        loop {
            std::thread::park();
        }
    }
}

#[test]
fn a_keychain_that_does_not_answer_is_not_waited_for_forever() {
    let pc = Computer::new();
    let removal = Removal {
        places: &pc.places,
        vault: Arc::new(Silent),
        forget_in_browsers: &|_| Ok(()),
        keep_keys: false,
        patience: Patience {
            keychain: Duration::from_millis(50),
            ..NO_WAIT
        },
    };
    assert_eq!(removal.run(), Outcome::Keychain);
    assert!(pc.places.data.join("auth/cookies.txt").exists());
}

/// The person unlocks it when ymd has already said that it could not.
struct Late {
    vault: MemoryVault,
    unlocked: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl Vault for Late {
    fn get(&self, _: &str) -> anyhow::Result<Option<String>> {
        unreachable!("nobody has to read a key to delete it")
    }
    fn set(&self, _: &str, _: &str) -> anyhow::Result<()> {
        unreachable!("nor to write one")
    }
    fn delete(&self, entry: &str) -> anyhow::Result<()> {
        self.vault.delete(entry)
    }
    fn list(&self) -> anyhow::Result<Vec<String>> {
        self.unlocked.lock().unwrap().recv().unwrap();
        self.vault.list()
    }
}

#[test]
fn a_key_does_not_go_once_nobody_waits() {
    let pc = Computer::new();
    let (unlock, unlocked) = std::sync::mpsc::channel();
    let vault = Arc::new(Late {
        vault: MemoryVault::default(),
        unlocked: unlocked.into(),
    });
    vault.vault.set("twitch.tv", "secret").unwrap();
    let removal = Removal {
        places: &pc.places,
        vault: vault.clone(),
        forget_in_browsers: &|_| Ok(()),
        keep_keys: false,
        patience: Patience {
            keychain: Duration::from_millis(50),
            ..NO_WAIT
        },
    };
    assert_eq!(removal.run(), Outcome::Keychain);
    unlock.send(()).unwrap();
    // Until who was asking is gone.
    while Arc::strong_count(&vault) > 1 {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(vault.vault.list().unwrap(), ["twitch.tv"]);
}

#[test]
fn an_account_out_of_the_index_goes() {
    let pc = Computer::new();
    fs::write(pc.places.data.join("auth/accounts.json"), b"damaged").unwrap();
    pc.vault.set("a-site-nobody-wrote-down", "secret").unwrap();
    assert_eq!(pc.remove(), DONE);
    assert!(pc.vault.list().unwrap().is_empty());
}

#[test]
fn another_program_keeps_its_key() {
    let pc = Computer::new();
    let others = [
        "Another Program",
        "UPPER",
        "a key/with a path",
        "telegram bot 2",
    ];
    for name in others {
        pc.vault.set(name, "secret").unwrap();
    }
    assert_eq!(pc.remove(), DONE);
    let mut kept = pc.vault.list().unwrap();
    kept.sort_by_key(|name| others.iter().position(|other| other == name));
    assert_eq!(kept, others);
}

#[test]
fn any_other_folder_is_refused() {
    let pc = Computer::new();
    let before = pc.files();
    let change = |f: &dyn Fn(&mut Places)| {
        let mut places = pc.places.clone();
        f(&mut places);
        places
    };
    for places in [
        change(&|p| p.data = pc.root.clone()),
        change(&|p| p.data = "com.ymd.app".into()),
        change(&|p| p.config = pc.root.join("config")),
        change(&|p| p.tools = "bin".into()),
        change(&|p| p.window = vec![pc.root.join("cache")]),
    ] {
        let removal = Removal {
            places: &places,
            vault: pc.vault.clone(),
            forget_in_browsers: &|_| unreachable!("nothing goes"),
            keep_keys: false,
            patience: NO_WAIT,
        };
        assert_eq!(removal.run(), Outcome::NoFolder);
    }
    assert_eq!(pc.files(), before);
    assert_eq!(pc.vault.list().unwrap().len(), 5);
}

#[test]
fn a_browser_that_refuses_does_not_stop_it() {
    let pc = Computer::new();
    let removal = Removal {
        places: &pc.places,
        vault: pc.vault.clone(),
        forget_in_browsers: &|_| Err(io::ErrorKind::PermissionDenied.into()),
        keep_keys: false,
        patience: NO_WAIT,
    };
    let left = Outcome::Left(BTreeSet::from([Kind::Browsers]));
    assert_eq!(removal.run(), left);
    pc.there_are(&[]);
}

/// A program that is still running, or a folder that refuses.
#[test]
fn what_could_not_go_is_told_and_goes_later() {
    let pc = Computer::new();
    let held = pc.places.data.join("karaoke").join("1");
    let hold = hold(&held.join("vocals.ogg"));
    let left = Outcome::Left(BTreeSet::from([Kind::Songs]));
    assert_eq!(pc.remove(), left);
    assert_eq!(left.code(), 4);
    pc.there_are(&["data/com.ymd.app/karaoke/1/vocals.ogg"]);

    // It lets go while ymd tries again.
    let letting_go = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(hold);
    });
    let patience = Patience {
        files: Duration::from_secs(30),
        ..NO_WAIT
    };
    assert_eq!(pc.remove_with(false, patience), DONE);
    letting_go.join().unwrap();
}

/// Holds `file` so that nobody can read it, until it is dropped.
#[cfg(windows)]
fn hold_reading(file: &Path) -> impl Send {
    hold(file)
}

#[cfg(unix)]
fn hold_reading(file: &Path) -> impl Send {
    close(file, 0o000)
}

#[cfg(unix)]
fn link(to: &Path, link: &Path) {
    std::os::unix::fs::symlink(to, link).unwrap();
}

/// A junction, which anybody can make.
#[cfg(windows)]
fn link(to: &Path, link: &Path) {
    let mut make = std::process::Command::new("cmd");
    make.args(["/d", "/c", "mklink", "/J"]).arg(link).arg(to);
    make.stdout(std::process::Stdio::null());
    assert!(make.status().unwrap().success());
}

/// Holds `file` so that nobody can delete it, until it is dropped.
#[cfg(windows)]
fn hold(file: &Path) -> impl Send {
    use std::os::windows::fs::OpenOptionsExt;
    // Nobody else may do anything with it.
    fs::File::options()
        .read(true)
        .share_mode(0)
        .open(file)
        .unwrap()
}

#[cfg(unix)]
fn hold(file: &Path) -> impl Send {
    close(file.parent().unwrap(), 0o555)
}

/// Gives `path` other permissions, until it is dropped.
#[cfg(unix)]
fn close(path: &Path, mode: u32) -> impl Send {
    use std::os::unix::fs::PermissionsExt;
    struct Closed(PathBuf);
    impl Drop for Closed {
        fn drop(&mut self) {
            fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    Closed(path.to_path_buf())
}

/// `cargo test -p ymd-core --features test-support --release --test remove_all -- --ignored`
#[test]
#[ignore = "it measures times and writes 1.2 GB"]
fn it_goes_in_time() {
    let pc = Computer::new();
    let block = vec![7; 100 << 20];
    for i in 0..12 {
        fs::write(
            pc.tools()
                .join(format!("{}.{i:032x}.old", exe_name("node"))),
            &block,
        )
        .unwrap();
    }
    let start = std::time::Instant::now();
    assert_eq!(pc.remove(), DONE);
    let took = start.elapsed();
    println!("1.2 GB in {took:?}");
    assert!(took < Duration::from_secs(10));
}
