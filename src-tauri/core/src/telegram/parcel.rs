//! A file for a chat, the same whichever way it goes: through the Bot API ([`super::api`]) or
//! straight to Telegram's servers ([`super::direct`]).

use super::api::Button;
use std::path::Path;

pub struct Parcel<'a> {
    pub chat: i64,
    pub file: &'a Path,
    pub name: String,
    pub what: What,
    /// A JPEG.
    pub picture: Option<&'a [u8]>,
    /// The rows of buttons under it.
    pub buttons: Vec<Vec<Button>>,
}

/// What Telegram should take it for. The durations are in seconds.
#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Song {
        title: String,
        performer: Option<String>,
        duration: Option<f64>,
    },
    Video {
        caption: String,
        /// Width and height.
        frame: Option<(u32, u32)>,
        duration: Option<f64>,
    },
    /// The chat shows its name.
    Document,
}
