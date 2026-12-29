//! Telegram's servers for tests: they speak enough of its protocol (MTProto 2.0,
//! <https://core.telegram.org/mtproto/description>) for a bot to log in and send a file. Everything
//! goes well unless they are told otherwise.
//!
//! They can't prove that they are Telegram, so ymd starts with the key already agreed on.

use grammers_crypto::aes::{ige_decrypt, ige_encrypt};
use grammers_tl_types::functions::{auth, help, messages, upload};
use grammers_tl_types::functions::{GetFutureSalts, InitConnection, InvokeWithLayer};
use grammers_tl_types::{enums, types, Deserializable, Identifiable, Serializable};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ymd_core::telegram::direct::STAND_IN_KEY as KEY;

pub const LOGIN: u32 = auth::ImportBotAuthorization::CONSTRUCTOR_ID;
pub const LOGOUT: u32 = auth::LogOut::CONSTRUCTOR_ID;
pub const PART: u32 = upload::SaveBigFilePart::CONSTRUCTOR_ID;
pub const COVER: u32 = upload::SaveFilePart::CONSTRUCTOR_ID;
pub const MESSAGE: u32 = messages::SendMedia::CONSTRUCTOR_ID;
pub const HELLO: u32 = InvokeWithLayer::<()>::CONSTRUCTOR_ID;

/// What they do with a request, instead of what they should.
#[derive(Clone, Copy)]
pub enum Reply {
    Error(i32, &'static str),
    /// Do what it asks, and close the connection without a word.
    Silence,
    /// Close the connection as if it had never arrived.
    HangUp,
    /// Never answer.
    Freeze,
    /// Send what is no answer to anything, for another session.
    Nonsense,
    /// Say that what it was signed with is old, which happens every hour, and with what to do it.
    Renew,
}

/// A part of a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub size: usize,
    pub digest: [u8; 32],
}

#[derive(Default)]
struct State {
    replies: HashMap<u32, VecDeque<Reply>>,
    /// Every request, by what it was.
    asked: Vec<u32>,
    hellos: Vec<InitConnection<help::GetConfig>>,
    logins: Vec<auth::ImportBotAuthorization>,
    files: HashMap<i64, BTreeMap<i32, Part>>,
    covers: HashMap<i64, Vec<u8>>,
    messages: Vec<messages::SendMedia>,
    open: usize,
    /// It was told to leave, and has not entered again.
    out: bool,
    /// The data of the app are of no use.
    refusing: bool,
    delay: Duration,
    last: i64,
}

#[derive(Clone)]
pub struct Servers {
    pub address: SocketAddrV4,
    state: Arc<Mutex<State>>,
}

