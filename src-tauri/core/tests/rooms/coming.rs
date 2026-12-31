//! Coming into a room, being in it, losing it and leaving it.

use super::hostile::Guest;
use super::server::{a_moment, late_reader, Answer, Server, KEY};
use super::way::Way;
use super::ymd::{hurry, together, Ymd};
use pretty_assertions::assert_eq;
use std::sync::Arc;
use std::time::Duration;
use ymd_core::karaoke::share::Beat;
use ymd_core::model::{ErrorCode, Room, RoomCharacter, RoomMe, RoomOut, RoomPhase};
use ymd_core::rooms::beat::Go;
use ymd_core::rooms::invite::{Invitation, ServerName};
use ymd_core::rooms::link::{Entry, Link, News, Patience};
use ymd_core::rooms::queue::Queue;
use ymd_core::rooms::seal::RoomKey;

const OVER: RoomPhase = RoomPhase::Out {
    why: RoomOut::Over,
    until: None,
};

fn names(room: &Room) -> Vec<&str> {
    room.people.iter().map(|person| &*person.name).collect()
}

/// S1.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_connects_by_itself() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    // Having songs, looking at an invitation and not being in a room ask nobody for anything.
    ana.has(1, 0);
    ana.rooms.songs_changed();
    assert!(ana.rooms.room().is_none());
    let invitation = {
        let there = ana.opens().await;
        ana.rooms.leave().await;
        there
    };
    let before = server.connections();
    assert_eq!(
        beto.rooms.read(&invitation).unwrap(),
        "ymd-rooms.ana.workers.dev"
    );
    beto.rooms.leave().await;
    assert!(beto.rooms.get_song().is_err() && beto.rooms.start().is_err());
    tokio::time::sleep(Duration::from_millis(300)).await;
    // Nor does whoever left.
    assert_eq!(server.connections(), before);
    assert_eq!(before, 1);
    assert!(ana.rooms.room().is_none());
}

/// F2: the host lets everybody in, one by one, and puts somebody out.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_is_put_out_hears_nothing_more() {
    let server = Server::new().await;
    let (ana, beto, caro) = (
        Ymd::new("Ana", &server),
        Ymd::new("Beto", &server),
        Ymd::new("Caro", &server),
    );
    let invitation = ana.opens().await;
    let character = Some(RoomCharacter {
        id: "xolo-1".into(),
        version: 1,
    });
    let me = RoomMe {
        name: "  Beto \u{202e}\n".into(),
        character: character.clone(),
    };
    beto.rooms.join(&invitation, me).await.unwrap();
    let room = ana.until("a knock", |room| !room.knocks.is_empty()).await;
    assert_eq!(
        (&*room.knocks[0].name, &room.knocks[0].character),
        ("Beto", &character)
    );
    // Not this time.
    ana.rooms.answer(room.knocks[0].call, false).unwrap();
    let refused = RoomPhase::Out {
        why: RoomOut::Refused,
        until: None,
    };
    beto.until("refused", |room| room.phase == refused).await;
    beto.rooms.leave().await;
    together_with(&ana, &invitation, &[&beto, &caro]).await;
    for ymd in [&ana, &beto, &caro] {
        let room = ymd.until("everybody", |room| room.people.len() == 3).await;
        assert_eq!(names(&room), ["Ana", "Beto", "Caro"]);
        assert_eq!(room.invitation.is_some(), ymd.name == "Ana");
    }

    assert!(beto.rooms.put_out(2).is_err(), "only the host");
    ana.rooms.put_out(1).unwrap();
    let out = RoomPhase::Out {
        why: RoomOut::PutOut,
        until: None,
    };
    beto.until("out", |room| room.phase == out).await;
    caro.until("without them", |room| room.people.len() == 2)
        .await;
    let new = ana.room().invitation.unwrap();
    assert_ne!(new, invitation);
    // What they had is of no use, and who stays is still there.
    beto.rooms.leave().await;
    let no = beto.rooms.join(&invitation, beto.me()).await.unwrap_err();
    assert_eq!(no.code, ErrorCode::RoomNotFound);
    assert!(beto.rooms.room().is_none());
    caro.rooms.listen(true).unwrap();
    ana.until("Caro is there", |room| room.people[1].listens)
        .await;
    assert_eq!(server.cuts(), [""; 0]);
}

