//! Managed toolchain: yt-dlp, ffmpeg/ffprobe, Node.js, aria2c, AtomicParsley, the transcriber,
//! the translator, the separator, the program of Karaoke.
//! Owner: deps agent (A).

pub mod archive;
pub mod catalog;
pub mod download;
mod files;
pub mod former;
pub mod github;
pub mod jsruntime;
pub mod karaoke;
pub mod known;
pub mod manager;
pub mod manifest;
pub mod nodejs;
pub mod owned;
pub mod separator;
pub mod transcriber;
pub mod translator;
mod translator_models;
pub mod verify;
pub mod version;

use crate::model::JsRuntimeInfo;
use std::path::PathBuf;

/// Resolved tool locations handed to every yt-dlp invocation.
#[derive(Debug, Clone, Default)]
pub struct Tools {
    pub ytdlp: Option<PathBuf>,
    /// Directory containing ffmpeg + ffprobe (for `--ffmpeg-location`).
    pub ffmpeg_dir: Option<PathBuf>,
    pub js_runtime: Option<JsRuntimeInfo>,
    pub aria2c: Option<PathBuf>,
    pub atomicparsley: Option<PathBuf>,
}
