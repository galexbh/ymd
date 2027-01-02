//! What ymd does, whatever window it has: the Tauri app is one, and the tests another.
//!
//! Each module uses those of its own layer or of the ones below, never in a circle
//! (`tests/architecture.rs`). What it needs from outside goes through a trait: [`app::Shell`] is
//! the window.

#![deny(unsafe_code)]
#![deny(clippy::dbg_macro, clippy::undocumented_unsafe_blocks)]
#![cfg_attr(
    not(test),
    deny(
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented,
        clippy::unwrap_used
    )
)]

pub mod addon;
pub mod app;
pub mod auth;
pub mod deps;
pub mod diagnostics;
pub mod history;
pub mod jobs;
pub mod karaoke;
pub mod lock;
pub mod model;
pub mod open_url;
pub mod paths;
pub mod process;
pub mod rooms;
pub mod separate;
pub mod settings;
pub mod telegram;
pub mod text;
pub mod timers;
pub mod tmp;
pub mod transcribe;
pub mod ytdlp;
