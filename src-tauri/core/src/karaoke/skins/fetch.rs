//! Where what others draw comes from, and how it is downloaded.
//!
//! - It is asked only when somebody opens the gallery or wants something of it.
//! - The address is always the same one, and it leads to no other.
//! - What comes is only a text and some pictures. The text says who signed it ([`super::signed`]),
//!   and the size and the sum of each picture.

use super::signed::untrusted;
use crate::deps::download::{self, Size};
use crate::deps::verify;
use crate::model::{CmdResult, CommandError, ErrorCode};
use reqwest::redirect::Policy;
use reqwest::Client;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

/// The branch `gallery` of <https://github.com/Sakuori/ymd-skins>, where only what was accepted is.
pub const GALLERY: &str = "https://raw.githubusercontent.com/Sakuori/ymd-skins/gallery";

/// Who signs the lists: the second line of a `minisign.pub`, for a key that is used for nothing else.
/// Without it ymd would trust no gallery and ask for none. This is the public one; the other one is
/// only a secret of the `gallery` environment of that repository.
pub const GALLERY_KEY: Option<&str> =
    Some("RWQIIM7WVGRlg0rpBJW6Thz/SiIXBOC9XEOk6gpw1AsyWfnbDYhRNDhi");

const CONNECT: Duration = Duration::from_secs(10);
/// Without a byte.
const QUIET: Duration = Duration::from_secs(20);
const LIMIT: Duration = Duration::from_secs(3 * 60);

fn unreachable(why: impl std::fmt::Display) -> CommandError {
    CommandError::new(ErrorCode::GalleryUnreachable, why.to_string())
}

pub fn client(gallery: &str) -> CmdResult<Client> {
    Client::builder()
        .user_agent(concat!("ymd/", env!("CARGO_PKG_VERSION")))
        // Tests serve plain HTTP from this computer.
        .https_only(gallery.starts_with("https://"))
        .redirect(Policy::none())
        .connect_timeout(CONNECT)
        .read_timeout(QUIET)
        .timeout(LIMIT)
        .build()
        .map_err(CommandError::unknown)
}

/// What `url` has, up to `most` bytes. Nobody has looked at it yet. `what` is for the error.
pub async fn bytes(http: &Client, url: &str, what: &str, most: usize) -> CmdResult<Vec<u8>> {
    let mut answer = http.get(url).send().await.map_err(unreachable)?;
    if !answer.status().is_success() {
        let status = answer.status().as_u16();
        return Err(unreachable(format!("the gallery answers {status}")));
    }
    let mut file = Vec::new();
    while let Some(chunk) = answer.chunk().await.map_err(unreachable)? {
        if file.len() + chunk.len() > most {
            return Err(untrusted(&format!("has {what} that is too large")));
        }
        file.extend_from_slice(&chunk);
    }
    Ok(file)
}

/// Downloads into `dest` the sheet of `url`, which has that size and that sum and is one for `is_sheet`.
/// Nothing else is taken for it.
pub async fn sheet(
    http: &Client,
    url: &str,
    dest: &Path,
    (bytes, sha256): (u64, &str),
    is_sheet: impl FnOnce(&[u8]) -> bool + Send + 'static,
) -> CmdResult<()> {
    let came = download::to_file(http, url, dest, Size::Exactly(bytes), |_, _| {}).await;
    came.map_err(|e| {
        let of_the_disk = e.downcast_ref::<std::io::Error>().map(std::io::Error::kind);
        match of_the_disk {
            Some(ErrorKind::StorageFull | ErrorKind::QuotaExceeded) => {
                CommandError::new(ErrorCode::DiskFull, format!("{e:#}"))
            }
            Some(_) => CommandError::unknown(format!("{e:#}")),
            None => unreachable(format!("{e:#}")),
        }
    })?;
    let (dest, sum) = (dest.to_owned(), sha256.to_owned());
    crate::addon::blocking(move || {
        verify::verify_file(&dest, &sum)
            .map_err(|e| untrusted(&format!("sent another sheet: {e:#}")))?;
        let sheet = super::read(&dest, bytes).map_err(CommandError::unknown)?;
        if !is_sheet(&sheet) {
            return Err(untrusted("sent what is not a sheet"));
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use httpmock::prelude::*;
    use pretty_assertions::assert_eq;

    /// Nobody between ymd and the gallery can give another list, nor know what somebody looks at.
    #[tokio::test]
    async fn nothing_goes_without_https() {
        let server = MockServer::start_async().await;
        let asked = server.mock(|when, then| {
            when.any_request();
            then.status(200);
        });
        assert!(GALLERY.starts_with("https://"));
        let http = client(GALLERY).unwrap();
        let failed = http.get(server.base_url()).send().await.unwrap_err();
        assert!(failed.is_builder(), "{failed:?}");
        assert_eq!(asked.calls(), 0);
    }
}
