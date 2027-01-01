//! The two forms of the gallery, on the page of its repository: to send a stage and to report one.
//! ymd only opens them, and nothing goes until somebody presses the button of the page.

use super::{data, failed};
use crate::model::{CmdResult, CommandError, KaraokeVenue};
use crate::open_url::web_page;
use url::Url;

const FORMS: &str = "https://github.com/Sakuori/ymd-skins/issues/new";

fn form(fields: &[(&str, &str)]) -> CmdResult<String> {
    let page = Url::parse_with_params(FORMS, fields).map_err(CommandError::unknown)?;
    web_page(page.as_str()).ok_or_else(|| failed("that is not a page"))
}

/// The form to send `venue`. Its texts are short, so there is always room for them in an address.
pub fn proposal(venue: &KaraokeVenue) -> CmdResult<String> {
    let name = &venue.data.name;
    form(&[
        ("template", "stage.yml"),
        ("name", name),
        ("author", &venue.author),
        ("title", &format!("Escenario: {name}")),
    ])
}

/// The form to report the one with this `id`. It is the one of the characters, and so is the name
/// of its field.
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
    use serde_json::{json, Value};

    fn venue(name: &str, author: &str) -> KaraokeVenue {
        let file = include_str!("../../../tests/fixtures/stages/stage.json");
        let mut data: Value = serde_json::from_str(file).unwrap();
        data["name"] = name.into();
        serde_json::from_value(json!({
            "id": data::MINE, "version": 1, "author": author, "license": "CC-BY-4.0",
            "withdrawn": false, "data": data,
        }))
        .unwrap()
    }

    /// Whatever the texts have, they stay in their field.
    #[test]
    fn the_form_has_the_name_and_the_author() {
        let (name, author) = ("Patio & sol=1#", "Ana \"ñ\" 100%");
        let page = proposal(&venue(name, author)).unwrap();
        assert!(
            page.starts_with(&format!("{FORMS}?template=stage.yml&name=Patio")),
            "{page}"
        );
        assert!(page.is_ascii() && !page.contains([' ', '"', '#']), "{page}");
        let fields: Vec<_> = Url::parse(&page)
            .unwrap()
            .query_pairs()
            .into_owned()
            .collect();
        let expected = [
            ("template", "stage.yml"),
            ("name", name),
            ("author", author),
            ("title", "Escenario: Patio & sol=1#"),
        ];
        assert_eq!(fields, expected.map(|(a, b)| (a.to_owned(), b.to_owned())));
    }

    /// GitHub refuses an address that is much longer than this.
    #[test]
    fn the_longest_texts_fit_in_an_address() {
        let long = "\u{1f3a4}".repeat(40);
        let page = proposal(&venue(&long, &long)).unwrap();
        assert!(page.len() <= 6000, "{}", page.len());
    }

    #[test]
    fn only_one_of_the_gallery_can_be_reported() {
        let page = report("arrecife-31").unwrap();
        assert_eq!(
            page,
            format!("{FORMS}?template=report.yml&character=arrecife-31")
        );
        for id in [data::MINE, "patio", "patio-1&title=a", ""] {
            assert!(report(id).is_err(), "{id}");
        }
    }
}
