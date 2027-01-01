//! What is too large for the bot, straight to Telegram's servers: the tests of
//! `telegram/direct.rs`, with those of `support/straight.rs`.

use super::straight::{Part, Reply, COVER, HELLO, LOGIN, LOGOUT, MESSAGE, PART};
use super::*;
use grammers_tl_types::{enums, types};
use pretty_assertions::assert_eq;
use sha2::{Digest, Sha256};
use ymd_core::model::TelegramApi;

const ID: &str = "7654321";
const HASH: &str = "0123456789abcdef0123456789abcdef";
/// Just over what a bot takes, and not a whole number of parts.
const LARGE: u64 = 50_000_001;
const PARTS: usize = 96;

impl Harness {
    /// A bot that sends large files, already linked.
    async fn with_api(&self) {
        self.link().await;
        self.telegram.set_api(ID, HASH).await.unwrap();
    }

    fn api(&self) -> TelegramApi {
        self.telegram.status().api
    }

    /// Puts in the catalog a file that is too large for the bot, with something in every part.
    fn save_large(&self, name: &str) -> i64 {
        let item = self.save(name, "");
        self.fill(name);
        item
    }

    fn fill(&self, name: &str) {
        use std::io::{Seek, SeekFrom, Write};
        self.enlarge(name, LARGE);
        let mut file = std::fs::File::options()
            .write(true)
            .open(self.song(name))
            .unwrap();
        for n in 1..PARTS as u64 {
            file.seek(SeekFrom::Start(n * 512 * 1024)).unwrap();
            file.write_all(format!("part {n}").as_bytes()).unwrap();
        }
    }

    /// What Telegram should have of a file.
    fn parts_of(&self, name: &str) -> Vec<Part> {
        let bytes = std::fs::read(self.song(name)).unwrap();
        let part = |bytes: &[u8]| Part {
            size: bytes.len(),
            digest: Sha256::digest(bytes).into(),
        };
        bytes.chunks(512 * 1024).map(part).collect()
    }

    async fn until_cut(&self) {
        eventually("no connection", || self.straight.connections() == 0).await;
    }

