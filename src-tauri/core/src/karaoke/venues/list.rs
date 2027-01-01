//! The list of the stages: which ones there are, and the size and the sum of their two sheets.
//!
//! It is not in the one of the characters, but it has the same signature. So it says what it is, and
//! each one refuses the other.

use super::data;
use crate::karaoke::skins::signed::{self, is_sum, odd, untrusted};
use crate::karaoke::skins::text;
use crate::model::{CmdResult, KaraokeVenue, VenueData};
use serde::Deserialize;
use std::collections::HashSet;

/// Bytes of the file, with the list and its signature.
pub const LIST_MAX: usize = 1_000_000;
const VENUES_MAX: usize = 500;
/// The only version of the list there is.
const VERSION: u32 = 1;
const KIND: &str = "stages";

#[derive(Deserialize)]
struct Written {
    version: u32,
    kind: String,
    number: u64,
    stages: Vec<Row>,
    #[serde(default)]
    withdrawn: Vec<String>,
}

#[derive(Deserialize)]
struct Row {
    id: String,
    version: u32,
    author: String,
    license: String,
    #[serde(flatten)]
    sheet: Picture,
    small: Picture,
    data: VenueData,
}

/// How to know a picture.
#[derive(Clone, Deserialize)]
pub struct Picture {
    pub bytes: u64,
    /// In lower case.
    pub sha256: String,
}

pub struct List {
    /// It grows with each list.
    pub number: u64,
    /// Without those that were withdrawn.
    pub entries: Vec<Entry>,
    pub withdrawn: HashSet<String>,
}

/// One of the gallery, and how to know its sheets.
#[derive(Clone)]
pub struct Entry {
    pub venue: KaraokeVenue,
    pub sheet: Picture,
    pub small: Picture,
}

/// The list that `file` has, if `key` signed it.
pub fn read(file: &[u8], key: &str) -> CmdResult<List> {
    understood(&signed::list(file, key)?)
}

fn understood(list: &str) -> CmdResult<List> {
    let Written {
        version,
        kind,
        number,
        stages,
        withdrawn,
    } = serde_json::from_str(list).map_err(|e| odd("a list", &e))?;
    if kind != KIND {
        return Err(untrusted("has a list of something else"));
    }
    if version != VERSION {
        return Err(untrusted(&format!("has a list of version {version}")));
    }
    if stages.len() > VENUES_MAX {
        return Err(untrusted("has too many stages"));
    }
    if !withdrawn.iter().all(|id| data::is_id(id)) {
        return Err(untrusted("withdraws what cannot be a stage"));
    }
    let withdrawn: HashSet<_> = withdrawn.into_iter().collect();
    let entries = stages.into_iter().map(entry);
    let mut entries = entries.collect::<CmdResult<Vec<_>>>()?;
    let mut seen = HashSet::new();
    if !entries.iter().all(|one| seen.insert(&one.venue.id)) {
        return Err(untrusted("has a stage twice"));
    }
    entries.retain(|one| !withdrawn.contains(&one.venue.id));
    Ok(List {
        number,
        entries,
        withdrawn,
    })
}

fn entry(row: Row) -> CmdResult<Entry> {
    let Row {
        id,
        version,
        author,
        license,
        sheet,
        small,
        data,
    } = row;
    if !data::is_id(&id) {
        return Err(untrusted("has a stage without a name for its files"));
    }
    let wrong = |what: &str| untrusted(&format!("has {id} with {what} that cannot be"));
    if version == 0 {
        return Err(wrong("a version"));
    }
    let sheet = sheet.checked(data::SHEET_MAX).map_err(wrong)?;
    let small = small.checked(data::SMALL_MAX).map_err(wrong)?;
    let (Some(author), Some(license)) = (text::line(&author), text::line(&license)) else {
        return Err(wrong("an author or a license"));
    };
    let data = data::checked(data).map_err(wrong)?;
    Ok(Entry {
        venue: KaraokeVenue {
            id,
            version,
            author,
            license,
            withdrawn: false,
            data,
        },
        sheet,
        small,
    })
}