/// F18: whoever was refused stops calling, and who is inside stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn another_invitation_leaves_out_who_was_at_the_door() {
    let server = Server::new().await;
    let (ana, beto, caro) = (
        Ymd::new("Ana", &server),
        Ymd::new("Beto", &server),
        Ymd::new("Caro", &server),
    );
    together(&[&ana, &beto]).await;
    let old = ana.room().invitation.unwrap();
    caro.rooms.join(&old, caro.me()).await.unwrap();
    ana.until("a knock", |room| !room.knocks.is_empty()).await;
    assert!(beto.rooms.renew().is_err(), "only the host");
    ana.rooms.renew().unwrap();
    let refused = RoomPhase::Out {
        why: RoomOut::Refused,
        until: None,
    };
    caro.until("refused", |room| room.phase == refused).await;
    let room = ana.until("nobody", |room| room.knocks.is_empty()).await;
    let new = room.invitation.unwrap();
    assert_ne!(new, old);
    caro.rooms.leave().await;
    let no = caro.rooms.join(&old, caro.me()).await.unwrap_err();
    assert_eq!(no.code, ErrorCode::RoomNotFound);
    // The new one is good, also after losing the connection.
    server.cut(0).await;
    ana.until("lost", |room| room.phase == RoomPhase::Lost)
        .await;
    ana.is_in().await;
    together_with(&ana, &new, &[&caro]).await;
    // Beto was there already, and hears of Caro on their own.
    let room = beto.until("everybody", |room| room.people.len() == 3).await;
    assert_eq!(names(&room), ["Ana", "Beto", "Caro"]);
    assert_eq!(server.cuts(), [""; 0]);
}

/// F2, when what the host asks is lost with the connection and nobody knows yet that there is none.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_was_put_out_without_a_connection_does_not_stay() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    together(&[&ana, &beto]).await;
    let old = ana.room().invitation.unwrap();
    server.is_dumb(true);
    ana.rooms.put_out(1).unwrap();
    // The server took it, and did nothing.
    let asked = |server: &Server| {
        let passed = server.passed().into_iter().filter_map(|passed| passed.text);
        passed.filter(|text| text.contains("put_out")).count()
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!((asked(&server), ana.room().people.len()), (0, 1));
    server.cut(0).await;
    server.is_dumb(false);
    let out = RoomPhase::Out {
        why: RoomOut::PutOut,
        until: None,
    };
    beto.until("out", |room| room.phase == out).await;
    // Nor can they come again with what they had.
    beto.rooms.leave().await;
    let no = beto.rooms.join(&old, beto.me()).await.unwrap_err();
    assert_eq!(no.code, ErrorCode::RoomNotFound);
    ana.is_in().await;
    assert_eq!(names(&ana.room()), ["Ana"]);
}

/// The same as `together`, in a room that is open already.
async fn together_with(host: &Ymd, invitation: &str, guests: &[&Ymd]) {
    for guest in guests {
        let many = host.room().people.len();
        guest.rooms.join(invitation, guest.me()).await.unwrap();
        let room = host.until("a knock", |room| !room.knocks.is_empty()).await;
        host.rooms.answer(room.knocks[0].call, true).unwrap();
        host.until("they are in", |room| room.people.len() > many)
            .await;
    }
    let all = host.room().people.len();
    for guest in guests {
        guest
            .until("everybody", |room| room.people.len() == all)
            .await;
    }
}

