//! Tauri commands: thin async wrappers over the domain modules. Every command returns
//! `CmdResult<T>` so the UI always gets `{ code, detail }` on failure.

pub mod auth;
pub mod deps;
pub mod diagnostics;
pub mod history;
pub mod jobs;
pub mod open;
pub mod separate;
pub mod settings;
pub mod telegram;
pub mod transcribe;

use crate::model::{CmdResult, CommandError};
use crate::state::AppState;
use std::sync::Arc;

pub type State<'a> = tauri::State<'a, Arc<AppState>>;

/// Runs `f` on tokio's blocking pool. For the disk, SQLite and above all the keychain, which
/// can wait for the user to unlock it: a command must not hold a thread downloads run on.
async fn blocking<T, E>(f: impl FnOnce() -> Result<T, E> + Send + 'static) -> CmdResult<T>
where
    T: Send + 'static,
    E: Into<CommandError> + Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(CommandError::unknown)?
        .map_err(Into::into)
}