impl Servers {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let SocketAddr::V4(address) = listener.local_addr().unwrap() else {
            unreachable!("it was asked for one of these")
        };
        let me = Self {
            address,
            state: Arc::default(),
        };
        let server = me.clone();
        std::thread::spawn(move || {
            for connection in listener.incoming().flatten() {
                let server = server.clone();
                std::thread::spawn(move || {
                    server.state.lock().unwrap().open += 1;
                    // An error is a client that left.
                    let _ = server.attend(connection);
                    server.state.lock().unwrap().open -= 1;
                });
            }
        });
        me
    }

    /// The next time they are asked for that, they do this.
    pub fn next(&self, what: u32, reply: Reply) {
        let mut state = self.state.lock().unwrap();
        state.replies.entry(what).or_default().push_back(reply);
    }

    /// Whether they stop taking the data of the app.
    pub fn refuse_data(&self, refusing: bool) {
        self.state.lock().unwrap().refusing = refusing;
    }

    /// From now on, they take this long to answer.
    pub fn answers_after(&self, delay: Duration) {
        self.state.lock().unwrap().delay = delay;
    }

    pub fn asked_for(&self, what: u32) -> usize {
        let state = self.state.lock().unwrap();
        state.asked.iter().filter(|asked| **asked == what).count()
    }

    pub fn asked(&self) -> usize {
        self.state.lock().unwrap().asked.len()
    }

    pub fn connections(&self) -> usize {
        self.state.lock().unwrap().open
    }

    pub fn hellos(&self) -> Vec<InitConnection<help::GetConfig>> {
        self.state.lock().unwrap().hellos.clone()
    }

    pub fn logins(&self) -> Vec<auth::ImportBotAuthorization> {
        self.state.lock().unwrap().logins.clone()
    }

    pub fn messages(&self) -> Vec<messages::SendMedia> {
        self.state.lock().unwrap().messages.clone()
    }

    /// Of the files that arrived.
    pub fn names(&self) -> Vec<String> {
        let name = |message: messages::SendMedia| {
            let enums::InputMedia::UploadedDocument(media) = message.media else {
                panic!("it is not a file: {:?}", message.media)
            };
            let enums::InputFile::Big(file) = media.file else {
                panic!("it is not large: {:?}", media.file)
            };
            file.name
        };
        self.messages().into_iter().map(name).collect()
    }

    /// The parts they have of a file, in order, if there is none missing.
    pub fn file(&self, file: &enums::InputFile) -> Vec<Part> {
        let enums::InputFile::Big(file) = file else {
            panic!("it is not large: {file:?}")
        };
        let state = self.state.lock().unwrap();
        let parts = &state.files[&file.id];
        let numbers: Vec<i32> = parts.keys().copied().collect();
        assert_eq!(numbers, (0..file.parts).collect::<Vec<_>>());
        parts.values().cloned().collect()
    }

    pub fn cover(&self, file: &enums::InputFile) -> Vec<u8> {
        let enums::InputFile::File(file) = file else {
            panic!("it is not a small file: {file:?}")
        };
        self.state.lock().unwrap().covers[&file.id].clone()
    }

    fn attend(&self, mut connection: TcpStream) -> std::io::Result<()> {
        connection.set_nodelay(true)?;
        let mut sequence = 0;
        loop {
            let mut size = [0; 4];
            connection.read_exact(&mut size)?;
            let mut frame = vec![0; u32::from_le_bytes(size) as usize - 4];
            connection.read_exact(&mut frame)?;
            // Between the number of the frame and its checksum.
            let packet = &mut frame[4..];
            let end = packet.len() - 4;
            let (session, requests) = open(&mut packet[..end]);
            for (id, body) in requests {
                let what = u32::from_le_bytes(body[..4].try_into().unwrap());
                let known = self.is_known(what);
                let (reply, delay) = {
                    let mut state = self.state.lock().unwrap();
                    if known {
                        state.asked.push(what);
                    }
                    let reply = state.replies.get_mut(&what).and_then(VecDeque::pop_front);
                    (reply, state.delay)
                };
                std::thread::sleep(if known { delay } else { Duration::ZERO });
                let mut session = session;
                let answer = match reply {
                    Some(Reply::HangUp) => return Ok(()),
                    Some(Reply::Freeze) => {
                        // Until it leaves.
                        while connection.read(&mut [0; 1024])? > 0 {}
                        return Ok(());
                    }
                    Some(Reply::Silence) => {
                        self.answer(what, &body);
                        return Ok(());
                    }
                    Some(Reply::Nonsense) => {
                        session = [9; 8];
                        Some(vec![0; 4])
                    }
                    Some(Reply::Error(code, name)) => {
                        if what == LOGIN {
                            self.answer(what, &body);
                        }
                        let error = types::RpcError {
                            error_code: code,
                            error_message: name.into(),
                        };
                        Some(enums::RpcError::from(error).to_bytes())
                    }
                    Some(Reply::Renew) => {
                        let renewal = types::BadServerSalt {
                            bad_msg_id: id,
                            bad_msg_seqno: 1,
                            error_code: 48,
                            new_server_salt: 5,
                        };
                        Some(enums::BadMsgNotification::from(renewal).to_bytes())
                    }
                    None => self.answer(what, &body),
                };
                let Some(answer) = answer else { continue };
                let result = match reply {
                    Some(Reply::Renew) => answer,
                    None if what == GetFutureSalts::CONSTRUCTOR_ID => salts(id),
                    // Of which request it is.
                    _ => [
                        &0xf35c_6d01_u32.to_le_bytes()[..],
                        &id.to_le_bytes(),
                        &answer,
                    ]
                    .concat(),
                };
                let packet = close(session, self.next_id(), &result);
                connection.write_all(&frame_of(sequence, &packet))?;
                sequence += 1;
            }
        }
    }

    /// The rest is of the protocol.
    fn is_known(&self, what: u32) -> bool {
        [LOGIN, LOGOUT, PART, COVER, MESSAGE, HELLO].contains(&what)
    }

    fn next_id(&self) -> i64 {
        let now = i64::try_from(now().as_secs()).unwrap();
        let mut state = self.state.lock().unwrap();
        state.last = (state.last + 4).max(now << 32 | 1);
        state.last
    }

    /// Does it, and says what it answers.
    fn answer(&self, what: u32, body: &[u8]) -> Option<Vec<u8>> {
        let mut state = self.state.lock().unwrap();
        let error = match what {
            HELLO if state.refusing => Some((400, "CONNECTION_API_ID_INVALID")),
            PART | COVER | MESSAGE if state.out => Some((401, "AUTH_KEY_UNREGISTERED")),
            _ => None,
        };
        if let Some((error_code, name)) = error {
            let error_message = name.into();
            let error = types::RpcError {
                error_code,
                error_message,
            };
            return Some(enums::RpcError::from(error).to_bytes());
        }
        Some(match what {
            HELLO => {
                // After what it is and the layer.
                let hello = InitConnection::from_boxed_bytes(&body[8..]).unwrap();
                state.hellos.push(hello);
                config()
            }
            LOGIN => {
                let login = auth::ImportBotAuthorization::from_boxed_bytes(body).unwrap();
                state.logins.push(login);
                state.out = false;
                let authorization = types::auth::Authorization {
                    setup_password_required: false,
                    otherwise_relogin_days: None,
                    tmp_sessions: None,
                    future_auth_token: None,
                    user: types::UserEmpty { id: 5 }.into(),
                };
                enums::auth::Authorization::from(authorization).to_bytes()
            }
            LOGOUT => {
                state.out = true;
                let out = types::auth::LoggedOut {
                    future_auth_token: None,
                };
                enums::auth::LoggedOut::from(out).to_bytes()
            }
            PART => {
                let part = upload::SaveBigFilePart::from_boxed_bytes(body).unwrap();
                let kept = Part {
                    size: part.bytes.len(),
                    digest: Sha256::digest(&part.bytes).into(),
                };
                let file = state.files.entry(part.file_id).or_default();
                file.insert(part.file_part, kept);
                true.to_bytes()
            }
            COVER => {
                let cover = upload::SaveFilePart::from_boxed_bytes(body).unwrap();
                state.covers.insert(cover.file_id, cover.bytes);
                true.to_bytes()
            }
            MESSAGE => {
                let message = messages::SendMedia::from_boxed_bytes(body).unwrap();
                let numbers = |m: &messages::SendMedia| m.random_id;
                if state
                    .messages
                    .iter()
                    .map(numbers)
                    .any(|n| n == message.random_id)
                {
                    let error = types::RpcError {
                        error_code: 500,
                        error_message: "RANDOM_ID_DUPLICATE".into(),
                    };
                    return Some(enums::RpcError::from(error).to_bytes());
                }
                state.messages.push(message);
                enums::Updates::TooLong.to_bytes()
            }
            GetFutureSalts::CONSTRUCTOR_ID => Vec::new(),
            // That something arrived, or that the connection is alive.
            _ => return None,
        })
    }
}

