//! What those in a room tell each other, once it is open: JSON, of anybody or only of the host.
//!
//! It comes from somebody else, so it is a list of what there can be, and each piece of it is looked
//! at before it is used ([`super::trust`]).

use crate::model::{RoomCharacter, SingDifficulty};
use serde::{Deserialize, Serialize};

/// Who somebody is. The host gets it when they call, and everybody from the host.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub name: String,
    #[serde(default)]
    pub character: Option<RoomCharacter>,
    /// The version of their ymd.
    #[serde(default)]
    pub ymd: String,
}

/// How the copy that somebody has of the song is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Copy {
    Missing,
    Preparing,
    Checking,
    /// It is another version.
    Other,
    Ready,
}

/// What a turn ended with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Points {
    pub points: u32,
    pub hits: u32,
    /// The line that went best.
    #[serde(default)]
    pub best: Option<u32>,
}

/// What anybody can say.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Said {
    Card(Card),
    Copy {
        song: u32,
        state: Copy,
        #[serde(default)]
        progress: Option<f64>,
    },
    /// They sang their turn to the end.
    Sung {
        turn: u32,
        #[serde(flatten)]
        points: Points,
    },
    /// They left it. With `again`, it was not on purpose, and they will sing it from the start.
    Stopped {
        turn: u32,
        #[serde(default)]
        again: bool,
    },
    /// Whether they only want to listen.
    Listens {
        listens: bool,
    },
    /// Whether their voice goes with their points when they sing. It is only so that nobody takes the
    /// silence for a fault.
    Mutes {
        muted: bool,
    },
    #[serde(other)]
    Other,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub id: u8,
    pub name: String,
    #[serde(default)]
    pub character: Option<RoomCharacter>,
}

/// Somebody who the server does not have in the room, and is in its table.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Gone {
    /// The one of their turns: nobody in the room has it.
    pub id: u16,
    pub name: String,
    #[serde(default)]
    pub character: Option<RoomCharacter>,
    /// The seconds that they are still waited for, if they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<i64>,
}

/// Which song it is, and how much there is to know of it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen {
    /// The site and its id there, as yt-dlp says them. Never an address.
    pub extractor: String,
    pub id: String,
    pub title: String,
    pub ms: u64,
    /// In how many parts its lyrics, notes and loudness come.
    pub parts: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnState {
    Next,
    Singing,
    Done,
    Left,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    pub turn: u32,
    /// The number of a [`Person`] or of a [`Gone`].
    pub who: u16,
    pub state: TurnState,
    #[serde(default)]
    pub points: Option<Points>,
}

/// What only the host says.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Order {
    People {
        people: Vec<Person>,
    },
    /// Without `is`, there is none.
    Song {
        song: u32,
        is: Option<Chosen>,
    },
    Part {
        song: u32,
        part: u16,
        data: String,
    },
    /// Of those in the table, who the server does not have. It goes before it.
    Gone {
        gone: Vec<Gone>,
    },
    /// All of them, each time.
    Turns {
        turns: Vec<Turn>,
        difficulty: SingDifficulty,
        /// They are being sung, and not only planned.
        #[serde(default)]
        playing: bool,
    },
    #[serde(other)]
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, to_value};

    #[test]
    fn it_is_what_the_spec_says() {
        let card = Said::Card(Card {
            name: "Ana".into(),
            character: Some(RoomCharacter {
                id: "xolo-1".into(),
                version: 1,
            }),
            ymd: "0.22.0".into(),
        });
        assert_eq!(
            to_value(card).unwrap(),
            json!({"t": "card", "name": "Ana", "character": {"id": "xolo-1", "version": 1},
                "ymd": "0.22.0"})
        );
        let sung = json!({"t": "sung", "turn": 5, "points": 8420, "hits": 84, "best": 12});
        let points = Points {
            points: 8420,
            hits: 84,
            best: Some(12),
        };
        let read: Said = serde_json::from_value(sung.clone()).unwrap();
        assert!(read == Said::Sung { turn: 5, points });
        assert_eq!(to_value(read).unwrap(), sung);
        let listens: Said =
            serde_json::from_value(json!({"t": "listens", "listens": true})).unwrap();
        assert!(listens == Said::Listens { listens: true });
        let turns = json!({"t": "turns", "difficulty": "normal", "playing": true,
            "turns": [{"turn": 5, "who": 0, "state": "next", "points": null}]});
        let read: Order = serde_json::from_value(turns.clone()).unwrap();
        assert_eq!(to_value(read).unwrap(), turns);
        let gone = json!({"t": "gone", "gone": [
            {"id": 256, "name": "Beto", "character": {"id": "xolo-1", "version": 2}},
            {"id": 257, "name": "Caro", "character": null, "left": 92}]});
        let read: Order = serde_json::from_value(gone.clone()).unwrap();
        assert_eq!(to_value(read).unwrap(), gone);
        // Something a later version says.
        let later = json!({"t": "wave"});
        assert!(serde_json::from_value::<Said>(later.clone()).unwrap() == Said::Other);
        assert!(serde_json::from_value::<Order>(later).unwrap() == Order::Other);
    }
}
