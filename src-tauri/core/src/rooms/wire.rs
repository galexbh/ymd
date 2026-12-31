//! What goes between ymd and the server of a room. `rooms/server.js` is the other end.
//!
//! - What is for the server, or from it, is text: JSON in clear, with nothing of what is said in the
//!   room.
//! - What it hands out is binary: a byte for the channel, one for who it is for, or who it is from,
//!   and the rest sealed ([`super::seal`]).
//! - What comes from the server is not trusted either: anything out of here is as if it had not come.

use serde::{Deserialize, Serialize};

/// The largest message there is, in bytes.
pub const MESSAGE_MAX: usize = 4096;
/// What goes before what is sealed.
const HEAD: usize = 2;
/// The most that can be said at once.
pub const SAID_MAX: usize = MESSAGE_MAX - HEAD - super::seal::ADDED;
/// The host, always.
pub const HOST: u8 = 0;
/// For everybody else.
pub const ALL: u8 = 255;
/// The longest room there is, in seconds.
const LONGEST: u64 = 4 * 60 * 60;
/// How long the place of somebody without a connection waits, in seconds.
pub const PLACE_WAITS: i64 = 2 * 60;
/// The letters that a seat can have.
const SEAT_MAX: usize = 128;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Channel {
    /// What anybody says.
    Said,
    /// What only the host does.
    Orders,
    /// The voice and the points of who sings.
    Voice,
}

impl Channel {
    pub fn number(self) -> u8 {
        match self {
            Self::Said => 1,
            Self::Orders => 2,
            Self::Voice => 3,
        }
    }

    fn of(number: u8) -> Option<Self> {
        [Self::Said, Self::Orders, Self::Voice]
            .into_iter()
            .find(|channel| channel.number() == number)
    }
}

/// `to` is the number of one, or [`ALL`].
pub fn frame(channel: Channel, to: u8, sealed: &[u8]) -> Vec<u8> {
    [&[channel.number(), to], sealed].concat()
}

/// The channel, who says it and what is sealed.
pub fn read(frame: &[u8]) -> Option<(Channel, u8, &[u8])> {
    let ([channel, from], sealed) = frame.split_first_chunk::<HEAD>()?;
    let whole = frame.len() <= MESSAGE_MAX && *from != ALL;
    Some((Channel::of(*channel).filter(|_| whole)?, *from, sealed))
}

/// Why the server closes the connection for good.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// The host did not let them in.
    Refused,
    PutOut,
    /// The time is over, or the host closed the room.
    Over,
    Full,
    Rude,
    /// They did not read, or say that they were there. Their place waits for them.
    Slow,
    /// They came in again from somewhere else.
    Replaced,
    #[serde(other)]
    Other,
}

/// What lets somebody come back to their place. No `Debug`.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct Seat(String);

impl Seat {
    pub fn text(&self) -> &str {
        &self.0
    }

    /// It goes in a header.
    fn is_good(&self) -> bool {
        let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_');
        (1..=SEAT_MAX).contains(&self.0.len()) && self.0.bytes().all(plain)
    }
}

/// Somebody without a connection, and the seconds that their place still waits for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Absent {
    pub id: u8,
    pub left: i64,
}

/// What the server says. No `Debug`: it has a seat.
#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum FromServer {
    In {
        you: u8,
        seat: Seat,
        /// The seconds that the room has left.
        left: u64,
        people: Vec<u8>,
        /// Those of them who lost the connection.
        #[serde(default)]
        away: Vec<Absent>,
    },
    Wait,
    /// Whoever calls has a number of their own until they are let in.
    Knock {
        call: u32,
        card: String,
    },
    Unknock {
        call: u32,
    },
    Joined {
        id: u8,
        call: u32,
    },
    Away {
        id: u8,
    },
    Back {
        id: u8,
    },
    Left {
        id: u8,
    },
    Out {
        why: Why,
    },
    /// It heard that ymd is here.
    Here,
    /// Something a later version adds.
    #[serde(other)]
    Other,
}

impl FromServer {
    pub fn read(text: &str) -> Option<Self> {
        if text.len() > MESSAGE_MAX {
            return None;
        }
        let mut said = serde_json::from_str(text).ok()?;
        if let Self::In {
            you,
            seat,
            left,
            away,
            ..
        } = &mut said
        {
            if *you == ALL || !seat.is_good() {
                return None;
            }
            *left = (*left).min(LONGEST);
            for absent in away {
                absent.left = absent.left.clamp(0, PLACE_WAITS);
            }
        }
        Some(said)
    }
}

