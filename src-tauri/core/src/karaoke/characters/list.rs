//! The list of the gallery: who there is, and the size and the sum of each sheet.
//!
//! It comes in the same file as its signature. Nothing of it is looked at before the signature is
//! known to be that of the gallery, and even then what it says has its limits.

use super::data;
use crate::karaoke::skins::signed::{self, is_sum, odd, untrusted};
use crate::karaoke::skins::text;
use crate::model::{CharacterData, CmdResult, KaraokeCharacter};
use serde::de::{Deserializer, IgnoredAny};
use serde::Deserialize;
use std::collections::HashSet;

/// Bytes of the file, with the list, its signature and the small pictures.
pub const LIST_MAX: usize = 2 * 1024 * 1024;
const CHARACTERS_MAX: usize = 500;
/// The only version of the list there is.
const VERSION: u32 = 1;
/// How the small pictures begin: a PNG with less than 65,536 pixels in each side.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAA";

#[derive(Deserialize)]
struct Written {
    version: u32,
    number: u64,
    characters: Vec<Row>,
    #[serde(default)]
    withdrawn: Vec<String>,
    /// What the list of the stages has, and this one never does. That one has the same signature.
    #[serde(default, deserialize_with = "is_there")]
    kind: bool,
    #[serde(default, deserialize_with = "is_there")]
    stages: bool,
}

/// Whatever it is.
fn is_there<'de, D: Deserializer<'de>>(it: D) -> Result<bool, D::Error> {
    IgnoredAny::deserialize(it).map(|_| true)
}

#[derive(Deserialize)]
struct Row {
    id: String,
    version: u32,
    author: String,
    license: String,
    bytes: u64,
    sha256: String,
    small: String,
    data: CharacterData,
}

pub struct List {
    /// It grows with each list.
    pub number: u64,
    /// Without those that were withdrawn.
    pub entries: Vec<Entry>,
    pub withdrawn: HashSet<String>,
}

/// One of the gallery, and how to know its sheet.
#[derive(Clone)]
pub struct Entry {
    pub character: KaraokeCharacter,
    pub bytes: u64,
    /// In lower case.
    pub sha256: String,
    /// In Base64.
    pub small: String,
}

/// The list that `file` has, if `key` signed it.
pub fn read(file: &[u8], key: &str) -> CmdResult<List> {
    understood(&signed::list(file, key)?)
}

fn understood(list: &str) -> CmdResult<List> {
    let Written {
        version,
        number,
        characters,
        withdrawn,
        kind,
        stages,
    } = serde_json::from_str(list).map_err(|e| odd("a list", &e))?;
    if kind || stages {
        return Err(untrusted("has a list of something else"));
    }
    if version != VERSION {
        return Err(untrusted(&format!("has a list of version {version}")));
    }
    if characters.len() > CHARACTERS_MAX {
        return Err(untrusted("has too many characters"));
    }
    if !withdrawn.iter().all(|id| data::is_id(id)) {
        return Err(untrusted("withdraws what cannot be a character"));
    }
    let withdrawn: HashSet<_> = withdrawn.into_iter().collect();
    let entries = characters.into_iter().map(entry);
    let mut entries = entries.collect::<CmdResult<Vec<_>>>()?;
    let mut seen = HashSet::new();
    if !entries.iter().all(|one| seen.insert(&one.character.id)) {
        return Err(untrusted("has a character twice"));
    }
    entries.retain(|one| !withdrawn.contains(&one.character.id));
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
        bytes,
        sha256,
        small,
        data,
    } = row;
    if !data::is_id(&id) {
        return Err(untrusted("has a character without a name for its files"));
    }
    let wrong = |what: &str| untrusted(&format!("has {id} with {what} that cannot be"));
    if version == 0 {
        return Err(wrong("a version"));
    }
    if !(1..=data::SHEET_MAX).contains(&bytes) {
        return Err(wrong("a size"));
    }
    if !is_sum(&sha256) {
        return Err(wrong("a sum"));
    }
    if !is_picture(&small) {
        return Err(wrong("a picture"));
    }
    let (Some(author), Some(license)) = (text::line(&author), text::line(&license)) else {
        return Err(wrong("an author or a license"));
    };
    let data = data::checked(data).map_err(wrong)?;
    Ok(Entry {
        character: KaraokeCharacter {
            id,
            version,
            author,
            license,
            withdrawn: false,
            data,
        },
        bytes,
        sha256: sha256.to_ascii_lowercase(),
        small,
    })
}

