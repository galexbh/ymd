//! Output of yt-dlp and of what it starts, as lines of bounded length.

use super::MAX_LINE_BYTES;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::mpsc;

/// Splits a byte stream into lines on `\n` **and** `\r` (yt-dlp, ffmpeg and aria2c redraw
/// progress with a bare `\r`), keeping at most [`MAX_LINE_BYTES`] of each line: the rest of
/// an over-long line is dropped, so a stream without separators can't grow memory. Empty
/// lines are skipped.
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
            } else if self.buf.len() < MAX_LINE_BYTES {
                self.buf.push(b);
            } else {
                self.overflow = true;
            }
        }
    }

    /// Ends the current line (at a separator or EOF).
    pub(super) fn flush(&mut self, out: &mut impl FnMut(String)) {
        if !self.buf.is_empty() {
            out(String::from_utf8_lossy(&self.buf).into_owned());
        }
        self.buf.clear();
        self.overflow = false;
    }
}

/// Forwards lines (lossy UTF-8, see [`LineSplitter`]) to the job loop until EOF.
pub(super) fn read_lines<R>(stream: R, is_stderr: bool, tx: mpsc::UnboundedSender<(bool, String)>)
where
    R: AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(forward_lines(stream, is_stderr, tx));
}

pub(super) async fn forward_lines<R>(
    mut stream: R,
    is_stderr: bool,
    tx: mpsc::UnboundedSender<(bool, String)>,
) where
    R: AsyncRead + Unpin,
{
    let mut splitter = LineSplitter::default();
    let mut chunk = vec![0u8; 8 * 1024];
    let mut open = true;
    let mut send = |line: String| {
        if open && tx.send((is_stderr, line)).is_err() {
            open = false;
        }
    };
    loop {
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => splitter.push(&chunk[..n], &mut send),
        }
    }
    splitter.flush(&mut send);
}
