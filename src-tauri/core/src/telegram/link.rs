//! Waits for the person to press the start button of their bot, which is how ymd knows the
//! account it may write to.
//!
//! The button sends a random code that only the address ymd opens has. It works once, for ten
//! minutes, and a few wrong ones spoil it. Nobody else gets an answer. ymd asks for messages only
//! while it waits here, and once there is an account ([`super::chat`]).

use super::api::{Api, Failure, Message, Person, Update};
use super::key::Key;
use super::Pace;
use crate::model::{ErrorCode, TelegramAccount};
use std::time::Duration;
use tokio::time::Instant;

/// How long a request waits for a message.
pub(super) const LONG_POLL: Duration = Duration::from_secs(25);
/// Wrong codes that spoil the good one.
const WRONG_MAX: u32 = 5;
/// Two programs that ask for the messages of a bot take turns at being told so. One time can be
/// what was left of an earlier wait of ymd.
pub(super) const BUSY_MAX: u32 = 2;
/// Characters of a name that are kept.
const NAME_CHARS: usize = 64;

pub enum Outcome {
    Linked(TelegramAccount),
    /// Nobody pressed it in time, or there were too many wrong codes.
    Spoiled,
    Failed(Failure),
}

pub fn address(bot: &str, code: &str) -> String {
    format!("https://t.me/{bot}?start={code}")
}

/// `tell` gets why it is taking longer, and nothing once it goes on.
pub async fn wait(
    api: &Api,
    key: &Key,
    code: &str,
    pace: &Pace,
    tell: impl Fn(Option<ErrorCode>),
) -> Outcome {
    let until = Instant::now() + pace.link;
    let (mut next, mut fresh) = (-1, false);
    let (mut wrong, mut busy) = (0, 0);
    let mut waits = pace.waits();
    loop {
        let left = until.saturating_duration_since(Instant::now());
        // Telegram counts in seconds.
        if left < Duration::from_secs(1) {
            return Outcome::Spoiled;
        }
        // The first one, which answers at once, forgets what was written to the bot before.
        let poll = if fresh {
            LONG_POLL.min(left)
        } else {
            Duration::ZERO
        };
        let pause = match api.updates(key, next, poll).await {
            Ok(updates) => {
                tell(None);
                waits = pace.waits();
                for update in updates {
                    next = update.id.saturating_add(1);
                    match visitor(update, code) {
                        Visitor::Owner(account) => {
                            // Otherwise it would be the first thing the next wait finds.
                            let _ = api.updates(key, next, Duration::ZERO).await;
                            return Outcome::Linked(account);
                        }
                        Visitor::Wrong if fresh => {
                            wrong += 1;
                            if wrong >= WRONG_MAX {
                                return Outcome::Spoiled;
                            }
                        }
                        Visitor::Wrong | Visitor::Nobody => {}
                    }
                }
                if !fresh {
                    fresh = true;
                    next = next.max(0);
                }
                continue;
            }
            Err(Failure::Busy) => {
                busy += 1;
                if busy >= BUSY_MAX {
                    return Outcome::Failed(Failure::Busy);
                }
                pace.first
            }
            Err(Failure::Wait(asked)) => asked,
            Err(Failure::Unreachable { .. }) => {
                tell(Some(ErrorCode::TelegramUnreachable));
                waits.next().unwrap_or(pace.longest)
            }
            Err(failure) => return Outcome::Failed(failure),
        };
        tokio::time::sleep(pause.min(left)).await;
    }
}

enum Visitor {
    Owner(TelegramAccount),
    /// Somebody with a code that is not the one.
    Wrong,
    Nobody,
}

/// Who wrote to the bot. Only a person, in their own chat with it, can be the owner.
fn visitor(update: Update, code: &str) -> Visitor {
    let Some(message) = update.message else {
        return Visitor::Nobody;
    };
    let Message {
        from,
        chat,
        text,
        forward_origin,
        ..
    } = message;
    let (Some(person), Some(text)) = (from, text) else {
        return Visitor::Nobody;
    };
    if chat.kind != "private" || chat.id != person.id || person.is_bot || forward_origin.is_some() {
        return Visitor::Nobody;
    }
    match text.trim().strip_prefix("/start ") {
        Some(said) if said.trim() == code => Visitor::Owner(account(person)),
        Some(_) => Visitor::Wrong,
        None => Visitor::Nobody,
    }
}

fn account(person: Person) -> TelegramAccount {
    let last = person.last_name.as_deref().unwrap_or_default();
    let name = format!("{} {last}", person.first_name);
    TelegramAccount {
        id: person.id,
        name: name.trim().chars().take(NAME_CHARS).collect(),
        username: person.username,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn update(message: Value) -> Update {
        Update {
            id: 1,
            message: Some(serde_json::from_value(message).unwrap()),
            press: None,
        }
    }

    fn from_ana(text: &str) -> Value {
        json!({
            "from": { "id": 7, "is_bot": false, "first_name": "Ana", "username": "ana_demo" },
            "chat": { "id": 7, "type": "private" },
            "text": text,
        })
    }

    #[test]
    fn the_code_opens_the_door() {
        match visitor(update(from_ana("/start abc")), "abc") {
            Visitor::Owner(who) => {
                assert_eq!((who.id, who.name.as_str()), (7, "Ana"));
                assert_eq!(who.username.as_deref(), Some("ana_demo"));
            }
            _ => panic!("it did not let her in"),
        }
    }

    #[test]
    fn nobody_else_comes_in() {
        assert!(matches!(
            visitor(update(from_ana("/start abd")), "abc"),
            Visitor::Wrong
        ));
        for text in ["/start", "abc", "hola", "/startabc"] {
            assert!(
                matches!(visitor(update(from_ana(text)), "abc"), Visitor::Nobody),
                "{text}"
            );
        }
        let changed = |path: &str, value: Value| {
            let mut message = from_ana("/start abc");
            *message.pointer_mut(path).unwrap() = value;
            update(message)
        };
        let forwarded = {
            let mut message = from_ana("/start abc");
            message["forward_origin"] = json!({ "type": "user" });
            update(message)
        };
        for other in [
            changed("/chat/type", json!("group")),
            changed("/chat/id", json!(-100)),
            changed("/from/is_bot", json!(true)),
            forwarded,
            Update::default(),
        ] {
            let said = format!("{other:?}");
            assert!(matches!(visitor(other, "abc"), Visitor::Nobody), "{said}");
        }
    }
}