    /// Everything a message brings, and that the file in it is whole.
    fn arrived(&self, n: usize, name: &str) -> types::InputMediaUploadedDocument {
        let message = &self.straight.messages()[n];
        let enums::InputPeer::User(person) = &message.peer else {
            panic!("it is not for a person: {:?}", message.peer)
        };
        assert_eq!((person.user_id, person.access_hash), (ANA, 0));
        let enums::InputMedia::UploadedDocument(media) = &message.media else {
            panic!("it is not a file: {:?}", message.media)
        };
        assert_eq!(self.straight.file(&media.file), self.parts_of(name));
        media.clone()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_large_video_arrives_whole() {
    let h = harness();
    h.with_api().await;
    let status = h.telegram.status();
    assert_eq!(
        (status.api, status.file_limit),
        (TelegramApi::On, 2_000_000_000)
    );
    let item = h.save_large("a.mp4");
    let send = h.send(item).await;
    let last = h.end(&send).await;
    assert_eq!((last.stage, last.parts), (Stage::Done, 1));

    let media = h.arrived(0, "a.mp4");
    assert_eq!(
        (media.mime_type.as_str(), media.force_file),
        ("video/mp4", false)
    );
    let caption = &h.straight.messages()[0].message;
    assert_eq!(caption, "Una canción");
    let name = types::DocumentAttributeFilename {
        file_name: "a.mp4".into(),
    };
    assert_eq!(media.attributes[0], name.into());
    let enums::DocumentAttribute::Video(video) = &media.attributes[1] else {
        panic!("it is not a video: {:?}", media.attributes)
    };
    assert!(video.supports_streaming);
    assert_eq!(video.duration, 100.02);
    let cover = h.straight.cover(&media.thumb.unwrap());
    assert!(!cover.is_empty());

    // Not a byte of it went the other way, and nothing is left open.
    assert_eq!(h.server.asked_for("sendVideo").len(), 0);
    h.until_cut().await;
    h.is_idle().await;
    let sends = h.env.sends.lock().unwrap().clone();
    let progress: Vec<f64> = sends.iter().filter_map(|s| s.progress).collect();
    assert!(progress.is_sorted() && progress.len() > 50, "{progress:?}");
}

/// Telegram knows that it is ymd, and nothing of the computer or of who uses it.
#[tokio::test(flavor = "multi_thread")]
async fn it_enters_as_the_bot_and_says_little() {
    let h = harness();
    h.with_api().await;
    let login = &h.straight.logins()[0];
    assert_eq!(login.bot_auth_token, KEY);
    assert_eq!((login.api_id, login.api_hash.as_str()), (7_654_321, HASH));
    for hello in h.straight.hellos() {
        assert_eq!(hello.device_model, "ymd");
        assert_eq!(hello.system_version, std::env::consts::OS);
        assert_eq!(hello.app_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(
            (hello.system_lang_code, hello.lang_code),
            ("en".into(), "en".into())
        );
    }
    // Being logged in takes no connection.
    h.until_cut().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_fits_goes_with_the_bot() {
    let h = harness();
    h.with_api().await;
    let before = h.straight.asked();
    let item = h.save("a.mp4", "");
    h.enlarge("a.mp4", 50_000_000);
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    assert_eq!(h.server.asked_for("sendVideo").len(), 1);
    assert_eq!(h.straight.asked(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_audio_arrives_in_one_piece() {
    let h = harness();
    h.with_api().await;
    let item = h.save_large("largo.mp3");
    let send = h.send(item).await;
    let last = h.end(&send).await;
    assert_eq!((last.stage, last.parts), (Stage::Done, 1));
    let media = h.arrived(0, "largo.mp3");
    assert_eq!(media.mime_type, "audio/mpeg");
    let enums::DocumentAttribute::Audio(song) = &media.attributes[1] else {
        panic!("it is not a song: {:?}", media.attributes)
    };
    assert_eq!(
        (song.title.as_deref(), song.duration),
        (Some("Una canción"), 100)
    );
    assert!(!song.voice);
}

/// Telegram plays only MP4: what is of another kind goes as a file.
#[tokio::test(flavor = "multi_thread")]
async fn another_kind_arrives_as_a_file() {
    let h = harness();
    h.with_api().await;
    let item = h.save_large("a.mkv");
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    let media = h.arrived(0, "a.mkv");
    assert_eq!(
        (media.mime_type.as_str(), media.force_file),
        ("video/x-matroska", true)
    );
    assert_eq!(media.attributes.len(), 1);
    assert_eq!(h.straight.messages()[0].message, "");
}

#[tokio::test(flavor = "multi_thread")]
async fn this_way_has_a_limit_too() {
    let h = harness();
    h.with_api().await;
    let item = h.save("a.mp4", "");
    h.enlarge("a.mp4", 2_000_000_001);
    let send = h.send(item).await;
    assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramTooLarge);
    assert_eq!(h.straight.asked_for(PART), 0);
}

// ───────────────────────────── The data of the app ─────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn data_that_are_wrong_are_not_kept() {
    let h = harness();
    assert_eq!(
        code_of(h.telegram.set_api(ID, HASH).await),
        ErrorCode::TelegramKey
    );
    h.telegram.set_key(KEY).await.unwrap();
    // These can't be, and there is nothing to ask.
    for (id, hash) in [("", ""), (ID, "0123"), (HASH, ID), ("-1", HASH)] {
        let wrong = h.telegram.set_api(id, hash).await;
        assert_eq!(code_of(wrong), ErrorCode::TelegramApi);
    }
    assert_eq!(h.straight.asked(), 0);

    for refusal in ["API_ID_INVALID", "API_ID_PUBLISHED_FLOOD"] {
        h.straight.next(LOGIN, Reply::Error(400, refusal));
        let refused = h.telegram.set_api(ID, HASH).await;
        assert_eq!(code_of(refused), ErrorCode::TelegramApi);
    }
    h.straight
        .next(HELLO, Reply::Error(400, "CONNECTION_API_ID_INVALID"));
    let refused = h.telegram.set_api(ID, HASH).await;
    assert_eq!(code_of(refused), ErrorCode::TelegramApi);
    assert_eq!(
        (h.api(), h.env.keys.has(Secret::App)),
        (TelegramApi::Off, None)
    );
    // The bot is as it was.
    assert_eq!(h.stage(), TelegramStage::Unlinked);
    h.until_cut().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn each_failure_to_enter_has_its_reason() {
    let h = harness();
    h.telegram.set_key(KEY).await.unwrap();
    for (reply, code) in [
        (
            Reply::Error(400, "ACCESS_TOKEN_INVALID"),
            ErrorCode::TelegramKey,
        ),
        (
            Reply::Error(420, "FLOOD_WAIT_3600"),
            ErrorCode::TelegramFailed,
        ),
        (
            Reply::Error(500, "INTERNAL"),
            ErrorCode::TelegramUnreachable,
        ),
        (Reply::HangUp, ErrorCode::TelegramUnreachable),
        (Reply::Nonsense, ErrorCode::TelegramUnreachable),
    ] {
        h.straight.next(LOGIN, reply);
        assert_eq!(code_of(h.telegram.set_api(ID, HASH).await), code);
        assert_eq!(h.api(), TelegramApi::Off);
    }
}

/// Each bot is in one of Telegram's servers, and the first one says in which.
#[tokio::test(flavor = "multi_thread")]
async fn it_goes_where_the_bot_is() {
    let h = harness();
    h.telegram.set_key(KEY).await.unwrap();
    h.straight.next(LOGIN, Reply::Error(303, "USER_MIGRATE_4"));
    h.telegram.set_api(ID, HASH).await.unwrap();
    assert_eq!(h.straight.logins().len(), 2);
    // But not for ever.
    for _ in 0..3 {
        h.straight.next(LOGIN, Reply::Error(303, "USER_MIGRATE_4"));
    }
    assert_eq!(
        code_of(h.telegram.set_api(ID, HASH).await),
        ErrorCode::TelegramFailed
    );
    assert_eq!(h.straight.logins().len(), 5);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_remembers_that_there_are_data_without_asking_for_them() {
    let h = harness();
    h.with_api().await;
    let kept = h.env.keys.has(Secret::App);
    assert_eq!(kept, Some(format!("{ID}:{HASH}")));
    h.telegram.shutdown().await;
    let (asked, looks) = (h.straight.asked(), h.env.keys.looks.load(Ordering::SeqCst));
    let next = h.again();
    assert_eq!(next.status().api, TelegramApi::On);
    assert_eq!(h.straight.asked(), asked);
    assert_eq!(h.env.keys.looks.load(Ordering::SeqCst), looks);
    // It enters once there is something to send, and only then.
    let item = h.save_large("a.mp4");
    let send = next.send(item).await.unwrap();
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    assert_eq!(h.straight.logins().len(), 2);
    let send = next.send(item).await.unwrap();
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    assert_eq!(h.straight.logins().len(), 2);
    next.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_keychain_they_last_until_ymd_closes() {
    let h = harness();
    h.env.keys.locked.store(true, Ordering::SeqCst);
    h.with_api().await;
    assert_eq!(
        (h.api(), h.telegram.status().kept),
        (TelegramApi::On, false)
    );
    assert!(!h.env.notes().exists());
    assert_eq!(h.again().status().stage, TelegramStage::Off);
}

/// Half kept is worse than not at all.
#[tokio::test(flavor = "multi_thread")]
async fn a_keychain_that_does_not_take_them_is_told() {
    let h = harness();
    h.link().await;
    h.env.keys.locked.store(true, Ordering::SeqCst);
    assert_eq!(
        code_of(h.telegram.set_api(ID, HASH).await),
        ErrorCode::Unknown
    );
    assert_eq!(h.api(), TelegramApi::Off);

    h.env.keys.locked.store(false, Ordering::SeqCst);
    h.telegram.set_api(ID, HASH).await.unwrap();
    h.env.keys.locked.store(true, Ordering::SeqCst);
    assert_eq!(code_of(h.telegram.forget_api().await), ErrorCode::Unknown);
    assert_eq!(h.api(), TelegramApi::On);
}

#[tokio::test(flavor = "multi_thread")]
async fn taking_them_away_leaves_the_bot() {
    let h = harness();
    h.with_api().await;
    let status = h.telegram.forget_api().await.unwrap();
    assert_eq!(
        (status.api, status.file_limit),
        (TelegramApi::Off, 50_000_000)
    );
    assert_eq!(status.stage, TelegramStage::On);
    assert_eq!(h.env.keys.has(Secret::App), None);
    assert_eq!(h.env.keys.has(Secret::Bot).as_deref(), Some(KEY));
    eventually("it leaves", || h.straight.asked_for(LOGOUT) == 1).await;
    let item = h.save_large("a.mp4");
    let send = h.send(item).await;
    assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramTooLarge);
    assert_eq!(h.again().status().api, TelegramApi::Off);
}

/// What was on its way does not enter again with what was just taken away.
#[tokio::test(flavor = "multi_thread")]
async fn taking_them_away_stops_what_needs_them() {
    let h = harness();
    h.with_api().await;
    h.straight.answers_after(Duration::from_millis(20));
    let item = h.save_large("a.mp4");
    let send = h.send(item).await;
    eventually("it is on its way", || h.straight.asked_for(PART) > 5).await;
    // Even if Telegram is not told, and would go on taking it.
    h.straight.next(LOGOUT, Reply::HangUp);
    h.telegram.forget_api().await.unwrap();
    let sent = h.straight.asked_for(PART);
    assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramApi);
    // At most, what had left already.
    assert!(h.straight.asked_for(PART) <= sent + 2);
    assert_eq!(h.straight.logins().len(), 1);
    assert_eq!(h.straight.messages().len(), 0);
    // It is not that Telegram refused them.
    assert_eq!(h.api(), TelegramApi::Off);
    h.until_cut().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn taking_them_away_stops_it_from_entering() {
    let h = harness();
    h.with_api().await;
    h.telegram.shutdown().await;
    let next = h.again();
    let hellos = h.straight.asked_for(HELLO);
    h.straight.next(HELLO, Reply::Freeze);
    let item = h.save_large("a.mp4");
    let send = next.send(item).await.unwrap();
    eventually("it enters", || h.straight.asked_for(HELLO) > hellos).await;
    next.forget_api().await.unwrap();
    assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramApi);
    h.until_cut().await;
    assert_eq!(h.straight.logins().len(), 1);
    next.shutdown().await;
}

/// Where only these servers are blocked, the bot goes on meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_waits_for_the_data_to_be_tried() {
    let h = harness();
    h.link().await;
    h.straight.next(HELLO, Reply::Freeze);
    let telegram = Arc::clone(&h.telegram);
    let trying = tokio::spawn(async move { telegram.set_api(ID, HASH).await });
    eventually("it tries", || h.straight.asked_for(HELLO) == 1).await;
    let started = Instant::now();
    h.telegram.forget_api().await.unwrap();
    // The one that froze does so for 30 s.
    assert!(started.elapsed() < Duration::from_secs(10));
    h.telegram.off().await.unwrap();
    assert_eq!(code_of(trying.await.unwrap()), ErrorCode::TelegramKey);
    assert_eq!(h.env.keys.has(Secret::App), None);
    h.until_cut().await;
}

/// They are others now, and a file on its way goes with them.
#[tokio::test(flavor = "multi_thread")]
async fn other_data_take_over_what_is_on_its_way() {
    let h = harness();
    h.with_api().await;
    h.straight.answers_after(Duration::from_millis(10));
    let item = h.save_large("a.mp4");
    let send = h.send(item).await;
    eventually("it is on its way", || h.straight.asked_for(PART) > 5).await;
    h.telegram.set_api("55", HASH).await.unwrap();
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    h.arrived(0, "a.mp4");
    let last = h.straight.hellos().pop().unwrap();
    assert_eq!(last.api_id, 55);
}

/// Telegram can take them back at any moment: what does not need them goes on.
#[tokio::test(flavor = "multi_thread")]
async fn data_that_stop_working_leave_the_bot_alone() {
    let h = harness();
    h.with_api().await;
    h.straight.refuse_data(true);
    let video = h.save_large("a.mp4");
    let send = h.send(video).await;
    assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramApi);
    let status = h.telegram.status();
    assert_eq!(
        (status.api, status.file_limit),
        (TelegramApi::Refused, 50_000_000)
    );
    eventually("they are of no use", || {
        h.env.keys.has(Secret::App).is_none()
    })
    .await;
    let remembered = || h.again().status().api == TelegramApi::Refused;
    eventually("it is remembered", remembered).await;

    // With others, all of it works again.
    h.straight.refuse_data(false);
    h.telegram.set_api(ID, HASH).await.unwrap();
    let send = h.send(video).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);

    // An audio gets there all the same, in parts.
    let audio = h.save("largo.mp3", "");
    h.enlarge("largo.mp3", 60_000_000);
    h.straight.refuse_data(true);
    let send = h.send(audio).await;
    let last = h.end(&send).await;
    assert_eq!((last.stage, last.parts), (Stage::Done, 2));
    assert_eq!(h.server.asked_for("sendAudio").len(), 2);
    assert_eq!(h.api(), TelegramApi::Refused);
}

#[tokio::test(flavor = "multi_thread")]
async fn data_that_are_nowhere_are_asked_for_again() {
    let h = harness();
    h.with_api().await;
    h.telegram.shutdown().await;
    h.env.keys.delete(Secret::App).unwrap();
    let next = h.again();
    let item = h.save_large("a.mp4");
    let send = next.send(item).await.unwrap();
    assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramApi);
    assert_eq!(next.status().api, TelegramApi::Refused);
    next.shutdown().await;
}

// ───────────────────────────── On the way ─────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn after_a_cut_it_goes_on_from_there() {
    let h = harness();
    h.with_api().await;
    h.straight.answers_after(Duration::from_millis(5));
    let item = h.save_large("a.mp4");
    let send = h.send(item).await;
    // More times than it tries in the same place.
    for n in [15, 30, 45, 60, 75, 90] {
        eventually("it goes on", || h.straight.asked_for(PART) >= n).await;
        h.straight.next(PART, Reply::HangUp);
    }
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    assert!(h.stages(&send).contains(&Stage::Waiting));
    h.arrived(0, "a.mp4");
    // Only what was on its way goes twice.
    let asked = h.straight.asked_for(PART);
    assert!((PARTS + 6..=PARTS + 18).contains(&asked), "{asked}");
}

#[tokio::test(flavor = "multi_thread")]
async fn it_does_not_try_for_ever_in_the_same_place() {
    let h = harness();
    h.with_api().await;
    for _ in 0..20 {
        h.straight.next(PART, Reply::HangUp);
    }
    let item = h.save_large("a.mp4");
    let send = h.send(item).await;
    assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramUnreachable);
    assert!(h.straight.asked_for(PART) <= 8);
    assert_eq!(h.straight.messages().len(), 0);
}