/// F6, for a guest and for the host. What happened meanwhile is told to whoever comes back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cut_does_not_end_the_room() {
    let server = Server::new().await;
    let (ana, beto, caro) = (
        Ymd::new("Ana", &server),
        Ymd::new("Beto", &server),
        Ymd::new("Caro", &server),
    );
    let item = ana.has(1, 0);
    beto.has(1, 0);
    caro.has(1, 0);
    together(&[&ana, &beto, &caro]).await;
    server.is_down(true);
    server.cut(1).await;
    beto.until("lost", |room| room.phase == RoomPhase::Lost)
        .await;
    let away = |room: &Room| room.people[1].away_until.is_some();
    ana.until("Beto is away", away).await;
    caro.until("Beto is away", away).await;
    ana.rooms.song(Some(item)).await.unwrap();
    server.is_down(false);
    let room = beto.is_in().await;
    assert_eq!(room.me, 1);
    for ymd in [&ana, &beto, &caro] {
        ymd.is_ready(3).await;
        assert!(!away(&ymd.room()));
    }

    server.is_down(true);
    server.cut(0).await;
    ana.until("lost", |room| room.phase == RoomPhase::Lost)
        .await;
    caro.until("Ana is away", |room| room.people[0].away_until.is_some())
        .await;
    // Without the host nobody orders, and she can do nothing either.
    let e = ana.rooms.start().unwrap_err();
    assert_eq!(e.code, ErrorCode::RoomUnreachable);
    caro.rooms.listen(true).unwrap();
    let me = RoomMe {
        name: "Carolina".into(),
        character: None,
    };
    caro.rooms.me(&me).unwrap();
    server.is_down(false);
    ana.is_in().await;
    for ymd in [&ana, &beto, &caro] {
        let is = |room: &Room| {
            let caro = &room.people[2];
            (&*caro.name, caro.listens, room.people[0].away_until) == ("Carolina", true, None)
        };
        ymd.until("Caro listens", is).await;
        assert_eq!(names(&ymd.room()), ["Ana", "Beto", "Carolina"]);
    }
    assert_eq!(server.cuts(), [""; 0]);
}

/// F6: whoever comes in late sees the same time as the others for who lost the connection.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whoever_comes_in_late_sees_how_long_a_place_waits() {
    let server = Server::new().await;
    let (ana, caro) = (Ymd::new("Ana", &server), Ymd::new("Caro", &server));
    let invitation = ana.opens().await;
    let eva = Guest::comes(&ana, &server, "Eva").await;
    drop(eva);
    let is_away = |room: &Room| room.people.len() > 1 && room.people[1].away_until.is_some();
    let until = |room: Room| room.people[1].away_until.unwrap();
    let seen = until(ana.until("Eva is away", is_away).await);
    tokio::time::sleep(Duration::from_secs(4)).await;
    caro.rooms.join(&invitation, caro.me()).await.unwrap();
    let room = ana.until("a knock", |room| !room.knocks.is_empty()).await;
    ana.rooms.answer(room.knocks[0].call, true).unwrap();
    let late = until(caro.until("Eva is away", is_away).await);
    // The server says it in whole seconds.
    assert!((late - seen).abs() < 2000, "{late} and {seen}");
}

/// Cloudflare can start the object of a room again. The host opens it as it was, and the others knock
/// with the invitation they had.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_forgot_the_room_gets_it_again() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    together(&[&ana, &beto]).await;
    ana.rooms.song(Some(item)).await.unwrap();
    beto.is_ready(2).await;
    let invitation = ana.room().invitation;
    server.forgets().await;
    beto.until("at the door", |room| room.phase == RoomPhase::Waiting)
        .await;
    let room = ana.until("a knock", |room| !room.knocks.is_empty()).await;
    assert_eq!((room.phase, room.invitation), (RoomPhase::In, invitation));
    ana.rooms.answer(room.knocks[0].call, true).unwrap();
    for ymd in [&ana, &beto] {
        let room = ymd.is_ready(2).await;
        assert_eq!(names(&room), ["Ana", "Beto"]);
        assert!(room.song.is_some());
    }
    assert_eq!(server.cuts(), [""; 0]);
}