/// What is asked of the server. No `Debug`: some have the door.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ToServer {
    Open {
        door: String,
    },
    Knock {
        card: String,
    },
    Admit {
        call: u32,
    },
    Refuse {
        call: u32,
    },
    PutOut {
        id: u8,
        door: String,
    },
    Singer {
        id: Option<u8>,
    },
    /// There is nothing to say, and ymd is still there.
    Here,
    Leave,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The messages of the spec, letter by letter: the server is written with them too.
    #[test]
    fn it_speaks_as_the_server_does() {
        let door = || "puerta".to_owned();
        for (asked, text) in [
            (
                ToServer::Open { door: door() },
                r#"{"t":"open","door":"puerta"}"#,
            ),
            (
                ToServer::Knock { card: "abc".into() },
                r#"{"t":"knock","card":"abc"}"#,
            ),
            (ToServer::Admit { call: 4 }, r#"{"t":"admit","call":4}"#),
            (ToServer::Refuse { call: 4 }, r#"{"t":"refuse","call":4}"#),
            (
                ToServer::PutOut {
                    id: 4,
                    door: door(),
                },
                r#"{"t":"put_out","id":4,"door":"puerta"}"#,
            ),
            (ToServer::Singer { id: Some(4) }, r#"{"t":"singer","id":4}"#),
            (ToServer::Singer { id: None }, r#"{"t":"singer","id":null}"#),
            (ToServer::Here, r#"{"t":"here"}"#),
            (ToServer::Leave, r#"{"t":"leave"}"#),
        ] {
            assert_eq!(serde_json::to_string(&asked).unwrap(), text);
        }
        let said = r#"{"t":"in","you":3,"seat":"a-b_C","left":14400,"people":[0,3],"away":[{"id":0,"left":92}]}"#;
        let Some(FromServer::In {
            you,
            seat,
            left,
            people,
            away,
        }) = FromServer::read(said)
        else {
            panic!("it is in");
        };
        assert_eq!((you, seat.text(), left), (3, "a-b_C", 14400));
        assert_eq!(people, [0, 3]);
        assert_eq!(away, [Absent { id: 0, left: 92 }]);
        for (why, is) in [
            ("refused", Why::Refused),
            ("put_out", Why::PutOut),
            ("over", Why::Over),
            ("full", Why::Full),
            ("rude", Why::Rude),
            ("slow", Why::Slow),
            ("replaced", Why::Replaced),
            ("later", Why::Other),
        ] {
            let said = FromServer::read(&format!(r#"{{"t":"out","why":"{why}"}}"#));
            assert!(matches!(said, Some(FromServer::Out { why }) if why == is));
        }
        assert!(matches!(
            FromServer::read(r#"{"t":"echo","n":1}"#),
            Some(FromServer::Other)
        ));
    }

    #[test]
    fn what_makes_no_sense_did_not_come() {
        let long = format!(r#"{{"t":"wait","a":"{}"}}"#, "a".repeat(MESSAGE_MAX));
        for text in [
            "",
            "[]",
            r#"{"t":"joined"}"#,
            r#"{"t":"left","id":300}"#,
            r#"{"t":"in","you":255,"seat":"a","left":1,"people":[]}"#,
            r#"{"t":"in","you":1,"seat":"a\r\nHost: b","left":1,"people":[]}"#,
            r#"{"t":"in","you":1,"seat":"","left":1,"people":[]}"#,
            &long,
        ] {
            assert!(FromServer::read(text).is_none(), "{text}");
        }
        let forever = r#"{"t":"in","you":1,"seat":"a","left":999999,"people":[]}"#;
        let said = FromServer::read(forever);
        assert!(matches!(said, Some(FromServer::In { left, .. }) if left == LONGEST));

        let said = frame(Channel::Voice, ALL, b"abc");
        assert_eq!(said, [3, 255, b'a', b'b', b'c']);
        let (channel, from, sealed) = read(&[2, 0, 9]).unwrap();
        assert!(channel == Channel::Orders);
        assert_eq!((from, sealed), (HOST, &[9][..]));
        let long = vec![1; MESSAGE_MAX + 1];
        for frame in [&[][..], &[1], &[0, 1, 2], &[4, 1, 2], &[1, ALL, 2], &long] {
            assert!(read(frame).is_none());
        }
    }
}
