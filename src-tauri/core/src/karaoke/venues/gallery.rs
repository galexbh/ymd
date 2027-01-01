//! Where the stages of others come from: the list, and the two sheets of each one. ymd makes their
//! addresses, and the list has none.

use super::data;
use super::list::{self, Entry};
use crate::karaoke::skins::fetch;
use crate::karaoke::skins::signed::untrusted;
use crate::model::{CmdResult, KaraokeVenue};
use reqwest::Client;
use sha2::{Digest, Sha256};
use std::path::Path;

/// Where the files of one are, without how each one ends.
fn place_of(gallery: &str, venue: &KaraokeVenue) -> String {
    let KaraokeVenue { id, version, .. } = venue;
    format!("{gallery}/stages/{id}/{version}")
}

/// The file with the list and its signature. Nobody has looked at it yet.
pub async fn list(http: &Client, gallery: &str) -> CmdResult<Vec<u8>> {
    let url = format!("{gallery}/stages.json");
    fetch::bytes(http, &url, "a list", list::LIST_MAX).await
}

/// Downloads the sheet of `entry` into `dest`, and nothing that is not that sheet.
pub async fn sheet(http: &Client, gallery: &str, entry: &Entry, dest: &Path) -> CmdResult<()> {
    let url = format!("{}.png", place_of(gallery, &entry.venue));
    let said = (entry.sheet.bytes, entry.sheet.sha256.as_str());
    let data = entry.venue.data.clone();
    let is_sheet = move |png: &[u8]| data::is_sheet(png, &data);
    fetch::sheet(http, &url, dest, said, is_sheet).await
}

/// The small sheet of `entry`, and nothing that is not it.
pub async fn small(http: &Client, gallery: &str, entry: &Entry) -> CmdResult<Vec<u8>> {
    let url = format!("{}-small.png", place_of(gallery, &entry.venue));
    let most = usize::try_from(entry.small.bytes).unwrap_or(usize::MAX);
    let small = fetch::bytes(http, &url, "a small sheet", most).await?;
    match is_small_of(entry, &small) {
        true => Ok(small),
        false => Err(untrusted("sent another small sheet")),
    }
}

/// Whether it is the small sheet that the list says, and can be shown.
pub fn is_small_of(entry: &Entry, png: &[u8]) -> bool {
    png.len() as u64 == entry.small.bytes
        && hex::encode(Sha256::digest(png)) == entry.small.sha256
        && data::is_small(png, &entry.venue.data)
}

#[cfg(test)]
mod tests {
    use super::super::list::Picture;
    use super::*;
    use crate::model::ErrorCode;
    use httpmock::prelude::*;
    use pretty_assertions::assert_eq;

    const SHEET: &[u8] = include_bytes!("../../../tests/fixtures/stages/patio-1.1.png");
    const SMALL: &[u8] = include_bytes!("../../../tests/fixtures/stages/patio-1.1-small.png");
    const OTHER: &[u8] = include_bytes!("../../../tests/fixtures/stages/muelle-2.1-small.png");

    fn picture(what: &[u8]) -> Picture {
        Picture {
            bytes: what.len() as u64,
            sha256: hex::encode(Sha256::digest(what)),
        }
    }

    /// Its two sheets are `what`, as the list says.
    fn entry(what: &[u8]) -> Entry {
        let file = include_bytes!("../../../tests/fixtures/stages/first.json");
        let key = include_str!("../../../tests/fixtures/stages/key.pub");
        let list = list::read(file, key.lines().last().unwrap()).ok().unwrap();
        Entry {
            sheet: picture(what),
            small: picture(what),
            ..list.entries.into_iter().next().unwrap()
        }
    }

    /// A picture that begins to move, with the measures of `still`.
    fn moving(still: &[u8]) -> Vec<u8> {
        let (head, rest) = still.split_at(33);
        [head, b"\0\0\0\x08acTL\0\0\0\x02\0\0\0\0sum.", rest].concat()
    }

    /// What `place` has is `what`, and the list says so.
    async fn came(place: &str, what: &[u8]) -> (CmdResult<()>, CmdResult<Vec<u8>>) {
        let server = MockServer::start_async().await;
        let asked = server.mock(|when, then| {
            when.path(place);
            then.status(200).body(what);
        });
        let (gallery, http) = (server.base_url(), fetch::client("").unwrap());
        let (dir, entry) = (tempfile::tempdir().unwrap(), entry(what));
        let came = (
            sheet(&http, &gallery, &entry, &dir.path().join("a")).await,
            small(&http, &gallery, &entry).await,
        );
        assert_eq!(asked.calls(), 1);
        came
    }

    /// S5: even if who signs the list was wrong. One that is larger would take memory and time to be
    /// opened, and one that moves would not stop.
    #[tokio::test]
    async fn a_small_one_with_other_measures_is_refused() {
        let place = "/stages/patio-1/1-small.png";
        let (_, small) = came(place, SMALL).await;
        assert_eq!(small.unwrap(), SMALL);
        for wrong in [SHEET, OTHER, &moving(SMALL), b"<svg onload=\"a\"/>"] {
            let (_, small) = came(place, wrong).await;
            assert_eq!(small.unwrap_err().code, ErrorCode::GalleryUntrusted);
        }
    }

    #[tokio::test]
    async fn a_sheet_with_other_measures_is_refused() {
        let place = "/stages/patio-1/1.png";
        let (sheet, _) = came(place, SHEET).await;
        sheet.unwrap();
        for wrong in [SMALL, &moving(SHEET), b"<svg onload=\"a\"/>"] {
            let (sheet, _) = came(place, wrong).await;
            let failed = sheet.unwrap_err();
            assert_eq!(failed.code, ErrorCode::GalleryUntrusted);
            assert!(failed.detail.contains("not a sheet"), "{}", failed.detail);
        }
    }
}
