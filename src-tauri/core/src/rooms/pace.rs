//! How much can be said, or heard, as time goes by: so many in a second, and some at once after a
//! while without any.

use std::io;
use std::pin::Pin;
use std::task::{ready, Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::Instant;

pub struct Pace {
    every_second: f64,
    at_once: f64,
    /// What there is place for now, and when that was counted.
    left: f64,
    at: Instant,
}

impl Pace {
    pub fn new(every_second: f64, at_once: f64) -> Self {
        Self {
            every_second,
            at_once,
            left: at_once,
            at: Instant::now(),
        }
    }

    fn count(&mut self, now: Instant) {
        let since = now.saturating_duration_since(self.at).as_secs_f64();
        self.left = (self.left + since * self.every_second).min(self.at_once);
        self.at = now.max(self.at);
    }

    /// Counts so many, and says whether there was place for all of them.
    pub fn take(&mut self, many: f64, now: Instant) -> bool {
        self.count(now);
        self.left -= many;
        self.left >= 0.0
    }

    /// How long until there is place for one, if there is none.
    pub fn wait(&mut self, now: Instant) -> Option<Duration> {
        self.count(now);
        let missing = 1.0 - self.left;
        (missing > 0.0).then(|| Duration::from_secs_f64(missing / self.every_second))
    }
}

/// A connection where what comes has a limit, in bytes. Past it nothing else is read, and there is an
/// error, [`io::ErrorKind::QuotaExceeded`]: what is not even a message takes work too.
pub struct Paced<S> {
    inner: S,
    pace: Pace,
    over: bool,
}

impl<S> Paced<S> {
    pub fn new(inner: S, pace: Pace) -> Self {
        let over = false;
        Self { inner, pace, over }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Paced<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.over {
            return Poll::Ready(Err(io::ErrorKind::QuotaExceeded.into()));
        }
        let before = buf.filled().len();
        ready!(Pin::new(&mut self.inner).poll_read(cx, buf))?;
        let came = u32::try_from(buf.filled().len() - before).unwrap_or(u32::MAX);
        self.over = !self.pace.take(f64::from(came), Instant::now());
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Paced<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    #[test]
    fn some_can_go_at_once_and_the_rest_wait() {
        let mut pace = Pace::new(10.0, 3.0);
        let now = Instant::now();
        assert_eq!(pace.wait(now), None);
        assert!(pace.take(3.0, now));
        assert_eq!(pace.wait(now), Some(Duration::from_millis(100)));
        assert!(!pace.take(1.0, now));
        assert_eq!(pace.wait(now), Some(Duration::from_millis(200)));
        assert_eq!(pace.wait(now + Duration::from_millis(200)), None);
        // However long it is, no more than those are kept.
        let later = now + Duration::from_secs(60);
        assert!(pace.take(3.0, later));
        assert!(!pace.take(1.0, later));
    }

    #[tokio::test]
    async fn too_much_of_anything_is_an_error() {
        let bytes = [7; 100];
        let mut few = Paced::new(&bytes[..], Pace::new(1.0, 100.0));
        let mut read = Vec::new();
        assert_eq!(few.read_to_end(&mut read).await.unwrap(), 100);
        let mut many = Paced::new(&bytes[..], Pace::new(1.0, 99.0));
        let e = many.read_to_end(&mut read).await.unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::QuotaExceeded);
    }
}
