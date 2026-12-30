//! What a character can be, wherever it comes from: the gallery, the disk or the folder of who draws.
//!
//! It is only numbers, colors and three short texts, and each one has its limits: with others, a
//! character could cover the notes of whoever sings.

use crate::karaoke::lyrics;
use crate::model::{CharacterCut, CharacterData, CharacterEye, CharacterFace, CharacterPoint};
use std::ops::RangeInclusive;

/// The id of the one that is being tried. None of the gallery can have it.
pub const MINE: &str = "mine";
/// The longest id, and the longest name, author or license.
const ID_CHARS: usize = 40;
const TEXT_CHARS: usize = 40;
/// Bytes of the largest sheet, and the most pixels that a side of it has.
pub const SHEET_MAX: u64 = 1024 * 1024;
const SHEET_SIDE: f64 = 1024.0;

/// How tall one is in units of its own. Those of ymd and of its template are 1130.
const TALL: RangeInclusive<f64> = 500.0..=2000.0;
const SCALE: RangeInclusive<f64> = 0.1..=8.0;
/// The shortest arm, forearm or leg that can be bent.
const LIMB: f64 = 2.0;
/// The size of an eye. A cell of the head is 640 wide.
const EYE: RangeInclusive<f64> = 1.0..=320.0;

/// Whether it can be the id of one of the gallery: lower case letters, numbers and hyphens, and at
/// the end the number of its proposal. It is the name of its files.
pub fn is_id(id: &str) -> bool {
    let known = |b: u8| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-');
    let named = |(name, number): (&str, &str)| {
        !name.is_empty()
            && !name.starts_with('-')
            && !number.is_empty()
            && number.bytes().all(|b| b.is_ascii_digit())
    };
    id.len() <= ID_CHARS && id.bytes().all(known) && id.rsplit_once('-').is_some_and(named)
}

/// A text as it can be shown: a short line. Nothing if it is not one.
pub fn text(text: &str) -> Option<String> {
    let short = text.chars().take(TEXT_CHARS + 1).count() <= TEXT_CHARS;
    let shown = (short && !text.contains(char::is_control)).then(|| lyrics::plain(text));
    shown.filter(|shown| shown.contains(is_seen_alone))
}

/// Not a space nor what only changes the letters around it, as some alphabets and the emojis need: a
/// name of nothing else would be a name that nobody sees.
fn is_seen_alone(letter: char) -> bool {
    !letter.is_whitespace() && !matches!(letter, '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}')
}

fn is_color(color: &str) -> bool {
    let digits = color.strip_prefix('#');
    digits.is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Whether the piece is in the sheet, and is no larger than who has it.
fn is_cut(cut: &CharacterCut, tall: f64) -> bool {
    let CharacterCut {
        x,
        y,
        w,
        h,
        scale,
        pivot,
        flip: _,
    } = *cut;
    let inside = |from: f64, long: f64| from >= 0.0 && long >= 1.0 && from + long <= SHEET_SIDE;
    inside(x, w)
        && inside(y, h)
        && SCALE.contains(&scale)
        && w.max(h) * scale <= tall
        && is_near(pivot, SHEET_SIDE)
}

fn is_near(point: CharacterPoint, far: f64) -> bool {
    point.x.abs() <= far && point.y.abs() <= far
}

/// The data as they can be shown, or what is wrong with them.
pub fn checked(mut data: CharacterData) -> Result<CharacterData, &'static str> {
    data.name = text(&data.name).ok_or("its name")?;
    match wrong(&data) {
        Some(what) => Err(what),
        None => Ok(data),
    }
}

/// The first of its numbers or colors that cannot be.
fn wrong(data: &CharacterData) -> Option<&'static str> {
    let CharacterData {
        name: _,
        tall,
        pieces,
        joints,
        arm,
        leg,
        mic,
        face,
    } = data;
    let tall = *tall;
    let cuts = [
        &pieces.head,
        &pieces.torso,
        &pieces.arm_l,
        &pieces.fore_l,
        &pieces.arm_r,
        &pieces.fore_r,
        &pieces.leg_l,
        &pieces.leg_r,
    ];
    let joints = [
        joints.neck,
        joints.shoulder_l,
        joints.shoulder_r,
        joints.hip_l,
        joints.hip_r,
    ];
    let limb = |long: f64| (LIMB..=tall).contains(&long);
    let CharacterFace {
        scale,
        eyes,
        mouth,
        eye: CharacterEye { w, h },
        ink,
        white,
        iris,
        brow,
        lips,
        tongue,
    } = face;
    let mut features = eyes.iter().chain([mouth]);
    let checks = [
        (TALL.contains(&tall), "how tall it is"),
        (cuts.iter().all(|cut| is_cut(cut, tall)), "its pieces"),
        (
            joints.into_iter().all(|joint| is_near(joint, tall)),
            "its joints",
        ),
        (limb(*arm) && limb(*leg), "its arms or its legs"),
        (limb(mic.x.hypot(mic.y)), "its microphone"),
        (
            SCALE.contains(scale)
                && features.all(|feature| is_near(*feature, tall))
                && EYE.contains(w)
                && EYE.contains(h),
            "its face",
        ),
        (
            [ink, white, iris, brow, lips, tongue]
                .into_iter()
                .all(|color| is_color(color)),
            "its colors",
        ),
    ];
    let wrong = checks.into_iter().find(|(fine, _)| !fine);
    wrong.map(|(_, what)| what)
}