/// Whoever opens it ends it, and nobody looks for it any more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_room_ends_when_the_host_leaves() {
    let server = Server::new().await;
    let (ana, beto, caro) = (
        Ymd::new("Ana", &server),
        Ymd::new("Beto", &server),
        Ymd::new("Caro", &server),
    );
    assert!(!ana.rooms.is_hosting());
    together(&[&ana, &beto, &caro]).await;
    // Only hers would go on spending hours of her account behind a hidden window.
    assert!(ana.rooms.is_hosting());
    assert!(!beto.rooms.is_hosting());
    let again = ana.rooms.open(ana.me()).await.unwrap_err();
    assert_eq!(again.detail, "there is a room already");
    // A guest only leaves.
    beto.rooms.leave().await;
    ana.until("Beto left", |room| room.people.len() == 2).await;
    ana.rooms.leave().await;
    assert!(ana.rooms.room().is_none());
    assert!(!ana.rooms.is_hosting());
    caro.until("over", |room| room.phase == OVER).await;
    let before = server.requests().len();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(server.requests().len(), before);
    // It is still shown until they leave, and then there can be another one.
    caro.rooms.leave().await;
    assert!(caro.rooms.room().is_none());
    caro.opens().await;
}

/// Whoever leaves with something unheard is not taken for somebody who lost the connection.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_leaves_is_heard_however_much_they_did_not_hear() {
    let (origin, reads) = late_reader().await;
    let invitation = Invitation::fresh(ServerName::parse("a.b.workers.dev").unwrap()).unwrap();
    let key = RoomKey::new(&invitation.room, &invitation.secret);
    let address = format!("{origin}/v1/rooms/{}", invitation.room.text());
    let entry = Entry::Host(KEY.into());
    let queue = Arc::new(Queue::default());
    let (link, mut news) = Link::open(address, entry, key, queue, hurry()).unwrap();
    // Nobody hears the rest.
    assert!(matches!(news.recv().await, Some(News::Up)));
    tokio::time::sleep(Duration::from_millis(200)).await;
    link.leave().await;
    assert!(reads.await.unwrap(), "it was not told that they leave");
}

/// S1 and F6 without a word: a network that goes away tells nobody. It is noticed because nothing is
/// answered, and only then: whoever sings alone hears nothing else for a whole song.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_connection_that_says_nothing_is_lost() {
    let server = Server::new().await;
    let patience = Patience {
        heartbeat: Duration::from_millis(100),
        silence: Duration::from_millis(1500),
        ..hurry()
    };
    let invitation = Invitation::fresh(ServerName::parse("a.b.workers.dev").unwrap()).unwrap();
    let key = RoomKey::new(&invitation.room, &invitation.secret);
    let address = format!("{}/v1/rooms/{}", server.origin(), invitation.room.text());
    let queue = Arc::new(Queue::default());
    let entry = Entry::Host(KEY.into());
    let (link, mut news) = Link::open(address, entry, key, Arc::clone(&queue), patience).unwrap();
    assert!(matches!(news.recv().await, Some(News::Up)));
    let sings = async {
        let mut tenths = tokio::time::interval(Duration::from_millis(100));
        for time in 0..=u8::MAX {
            tenths.tick().await;
            queue.sing(Go { turn: 1, time }, Beat::default());
        }
    };
    let lost = async { while !matches!(news.recv().await.unwrap(), News::Lost) {} };
    let while_singing = tokio::time::timeout(Duration::from_secs(4), async {
        tokio::select! {
            () = sings => {}
            () = lost => {}
        }
    });
    assert!(while_singing.await.is_err(), "it was lost while they sang");

    server.is_dumb(true);
    let lost = async { while !matches!(news.recv().await.unwrap(), News::Lost) {} };
    let lost = tokio::time::timeout(Duration::from_secs(20), lost);
    assert!(lost.await.is_ok());
    // Without anybody who says goodbye, it does not wait for long.
    link.leave().await;
}