/// What the next messages have to be signed with, for as long as a test lasts.
fn salts(id: i64) -> Vec<u8> {
    let now = i32::try_from(now().as_secs()).unwrap();
    let mut said = 0xae50_0895_u32.to_le_bytes().to_vec();
    said.extend(id.to_le_bytes());
    said.extend(now.to_le_bytes());
    said.extend(2_u32.to_le_bytes());
    for hours in [0, 1] {
        let since = now + hours * 3600;
        said.extend(since.to_le_bytes());
        said.extend((since + 3600).to_le_bytes());
        said.extend((i64::from(hours) + 1).to_le_bytes());
    }
    said
}

fn now() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap()
}

/// The settings of the service: nothing that ymd looks at.
fn config() -> Vec<u8> {
    let mut words = vec![types::Config::CONSTRUCTOR_ID, 0, 0, 0, 0xbc79_9737, 2];
    // No servers.
    words.extend([0x1cb5_c415, 0]);
    // Numbers, and texts without a letter.
    words.extend([0; 26]);
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

/// What keeps a message secret, that depends on who writes it: 0 for ymd and 8 for the servers.
fn secrets(who: usize, seal: &[u8]) -> ([u8; 32], [u8; 32]) {
    let first = Sha256::new().chain_update(seal);
    let first = first.chain_update(&KEY[who..who + 36]).finalize();
    let second = Sha256::new().chain_update(&KEY[40 + who..40 + who + 36]);
    let second = second.chain_update(seal).finalize();
    let join = |a: &[u8], b: &[u8]| {
        let all = [&a[..8], &b[8..24], &a[24..]].concat();
        all.try_into().unwrap()
    };
    (join(&first, &second), join(&second, &first))
}

fn seal(who: usize, text: &[u8]) -> [u8; 16] {
    let seal = Sha256::new().chain_update(&KEY[88 + who..88 + who + 32]);
    let seal = seal.chain_update(text).finalize();
    seal[8..24].try_into().unwrap()
}

/// The session it is of, and each request with its number.
fn open(packet: &mut [u8]) -> ([u8; 8], Vec<(i64, Vec<u8>)>) {
    let (head, text) = packet.split_at_mut(24);
    let (key, iv) = secrets(0, &head[8..]);
    ige_decrypt(text, &key, &iv);
    assert_eq!(seal(0, text), head[8..], "somebody changed it");
    let session = text[8..16].try_into().unwrap();
    let mut requests = Vec::new();
    unpack(&text[16..], &mut requests);
    (session, requests)
}

/// A message, or several in one.
fn unpack(text: &[u8], requests: &mut Vec<(i64, Vec<u8>)>) -> usize {
    let id = i64::from_le_bytes(text[..8].try_into().unwrap());
    let size = u32::from_le_bytes(text[12..16].try_into().unwrap()) as usize;
    let body = &text[16..16 + size];
    if body[..4] == 0x73f1_f8dc_u32.to_le_bytes() {
        let count = u32::from_le_bytes(body[4..8].try_into().unwrap());
        let mut at = 8;
        for _ in 0..count {
            at += unpack(&body[at..], requests);
        }
    } else {
        requests.push((id, body.to_vec()));
    }
    16 + size
}

fn close(session: [u8; 8], id: i64, body: &[u8]) -> Vec<u8> {
    let mut text = vec![0; 8];
    text.extend(session);
    text.extend(id.to_le_bytes());
    text.extend(1_u32.to_le_bytes());
    text.extend(u32::try_from(body.len()).unwrap().to_le_bytes());
    text.extend(body);
    // From 12 bytes on, up to a whole block.
    text.resize((text.len() + 12).next_multiple_of(16), 0);
    let seal = seal(8, &text);
    let (key, iv) = secrets(8, &seal);
    ige_encrypt(&mut text, &key, &iv);
    let number = grammers_crypto::AuthKey::from_bytes(KEY).key_id();
    [&number[..], &seal, &text].concat()
}

fn frame_of(sequence: u32, packet: &[u8]) -> Vec<u8> {
    let size = u32::try_from(packet.len() + 12).unwrap();
    let mut frame = [&size.to_le_bytes()[..], &sequence.to_le_bytes(), packet].concat();
    let mut sum = flate2::Crc::new();
    sum.update(&frame);
    frame.extend(sum.sum().to_le_bytes());
    frame
}
