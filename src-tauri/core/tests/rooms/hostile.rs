//! Who is no ymd: a guest that says what they want, and a server that somebody changed. Neither of them
//! can hold the others, nor take this computer.

use super::server::{a_moment, Server};
use super::ymd::{hurry, together, Told, Ymd};
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{FutureExt, SinkExt, StreamExt};
use pretty_assertions::assert_eq;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::protocol::Role;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;
use ymd_core::karaoke::share::Beat;
use ymd_core::model::{
    Room, RoomCopy, RoomOut, RoomPhase, RoomTurnState as Turn, SingDifficulty, SingOrder, SingPhase,
};
use ymd_core::rooms::accept::accept;
use ymd_core::rooms::beat::{self, Go};
use ymd_core::rooms::invite::{encode, Invitation, ServerName};
use ymd_core::rooms::link::{Entry, Link, News, Patience};
use ymd_core::rooms::parts;
use ymd_core::rooms::queue::Queue;
use ymd_core::rooms::say::{Card, Chosen, Order, Said};
use ymd_core::rooms::seal::{RoomKey, Sealer};
use ymd_core::rooms::wire::{frame, Channel, FromServer, ALL};

type Ws = WebSocketStream<TcpStream>;

fn card(name: &str) -> Card {
    Card {
        name: name.into(),
        character: None,
        ymd: String::new(),
    }
}

async fn head(stream: &mut TcpStream) -> String {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(stream.read_u8().await.unwrap());
    }
    String::from_utf8(head).unwrap()
}

/// Calls at the door of a room. Returns what the server answers too.
async fn calls(server: &Server, invitation: &Invitation) -> (String, TcpStream) {
    let origin = server.origin();
    let to = origin.strip_prefix("http://").unwrap();
    let mut tcp = TcpStream::connect(to).await.unwrap();
    let asks = format!(
        "GET /v1/rooms/{} HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
         Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: AAAAAAAAAAAAAAAAAAAAAA==\r\n\
         Authorization: Door {}\r\n\r\n",
        invitation.room.text(),
        invitation.door.text()
    );
    tcp.write_all(asks.as_bytes()).await.unwrap();
    let head = head(&mut tcp).await;
    (head, tcp)
}

/// A guest with a program of their own, and with the key of the room.
pub struct Guest {
    sink: SplitSink<Ws, Message>,
    stream: SplitStream<Ws>,
    sealer: Sealer,
    pub id: u8,
}

impl Guest {
    pub async fn comes(host: &Ymd, server: &Server, name: &str) -> Self {
        let invitation = Invitation::parse(&host.room().invitation.unwrap()).unwrap();
        let key = RoomKey::new(&invitation.room, &invitation.secret);
        let (head, tcp) = calls(server, &invitation).await;
        assert!(head.starts_with("HTTP/1.1 101"));
        let ws = WebSocketStream::from_raw_socket(tcp, Role::Client, None).await;
        let (mut sink, stream) = ws.split();
        let card = serde_json::to_vec(&card(name)).unwrap();
        let card = encode(&key.seal_card(&card).unwrap());
        let knock = format!(r#"{{"t":"knock","card":"{card}"}}"#);
        sink.send(Message::text(knock)).await.unwrap();
        let room = host.until("a knock", |room| !room.knocks.is_empty()).await;
        host.rooms.answer(room.knocks[0].call, true).unwrap();
        let mut guest = Self {
            sink,
            stream,
            sealer: Sealer::new(key).unwrap(),
            id: 0,
        };
        while guest.id == 0 {
            if let Some(Ok(Message::Text(text))) = guest.stream.next().await {
                if let Some(FromServer::In { you, .. }) = FromServer::read(&text) {
                    guest.id = you;
                }
            }
        }
        guest
    }

    /// Whether they could still say it.
    pub async fn says(&mut self, channel: Channel, plain: &[u8]) -> bool {
        // What comes is taken, so that nobody has to wait for them.
        while let Some(Some(Ok(_))) = self.stream.next().now_or_never() {}
        let sealed = self.sealer.seal(channel, self.id, plain).unwrap();
        let message = Message::binary(frame(channel, ALL, &sealed));
        self.sink.send(message).await.is_ok()
    }
}

/// A server that lets everybody in and then says what the test wants.
struct Hostile {
    origin: String,
    came: mpsc::Receiver<Ws>,
    times: Arc<AtomicUsize>,
}

const IN: &str = r#"{"t":"in","you":1,"seat":"aaaa","left":14000,"people":[0,1]}"#;

impl Hostile {
    async fn new() -> Self {
        Self::that_says(Some(IN)).await
    }

