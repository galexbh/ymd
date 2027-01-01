//! What a stage can be, wherever it comes from: the gallery, the disk or the folder of who draws.
//!
//! It is only a name, and where each of its pieces is in its sheet. Its sheet measures what they
//! take, and the small one exactly half of it: a picture with any other measures is not opened.

use crate::karaoke::skins::text;
pub use crate::karaoke::skins::{is_id, MINE};
use crate::model::{VenueBox, VenueData};

/// Bytes of the largest sheet, and of the largest small one.
pub const SHEET_MAX: u64 = 1_000_000;
pub const SMALL_MAX: u64 = 100_000;
/// The most pixels that a side of a sheet has.
const SHEET_SIDE: u32 = 2048;
/// How many pieces a stage has. They are all different, so if there are as many none is missing.
const PIECES: usize = 11;

/// The data as they can be shown, or what is wrong with them.
pub fn checked(mut data: VenueData) -> Result<VenueData, &'static str> {
    data.name = text::line(&data.name).ok_or("its name")?;
    if data.pieces.len() != PIECES || !data.pieces.values().all(is_box) {
        return Err("its pieces");
    }
    Ok(data)
}

/// Whether the piece is in a sheet, and in the small one too.
fn is_box(piece: &VenueBox) -> bool {
    let VenueBox { x, y, w, h } = *piece;
    let (right, low) = ends(piece);
    [x, y, w, h].iter().all(|n| n % 2 == 0)
        && w > 0
        && h > 0
        && right <= SHEET_SIDE
        && low <= SHEET_SIDE
}

fn ends(piece: &VenueBox) -> (u32, u32) {
    let VenueBox { x, y, w, h } = *piece;
    (u32::from(x) + u32::from(w), u32::from(y) + u32::from(h))
}

/// What the sheet of `data` measures: it ends where its pieces do.
fn size(data: &VenueData) -> (u32, u32) {
    let ends = data.pieces.values().map(ends);
    ends.fold((0, 0), |(w, h), (right, low)| (w.max(right), h.max(low)))
}

/// Whether it is a picture with the measures of the sheet of `data`.
pub fn is_sheet(png: &[u8], data: &VenueData) -> bool {
    sides(png) == Some(size(data))
}

/// Whether it is one with half of them.
pub fn is_small(png: &[u8], data: &VenueData) -> bool {
    let (w, h) = size(data);
    sides(png) == Some((w / 2, h / 2))
}

/// What a PNG measures. Nothing if it is not one of 8 bits with a single picture, if something is
/// missing or if there is anything after it. Its pixels are not looked at.
fn sides(png: &[u8]) -> Option<(u32, u32)> {
    let mut rest = png.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let mut sides = None;
    loop {
        let (long, after) = rest.split_first_chunk()?;
        let (name, after) = after.split_first_chunk::<4>()?;
        let long = usize::try_from(u32::from_be_bytes(*long)).ok()?;
        let (body, after) = after.split_at_checked(long)?;
        let (_sum, after) = after.split_first_chunk::<4>()?;
        rest = after;
        match name {
            b"IHDR" if sides.is_none() => sides = Some(header(body)?),
            _ if sides.is_none() => return None,
            // Two sizes, or something that moves.
            b"IHDR" | b"acTL" | b"fcTL" | b"fdAT" => return None,
            b"IEND" => return sides.filter(|_| rest.is_empty()),
            _ => {}
        }
    }
}

