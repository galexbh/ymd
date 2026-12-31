//! Where the characters of others come from: the list, and the sheet of each one.
//!
//! - It is asked only when somebody opens the gallery or wants a character of it.
//! - The address is always the same one, and it leads to no other.
//! - What comes is only a text and a picture. The text says who signed it ([`super::list`]), and the
//!   sum of the picture.

use super::list::{self, Entry};
use super::{data, shelf};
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

/// Who signs the list: the second line of a `minisign.pub`, for a key that is used for nothing else.
/// It does not exist yet, and without it ymd trusts no gallery and asks for none. Whoever makes the
/// key puts the public one here (`Some("RW…")`); the other one is only a secret of the `gallery`
/// environment of that repository.
pub const GALLERY_KEY: Option<&str> = None;

const CONNECT: Duration = Duration::from_secs(10);
/// Without a byte.
const QUIET: Duration = Duration::from_secs(20);
const LIMIT: Duration = Duration::from_secs(3 * 60);

fn unreachable(why: impl std::fmt::Display) -> CommandError {
    CommandError::new(ErrorCode::GalleryUnreachable, why.to_string())
}

fn client(gallery: &str) -> CmdResult<Client> {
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

/// The file with the list and its signature. Nobody has looked at it yet.
pub async fn list(gallery: &str) -> CmdResult<Vec<u8>> {
    let asked = client(gallery)?.get(format!("{gallery}/gallery.json"));
    let mut answer = asked.send().await.map_err(unreachable)?;
    if !answer.status().is_success() {
        let status = answer.status().as_u16();
        return Err(unreachable(format!("the gallery answers {status}")));
    }
    let mut file = Vec::new();
    while let Some(chunk) = answer.chunk().await.map_err(unreachable)? {
        if file.len() + chunk.len() > list::LIST_MAX {
            return Err(list::untrusted("has a list that is too large"));
        }
        file.extend_from_slice(&chunk);
    }
    Ok(file)
}

/// Downloads the sheet of `entry` into `dest`, and nothing that is not that sheet.
pub async fn sheet(gallery: &str, entry: &Entry, dest: &Path) -> CmdResult<()> {
    let (id, version) = (&entry.character.id, entry.character.version);
    let url = format!("{gallery}/{id}/{version}.png");
    let http = client(gallery)?;
    let size = Size::Exactly(entry.bytes);
    let came = download::to_file(&http, &url, dest, size, |_, _| {}).await;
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
    let (dest, sum) = (dest.to_owned(), entry.sha256.clone());
    crate::addon::blocking(move || {
        verify::verify_file(&dest, &sum)
            .map_err(|e| list::untrusted(&format!("sent another sheet: {e:#}")))?;
        let sheet = shelf::read(&dest, data::SHEET_MAX).map_err(CommandError::unknown)?;
        if !data::is_sheet(&sheet) {
            return Err(list::untrusted("sent what is not a sheet"));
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
    use sha2::{Digest, Sha256};

    /// Its sheet is `what`, as the list says.
    fn entry(what: &[u8]) -> Entry {
        let file = include_bytes!("../../../tests/fixtures/gallery/first.json");
        let key = include_str!("../../../tests/fixtures/gallery/key.pub");
        let list = list::read(file, key.lines().last().unwrap()).ok().unwrap();
        Entry {
            bytes: what.len() as u64,
            sha256: hex::encode(Sha256::digest(what)),
            ..list.entries.into_iter().next().unwrap()
        }
    }

    /// Nobody between ymd and the gallery can give another list, nor know which character it is.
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

    /// Not even if who signs the list was wrong.
    #[tokio::test]
    async fn only_a_picture_is_a_sheet() {
        let what = b"<svg onload=\"a\"/>";
        let server = MockServer::start_async().await;
        let sheet_of = server.mock(|when, then| {
            when.path("/xolo-1/1.png");
            then.status(200).body(what);
        });
        let dir = tempfile::tempdir().unwrap();
        let came = sheet(&server.base_url(), &entry(what), &dir.path().join("a")).await;
        let failed = came.unwrap_err();
        assert_eq!(failed.code, ErrorCode::GalleryUntrusted);
        assert!(failed.detail.contains("not a sheet"), "{}", failed.detail);
        assert_eq!(sheet_of.calls(), 1);
    }
}
