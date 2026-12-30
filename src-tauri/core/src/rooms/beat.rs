//! How the voice and the points of who sings travel: some bytes ten times a second, and not JSON.
//!
//! All the numbers go with their largest byte last. The places are of the song of the host.
//!
//! | Bytes      | What                                                                        |
//! | ---------- | --------------------------------------------------------------------------- |
//! | 1          | 1, the version, and 16 if it is paused, 32 if it is over                    |
//! | 4, 1       | The turn, and how many times it began                                       |
//! | 4          | Where its sound begins, in milliseconds                                     |
//! | 2, 1, 2    | Points, hits and the best line, 65535 for none                              |
//! | 1, 3 each  | How many lines, and of each one its place and how it went                   |
//! | 1, 5 each  | How many moments of the voice, and of each one how far it is from the place |
//! |            | of the beat, its note in hundredths, 65535 for none, and its volume in      |
//! |            | hundredths, with 128 more if it counts                                      |
//! | 1, 2+n each| How many packets of Opus, and of each one its length and itself             |

use crate::karaoke::share::{Beat, Packet, Voice, LINES, NOTES, PACKETS};
use crate::model::{LineVerdict, SingVerdict};

const VERSION: u8 = 1;
const PAUSED: u8 = 16;
const OVER: u8 = 32;
const NONE: u16 = u16::MAX;
const HEARD: u8 = 128;
/// A packet of 20 ms of a voice at 24 kbit/s has some 60 bytes.
const PACKET_MAX: usize = 700;

const VERDICTS: [SingVerdict; 4] = [
    SingVerdict::Perfect,
    SingVerdict::Good,
    SingVerdict::Almost,
    SingVerdict::Missed,
];

/// Which singing it is of. The same turn can begin more than once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Go {
    pub turn: u32,
    pub time: u8,
}

fn count(bytes: &mut Vec<u8>, many: usize) {
    // There are never more than a few.
    bytes.push(u8::try_from(many).unwrap_or(u8::MAX));
}

fn hundredths(value: f64) -> f64 {
    (value * 100.0).round()
}

pub fn write(go: Go, beat: &Beat) -> Vec<u8> {
    let small = |n: u32| u16::try_from(n).unwrap_or(NONE);
    let ms = u32::try_from(beat.ms).unwrap_or(u32::MAX);
    let mut bytes = Vec::with_capacity(512);
    let flag = |is: bool, flag: u8| if is { flag } else { 0 };
    bytes.push(VERSION | flag(beat.paused, PAUSED) | flag(beat.over, OVER));
    bytes.extend(go.turn.to_le_bytes());
    bytes.push(go.time);
    bytes.extend(ms.to_le_bytes());
    bytes.extend(small(beat.points).to_le_bytes());
    bytes.push(u8::try_from(beat.hits).unwrap_or(u8::MAX));
    bytes.extend(beat.best.map_or(NONE, small).to_le_bytes());
    count(&mut bytes, beat.lines.len().min(LINES));
    for LineVerdict { line, verdict } in beat.lines.iter().take(LINES) {
        bytes.extend(small(*line).to_le_bytes());
        let verdict = VERDICTS.iter().position(|v| v == verdict);
        count(&mut bytes, verdict.unwrap_or(VERDICTS.len()));
    }
    count(&mut bytes, beat.notes.len().min(NOTES));
    for voice in beat.notes.iter().take(NOTES) {
        let far = i128::from(voice.ms) - i128::from(beat.ms);
        let far = far.clamp(i128::from(i16::MIN), i128::from(i16::MAX));
        bytes.extend(i16::try_from(far).unwrap_or_default().to_le_bytes());
        // Both are within what is sung, so nothing is cut.
        let note = voice.note.map_or(NONE, |note| hundredths(note) as u16);
        bytes.extend(note.to_le_bytes());
        bytes.push(hundredths(voice.level) as u8 | flag(voice.heard, HEARD));
    }
    let packets = beat.opus.iter().take(PACKETS);
    let packets: Vec<_> = packets.filter(|p| p.0.len() <= PACKET_MAX).collect();
    count(&mut bytes, packets.len());
    for Packet(packet) in packets {
        let long = u16::try_from(packet.len()).unwrap_or_default();
        bytes.extend(long.to_le_bytes());
        bytes.extend_from_slice(packet);
    }
    bytes
}

/// What is left to read.
struct Rest<'a>(&'a [u8]);

impl<'a> Rest<'a> {
    fn some(&mut self, many: usize) -> Option<&'a [u8]> {
        let (some, rest) = self.0.split_at_checked(many)?;
        self.0 = rest;
        Some(some)
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.some(N)?.try_into().ok()
    }

    fn byte(&mut self) -> Option<u8> {
        self.take::<1>().map(|[byte]| byte)
    }

    fn short(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }

    fn long(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }

    /// A list of `most` at most.
    fn list<T>(&mut self, most: usize, one: impl Fn(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let many = usize::from(self.byte()?);
        if many > most {
            return None;
        }
        (0..many).map(|_| one(self)).collect()
    }
}

