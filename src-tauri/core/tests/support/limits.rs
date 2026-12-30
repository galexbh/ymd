//! How long ymd waits for the fake programs. A busy computer can take seconds to start one, and that
//! is not what these tests are about: only the ones that hang are waited for a short while.

use super::running::is_running;
use std::future::Future;
use std::path::Path;
use std::time::{Duration, Instant};
use ymd_core::addon::program::Limits;
use ymd_core::addon::SHUTDOWN_LIMIT;

const LONG: Duration = Duration::from_secs(120);
const SHORT: Duration = Duration::from_secs(1);

/// What nothing takes, however busy the computer is. It is less than what ymd waits for a program that
/// hangs, so whatever has to end without waiting for it ends before this.
pub const TOO_LONG: Duration = Duration::from_secs(60);

/// For a program that does its work, or fails by itself.
pub const CALM: Limits = Limits {
    ready: LONG,
    quiet: LONG,
};

/// For what `script` does. One that hangs is waited for a short while, but only where it does.
pub fn limits_of(script: &str) -> Limits {
    let Some((before, _)) = script.split_once("hang") else {
        return CALM;
    };
    let is_ready = before.contains(r#""ready""#);
    Limits {
        ready: if is_ready { LONG } else { SHORT },
        quiet: SHORT,
    }
}

/// Closes ymd with `quits` while the programs that note their pid in `file` work. It waits for them to
/// close, but not without end: only a busy computer can still have them after that.
pub async fn quits_with(file: &Path, quits: impl Future<Output = ()>) {
    let asked = Instant::now();
    quits.await;
    assert!(!is_running(file) || asked.elapsed() >= SHUTDOWN_LIMIT);
    while is_running(file) {
        assert!(asked.elapsed() < TOO_LONG, "it still runs");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