    /// `first` is what it says to whoever comes, if it says something.
    async fn that_says(first: Option<&'static str>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let (comes, came) = mpsc::channel(8);
        let times = Arc::<AtomicUsize>::default();
        let count = Arc::clone(&times);
        tokio::spawn(async move {
            while let Ok((mut tcp, _)) = listener.accept().await {
                count.fetch_add(1, Ordering::Relaxed);
                let head = head(&mut tcp).await;
                let key = head.lines().find_map(|line| {
                    let (name, value) = line.split_once(": ")?;
                    name.eq_ignore_ascii_case("sec-websocket-key")
                        .then_some(value)
                });
                let answer = format!(
                    "HTTP/1.1 101 S\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                     Sec-WebSocket-Accept: {}\r\n\r\n",
                    accept(key.unwrap())
                );
                tcp.write_all(answer.as_bytes()).await.unwrap();
                let mut ws = WebSocketStream::from_raw_socket(tcp, Role::Server, None).await;
                if let Some(first) = first {
                    ws.send(Message::text(first)).await.unwrap();
                }
                // Nobody takes it once the test is over.
                let _ = comes.send(ws).await;
            }
        });
        Self {
            origin,
            came,
            times,
        }
    }

    /// Somebody comes into a room of this server, and gives its end of the connection.
    async fn takes(&mut self, ymd: &Ymd, invitation: &Invitation) -> Ws {
        let link = invitation.link();
        ymd.rooms.join(&link, ymd.me()).await.unwrap();
        self.came.recv().await.unwrap()
    }

    fn guest(&self, name: &'static str) -> Ymd {
        Ymd::at(name, self.origin.clone(), None, hurry())
    }
}

fn invitation() -> Invitation {
    let server = ServerName::parse("ymd-rooms.eva.workers.dev").unwrap();
    Invitation::fresh(server).unwrap()
}

const LOST: RoomPhase = RoomPhase::Out {
    why: RoomOut::Lost,
    until: None,
};

/// F2 and S7: two guests change their name as often as the server lets them. It takes nothing of what
/// the host says to the others, and whoever is put out goes out at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_says_too_much_holds_nobody() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    together(&[&ana, &beto]).await;
    let mut guests = Vec::new();
    for name in ["Eva", "Eve"] {
        guests.push(Guest::comes(&ana, &server, name).await);
    }
    let ids: Vec<_> = guests.iter().map(|guest| guest.id).collect();
    let orders = || {
        let passed = server.passed().into_iter();
        passed
            .filter(|passed| passed.from == Some(0) && passed.sealed.is_some())
            .count()
    };
    let before = orders();
    let floods = guests.into_iter().map(|mut guest| {
        tokio::spawn(async move {
            let start = Instant::now();
            for n in 1..u32::MAX {
                let said = Said::Card(card(&format!("Eva {n}")));
                let said = serde_json::to_vec(&said).unwrap();
                if !guest.says(Channel::Said, &said).await {
                    return;
                }
                let next = start + Duration::from_secs_f64(f64::from(n) / 19.0);
                tokio::time::sleep_until(next.into()).await;
            }
        })
    });
    let floods: Vec<_> = floods.collect();
    tokio::time::sleep(Duration::from_secs(4)).await;
    // More than 150 names, and everybody was told some times of the last ones.
    let told = orders() - before;
    assert!((2..=8).contains(&told), "{told}");
    let asked = Instant::now();
    for id in &ids {
        ana.rooms.put_out((*id).into()).unwrap();
    }
    for flood in floods {
        flood.await.unwrap();
    }
    assert!(asked.elapsed() < Duration::from_secs(2), "{asked:?}");
    beto.until("without them", |room| room.people.len() == 2)
        .await;
    assert_eq!(server.cuts(), [""; 0]);
}