/// The answer of the message is lost, and nobody knows whether it did its work: it is asked for
/// again, and arrives once.
#[tokio::test(flavor = "multi_thread")]
async fn it_never_arrives_twice() {
    let h = harness();
    h.with_api().await;
    h.straight.next(MESSAGE, Reply::Silence);
    let item = h.save_large("a.mp4");
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    assert_eq!(h.straight.asked_for(MESSAGE), 2);
    assert_eq!(h.straight.messages().len(), 1);
    assert_eq!(h.straight.asked_for(PART), PARTS);
}

/// Nobody knows whether it arrived whole, so it does not go in parts too.
#[tokio::test(flavor = "multi_thread")]
async fn without_the_data_it_does_not_arrive_twice_either() {
    let h = harness();
    h.with_api().await;
    h.straight.next(MESSAGE, Reply::Silence);
    let item = h.save_large("largo.mp3");
    let send = h.send(item).await;
    eventually("it is on its way", || h.straight.asked_for(PART) > 0).await;
    // For the ones that enter from now on.
    h.straight.refuse_data(true);
    assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramUnreachable);
    assert_eq!(h.straight.messages().len(), 1);
    assert_eq!(h.server.asked_for("sendAudio").len(), 0);
    assert_eq!(h.api(), TelegramApi::Refused);
}

