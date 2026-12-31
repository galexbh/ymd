//! The two forms of the gallery, on the page of its repository: to send a character and to report
//! one. ymd only opens them. What they say is there for whoever sends it to read, and nothing goes
//! until they press the button of the page.

use super::data;
use crate::model::{CmdResult, CommandError, ErrorCode, KaraokeCharacter};
use crate::open_url::web_page;
use serde_json::Value;
use url::Url;

const FORMS: &str = "https://github.com/Sakuori/ymd-skins/issues/new";
/// Characters of an address: GitHub refuses the ones that are much longer.
const ADDRESS_MAX: usize = 6000;

fn failed(why: &str) -> CommandError {
    CommandError::new(ErrorCode::CharacterFailed, why)
}

fn form(fields: &[(&str, &str)]) -> CmdResult<String> {
    let page = Url::parse_with_params(FORMS, fields).map_err(CommandError::unknown)?;
    let page = web_page(page.as_str()).ok_or_else(|| failed("that is not a page"))?;
    if page.len() > ADDRESS_MAX {
        return Err(failed("character.json is too long for the form"));
    }
    Ok(page)
}

/// The form to send `character`, with the `character.json` of who drew it.
pub fn proposal(character: &KaraokeCharacter, written: &[u8]) -> CmdResult<String> {
    // Some editors of Windows begin a file with this, and the program takes it.
    let written = written.strip_prefix(b"\xef\xbb\xbf").unwrap_or(written);
    // Without the spaces that make it easy to read.
    let data: Value = serde_json::from_slice(written)
        .map_err(|e| failed(&format!("character.json changed, at column {}", e.column())))?;
    let name = &character.data.name;
    form(&[
        ("template", "character.yml"),
        ("title", &format!("Personaje: {name}")),
        ("name", name),
        ("author", &character.author),
        ("data", &data.to_string()),
    ])
}

/// The form to report the one with this `id`.
pub fn report(id: &str) -> CmdResult<String> {
    if !data::is_id(id) {
        return Err(failed("it is not one of the gallery"));
    }
    form(&[("template", "report.yml"), ("character", id)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use serde_json::json;
    use std::collections::HashMap;

    fn character(name: &str, author: &str) -> KaraokeCharacter {
        let file = include_str!("../../../tests/fixtures/gallery/character.json");
        let mut data: Value = serde_json::from_str(file).unwrap();
        data["name"] = name.into();
        serde_json::from_value(json!({
            "id": data::MINE, "version": 1, "author": author, "license": "CC-BY-4.0",
            "withdrawn": false, "data": data,
        }))
        .unwrap()
    }

    fn fields(page: &str) -> HashMap<String, String> {
        Url::parse(page)
            .unwrap()
            .query_pairs()
            .into_owned()
            .collect()
    }

    /// Whatever the texts have, they stay in their field.
    #[test]
    fn the_form_has_what_was_written() {
        let (name, author) = ("Luna & sol=1#", "Ana \"ñ\" 100%");
        let written = json!({ "version": 1, "name": name, "author": author, "points": {} });
        let written = serde_json::to_vec_pretty(&written).unwrap();
        let page = proposal(&character(name, author), &written).unwrap();
        let marked = [b"\xef\xbb\xbf", written.as_slice()].concat();
        assert_eq!(proposal(&character(name, author), &marked).unwrap(), page);
        assert!(
            page.starts_with(&format!("{FORMS}?template=character.yml&title=Personaje")),
            "{page}"
        );
        assert!(page.is_ascii() && !page.contains([' ', '"', '#']), "{page}");
        let fields = fields(&page);
        assert_eq!(fields.len(), 5);
        assert_eq!(fields["title"], format!("Personaje: {name}"));
        assert_eq!(
            (fields["name"].as_str(), fields["author"].as_str()),
            (name, author)
        );
        let data = &fields["data"];
        assert!(!data.contains('\n'), "{data}");
        let data: Value = serde_json::from_str(data).unwrap();
        assert_eq!(data, serde_json::from_slice::<Value>(&written).unwrap());
    }

    #[test]
    fn an_address_that_nobody_can_open_is_not_opened() {
        let long = json!({ "name": "ñ".repeat(ADDRESS_MAX / 6) }).to_string();
        let Err(e) = proposal(&character("Luna", "Ana"), long.as_bytes()) else {
            panic!("it is taken");
        };
        assert_eq!(e.code, ErrorCode::CharacterFailed);
        assert!(e.detail.contains("too long"), "{}", e.detail);
        assert!(proposal(&character("Luna", "Ana"), b"{").is_err());
    }

    #[test]
    fn only_one_of_the_gallery_can_be_reported() {
        let page = report("xolo-1").unwrap();
        assert_eq!(
            page,
            format!("{FORMS}?template=report.yml&character=xolo-1")
        );
        for id in [data::MINE, "kiri", "xolo-1&title=a", ""] {
            assert!(report(id).is_err(), "{id}");
        }
    }
}