/// S7: what a server says has a limit, a lot larger than what can be said in a room. Past it there is
/// no room, and nobody looks for it again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_says_too_much_is_left() {
    let mut server = Hostile::new().await;
    let beto = server.guest("Beto");
    let mut ws = server.takes(&beto, &invitation()).await;
    beto.rooms.listen(true).unwrap();
    let back = || Message::text(r#"{"t":"back","id":0}"#);
    // All that waits after a network that stopped comes at once.
    for _ in 0..1500 {
        ws.feed(back()).await.unwrap();
    }
    ws.send(Message::text(r#"{"t":"away","id":1}"#))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(beto.room().phase, RoomPhase::In);
    // And this has no end.
    let start = Instant::now();
    while ws.send(back()).await.is_ok() {
        assert!(start.elapsed() < Duration::from_secs(30));
    }
    beto.until("it is left", |room| room.phase == LOST).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(server.times.load(Ordering::Relaxed), 1);
}

/// S7: one that answers the call and then says nothing is none, however long each time takes. Nobody
/// waits for it without end.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_says_nothing_is_left() {
    let mut server = Hostile::that_says(None).await;
    let patience = Patience {
        silence: Duration::from_millis(400),
        lost: Duration::from_millis(1500),
        ..hurry()
    };
    let invitation = invitation();
    let key = RoomKey::new(&invitation.room, &invitation.secret);
    let address = format!("{}/v1/rooms/{}", server.origin, invitation.room.text());
    let entry = Entry::Guest(invitation.door, card("Beto"));
    let queue = Arc::new(Queue::default());
    let (_link, mut news) = Link::open(address, entry, key, queue, patience).unwrap();
    let gone = async { while !matches!(news.recv().await, Some(News::Gone(_))) {} };
    let mut open = Vec::new();
    tokio::select! {
        () = gone => {}
        () = async { while let Some(ws) = server.came.recv().await { open.push(ws) } } => {}
        () = tokio::time::sleep(Duration::from_secs(10)) => panic!("it looks for it for ever"),
    }
    assert!(server.times.load(Ordering::Relaxed) > 1);
}

/// The same with pieces of a message that never ends, which are not even one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_message_without_an_end_is_left() {
    let mut server = Hostile::new().await;
    let beto = server.guest("Beto");
    let mut ws = server.takes(&beto, &invitation()).await;
    // The first piece of a text, and then empty ones.
    let tcp = ws.get_mut();
    tcp.write_all(&[0x01, 0x00]).await.unwrap();
    let pieces = [0; 64 * 1024];
    let mut sent = 0;
    while tcp.write_all(&pieces).await.is_ok() {
        sent += pieces.len();
        assert!(sent < 64 * 1024 * 1024);
    }
    beto.until("it is left", |room| room.phase == LOST).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(server.times.load(Ordering::Relaxed), 1);
}