#[tokio::test(flavor = "multi_thread")]
async fn parts_that_telegram_forgot_go_again_once() {
    let h = harness();
    h.with_api().await;
    let item = h.save_large("a.mp4");
    h.straight
        .next(MESSAGE, Reply::Error(400, "FILE_PART_5_MISSING"));
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    assert_eq!(h.straight.asked_for(PART), PARTS * 2);
    h.arrived(0, "a.mp4");

    for _ in 0..2 {
        h.straight
            .next(MESSAGE, Reply::Error(400, "FILE_PART_5_MISSING"));
    }
    let send = h.send(item).await;
    assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramFailed);
    assert_eq!(h.straight.asked_for(PART), PARTS * 4);
}

/// Hours can go by from one file to the next one.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_login_is_still_of_use() {
    let h = harness();
    h.with_api().await;
    h.straight.next(HELLO, Reply::Renew);
    h.straight.next(PART, Reply::Renew);
    let item = h.save_large("a.mp4");
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    assert!(!h.stages(&send).contains(&Stage::Waiting));
    assert_eq!(h.straight.logins().len(), 1);
    h.arrived(0, "a.mp4");
}

#[tokio::test(flavor = "multi_thread")]
async fn if_it_is_thrown_out_it_enters_again() {
    let h = harness();
    h.with_api().await;
    h.straight
        .next(PART, Reply::Error(401, "AUTH_KEY_UNREGISTERED"));
    let item = h.save_large("a.mp4");
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    assert_eq!(h.straight.logins().len(), 2);
    h.arrived(0, "a.mp4");
}