/// Somebody who sings all the time through a network that can stand still.
struct Singing {
    way: Way,
    queue: Arc<Queue>,
    news: tokio::sync::mpsc::Receiver<News>,
    link: Link,
}

impl Singing {
    async fn to(server: &Server, patience: Patience) -> Self {
        let way = Way::to(server.origin().replace("http://", "")).await;
        let name = ServerName::parse("a.b.workers.dev").unwrap();
        let invitation = Invitation::fresh(name).unwrap();
        let key = RoomKey::new(&invitation.room, &invitation.secret);
        let room = invitation.room.text();
        let address = format!("http://127.0.0.1:{}/v1/rooms/{room}", way.port);
        let queue = Arc::new(Queue::default());
        let entry = Entry::Host(KEY.into());
        let link = Link::open(address, entry, key, Arc::clone(&queue), patience);
        let (link, news) = link.unwrap();
        Self {
            way,
            queue,
            news,
            link,
        }
    }

    fn sings(&self) -> tokio::task::JoinHandle<()> {
        let queue = Arc::clone(&self.queue);
        tokio::spawn(async move {
            let mut tenths = tokio::time::interval(Duration::from_millis(100));
            loop {
                tenths.tick().await;
                queue.sing(Go { turn: 1, time: 1 }, Beat::default());
            }
        })
    }

    /// What is known of the connection next, if it is before a time.
    async fn hears(&mut self, time: Duration) -> Option<&'static str> {
        let next = async {
            loop {
                match self.news.recv().await.unwrap() {
                    News::Quiet(true) => return "quiet",
                    News::Quiet(false) => return "heard",
                    News::Lost => return "lost",
                    _ => {}
                }
            }
        };
        tokio::time::timeout(time, next).await.ok()
    }
}

/// F6: whoever sings knows soon that they may not be heard, and it goes away as soon as something comes.
/// The connection is only given up much later.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whoever_sings_knows_soon_that_nobody_hears() {
    let real = Patience::default();
    assert!(real.sung_quiet < Duration::from_secs(10));
    assert!(real.sung_quiet * 3 <= real.sung_silence && real.sung_silence < real.silence);
    let server = Server::new().await;
    let patience = Patience {
        heartbeat: Duration::from_secs(30),
        silence: Duration::from_secs(60),
        sung_quiet: Duration::from_millis(2500),
        sung_silence: Duration::from_secs(8),
        ..hurry()
    };
    let mut ana = Singing::to(&server, patience).await;
    let secs = Duration::from_secs;
    // Longer than that without a word is nothing while nobody sings.
    assert_eq!(ana.hears(secs(4)).await, None);
    let sings = ana.sings();
    assert_eq!(ana.hears(secs(5)).await, None, "the server answers");

    ana.way.stands(true);
    assert_eq!(ana.hears(secs(6)).await, Some("quiet"));
    // Once is enough.
    assert_eq!(ana.hears(secs(1)).await, None);
    ana.way.stands(false);
    assert_eq!(ana.hears(secs(2)).await, Some("heard"));
    assert_eq!(ana.hears(secs(4)).await, None, "it goes on");

    ana.way.stands(true);
    let since = std::time::Instant::now();
    assert_eq!(ana.hears(secs(6)).await, Some("quiet"));
    assert_eq!(ana.hears(secs(20)).await, Some("lost"));
    assert!(since.elapsed() > secs(6), "{:?}", since.elapsed());
    assert_eq!(server.cuts(), [""; 0]);
    sings.abort();
    ana.link.leave().await;
}

