//! Where the characters of others come from: the list, and the sheet of each one.

use super::data;
use super::list::{self, Entry};
use crate::karaoke::skins::fetch;
use crate::model::CmdResult;
use std::path::Path;

/// The file with the list and its signature. Nobody has looked at it yet.
pub async fn list(gallery: &str) -> CmdResult<Vec<u8>> {
    let http = fetch::client(gallery)?;
    let url = format!("{gallery}/gallery.json");
    fetch::bytes(&http, &url, "a list", list::LIST_MAX).await
}

/// Downloads the sheet of `entry` into `dest`, and nothing that is not that sheet.
pub async fn sheet(gallery: &str, entry: &Entry, dest: &Path) -> CmdResult<()> {
    let (id, version) = (&entry.character.id, entry.character.version);
    let http = fetch::client(gallery)?;
    let url = format!("{gallery}/{id}/{version}.png");
    let said = (entry.bytes, entry.sha256.as_str());
    fetch::sheet(&http, &url, dest, said, data::is_sheet).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ErrorCode;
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
