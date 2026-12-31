//! Getting the song of a room: with a click, from a site that ymd knows, and with the lyrics that
//! everybody has.

use super::server::Server;
use super::ymd::{lines, together, Told, Ymd, VIDEO};
use pretty_assertions::assert_eq;
use serde_json::json;
use std::time::Duration;
use ymd_core::model::{ErrorCode, JobStage, LyricsMarks, LyricsSource, Room, RoomCopy, SingPhase};
use ymd_core::rooms::RoomsEnv;

/// How the copy of the guest is.
fn copy(is: impl Fn(RoomCopy) -> bool) -> impl Fn(&Room) -> bool {
    move |room| is(room.people[1].copy)
}

const PREPARING: fn(RoomCopy) -> bool = |copy| matches!(copy, RoomCopy::Preparing { .. });

/// F4 and S6. Nobody downloads anything until somebody asks for it, and nobody has to have the
/// add-on that writes lyrics down.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_song_is_downloaded_and_prepared_with_a_click() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    together(&[&ana, &beto]).await;
    ana.rooms.song(Some(item)).await.unwrap();
    let is = |room: &Room| room.song.is_some() && room.people[1].copy == RoomCopy::Missing;
    let song = beto.until("a song", is).await.song.unwrap();
    assert!(song.gettable && song.item_id.is_none());
    tokio::time::sleep(Duration::from_millis(200)).await;
    let downloads = || beto.env.downloads.lock().unwrap().clone();
    assert_eq!(downloads(), []);

    beto.prepares(1, 400);
    beto.rooms.get_song().unwrap();
    beto.until("it is on its way", copy(PREPARING)).await;
    assert!(beto.rooms.get_song().is_err(), "once is enough");
    while downloads().is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let (id, url) = downloads().pop().unwrap();
    assert_eq!(url, format!("https://www.youtube.com/watch?v={VIDEO}"));
    // Another download is none of the room.
    let other = beto.job(ymd_core::model::JobId::new_v4(), 8, JobStage::Error);
    beto.rooms.job(&other);
    beto.rooms.job(&beto.job(id, 9, JobStage::Downloading));
    let half = RoomCopy::Preparing {
        progress: Some(0.5),
    };
    // Everybody sees how it goes.
    ana.until("half of it", copy(|copy| copy == half)).await;
    let own = beto.saves(id, 9);
    beto.rooms.job(&beto.job(id, 9, JobStage::Done));

    let room = beto.is_ready(2).await;
    assert_eq!(room.song.unwrap().item_id, Some(own));
    ana.is_ready(2).await;
    // It was shown as soon as it was in the catalog, and not once it was prepared.
    let shown = beto.told().into_iter().any(|told| {
        let Told::Room(room) = told else { return false };
        let is_there = room.song.is_some_and(|song| song.item_id == Some(own));
        is_there && PREPARING(room.people[1].copy)
    });
    assert!(shown);
    let songs = beto.karaoke.songs().await.unwrap();
    assert_eq!((songs.len(), songs[0].source), (1, LyricsSource::Room));
    let its = beto.karaoke.lyrics(own).await.unwrap();
    assert_eq!(its.marks, LyricsMarks::Words);
    // Those of the host, where this copy has them.
    let theirs = lines(400);
    assert_eq!(its.lines.len(), theirs.len());
    for (is, was) in its.lines.iter().zip(&theirs) {
        assert_eq!(is.words[0].text, was.words[0].text);
        assert!(is.start.abs_diff(was.start) <= 20, "{}", is.start);
    }
    assert_eq!(downloads().len(), 1);

    // It is a song like any other, and it can be sung in the room.
    ana.rooms
        .turns(&[1], ymd_core::model::SingDifficulty::Easy)
        .unwrap();
    ana.rooms.start().unwrap();
    beto.until("their turn", |room| room.playing).await;
    let song = beto.sings().await;
    beto.sung(&song, SingPhase::Ended).await;
}