/// F6: what was said while the network stood still gets to the server at once. It takes nobody for
/// somebody who says too much, and the song goes on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_network_that_stands_still_puts_nobody_out() {
    let server = Server::new().await;
    let mut ana = Singing::to(&server, Patience::default()).await;
    let sings = ana.sings();
    let voices = || {
        let passed = server.passed().into_iter();
        passed.filter(|passed| passed.sealed.is_some()).count()
    };
    tokio::time::sleep(Duration::from_secs(2)).await;
    ana.way.stands(true);
    tokio::time::sleep(Duration::from_secs(9)).await;
    let before = voices();
    ana.way.stands(false);
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(server.cuts(), [""; 0]);
    let later = voices() - before;
    // What was on its way, and then ten in a second. What waited for longer is no use.
    assert!((40..=100).contains(&later), "{later}");
    let wait = Duration::from_millis(10);
    assert_eq!(ana.hears(wait).await, Some("quiet"));
    assert_eq!(ana.hears(wait).await, Some("heard"));
    assert_eq!(ana.hears(wait).await, None);
    sings.abort();
    ana.link.leave().await;
}

/// It is looked for during a time, and not for ever.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_connection_that_does_not_come_back_ends_the_room() {
    let server = Server::new().await;
    let patience = Patience {
        lost: Duration::from_millis(600),
        ..hurry()
    };
    let ana = Ymd::with_patience("Ana", &server, patience);
    ana.opens().await;
    server.is_down(true);
    server.cut(0).await;
    let lost = RoomPhase::Out {
        why: RoomOut::Lost,
        until: None,
    };
    ana.until("lost for good", |room| room.phase == lost).await;
    assert!(ana.rooms.start().is_err());
}

/// F6: the time that a place waits is counted from the last cut, although the connection did not last
/// between one and the other.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn each_cut_has_all_its_time() {
    let server = Server::new().await;
    let patience = Patience {
        lost: Duration::from_secs(3),
        ..hurry()
    };
    let ana = Ymd::with_patience("Ana", &server, patience);
    ana.opens().await;
    for _ in 0..3 {
        server.is_down(true);
        server.cut(0).await;
        ana.until("lost", |room| room.phase == RoomPhase::Lost)
            .await;
        tokio::time::sleep(Duration::from_millis(1800)).await;
        server.is_down(false);
        let room = ana.until("again", |room| room.phase != RoomPhase::Lost);
        assert_eq!(room.await.phase, RoomPhase::In);
    }
}

/// F6: it looks for the connection until the very end of that time, and not until the last wait that
/// fits in it whole.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn it_looks_until_the_end() {
    let server = Server::new().await;
    let patience = Patience {
        wait: Duration::from_secs(2),
        longest_wait: Duration::from_secs(2),
        lost: Duration::from_secs(5),
        ..hurry()
    };
    let ana = Ymd::with_patience("Ana", &server, patience);
    ana.opens().await;
    server.is_down(true);
    server.cut(0).await;
    // It looks after 2 s, after 4 and once more at the end.
    tokio::time::sleep(Duration::from_millis(4400)).await;
    server.is_down(false);
    let room = ana.until("again", |room| room.phase != RoomPhase::Lost);
    assert_eq!(room.await.phase, RoomPhase::In);
}

/// F7, before coming in and once inside.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_daily_limit_is_told() {
    let server = Server::new().await;
    let ana = Ymd::new("Ana", &server);
    ana.opens().await;
    let limit = Answer {
        status: 429,
        headers: String::new(),
        body: "error code: 1027".into(),
    };
    server.answers(Some(limit));
    server.cut(0).await;
    let is = |room: &Room| {
        matches!(
            room.phase,
            RoomPhase::Out {
                why: RoomOut::Limit,
                ..
            }
        )
    };
    let room = ana.until("the limit", is).await;
    let tomorrow = chrono::Utc::now().date_naive() + chrono::Days::new(1);
    let midnight = tomorrow.and_time(chrono::NaiveTime::MIN).and_utc();
    let RoomPhase::Out { until, .. } = room.phase else {
        unreachable!()
    };
    assert_eq!(until, Some(midnight.timestamp_millis()));
    ana.rooms.leave().await;
    let e = ana.rooms.open(ana.me()).await.unwrap_err();
    assert_eq!(e.code, ErrorCode::RoomLimit);
    assert_eq!(e.detail, midnight.to_rfc3339());
    assert!(ana.rooms.room().is_none());
}

