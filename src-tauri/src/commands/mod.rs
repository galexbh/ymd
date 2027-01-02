//! Tauri commands: each one receives, calls ymd (`app`) and answers. A rule here could not be
//! tested without a window. Every command returns `CmdResult<T>` so the UI always gets
//! `{ code, detail }` on failure.

pub mod auth;
pub mod deps;
pub mod diagnostics;
pub mod history;
pub mod jobs;
pub mod karaoke;
pub mod open;
pub mod remove;
pub mod rooms;
pub mod separate;
pub mod settings;
pub mod telegram;
pub mod transcribe;

use std::sync::Arc;
use ymd_core::app::{blocking, App};

pub type State<'a> = tauri::State<'a, Arc<App>>;
