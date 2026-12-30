//! The way of somebody to the server, for the tests that need a network that fails.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

/// The way of somebody to the server, that can be cut or stand still.
pub struct Way {
    pub port: u16,
    cuts: watch::Sender<u32>,
    down: Arc<AtomicBool>,
    stands: watch::Sender<bool>,
    /// Bytes that went out and that came in.
    bytes: Arc<[AtomicU64; 2]>,
}

impl Way {
    pub async fn to(server: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (cuts, cut) = watch::channel(0);
        let (stands, still) = watch::channel(false);
        let (down, bytes) = (
            Arc::<AtomicBool>::default(),
            Arc::<[AtomicU64; 2]>::default(),
        );
        let (is_down, count) = (Arc::clone(&down), Arc::clone(&bytes));
        tokio::spawn(async move {
            while let Ok((mut here, _)) = listener.accept().await {
                if is_down.load(Ordering::Relaxed) {
                    continue;
                }
                let mut there = TcpStream::connect(&server).await.unwrap();
                let (mut cut, count) = (cut.clone(), Arc::clone(&count));
                let still = [still.clone(), still.clone()];
                cut.mark_unchanged();
                tokio::spawn(async move {
                    let (mut in_here, mut out_here) = here.split();
                    let (mut in_there, mut out_there) = there.split();
                    let [out, back] = still;
                    tokio::select! {
                        () = carry(&mut in_here, &mut out_there, &count[0], out) => {}
                        () = carry(&mut in_there, &mut out_here, &count[1], back) => {}
                        _ = cut.changed() => {}
                    }
                });
            }
        });
        Self {
            port,
            cuts,
            down,
            stands,
            bytes,
        }
    }

    /// The network goes away for a while.
    pub async fn cut(&self, time: Duration) {
        self.down.store(true, Ordering::Relaxed);
        self.cuts.send_modify(|cuts| *cuts += 1);
        tokio::time::sleep(time).await;
        self.down.store(false, Ordering::Relaxed);
    }

    /// Whether the network stands still, and closes nothing: what is said meanwhile gets there at once
    /// when it goes on.
    pub fn stands(&self, still: bool) {
        self.stands.send_replace(still);
    }

    pub fn passed(&self) -> [u64; 2] {
        [0, 1].map(|way| self.bytes[way].load(Ordering::Relaxed))
    }
}

async fn carry(
    from: &mut (impl tokio::io::AsyncRead + Unpin),
    to: &mut (impl tokio::io::AsyncWrite + Unpin),
    count: &AtomicU64,
    mut still: watch::Receiver<bool>,
) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut some = [0; 8192];
    while let Ok(many @ 1..) = from.read(&mut some).await {
        count.fetch_add(many as u64, Ordering::Relaxed);
        if still.wait_for(|still| !*still).await.is_err() {
            return;
        }
        if to.write_all(&some[..many]).await.is_err() {
            return;
        }
    }
}
