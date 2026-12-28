//! Output of yt-dlp and of what it starts, as lines of bounded length.

use super::{MAX_LINE_BYTES, MAX_OWN_LINE_BYTES};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::mpsc;
use tracing::Instrument;

/// What the lines ymd asks yt-dlp for begin with, but for those of the progress.
const OWN_PREFIX: &[u8] = b"YMD_";

/// Splits a byte stream into lines on `\n` **and** `\r` (yt-dlp, ffmpeg and aria2c redraw
/// progress with a bare `\r`), keeping at most [`MAX_LINE_BYTES`] of each line, or
/// [`MAX_OWN_LINE_BYTES`] of one of ymd's: the rest of an over-long line is dropped, so a
/// stream without separators can't grow memory. Empty lines are skipped.
#[derive(Default)]
pub(super) struct LineSplitter {
    buf: Vec<u8>,
    /// The current line already reached the cap: drop bytes until its end.
    overflow: bool,
}

impl LineSplitter {
    pub(super) fn push(&mut self, bytes: &[u8], out: &mut impl FnMut(String)) {
        for &b in bytes {
            if b == b'\n' || b == b'\r' {
                self.flush(out);
            } else if self.buf.len() < MAX_LINE_BYTES
                || (self.buf.len() < MAX_OWN_LINE_BYTES && self.is_own())
            {
                self.buf.push(b);
            } else {
                self.overflow = true;
            }
        }
    }

    fn is_own(&self) -> bool {
        self.buf.starts_with(OWN_PREFIX)
    }

    /// Ends the current line (at a separator or EOF).
    pub(super) fn flush(&mut self, out: &mut impl FnMut(String)) {
        if self.overflow && self.is_own() {
            tracing::warn!("a line ymd asked yt-dlp for was too long and was cut");
        }
        if !self.buf.is_empty() {
            out(String::from_utf8_lossy(&self.buf).into_owned());
        }
        self.buf.clear();
        self.overflow = false;
    }
}

/// Lines that can wait for the job loop. It also records the files, and the disk may be slow:
/// yt-dlp waits then, instead of its output piling up in memory.
pub(super) const LINES_WAITING: usize = 1024;

/// Forwards lines (lossy UTF-8, see [`LineSplitter`]) to the job loop until EOF.
pub(super) fn read_lines<R>(stream: R, is_stderr: bool, tx: mpsc::Sender<(bool, String)>)
where
    R: AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(forward_lines(stream, is_stderr, tx).in_current_span());
}

pub(super) async fn forward_lines<R>(
    mut stream: R,
    is_stderr: bool,
    tx: mpsc::Sender<(bool, String)>,
) where
    R: AsyncRead + Unpin,
{
    let mut splitter = LineSplitter::default();
    let mut chunk = vec![0u8; 8 * 1024];
    let mut lines = Vec::new();
    let mut open = true;
    loop {
        let read = stream.read(&mut chunk).await.unwrap_or(0);
        let mut keep = |line| lines.push(line);
        if read == 0 {
            splitter.flush(&mut keep);
        } else {
            splitter.push(&chunk[..read], &mut keep);
        }
        for line in lines.drain(..) {
            // With nobody listening any more the rest is still read, so its writer can go on.
            open = open && tx.send((is_stderr, line)).await.is_ok();
        }
        if read == 0 {
            break;
        }
    }
}