impl Picture {
    /// The same, or what is wrong with it if there can be none like that.
    fn checked(self, most: u64) -> Result<Self, &'static str> {
        if !(1..=most).contains(&self.bytes) {
            return Err("a size");
        }
        if !is_sum(&self.sha256) {
            return Err("a sum");
        }
        Ok(Self {
            sha256: self.sha256.to_ascii_lowercase(),
            ..self
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ErrorCode;
    use pretty_assertions::assert_eq;
    use serde_json::{json, Value};

    /// How they were made is in the `README.md` next to them.
    const FIRST: &str = include_str!("../../../tests/fixtures/stages/first.json");
    const STRANGER: &str = include_str!("../../../tests/fixtures/stages/stranger.json");
    const KEY: &str = include_str!("../../../tests/fixtures/stages/key.pub");

    fn key() -> &'static str {
        KEY.lines().last().unwrap()
    }

    fn list() -> Value {
        let file: Value = serde_json::from_str(FIRST).unwrap();
        serde_json::from_str(file["list"].as_str().unwrap()).unwrap()
    }

    fn why(result: CmdResult<List>) -> String {
        let Err(e) = result else {
            panic!("it is taken");
        };
        assert_eq!(e.code, ErrorCode::GalleryUntrusted, "{}", e.detail);
        e.detail
    }

    #[test]
    fn a_signed_list_is_read() {
        let list = read(FIRST.as_bytes(), key()).ok().unwrap();
        assert_eq!(list.number, 7);
        let ids: Vec<_> = list.entries.iter().map(|one| &one.venue.id).collect();
        assert_eq!(ids, ["patio-1", "muelle-2"]);
        assert!(list.withdrawn.contains("otro-3"));
        let Entry {
            venue,
            sheet,
            small,
        } = &list.entries[0];
        assert_eq!(venue.data.name, "Patio");
        assert_eq!((sheet.bytes, small.bytes), (1471, 439));
        assert_ne!(sheet.sha256, small.sha256);
        for wrong in [
            read(STRANGER.as_bytes(), key()),
            read(FIRST.replace("Sakuori", "Mallory").as_bytes(), key()),
        ] {
            assert!(why(wrong).contains("not signed"));
        }
    }

    /// Even signed, it has to be a list of stages.
    #[test]
    fn another_kind_of_list_is_not_this_one() {
        for kind in [json!("characters"), json!("Stages"), json!(""), json!(7)] {
            let mut list = list();
            list["kind"] = kind;
            why(understood(&list.to_string()));
        }
        for gone in ["kind", "stages", "number", "version"] {
            let mut list = list();
            list.as_object_mut().unwrap().remove(gone);
            why(understood(&list.to_string()));
        }
    }

    /// Even signed, what it says has to make sense.
    #[test]
    fn what_makes_no_sense_is_refused_whole() {
        let sum = "a".repeat(64);
        for (place, wrong) in [
            ("/version", json!(2)),
            ("/number", json!(-1)),
            ("/stages", json!({})),
            ("/withdrawn/0", json!("../../otro-3")),
            ("/stages/0/id", json!("..\\patio-1")),
            ("/stages/0/id", json!("mine")),
            ("/stages/0/id", json!("muelle-2")),
            ("/stages/0/version", json!(0)),
            ("/stages/0/author", json!("a".repeat(41))),
            ("/stages/0/author", json!("Ana\u{7}")),
            ("/stages/0/license", json!("")),
            ("/stages/0/bytes", json!(0)),
            ("/stages/0/bytes", json!(1_000_001)),
            ("/stages/0/sha256", json!(sum[1..])),
            ("/stages/0/small", json!("iVBORw0KGgo=")),
            ("/stages/0/small/bytes", json!(0)),
            ("/stages/0/small/bytes", json!(100_001)),
            ("/stages/0/small/sha256", json!(format!("{}g", &sum[1..]))),
            ("/stages/0/data/name", json!("a".repeat(41))),
            ("/stages/0/data/pieces", json!({})),
            ("/stages/0/data/pieces/sky/x", json!(2048)),
            ("/stages/0/data/pieces/sky/w", json!(3)),
            ("/stages/0/data/pieces/lampB/h", json!(-2)),
        ] {
            let mut list = list();
            *list.pointer_mut(place).expect(place) = wrong;
            why(understood(&list.to_string()));
        }
        let mut heavy = list();
        heavy["stages"][0]["bytes"] = 1_000_000.into();
        heavy["stages"][0]["small"]["bytes"] = 100_000.into();
        assert!(understood(&heavy.to_string()).is_ok());
        let mut many = list();
        let rows = (0..=VENUES_MAX).map(|n| {
            let mut row = many["stages"][0].clone();
            row["id"] = format!("a-{n}").into();
            row
        });
        let mut rows: Vec<_> = rows.collect();
        many["stages"] = rows.clone().into();
        assert!(why(understood(&many.to_string())).contains("too many"));
        rows.pop();
        many["stages"] = rows.into();
        let many = many.to_string();
        assert!(understood(&many).is_ok());
        // As many as there can be fit in the file.
        let file = json!({ "list": many, "signature": "a".repeat(400) });
        assert!(file.to_string().len() < LIST_MAX);
    }

    /// What a later version of ymd adds to a row is not of this one.
    #[test]
    fn what_is_not_known_is_left_out() {
        let mut list = list();
        list["stages"][0]["sound"] = "a".into();
        list["stages"][0]["data"]["script"] = "alert(1)".into();
        let list = understood(&list.to_string()).ok().unwrap();
        let shown = serde_json::to_string(&list.entries[0].venue).unwrap();
        assert!(!shown.contains("alert"), "{shown}");
    }

    #[test]
    fn a_withdrawn_one_is_out_even_if_it_is_still_there() {
        let mut list = list();
        list["withdrawn"] = json!(["patio-1"]);
        let list = understood(&list.to_string()).ok().unwrap();
        assert_eq!(list.entries.len(), 1);
        assert_eq!(list.entries[0].venue.id, "muelle-2");
    }
}