/// Nothing if it is not one, from the first byte to the last. Whether what it says can be is for
/// [`super::trust`].
pub fn read(bytes: &[u8]) -> Option<(Go, Beat)> {
    let mut rest = Rest(bytes);
    let first = rest.byte()?;
    if first & !(PAUSED | OVER) != VERSION {
        return None;
    }
    let go = Go {
        turn: rest.long()?,
        time: rest.byte()?,
    };
    let ms = u64::from(rest.long()?);
    let some = |n: u16| (n != NONE).then_some(n);
    let beat = Beat {
        ms,
        paused: first & PAUSED != 0,
        over: first & OVER != 0,
        points: rest.short()?.into(),
        hits: rest.byte()?.into(),
        best: some(rest.short()?).map(u32::from),
        lines: rest.list(LINES, |rest| {
            Some(LineVerdict {
                line: rest.short()?.into(),
                verdict: *VERDICTS.get(usize::from(rest.byte()?))?,
            })
        })?,
        notes: rest.list(NOTES, |rest| {
            let far = i64::from(i16::from_le_bytes(rest.take()?));
            let (note, level) = (rest.short()?, rest.byte()?);
            Some(Voice {
                ms: ms.checked_add_signed(far)?,
                note: some(note).map(|note| f64::from(note) / 100.0),
                level: f64::from(level & !HEARD) / 100.0,
                heard: level & HEARD != 0,
            })
        })?,
        opus: rest.list(PACKETS, |rest| {
            let long = usize::from(rest.short()?);
            let good = (1..=PACKET_MAX).contains(&long);
            rest.some(long).filter(|_| good).map(|p| Packet(p.to_vec()))
        })?,
    };
    rest.0.is_empty().then_some((go, beat))
}

#[cfg(test)]
mod tests {
    use super::super::wire::SAID_MAX;
    use super::*;
    use pretty_assertions::assert_eq;

    const GO: Go = Go { turn: 5, time: 2 };

    fn voice(ms: u64, note: Option<f64>, level: f64) -> Voice {
        Voice {
            ms,
            note,
            level,
            heard: level > 0.4,
        }
    }

    fn beat(packet: usize) -> Beat {
        Beat {
            ms: 241_300,
            paused: true,
            over: false,
            points: 8420,
            hits: 84,
            best: Some(12),
            lines: (0..4)
                .map(|n| LineVerdict {
                    line: n * 300,
                    verdict: VERDICTS[n as usize],
                })
                .collect(),
            notes: vec![
                voice(241_200, Some(57.12), 0.61),
                voice(241_233, None, 0.08),
                voice(241_266, Some(0.0), 1.0),
                voice(241_301, Some(150.0), 0.0),
            ],
            opus: vec![Packet(vec![7; packet]); 5],
        }
    }

    #[test]
    fn what_is_written_is_read() {
        for beat in [beat(60), beat(PACKET_MAX), Beat::default()] {
            let bytes = write(GO, &beat);
            assert_eq!(read(&bytes), Some((GO, beat)));
            assert!(bytes.len() <= SAID_MAX, "{}", bytes.len());
        }
    }

    /// P3: with what sealing it and sending it adds, some 45 kbit/s.
    #[test]
    fn a_voice_fits_in_a_slow_connection() {
        let sealed = write(GO, &beat(60)).len() + super::super::seal::ADDED;
        // The two bytes of the frame, those of WebSocket and the ones of TLS and TCP.
        let sent = sealed + 2 + 8 + 22 + 40;
        assert!(sent * 8 * 10 <= 45_000, "{sent}");
    }

    #[test]
    fn what_is_not_a_beat_is_nothing() {
        let good = write(GO, &beat(60));
        for end in 0..good.len() {
            assert_eq!(read(&good[..end]), None, "{end}");
        }
        assert_eq!(read(&[good.as_slice(), &[0]].concat()), None);
        let with = |at: usize, byte: u8| {
            let mut other = good.clone();
            other[at] = byte;
            read(&other)
        };
        assert_eq!(with(0, 2), None, "another version");
        assert_eq!(with(15, 5), None, "too many lines");
        assert_eq!(with(18, 9), None, "a line that went as none does");
        // A moment before the song.
        let mut early = beat(60);
        (early.ms, early.notes) = (100, vec![voice(0, None, 0.0)]);
        let mut early = write(GO, &early);
        early[6..10].copy_from_slice(&10_u32.to_le_bytes());
        assert_eq!(read(&early), None);
    }
}
