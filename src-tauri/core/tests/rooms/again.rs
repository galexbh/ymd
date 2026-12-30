//! What goes wrong in the middle of a turn, and how everybody sings again after it.

use super::server::Server;
use super::ymd::{chooses, done, plays, together, Ymd};
use pretty_assertions::assert_eq;
use ymd_core::model::{
    Room, RoomPhase, RoomTurnState as Turn, SingDifficulty, SingPhase, SingState,
};

/// F1 and F6: Cloudflare can lose the room while somebody sings. Whoever sang is at the door, as if they
/// had just knocked, and the host is not left with a song that nobody sings.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_room_that_was_lost_while_they_sang_can_sing_again() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, item).await;
    beto.does("sing", "performs 200");
    plays(&all, &[1]).await;
    let song = beto.sings().await;
    ana.hears().await;
    server.forgets().await;
    beto.sung(&song, SingPhase::Ended).await;
    let waits = |room: &Room| room.phase == RoomPhase::Waiting;
    let door = beto.until("at the door", waits).await;
    assert_eq!((door.me, door.playing, door.ends_at), (0, false, 0));
    assert!(door.people.is_empty() && door.turns.is_empty() && door.song.is_none());
    let room = ana.until("a knock", |room| !room.knocks.is_empty()).await;
    assert!(!room.playing);
    assert_eq!(room.turns[0].state, Turn::Left);

    // They can get tired of waiting, and come back.
    beto.rooms.leave().await;
    ana.until("nobody", |room| room.knocks.is_empty()).await;
    let invitation = ana.room().invitation.unwrap();
    beto.rooms.join(&invitation, beto.me()).await.unwrap();
    let room = ana.until("a knock", |room| !room.knocks.is_empty()).await;
    ana.rooms.answer(room.knocks[0].call, true).unwrap();
    for ymd in all {
        ymd.is_ready(2).await;
    }
    beto.does("sing", "performs 4000");
    ana.rooms.turns(&[1], SingDifficulty::Easy).unwrap();
    plays(&all, &[1]).await;
    let song = beto.sings().await;
    beto.sung(&song, SingPhase::Ended).await;
    done(&all, 0, Turn::Done).await;
    let over = |state: &SingState| state.remote && state.phase == SingPhase::Ended;
    assert!(!ana.states(over).is_empty());
}