/// S6: neither what is pasted nor what a server answers takes ymd anywhere else.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_invitation_cannot_lead_elsewhere() {
    let (server, other) = (Server::new().await, Server::new().await);
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let invitation = ana.opens().await;
    let pieces = invitation.split_once('#').unwrap().1;
    for place in [
        "http://ymd-rooms.ana.workers.dev/",
        "https://ymd-rooms.ana.workers.dev.evil.com/",
        "https://evil.com/",
        "https://ana@evil.workers.dev:8443/",
        "https://127.0.0.1/",
    ] {
        let bad = format!("{place}#{pieces}");
        for e in [
            beto.rooms.read(&bad).unwrap_err(),
            beto.rooms.join(&bad, beto.me()).await.unwrap_err(),
        ] {
            assert_eq!(e.code, ErrorCode::RoomInvitation, "{place}");
            assert!(!e.detail.contains(pieces) && !e.detail.contains("evil"));
        }
    }
    assert_eq!(server.requests().len(), 1);
    for status in [301, 302, 307, 308] {
        server.answers(Some(Answer {
            status,
            headers: format!(
                "Location: {}/v1/rooms/{}\r\n",
                other.origin(),
                "a".repeat(22)
            ),
            body: String::new(),
        }));
        let e = beto.rooms.join(&invitation, beto.me()).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::RoomUnreachable, "{status}");
    }
    a_moment().await;
    assert_eq!(other.requests().len(), 0);
}

/// Each answer says what to do about it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn why_there_is_no_way_in_is_told() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    for (status, code) in [
        (403, ErrorCode::RoomServerMissing),
        (404, ErrorCode::RoomServerMissing),
        (200, ErrorCode::RoomUnreachable),
        (500, ErrorCode::RoomUnreachable),
        (503, ErrorCode::RoomUnreachable),
    ] {
        server.answers(Some(Answer {
            status,
            headers: String::new(),
            body: "<html>".repeat(2000),
        }));
        let e = ana.rooms.open(ana.me()).await.unwrap_err();
        assert_eq!(e.code, code, "{status}");
        assert!(!e.detail.contains("127.0.0.1"), "{}", e.detail);
        assert!(ana.rooms.room().is_none());
    }
    // Somebody took the server away in Cloudflare, before opening a room and with one open. To a guest
    // it is the room that is not there.
    let gone = Answer {
        status: 404,
        headers: String::new(),
        body: "error code: 1042".into(),
    };
    server.answers(None);
    let invitation = ana.opens().await;
    server.answers(Some(gone));
    let e = beto.rooms.join(&invitation, beto.me()).await.unwrap_err();
    assert_eq!(e.code, ErrorCode::RoomNotFound);
    server.cut(0).await;
    let lost = RoomPhase::Out {
        why: RoomOut::Lost,
        until: None,
    };
    ana.until("there is no server", |room| room.phase == lost)
        .await;
    ana.rooms.leave().await;
    let e = ana.rooms.open(ana.me()).await.unwrap_err();
    assert_eq!(e.code, ErrorCode::RoomServerMissing);
    server.answers(None);
    server.is_down(true);
    let e = ana.rooms.open(ana.me()).await.unwrap_err();
    assert_eq!(e.code, ErrorCode::RoomUnreachable);
    server.is_down(false);
    // Somebody who gets tired of waiting at the door.
    let invitation = ana.opens().await;
    beto.rooms.join(&invitation, beto.me()).await.unwrap();
    ana.until("a knock", |room| room.knocks.len() == 1).await;
    beto.rooms.leave().await;
    ana.until("nobody", |room| room.knocks.is_empty()).await;
}
