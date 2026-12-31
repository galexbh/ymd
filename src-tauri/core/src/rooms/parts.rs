//! What does not fit in a message: compressed, in parts and put together again.
//!
//! What comes is from somebody else. There is a limit for the parts, for what is kept while they come
//! and for what they turn into: a few bytes can become a gigabyte.

use super::wire::SAID_MAX;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use base64::Engine;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use std::io::{Read, Write};

/// The bytes of each part. In base64 they are a third more, and there is what goes around them.
const PART: usize = (SAID_MAX - 96) / 4 * 3;
/// The most there are. A song of 20 minutes takes less than half.
pub const PARTS_MAX: u16 = 200;
/// The most that they can be once they are together: that same song takes some 2 MB.
const WHOLE_MAX: usize = 8 * 1024 * 1024;

/// Nothing if it is too large.
pub fn cut(whole: &[u8]) -> Option<Vec<String>> {
    if whole.len() > WHOLE_MAX {
        return None;
    }
    let mut small = DeflateEncoder::new(Vec::new(), Compression::best());
    // It only writes to memory.
    small.write_all(whole).ok()?;
    let small = small.finish().ok()?;
    let parts = small.chunks(PART).map(|part| STANDARD_NO_PAD.encode(part));
    let parts: Vec<_> = parts.collect();
    (parts.len() <= usize::from(PARTS_MAX)).then_some(parts)
}

/// The parts that came so far.
pub struct Parts(Vec<Option<Vec<u8>>>);

impl Parts {
    /// Nothing if there cannot be so many.
    pub fn new(many: u16) -> Option<Self> {
        let good = (1..=PARTS_MAX).contains(&many);
        good.then(|| Self(vec![None; usize::from(many)]))
    }

    /// Keeps a part, and says whether it was missing. One that is not good never came.
    pub fn add(&mut self, part: u16, data: &str) -> bool {
        let Some(place @ None) = self.0.get_mut(usize::from(part)) else {
            return false;
        };
        let bytes = STANDARD_NO_PAD.decode(data).ok();
        *place = bytes.filter(|bytes| bytes.len() <= PART);
        place.is_some()
    }

    pub fn is_whole(&self) -> bool {
        self.0.iter().all(Option::is_some)
    }

    /// What they are together, unless one is missing, they are not what was cut or they are too
    /// large. It takes some work: call it where it may block.
    pub fn whole(self) -> Option<Vec<u8>> {
        let small = self.0.into_iter().collect::<Option<Vec<_>>>()?.concat();
        let limit = u64::try_from(WHOLE_MAX).ok()? + 1;
        let mut whole = Vec::new();
        let mut read = DeflateDecoder::new(small.as_slice()).take(limit);
        read.read_to_end(&mut whole).ok()?;
        (whole.len() <= WHOLE_MAX).then_some(whole)
    }
}

#[cfg(test)]
mod tests {
    use super::super::say::Order;
    use super::*;

    fn put_together(parts: &[String]) -> Option<Vec<u8>> {
        let mut together = Parts::new(u16::try_from(parts.len()).unwrap()).unwrap();
        for (n, part) in parts.iter().enumerate().rev() {
            assert!(!together.is_whole());
            assert!(together.add(u16::try_from(n).unwrap(), part));
        }
        assert!(together.is_whole());
        together.whole()
    }

    #[test]
    fn what_was_cut_is_put_together_again() {
        // Hard to compress.
        let mut whole = vec![0; 60_000];
        getrandom::fill(&mut whole).unwrap();
        for whole in [&whole[..], b"a", b""] {
            let parts = cut(whole).unwrap();
            if whole.is_empty() {
                // Even nothing takes a part.
                assert_eq!(parts.len(), 1);
            }
            assert_eq!(put_together(&parts).unwrap(), whole);
            for data in parts {
                let part = Order::Part {
                    song: u32::MAX,
                    part: PARTS_MAX,
                    data,
                };
                assert!(serde_json::to_string(&part).unwrap().len() <= SAID_MAX);
            }
        }
        assert!(cut(&vec![0; WHOLE_MAX + 1]).is_none());
    }

    #[test]
    fn a_part_comes_once_and_is_a_part() {
        assert!(Parts::new(0).is_none());
        assert!(Parts::new(PARTS_MAX + 1).is_none());
        let mut parts = Parts::new(2).unwrap();
        let long = STANDARD_NO_PAD.encode(vec![0; PART + 1]);
        for (part, data) in [(2, "AAAA"), (0, "not base64!"), (0, long.as_str())] {
            assert!(!parts.add(part, data));
        }
        assert!(parts.add(0, "AAAA"));
        assert!(!parts.add(0, "AAAA"));
        assert!(!parts.is_whole());
        assert!(parts.whole().is_none());
    }

    /// S7: some KB that become more than there can be.
    #[test]
    fn what_grows_too_much_is_left() {
        let mut small = DeflateEncoder::new(Vec::new(), Compression::best());
        small.write_all(&vec![0; WHOLE_MAX * 4]).unwrap();
        let small = small.finish().unwrap();
        assert!(small.len() < 64 * 1024, "{}", small.len());
        let parts: Vec<_> = small
            .chunks(PART)
            .map(|part| STANDARD_NO_PAD.encode(part))
            .collect();
        assert!(put_together(&parts).is_none());
        // Nor is something that nobody compressed.
        assert!(put_together(&["////".into()]).is_none());
    }
}