fn header(body: &[u8]) -> Option<(u32, u32)> {
    let (w, rest) = body.split_first_chunk()?;
    let (h, rest) = rest.split_first_chunk()?;
    // The bits, the kind of color, how it is packed and filtered, and in which order it is.
    let [8, 0 | 2 | 3 | 4 | 6, 0, 0, 0 | 1] = rest else {
        return None;
    };
    Some((u32::from_be_bytes(*w), u32::from_be_bytes(*h)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        GalleryState, GalleryVenue, KaraokeVenue, VenueFault, VenuePiece, VenueTrial,
    };
    use pretty_assertions::assert_eq;
    use serde_json::{json, Value};

    const WRITTEN: &str = include_str!("../../../tests/fixtures/stages/stage.json");
    const SHEET: &[u8] = include_bytes!("../../../tests/fixtures/stages/patio-1.1.png");
    const SMALL: &[u8] = include_bytes!("../../../tests/fixtures/stages/patio-1.1-small.png");

    fn stage() -> Value {
        serde_json::from_str(WRITTEN).unwrap()
    }

    fn patio() -> VenueData {
        checked(serde_json::from_value(stage()).unwrap()).unwrap()
    }

    #[test]
    fn the_window_says_a_stage_with_these_names() {
        let names = [
            "sky", "curtain", "side", "valance", "floor", "bloom", "branch", "lampA", "lampB",
            "petalA", "petalB",
        ];
        assert_eq!(names.len(), PIECES);
        let data = patio();
        let there = data.pieces.keys().map(|piece| json!(piece));
        assert_eq!(there.collect::<Vec<_>>(), names);
        assert_eq!(json!(data), stage());
        let venue = KaraokeVenue {
            id: "patio-1".into(),
            version: 1,
            author: "Ana".into(),
            license: "CC-BY-4.0".into(),
            withdrawn: false,
            data,
        };
        let shown = json!({
            "id": "patio-1", "version": 1, "author": "Ana", "license": "CC-BY-4.0",
            "withdrawn": false, "data": stage(),
        });
        let offered = GalleryVenue {
            venue: venue.clone(),
            bytes: 7,
            state: GalleryState::Newer,
        };
        let expected = json!({ "venue": shown, "bytes": 7, "state": "newer" });
        assert_eq!(json!(offered), expected);
        let trial = VenueTrial {
            folder: "a".into(),
            venue: Some(venue),
            fault: Some(VenueFault::Gap),
            piece: Some(VenuePiece::LampA),
        };
        let expected = json!({ "folder": "a", "venue": shown, "fault": "gap", "piece": "lampA" });
        assert_eq!(json!(trial), expected);
    }

    #[test]
    fn the_eleven_pieces_are_in_the_sheet() {
        for (place, wrong) in [
            ("/name", json!("a\nb")),
            ("/name", json!("")),
            ("/pieces/sky/x", json!(1)),
            ("/pieces/sky/w", json!(1061)),
            ("/pieces/side/y", json!(599)),
            ("/pieces/lampA/h", json!(0)),
            ("/pieces/petalB/w", json!(0)),
            // Two pixels further than a sheet can be.
            ("/pieces/curtain/x", json!(2048 - 430)),
            ("/pieces/floor/y", json!(1900)),
            ("/pieces/floor/x", json!(65534)),
        ] {
            let mut data = stage();
            *data.pointer_mut(place).expect(place) = wrong;
            let data = serde_json::from_value(data).expect(place);
            assert!(checked(data).is_err(), "{place}");
        }
        for (place, wrong) in [
            ("/pieces/sky/x", json!(-2)),
            ("/pieces/sky/x", json!(0.5)),
            ("/pieces/sky/w", json!(65536)),
            ("/pieces/sky", json!({ "x": 0, "y": 0, "w": 2 })),
        ] {
            let mut data = stage();
            *data.pointer_mut(place).expect(place) = wrong;
            assert!(
                serde_json::from_value::<VenueData>(data).is_err(),
                "{place}"
            );
        }
        for name in patio().pieces.keys() {
            let mut data = patio();
            data.pieces.remove(name);
            assert_eq!(checked(data), Err("its pieces"), "{name:?}");
        }
        // One that is not known does not make up for one that is missing.
        let mut data = stage();
        data["pieces"]["script"] = data["pieces"]["sky"].clone();
        assert!(serde_json::from_value::<VenueData>(data).is_err());
        // As large as they can be.
        let mut data = stage();
        data["pieces"]["curtain"]["x"] = json!(2048 - 432);
        assert!(checked(serde_json::from_value(data).unwrap()).is_ok());
    }

    fn chunk(name: &[u8], body: &[u8]) -> Vec<u8> {
        let long = u32::try_from(body.len()).unwrap().to_be_bytes();
        [&long, name, body, b"sum."].concat()
    }

    fn header(w: u32, h: u32, rest: [u8; 5]) -> Vec<u8> {
        chunk(
            b"IHDR",
            &[&w.to_be_bytes()[..], &h.to_be_bytes(), &rest].concat(),
        )
    }

    fn png(chunks: &[Vec<u8>]) -> Vec<u8> {
        [b"\x89PNG\r\n\x1a\n".as_slice(), &chunks.concat()].concat()
    }

    const PLAIN: [u8; 5] = [8, 6, 0, 0, 0];

    #[test]
    fn a_sheet_has_the_measures_of_its_pieces() {
        let data = patio();
        assert!(is_sheet(SHEET, &data) && is_small(SMALL, &data));
        // Each one is only what it is.
        assert!(!is_sheet(SMALL, &data) && !is_small(SHEET, &data));
        let (pixels, end) = (chunk(b"IDAT", b"pixels"), chunk(b"IEND", b""));
        let of = |w, h| png(&[header(w, h, PLAIN), pixels.clone(), end.clone()]);
        assert!(is_sheet(&of(1494, 950), &data) && is_small(&of(747, 475), &data));
        for (w, h) in [(1496, 950), (1494, 948), (950, 1494), (0, 0), (u32::MAX, 2)] {
            assert!(!is_sheet(&of(w, h), &data), "{w} {h}");
        }
        for (w, h) in [(748, 475), (747, 474), (1494, 950), (1, 1)] {
            assert!(!is_small(&of(w, h), &data), "{w} {h}");
        }
    }

    #[test]
    fn only_a_whole_picture_that_does_not_move_is_one() {
        let (pixels, end) = (chunk(b"IDAT", b"pixels"), chunk(b"IEND", b""));
        let first = header(20, 10, PLAIN);
        let whole = png(&[first.clone(), pixels.clone(), end.clone()]);
        assert_eq!(sides(&whole), Some((20, 10)));
        for color in [0, 2, 3, 4, 6] {
            let one = png(&[header(20, 10, [8, color, 0, 0, 1]), end.clone()]);
            assert_eq!(sides(&one), Some((20, 10)), "{color}");
        }
        for rest in [
            [16, 6, 0, 0, 0],
            [4, 3, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [8, 1, 0, 0, 0],
            [8, 6, 1, 0, 0],
            [8, 6, 0, 1, 0],
            [8, 6, 0, 0, 2],
        ] {
            let one = png(&[header(20, 10, rest), end.clone()]);
            assert_eq!(sides(&one), None, "{rest:?}");
        }
        for name in [b"acTL", b"fcTL", b"fdAT", b"IHDR"] {
            let more = chunk(name, &[0; 8]);
            for chunks in [
                [&first, &more, &pixels, &end],
                [&first, &pixels, &more, &end],
            ] {
                assert_eq!(sides(&png(&chunks.map(Clone::clone))), None, "{name:?}");
            }
        }
        let more = [whole.as_slice(), b"<script>"].concat();
        let long = png(&[first.clone(), b"\xff\xff\xff\xffIDAT".to_vec()]);
        for wrong in [
            more,
            long,
            png(&[pixels, first.clone(), end.clone()]),
            png(&[chunk(b"IHDR", &[0; 12]), end.clone()]),
            png(&[first]),
            png(&[end]),
            png(&[]),
            b"GIF89a".to_vec(),
            b"<svg onload=\"a\"/>".to_vec(),
            Vec::new(),
        ] {
            assert_eq!(sides(&wrong), None, "{wrong:?}");
        }
        // Wherever it is cut.
        for end in 0..whole.len() {
            assert_eq!(sides(&whole[..end]), None, "{end}");
        }
    }
}