/// S7: each song takes some work, and only the one that there is now is worth it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_of_songs_is_not_all_read() {
    const SONGS: u32 = 12;
    let mut server = Hostile::new().await;
    let beto = server.guest("Beto");
    let invitation = invitation();
    let mut ws = server.takes(&beto, &invitation).await;
    let key = RoomKey::new(&invitation.room, &invitation.secret);
    let mut host = Sealer::new(key).unwrap();
    // Two messages that turn into some megabytes.
    let large = format!(
        r#"{{"version":1,"ms":60000,"marks":"words","lines":[],"sure":[],"notes":[],"loudness":[],"pitch":[{}null]}}"#,
        "null,".repeat(560_000)
    );
    let texts = parts::cut(large.as_bytes()).unwrap();
    assert_eq!(texts.len(), 2);
    for song in 1..=SONGS {
        let is = Chosen {
            extractor: "Youtube".into(),
            id: "SkVqJ1SGeL0".into(),
            title: song.to_string(),
            ms: 60_000,
            parts: 2,
        };
        let is = Some(is);
        let parts = (0..).zip(texts.clone());
        let parts = parts.map(|(part, data)| Order::Part { song, part, data });
        for order in std::iter::once(Order::Song { song, is }).chain(parts) {
            let order = serde_json::to_vec(&order).unwrap();
            let sealed = host.seal(Channel::Orders, 0, &order).unwrap();
            let message = Message::binary(frame(Channel::Orders, 0, &sealed));
            ws.send(message).await.unwrap();
        }
        // More than what it takes to read one of them, in any computer.
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    // Whatever it was, they do not have it, and that is only known after reading it.
    let title = |room: &Room| {
        let song = room.song.as_ref()?;
        let read = room.people.iter().any(|p| p.copy == RoomCopy::Missing);
        (read || song.error.is_some()).then(|| song.title.clone())
    };
    let last = SONGS.to_string();
    beto.until("the last one", |room| title(room).as_ref() == Some(&last))
        .await;
    let read: BTreeSet<_> = beto
        .told()
        .iter()
        .filter_map(|told| match told {
            Told::Room(room) => title(room),
            _ => None,
        })
        .collect();
    assert!(read.len() <= 8, "{read:?}");
}

/// S4: the server says that this is another room with the same name, or that somebody just came in, and
/// repeats what the host said before.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_the_server_repeats_is_not_heard() {
    let mut server = Hostile::new().await;
    let invitation = invitation();
    let key = RoomKey::new(&invitation.room, &invitation.secret);
    let address = format!("{}/v1/rooms/{}", server.origin, invitation.room.text());
    let entry = Entry::Guest(invitation.door.clone(), card("Beto"));
    let queue = Arc::<Queue>::default();
    let opened = Link::open(address, entry, Arc::clone(&key), queue, hurry());
    let (link, mut news) = opened.unwrap();
    let mut ws = server.came.recv().await.unwrap();
    let (mut host, mut again) = (Sealer::new(key.clone()).unwrap(), Sealer::new(key).unwrap());
    let order = |song| serde_json::to_vec(&Order::Song { song, is: None }).unwrap();
    let says = |of: &mut Sealer, song| {
        let sealed = of.seal(Channel::Orders, 0, &order(song)).unwrap();
        Message::binary(frame(Channel::Orders, 0, &sealed))
    };
    let (first, second) = (says(&mut host, 1), says(&mut host, 2));
    let other = |seat: &str| Message::text(IN.replace("aaaa", seat));
    for message in [
        first.clone(),
        first.clone(),
        other("bbbb"),
        first.clone(),
        second.clone(),
        other("cccc"),
        first.clone(),
        second.clone(),
        // A host that comes again is another one.
        says(&mut again, 3),
    ] {
        ws.send(message).await.unwrap();
    }
    let mut hears = async |until| {
        let mut heard = Vec::new();
        while heard.last() != Some(&until) {
            if let News::Ordered(0, Order::Song { song, .. }) = news.recv().await.unwrap() {
                heard.push(song);
            }
        }
        heard
    };
    assert_eq!(hears(3).await, [1, 2, 3]);
    // Nor in another connection, once there is no place for them.
    drop(ws);
    let mut ws = server.came.recv().await.unwrap();
    for message in [first, second, says(&mut host, 4)] {
        ws.send(message).await.unwrap();
    }
    assert_eq!(hears(4).await, [4]);
    link.leave().await;
}

