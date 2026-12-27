//! Downloading a file to disk, and never more of it than there should be.

use anyhow::{bail, Context};
use futures_util::StreamExt;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

/// Minimum gap between two calls to the progress function (~10/s).
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

/// How long a file should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// ymd knows it beforehand: whatever has another size is another file.
    Exactly(u64),
    /// What the release says, for when the server does not.
    About(u64),
}

/// Downloads `url` into `dest`. `progress` gets the bytes so far and the total, if it is known.
pub async fn to_file(
    http: &reqwest::Client,
    url: &str,
    dest: &Path,
    size: Size,
    mut progress: impl FnMut(u64, Option<u64>),
) -> anyhow::Result<()> {
    let resp = http
        .get(url)
        .send()
        .await
        .with_context(|| format!("could not reach {url}"))?;
    let status = resp.status();
    if !status.is_success() {
        bail!("download of {url} failed: {status}");
    }
    let total = match (size, resp.content_length()) {
        (Size::Exactly(bytes), Some(said)) if said != bytes => {
            bail!("{url} is not the file it should be ({said} bytes instead of {bytes})")
        }
        (Size::Exactly(bytes), _) => Some(bytes),
        (Size::About(_), Some(said)) => Some(said),
        (Size::About(bytes), None) => (bytes > 0).then_some(bytes),
    };
    let mut file = tokio::fs::File::create(dest)
        .await
        .with_context(|| format!("create {}", dest.display()))?;
    if let Some(total) = total {
        // On Windows this takes the space now, so a full disk is told before downloading.
        file.set_len(total)
            .await
            .context("there is no room for the download")?;
    }
    let mut stream = resp.bytes_stream();
    let mut received = 0u64;
    let mut last = Instant::now();
    progress(0, total);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.with_context(|| format!("download of {url} was interrupted"))?;
        received += chunk.len() as u64;
        if total.is_some_and(|total| received > total) {
            bail!("download of {url} is longer than it should be");
        }
        file.write_all(&chunk).await?;
        if last.elapsed() >= PROGRESS_EVERY {
            progress(received, total);
            last = Instant::now();
        }
    }
    file.flush().await?;
    file.sync_all().await?;
    drop(file);
    progress(received, total);
    if let Some(t) = total {
        if received != t {
            bail!("download of {url} is incomplete ({received} of {t} bytes)");
        }
    }
    Ok(())
}