/// Whether it begins as a PNG that is no larger than a sheet.
pub fn is_sheet(png: &[u8]) -> bool {
    let Some(sides) = png.strip_prefix(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") else {
        return false;
    };
    let (sides, _) = sides.as_chunks::<4>();
    let fits = |side: &[u8; 4]| (1.0..=SHEET_SIDE).contains(&f64::from(u32::from_be_bytes(*side)));
    matches!(sides, [w, h, ..] if fits(w) && fits(h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// One of those that come with ymd.
    fn included(name: &str) -> Value {
        let file = format!("../../src/assets/stage/{name}.json");
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
    }

    /// The window and the core say the same of a character.
    #[test]
    fn those_of_ymd_are_characters_too() {
        for name in ["kiri", "amate"] {
            let data: CharacterData = serde_json::from_value(included(name)).unwrap();
            let data = checked(data).unwrap();
            assert_eq!(data.name.to_lowercase(), name);
            // Nothing of it is left out.
            let again = serde_json::to_value(&data).unwrap();
            assert_eq!(again["joints"]["shoulderL"]["x"], data.joints.shoulder_l.x);
            assert_eq!(again["pieces"]["legL"]["flip"], true);
            assert_eq!(again["pieces"]["legR"]["flip"], false);
            let fields = |value: &Value| value.as_object().unwrap().len();
            assert_eq!(fields(&again), fields(&included(name)));
            assert_eq!(fields(&again["face"]), fields(&included(name)["face"]));
        }
    }

    #[test]
    fn each_number_has_its_limits() {
        for (place, wrong, why) in [
            ("/name", json!("a\nb"), "its name"),
            ("/tall", json!(1), "how tall it is"),
            ("/tall", json!(1e9), "how tall it is"),
            ("/pieces/head/x", json!(-1), "its pieces"),
            ("/pieces/head/x", json!(1000), "its pieces"),
            ("/pieces/armL/h", json!(0), "its pieces"),
            ("/pieces/foreR/scale", json!(0), "its pieces"),
            ("/pieces/torso/scale", json!(7.9), "its pieces"),
            ("/pieces/legR/pivot/y", json!(1e300), "its pieces"),
            ("/joints/neck/y", json!(-5000), "its joints"),
            ("/joints/hipL/x", json!(5000), "its joints"),
            ("/arm", json!(0), "its arms or its legs"),
            ("/leg", json!(-364), "its arms or its legs"),
            ("/mic", json!({ "x": 0, "y": 0 }), "its microphone"),
            ("/face/scale", json!(100), "its face"),
            ("/face/mouth/x", json!(9000), "its face"),
            ("/face/eyes/1/y", json!(-9000), "its face"),
            ("/face/eye/w", json!(4000), "its face"),
            ("/face/iris", json!("url(https://a.com)"), "its colors"),
            ("/face/ink", json!("#12345"), "its colors"),
            ("/face/lips", json!("#12345g"), "its colors"),
        ] {
            let mut data = included("kiri");
            *data.pointer_mut(place).expect(place) = wrong;
            let data = serde_json::from_value(data).expect(place);
            assert_eq!(checked(data).unwrap_err(), why, "{place}");
        }
        // Two eyes, no more and no less.
        for eyes in [
            json!([]),
            json!([{ "x": 0, "y": 0 }]),
            json!(vec![json!({ "x": 0, "y": 0 }); 3]),
        ] {
            let mut data = included("kiri");
            data["face"]["eyes"] = eyes;
            assert!(serde_json::from_value::<CharacterData>(data).is_err());
        }
    }

    #[test]
    fn an_id_is_a_name_for_a_file() {
        let long = format!("{}-1", "a".repeat(ID_CHARS - 2));
        for id in ["xolo-1", "la-luna-2-30", "3-4", long.as_str()] {
            assert!(is_id(id), "{id}");
        }
        let long = format!("a{long}");
        for id in [
            "", "-1", "xolo", "xolo-", "xolo-a", "--1", "Xolo-1", "ñu-1", "../a-1", "a/b-1",
            "a b-1", "a.png-1", "com1", MINE, "kiri", "amate", &long,
        ] {
            assert!(!is_id(id), "{id}");
        }
    }

    #[test]
    fn a_text_is_a_short_line() {
        assert_eq!(text("Ana").as_deref(), Some("Ana"));
        assert_eq!(text(" Ana\u{202e}  López ").as_deref(), Some("Ana López"));
        let long = "ñ".repeat(TEXT_CHARS);
        assert_eq!(text(&long).as_ref(), Some(&long));
        for wrong in ["", "  ", "\u{200b}", "a\nb", "a\0", &format!("{long}a")] {
            assert_eq!(text(wrong), None, "{wrong:?}");
        }
        // What nobody would see, unless it goes with something.
        for wrong in ["\u{200d}", "\u{fe0f}", "\u{200c} \u{fe0f}"] {
            assert_eq!(text(wrong), None, "{wrong:?}");
        }
        for fine in ["\u{2764}\u{fe0f}", "\u{1f469}\u{200d}\u{1f3a4}"] {
            assert_eq!(text(fine).as_deref(), Some(fine));
        }
    }

    #[test]
    fn a_sheet_is_a_png_of_its_size() {
        let png = |w: u32, h: u32| {
            let start = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
            [
                start.as_slice(),
                &w.to_be_bytes(),
                &h.to_be_bytes(),
                &[8, 6],
            ]
            .concat()
        };
        assert!(is_sheet(&png(1024, 700)) && is_sheet(&png(1, 1)));
        for wrong in [
            png(1025, 10),
            png(10, 60_000),
            png(0, 10),
            png(10, 10)[..20].to_vec(),
            b"GIF89a".to_vec(),
            Vec::new(),
        ] {
            assert!(!is_sheet(&wrong), "{wrong:?}");
        }
    }
}