/// S7 and F16: who sings says with every beat that they begin again, and the song does not open each time.
/// Whoever closes it does not hear it again in that turn.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_sings_does_not_open_the_song_again_and_again() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    together(&[&ana, &beto]).await;
    let mut eva = Guest::comes(&ana, &server, "Eva").await;
    ana.rooms.song(Some(item)).await.unwrap();
    for ymd in [&ana, &beto] {
        let ready = |room: &Room| {
            let me = room
                .people
                .iter()
                .find(|person| person.id == u16::from(room.me));
            me.is_some_and(|me| me.copy == RoomCopy::Ready) && room.people.len() == 3
        };
        ymd.until("ready", ready).await;
    }
    let who = [eva.id, eva.id];
    ana.rooms.turns(&who, SingDifficulty::Normal).unwrap();
    ana.rooms.start().unwrap();
    let room = beto.until("playing", |room| room.playing).await;
    let turns: Vec<_> = room.turns.iter().map(|turn| turn.turn).collect();
    let opened = |ymd: &Ymd| {
        let opens = ymd.states(|state| state.remote && state.phase == SingPhase::Loading);
        let runs: BTreeSet<_> = opens.iter().map(|state| state.run_id.to_string()).collect();
        runs.len()
    };
    for time in 0..60_u8 {
        let (turn, ms) = (turns[0], u64::from(time) * 100);
        let beat = Beat {
            ms,
            ..Beat::default()
        };
        let beat = beat::write(Go { turn, time }, &beat);
        assert!(eva.says(Channel::Voice, &beat).await);
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    for ymd in [&ana, &beto] {
        assert!((1..=2).contains(&opened(ymd)), "{}", opened(ymd));
    }

    ana.rooms.skip(turns[0]).unwrap();
    beto.until("the next turn", |room| room.turns[0].state == Turn::Left)
        .await;
    let before = [&ana, &beto].map(opened);
    let mut closed = false;
    for tenth in 0..60_u64 {
        // Every two seconds they begin again.
        let (turn, time) = (turns[1], u8::try_from(tenth / 20).unwrap());
        let ms = tenth * 100;
        let beat = Beat {
            ms,
            ..Beat::default()
        };
        let beat = beat::write(Go { turn, time }, &beat);
        assert!(eva.says(Channel::Voice, &beat).await);
        tokio::time::sleep(Duration::from_millis(100)).await;
        if !closed && opened(&beto) > before[1] {
            let song = beto.states(|state| state.remote).pop().unwrap();
            assert!(beto.order(&song, SingOrder::Stop));
            closed = true;
        }
    }
    assert!(closed);
    let after = [&ana, &beto].map(opened);
    assert_eq!(after[1], before[1] + 1);
    assert!(after[0] > before[0] + 1, "{after:?}");
    assert_eq!(server.cuts(), [""; 0]);
}

/// F2: whoever has the invitation can take every place at the door, and stay. The others are told that
/// there is no place, and with another invitation the door is free again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_keeps_the_door_busy_is_left_outside_it() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let old = ana.opens().await;
    let invitation = Invitation::parse(&old).unwrap();
    let mut there = Vec::new();
    for _ in 0..4 {
        let (head, tcp) = calls(&server, &invitation).await;
        assert!(head.starts_with("HTTP/1.1 101"));
        there.push(tcp);
    }
    let (head, _) = calls(&server, &invitation).await;
    assert!(head.starts_with("HTTP/1.1 409"), "{head}");

    let before = server.requests().len();
    beto.rooms.join(&old, beto.me()).await.unwrap();
    let full = RoomPhase::Out {
        why: RoomOut::Full,
        until: None,
    };
    beto.until("full", |room| room.phase == full).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(server.requests().len(), before + 1, "it calls only once");
    beto.rooms.leave().await;

    ana.rooms.renew().unwrap();
    let another = |room: &Room| room.invitation.as_ref().is_some_and(|new| *new != old);
    let new = ana.until("another", another).await.invitation.unwrap();
    // The server hears of it a little later.
    while !calls(&server, &invitation).await.0.contains(" 404 ") {
        a_moment().await;
    }
    beto.rooms.join(&new, beto.me()).await.unwrap();
    let call = ana.until("a knock", |room| !room.knocks.is_empty()).await;
    ana.rooms.answer(call.knocks[0].call, true).unwrap();
    beto.is_in().await;
}