/// It waits when it is asked to, and does not stay for ever where nobody answers. What makes no
/// sense, which could be of anybody on the way, is one more cut.
#[tokio::test(flavor = "multi_thread")]
async fn it_gets_over_everything_else() {
    let h = harness();
    h.with_api().await;
    let item = h.save_large("a.mp4");
    for (what, reply) in [
        (PART, Reply::Error(420, "FLOOD_WAIT_1")),
        (PART, Reply::Freeze),
        (PART, Reply::Nonsense),
        (COVER, Reply::HangUp),
    ] {
        h.straight.next(what, reply);
        let send = h.send(item).await;
        assert_eq!(h.end(&send).await.stage, Stage::Done);
        assert!(h.stages(&send).contains(&Stage::Waiting));
    }
    assert_eq!(h.straight.messages().len(), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn each_failure_to_send_has_its_reason() {
    let h = harness();
    h.with_api().await;
    let item = h.save_large("a.mp4");
    for (name, code) in [
        ("USER_IS_BLOCKED", ErrorCode::TelegramBlocked),
        ("PEER_ID_INVALID", ErrorCode::TelegramBlocked),
        ("MEDIA_INVALID", ErrorCode::TelegramFailed),
    ] {
        h.straight.next(MESSAGE, Reply::Error(400, name));
        let send = h.send(item).await;
        assert_eq!(h.failure(&send).await.0, code, "{name}");
        assert_eq!(h.straight.messages().len(), 0);
    }
}

/// The parts would be of two versions of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_changes_on_the_way_is_not_sent() {
    let h = harness();
    h.with_api().await;
    h.straight.answers_after(Duration::from_millis(5));
    let item = h.save_large("a.mp4");
    let send = h.send(item).await;
    eventually("it is on its way", || h.straight.asked_for(PART) > 10).await;
    let file = std::fs::File::options().write(true).open(h.song("a.mp4"));
    let later = std::time::SystemTime::now() + Duration::from_secs(60);
    file.unwrap().set_modified(later).unwrap();
    assert_eq!(h.failure(&send).await.0, ErrorCode::FileChanged);
    assert_eq!(h.straight.messages().len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn canceling_cuts_these_connections_too() {
    let h = harness();
    h.with_api().await;
    h.straight.next(PART, Reply::Freeze);
    let item = h.save_large("a.mp4");
    let send = h.send(item).await;
    eventually("it is on its way", || h.straight.asked_for(PART) > 0).await;
    h.telegram.cancel_send(&send.run_id);
    assert_eq!(h.end(&send).await.stage, Stage::Canceled);
    h.until_cut().await;
    assert_eq!(h.straight.messages().len(), 0);
    h.is_idle().await;
}

// ───────────────────────────── The end ─────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn turning_it_off_ends_the_login_and_deletes_both() {
    let h = harness();
    h.with_api().await;
    h.straight.next(PART, Reply::Freeze);
    let item = h.save_large("a.mp4");
    let send = h.send(item).await;
    eventually("it is on its way", || h.straight.asked_for(PART) > 0).await;
    let status = h.telegram.off().await.unwrap();
    assert_eq!(
        (status.stage, status.api),
        (TelegramStage::Off, TelegramApi::Off)
    );
    assert_eq!(h.end(&send).await.stage, Stage::Canceled);
    assert!(h.env.keys.kept.lock().unwrap().is_empty());
    assert!(!h.env.notes().exists());
    eventually("it leaves", || h.straight.asked_for(LOGOUT) == 1).await;
    h.until_cut().await;
    let asked = h.straight.asked();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(h.straight.asked(), asked);
}

#[tokio::test(flavor = "multi_thread")]
async fn closing_ymd_ends_the_login() {
    let h = harness();
    h.with_api().await;
    h.telegram.shutdown().await;
    assert_eq!(h.straight.asked_for(LOGOUT), 1);
    h.until_cut().await;
}

/// And it does not wait for who does not answer.
#[tokio::test(flavor = "multi_thread")]
async fn closing_ymd_does_not_wait_for_the_goodbye() {
    let h = harness();
    h.with_api().await;
    h.straight.next(LOGOUT, Reply::Freeze);
    let started = Instant::now();
    h.telegram.shutdown().await;
    assert!(started.elapsed() < Duration::from_secs(4));
    h.until_cut().await;
}

/// Neither in a file, nor in a log at any level, nor in what the window gets.
#[tokio::test(flavor = "multi_thread")]
async fn the_data_are_in_no_trace() {
    let h = harness();
    h.with_api().await;
    let item = h.save_large("a.mp4");
    h.straight
        .next(PART, Reply::Error(401, "AUTH_KEY_UNREGISTERED"));
    h.straight.next(LOGIN, Reply::HangUp);
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    for refusal in [
        Reply::Error(400, "API_ID_INVALID"),
        Reply::HangUp,
        Reply::Nonsense,
    ] {
        h.straight.next(LOGIN, refusal);
        let failed = h.telegram.set_api(ID, HASH).await.unwrap_err();
        assert!(!failed.detail.contains(HASH) && !failed.detail.contains(ID));
    }
    // The file itself is not a trace.
    std::fs::remove_file(h.song("a.mp4")).unwrap();
    let traces = h.traces();
    for secret in [HASH, SECRET] {
        assert!(!traces.contains(secret), "{secret} is somewhere");
    }
    // By itself: the numbers of the messages are long and random, and one of them can have these
    // seven figures inside.
    let mut numbers = traces.split(|c: char| !c.is_ascii_digit());
    assert!(!numbers.any(|number| number == ID), "{ID} is somewhere");
}