/// Whether it is a PNG in Base64, and nothing else: it goes in an address.
fn is_picture(small: &str) -> bool {
    let known = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=');
    small.starts_with(PNG) && small.bytes().all(known)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ErrorCode;
    use pretty_assertions::assert_eq;
    use serde_json::{json, Value};

    /// How they were made is in the `README.md` next to them.
    const FIRST: &str = include_str!("../../../tests/fixtures/gallery/first.json");
    const STRANGER: &str = include_str!("../../../tests/fixtures/gallery/stranger.json");
    const KEY: &str = include_str!("../../../tests/fixtures/gallery/key.pub");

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

    /// The one that `Sakuori/ymd-skins` makes, which is written apart from this.
    #[test]
    fn the_list_of_the_gallery_is_understood() {
        let file = include_bytes!("../../../tests/fixtures/gallery/skins.json");
        let key = include_str!("../../../tests/fixtures/gallery/skins.pub");
        let List {
            number,
            entries,
            withdrawn,
        } = read(file, key.lines().last().unwrap()).ok().unwrap();
        assert_eq!((number, withdrawn.len()), (1, 0));
        let [xolo] = entries.as_slice() else {
            panic!("{}", entries.len());
        };
        let character = &xolo.character;
        assert_eq!((character.id.as_str(), character.version), ("xolo-1", 1));
        assert_eq!(
            (character.data.name.as_str(), xolo.bytes),
            ("Xolo", 278_607)
        );
        // Nothing of its numbers is lost on the way.
        let signed: Value = serde_json::from_slice(file).unwrap();
        let list: Value = serde_json::from_str(signed["list"].as_str().unwrap()).unwrap();
        let written: CharacterData =
            serde_json::from_value(list["characters"][0]["data"].clone()).unwrap();
        assert_eq!(character.data, written);
        assert_eq!(character.data.face.eyes[0].x, -62.79);
    }

    #[test]
    fn a_signed_list_is_read() {
        let list = read(FIRST.as_bytes(), key()).ok().unwrap();
        assert_eq!(list.number, 7);
        let ids: Vec<_> = list.entries.iter().map(|one| &one.character.id).collect();
        assert_eq!(ids, ["xolo-1", "luna-2"]);
        assert!(list.withdrawn.contains("otro-3"));
        assert_eq!(list.entries[0].character.data.name, "Xolo");
    }

    #[test]
    fn only_who_has_the_key_can_write_the_list() {
        let file: Value = serde_json::from_str(FIRST).unwrap();
        let with = |field: &str, value: Value| {
            let mut file = file.clone();
            file[field] = value;
            read(file.to_string().as_bytes(), key())
        };
        let (text, signature) = (file["list"].as_str(), file["signature"].as_str());
        let (text, signature) = (text.unwrap(), signature.unwrap());
        assert!(with("list", text.into()).is_ok());
        // Another list, the same one with a space, no signature and that of another list.
        let other = text.replace("\"number\":7", "\"number\":9");
        assert_ne!(other, text);
        let foreign: Value = serde_json::from_str(STRANGER).unwrap();
        for wrong in [
            with("list", other.into()),
            with("list", format!("{text} ").into()),
            with("signature", "".into()),
            with("signature", foreign["signature"].clone()),
            // What the comment says is signed too.
            with(
                "signature",
                signature.replace("gallery 7", "gallery 9").into(),
            ),
            read(STRANGER.as_bytes(), key()),
            read(FIRST.as_bytes(), "RWQ"),
        ] {
            assert!(why(wrong).contains("not signed"));
        }
        for wrong in [Value::Null, json!(7)] {
            why(with("signature", wrong));
        }
        // The list alone, as if nobody signed it.
        why(read(text.as_bytes(), key()));
        why(read(b"<html>", key()));
    }

    /// Even signed, what it says has to make sense.
    #[test]
    fn what_makes_no_sense_is_refused_whole() {
        let sum = "a".repeat(64);
        for (place, wrong) in [
            ("/version", json!(2)),
            ("/number", json!(-1)),
            ("/characters", json!({})),
            ("/withdrawn/0", json!("../../otro-3")),
            ("/characters/0/id", json!("..\\xolo-1")),
            ("/characters/0/id", json!("luna-2")),
            ("/characters/0/version", json!(0)),
            ("/characters/0/author", json!("a".repeat(41))),
            ("/characters/0/author", json!("Ana\u{7}")),
            ("/characters/0/license", json!("")),
            ("/characters/0/bytes", json!(0)),
            ("/characters/0/bytes", json!(data::SHEET_MAX + 1)),
            ("/characters/0/sha256", json!(sum[1..])),
            ("/characters/0/sha256", json!(format!("{}g", &sum[1..]))),
            ("/characters/0/small", json!("")),
            ("/characters/0/small", json!("R0lGODlh")),
            ("/characters/0/small", json!(format!("{PNG}\" onload=\"a"))),
            ("/characters/0/data/name", json!("a".repeat(41))),
            ("/characters/0/data/tall", json!(3)),
            ("/characters/0/data/face/ink", json!("red")),
            ("/characters/0/data/pieces", json!({})),
        ] {
            let mut list = list();
            *list.pointer_mut(place).expect(place) = wrong;
            why(understood(&list.to_string()));
        }
        let mut many = list();
        let rows = (0..=CHARACTERS_MAX).map(|n| {
            let mut row = many["characters"][0].clone();
            row["id"] = format!("a-{n}").into();
            row
        });
        let mut rows: Vec<_> = rows.collect();
        many["characters"] = rows.clone().into();
        assert!(why(understood(&many.to_string())).contains("too many"));
        rows.pop();
        many["characters"] = rows.into();
        assert!(understood(&many.to_string()).is_ok());
    }

    /// The list of the stages has the same signature.
    #[test]
    fn the_list_of_the_stages_is_not_this_one() {
        for (name, what) in [
            ("kind", json!("stages")),
            ("kind", json!("characters")),
            ("kind", Value::Null),
            ("stages", json!([])),
            ("stages", Value::Null),
        ] {
            let mut list = list();
            list[name] = what;
            let why = why(understood(&list.to_string()));
            assert!(why.contains("something else"), "{why}");
        }
        // The ymd of before this knew nothing of them, and refuses it all the same: it has no characters.
        let mut list = list();
        list.as_object_mut().unwrap().remove("characters");
        why(understood(&list.to_string()));
    }

    /// What a later version of ymd adds to a row is not of this one.
    #[test]
    fn what_is_not_known_is_left_out() {
        let mut list = list();
        list["characters"][0]["song"] = "a".into();
        list["characters"][0]["data"]["script"] = "alert(1)".into();
        let list = understood(&list.to_string()).ok().unwrap();
        let shown = serde_json::to_string(&list.entries[0].character).unwrap();
        assert!(!shown.contains("alert"), "{shown}");
    }

    #[test]
    fn a_withdrawn_one_is_out_even_if_it_is_still_there() {
        let mut list = list();
        list["withdrawn"] = json!(["xolo-1"]);
        let list = understood(&list.to_string()).ok().unwrap();
        assert_eq!(list.entries.len(), 1);
        assert_eq!(list.entries[0].character.id, "luna-2");
    }
}