/// The song was downloaded before: it only has to be prepared. What fails is told, and can be tried
/// again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_fails_can_be_tried_again() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    together(&[&ana, &beto]).await;
    ana.rooms.song(Some(item)).await.unwrap();
    let missing = |room: &Room| room.song.is_some() && room.people[1].copy == RoomCopy::Missing;
    beto.until("a song", missing).await;

    beto.rooms.get_song().unwrap();
    beto.until("it is on its way", copy(PREPARING)).await;
    while beto.env.downloads.lock().unwrap().is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let (id, _) = beto.env.downloads.lock().unwrap()[0];
    let mut job = beto.job(id, 1, JobStage::Error);
    let error = json!({ "code": "network", "detail": "no answer" });
    job.error = serde_json::from_value(error).unwrap();
    beto.rooms.job(&job);
    let error = |room: &Room| {
        let error = room.song.as_ref().and_then(|song| song.error.as_ref());
        error.map(|error| error.code)
    };
    let failed = |room: &Room| missing(room) && error(room) == Some(ErrorCode::Network);
    beto.until("why", failed).await;
    // It is nobody else's trouble.
    ana.until("without it", missing).await;
    assert_eq!(error(&ana.room()), None);

    // Now it is in the catalog, and what comes is another recording.
    let own = beto.saves(id, 1);
    beto.prepares(2, 0);
    beto.rooms.get_song().unwrap();
    let other = |room: &Room| error(room) == Some(ErrorCode::RoomOtherVersion);
    beto.until("another version", other).await;
    ana.until("another version", copy(|copy| copy == RoomCopy::Other))
        .await;
    assert_eq!(beto.env.downloads.lock().unwrap().len(), 1);
    // Nothing of it stays.
    assert!(beto.karaoke.songs().await.unwrap().is_empty());
    let left = std::fs::read_dir(beto.env.root.join("karaoke")).unwrap();
    assert_eq!(left.count(), 0);
    assert_eq!(beto.room().song.unwrap().item_id, Some(own));

    // It is still so after something else changes in the catalog.
    beto.rooms.songs_changed();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(other(&beto.room()) && beto.room().people[1].copy == RoomCopy::Other);
    // They delete it. It was never prepared, and the right one can be looked for again.
    RoomsEnv::history(&*beto.env).delete(own).unwrap();
    beto.karaoke.forget_gone();
    beto.rooms.songs_changed();
    let gone = |room: &Room| missing(room) && error(room).is_none();
    beto.until("without it", gone).await;
    ana.until("without it", missing).await;
    assert_eq!(beto.room().song.unwrap().item_id, None);
    beto.rooms.get_song().unwrap();
    while beto.env.downloads.lock().unwrap().len() < 2 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// The host goes on to another song while somebody still gets the last one. That one is no longer of
/// the room, and nothing of it is said.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn another_song_leaves_what_was_coming() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    together(&[&ana, &beto]).await;
    ana.rooms.song(Some(item)).await.unwrap();
    let missing = |room: &Room| room.song.is_some() && room.people[1].copy == RoomCopy::Missing;
    beto.until("a song", missing).await;
    beto.rooms.get_song().unwrap();
    beto.until("it is on its way", copy(PREPARING)).await;
    ana.rooms.song(None).await.unwrap();
    beto.until("no song", |room| room.song.is_none()).await;
    ana.rooms.song(Some(item)).await.unwrap();
    beto.until("a song", missing).await;
    beto.rooms.get_song().unwrap();
    beto.until("it is on its way", copy(PREPARING)).await;
    // The first one came to nothing, and the second one goes on.
    while beto.env.downloads.lock().unwrap().len() < 2 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let ids: Vec<_> = beto.env.downloads.lock().unwrap().clone();
    beto.rooms.job(&beto.job(ids[0].0, 1, JobStage::Error));
    beto.rooms.job(&beto.job(ids[1].0, 2, JobStage::Canceled));
    beto.until("nobody wants it", missing).await;
    assert_eq!(beto.room().song.unwrap().error, None);
}
