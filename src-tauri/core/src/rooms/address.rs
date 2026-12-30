//! Where a song of a room is downloaded from. A room says a site and an id there, never an address:
//! this makes it, and only for the sites where the id is all that it takes.
//!
//! Each one is as yt-dlp says it (`extractor_key`), and an id has the shape that it has there, so
//! nothing that comes from a room can lead anywhere else.

/// The site, what goes before the id, and whether it can be one.
type Site = (&'static str, &'static str, fn(&str) -> bool);

fn digits(id: &str) -> bool {
    (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

fn word(id: &str, plain: fn(u8) -> bool, long: std::ops::RangeInclusive<usize>) -> bool {
    long.contains(&id.len()) && id.bytes().all(plain)
}

const SITES: [Site; 5] = [
    ("Youtube", "https://www.youtube.com/watch?v=", |id| {
        let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_');
        word(id, plain, 11..=11)
    }),
    ("Soundcloud", "https://api.soundcloud.com/tracks/", digits),
    ("Vimeo", "https://vimeo.com/", digits),
    ("Dailymotion", "https://www.dailymotion.com/video/", |id| {
        word(id, |b| b.is_ascii_alphanumeric(), 5..=12)
    }),
    ("BiliBili", "https://www.bilibili.com/video/", |id| {
        id.starts_with("BV") && word(id, |b| b.is_ascii_alphanumeric(), 12..=12)
    }),
];

/// Nothing if ymd does not know how to make it.
pub fn of(extractor: &str, id: &str) -> Option<String> {
    let mut sites = SITES.iter();
    let (_, before, is_id) = sites.find(|(site, ..)| site.eq_ignore_ascii_case(extractor))?;
    is_id(id).then(|| format!("{before}{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_made_of_a_known_site_and_an_id_of_it() {
        for (extractor, id, address) in [
            (
                "Youtube",
                "SkVqJ1SGeL0",
                "https://www.youtube.com/watch?v=SkVqJ1SGeL0",
            ),
            (
                "youtube",
                "a-_aaaaaaaa",
                "https://www.youtube.com/watch?v=a-_aaaaaaaa",
            ),
            (
                "Soundcloud",
                "123456",
                "https://api.soundcloud.com/tracks/123456",
            ),
            ("Vimeo", "76979871", "https://vimeo.com/76979871"),
            (
                "BiliBili",
                "BV1GJ411x7h7",
                "https://www.bilibili.com/video/BV1GJ411x7h7",
            ),
        ] {
            assert_eq!(of(extractor, id).as_deref(), Some(address));
        }
        for (extractor, id) in [
            ("Generic", "https://evil.com"),
            ("Youtube", "SkVqJ1SGeL0&list=a"),
            ("Youtube", "SkVqJ1SGeL"),
            ("Youtube", "../../evil1"),
            ("Vimeo", "1/2"),
            ("Vimeo", ""),
            ("Soundcloud", "１２"),
            ("Dailymotion", "x2jvvep?a=b"),
            ("BiliBili", "BV1GJ411x7h7_p1"),
            ("", ""),
        ] {
            assert_eq!(of(extractor, id), None, "{extractor} {id}");
        }
    }
}
