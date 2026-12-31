//! Whether two copies of a song are the same recording, and how much later one of them begins. Pure
//! arithmetic with how loud the music of each one is, ten times a second: the sound itself never
//! leaves the computer of its owner.
//!
//! 1. One is slid over the other until they look the most alike. How loud each copy is does not
//!    matter, only how it goes up and down.
//! 2. Two values are a tenth of a second apart, and the place in between is found with how much of
//!    each neighbor there is in the values of the other: some milliseconds away from the true one.
//! 3. It is the same recording if that place is also the best one for nearly every stretch of the
//!    song. One that was cut in the middle, or that is played again, fits for a while and then does
//!    not.

/// Milliseconds of each value.
const STEP: f64 = 100.0;
/// How far one can begin from the other, in values: a minute. The program that plays them takes no more.
const FURTHEST: usize = 600;
/// How much of the song of the host has to be in the other copy.
const COVERED: f64 = 0.9;
/// The values of each stretch, and of the shortest song that can be told from another one.
const STRETCH: usize = 100;
const SHORTEST: usize = 2 * STRETCH;
/// How alike a stretch has to be, and how far from its place another one is looked for.
const ALIKE: f64 = 0.6;
const AROUND: isize = 20;
/// The share of the stretches that have to fit, and the most that may not of a few in a row: in a part
/// that is another one, a stretch can still look alike by chance.
const FIT: f64 = 0.85;
const ROW: usize = 4;
const MISFITS: usize = 2;
/// Going up and down less than this is not enough to compare anything.
const FLAT: f64 = 1e-4;
/// How much the place can change from the first third of the song to the last one, in milliseconds:
/// with more, they do not go at the same speed.
const DRIFT: f64 = 80.0;

/// How much later than the song of the `host` the `own` copy begins, in milliseconds. Nothing if it
/// is another recording.
pub fn match_up(host: &[f64], own: &[f64]) -> Option<i64> {
    if host == own {
        return Some(0);
    }
    if host.len() < SHORTEST {
        return None;
    }
    let least = (host.len() as f64 * COVERED).ceil() as usize;
    let furthest = isize::try_from(FURTHEST).unwrap_or(isize::MAX);
    let place = best(host, own, -furthest..=furthest, least)?;
    let place = side(host, own, place)?;
    if !fits(host, own, place) {
        return None;
    }
    let third = host.len() / 3;
    let of_third = |start: usize| {
        let stretch = host.get(start..start + third)?;
        let start = isize::try_from(start).ok()?;
        let here = place + start;
        // Where the copy ends sooner than the song, what there is of it.
        let near = best(stretch, own, here - AROUND..=here + AROUND, third / 2)?;
        exact(stretch, own, near).map(|at| at - start as f64)
    };
    let drift = of_third(0)? - of_third(host.len() - third)?;
    if drift.abs() * STEP > DRIFT {
        return None;
    }
    Some((exact(host, own, place)? * STEP).round() as i64)
}

/// The true place can be on either side of the best one: this is the one before it.
fn side(host: &[f64], own: &[f64], place: isize) -> Option<isize> {
    let sides = [place - 1, place].into_iter();
    let alike = sides.filter_map(|place| Some((place, between(host, own, place)?.1)));
    let best = alike.max_by(|(_, a), (_, b)| a.total_cmp(b));
    best.map(|(place, _)| place)
}

/// The true place, in values.
fn exact(host: &[f64], own: &[f64], place: isize) -> Option<f64> {
    let place = side(host, own, place)?;
    let (from, _) = between(host, own, place)?;
    Some(place as f64 + from)
}

/// The values of both where they meet, if `own` begins `place` values later.
fn meet<'a>(host: &'a [f64], own: &'a [f64], place: isize) -> (&'a [f64], &'a [f64]) {
    let skip = place.unsigned_abs();
    let (host, own) = if place < 0 {
        (host.get(skip..), Some(own))
    } else {
        (Some(host), own.get(skip..))
    };
    let (host, own) = (host.unwrap_or_default(), own.unwrap_or_default());
    let both = host.len().min(own.len());
    (
        host.get(..both).unwrap_or_default(),
        own.get(..both).unwrap_or_default(),
    )
}

/// How two rows of values go together: how much each one goes up and down, and both at once.
fn spread(a: &[f64], b: &[f64]) -> (f64, f64, f64) {
    let many = a.len().max(1) as f64;
    let (mean_a, mean_b) = (a.iter().sum::<f64>() / many, b.iter().sum::<f64>() / many);
    let mut sums = (0.0, 0.0, 0.0);
    for (a, b) in a.iter().zip(b) {
        let (a, b) = (a - mean_a, b - mean_b);
        sums.0 += a * a;
        sums.1 += b * b;
        sums.2 += a * b;
    }
    (sums.0 / many, sums.1 / many, sums.2 / many)
}

/// From -1 to 1. Nothing if one of them hardly changes.
fn alike(a: &[f64], b: &[f64]) -> Option<f64> {
    let (own_a, own_b, both) = spread(a, b);
    (own_a > FLAT && own_b > FLAT).then(|| both / (own_a * own_b).sqrt())
}

/// The place where they look the most alike, of those where at least `least` values meet.
fn best(
    host: &[f64],
    own: &[f64],
    places: impl Iterator<Item = isize>,
    least: usize,
) -> Option<isize> {
    let alike = places.filter_map(|place| {
        let (host, own) = meet(host, own, place);
        let alike = (host.len() >= least).then(|| alike(host, own))?;
        Some((place, alike?))
    });
    let best = alike.max_by(|(_, a), (_, b)| a.total_cmp(b));
    best.map(|(place, _)| place)
}

/// How far the true place is from `place` to the next one, from 0 to 1, and how alike they are
/// there. A value of the host is a part of one of `own` and a part of the next one: as much as it
/// begins later.
fn between(host: &[f64], own: &[f64], place: isize) -> Option<(f64, f64)> {
    let (host, own) = meet(host, own, place);
    let next = own.get(1..)?;
    let host = host.get(..next.len())?;
    let own = own.get(..next.len())?;
    let (h, a, with_a) = spread(host, own);
    let (_, b, with_b) = spread(host, next);
    let (_, _, ab) = spread(own, next);
    let whole = a * b - ab * ab;
    if h <= FLAT || whole <= FLAT * FLAT {
        return None;
    }
    let one = ((with_a * b - with_b * ab) / whole).max(0.0);
    let other = ((with_b * a - with_a * ab) / whole).max(0.0);
    let from = other / (one + other);
    if !from.is_finite() {
        return None;
    }
    let (one, other) = (1.0 - from, from);
    let mixed = one * one * a + other * other * b + 2.0 * one * other * ab;
    let alike = (one * with_a + other * with_b) / (h * mixed).sqrt();
    Some((from, alike))
}

/// Whether `place` is the one of nearly every stretch of the song.
fn fits(host: &[f64], own: &[f64], place: isize) -> bool {
    let (mut all, mut good, mut row) = (0_usize, 0_usize, [true; ROW]);
    let starts = (0_isize..).step_by(STRETCH);
    for (start, stretch) in starts.zip(host.as_chunks::<STRETCH>().0) {
        let here = place + start;
        // It is not in the other copy, or it does not change.
        let (met, _) = meet(stretch, own, here);
        if met.len() < STRETCH || spread(stretch, stretch).0 <= FLAT {
            continue;
        }
        all += 1;
        let near = best(stretch, own, here - AROUND..=here + AROUND + 1, STRETCH);
        let there = near.is_some_and(|near| (here - 1..=here + 2).contains(&near));
        let enough = between(stretch, own, here).is_some_and(|(_, alike)| alike >= ALIKE);
        row.rotate_left(1);
        row[ROW - 1] = there && enough;
        good += usize::from(there && enough);
        if row.iter().filter(|fits| !**fits).count() > MISFITS {
            return false;
        }
    }
    all > 0 && good as f64 >= FIT * all as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Always the same numbers, from 0 to 1.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self) -> f64 {
            // SplitMix64.
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
        }
    }

    /// Milliseconds of each value of [`song`].
    const FINE: usize = 5;

    /// The power of a song of `seconds`: drums over parts that are louder and quieter.
    fn song(seed: u64, bpm: f64, seconds: usize) -> Vec<f64> {
        let mut dice = Dice(seed);
        let beat = 60_000.0 / bpm / FINE as f64;
        let (mut part, mut note, mut hit) = (0.5, 0.5, 0.0);
        let many = seconds * 1000 / FINE;
        let mut power = Vec::with_capacity(many);
        for n in 0..many {
            let half = n as f64 / (beat / 2.0);
            if n == 0 || half.fract() < 2.0 / beat {
                hit = if dice.roll() < 0.7 { dice.roll() } else { hit };
                note = 0.3 + 0.7 * dice.roll();
            }
            if n % (8_000 / FINE) == 0 {
                part = 0.1 + 0.9 * dice.roll();
            }
            hit *= 0.97;
            power.push(part * (0.3 * note + hit) * (0.8 + 0.4 * dice.roll()));
        }
        power
    }

    /// What `ymd-karaoke` writes of how loud it is, with some noise of its own.
    fn loudness(power: &[f64], noise: f64) -> Vec<f64> {
        let mut dice = Dice(7);
        let tenths = power.chunks(100 / FINE);
        let loud = tenths.map(|t| (t.iter().sum::<f64>() / t.len() as f64).sqrt());
        let loud: Vec<f64> = loud.map(|l| l + noise * dice.roll()).collect();
        let mut sorted = loud.clone();
        sorted.sort_by(f64::total_cmp);
        let top = sorted[sorted.len() * 95 / 100];
        let share = |l: f64| ((l / top).min(1.0) * 100.0).round() / 100.0;
        loud.into_iter().map(share).collect()
    }

    /// `power` after `ms` of something else.
    fn after(ms: usize, power: &[f64]) -> Vec<f64> {
        let mut dice = Dice(99);
        let before = (0..ms / FINE).map(|_| 0.02 * dice.roll());
        before.chain(power.iter().copied()).collect()
    }

    #[test]
    fn the_same_song_is_put_in_its_place() {
        for (seed, bpm) in [(1, 92.0), (2, 121.0), (3, 174.0), (4, 66.0)] {
            let whole = song(seed, bpm, 200);
            let host = loudness(&whole, 0.0);
            for ms in [0, 5, 20, 45, 50, 55, 80, 95, 100, 730, 15_335, 59_000] {
                // A copy that begins later, one that begins sooner, and one that ends sooner.
                let later = after(ms, &whole);
                let found = match_up(&host, &loudness(&later, 0.0));
                let near = |found: Option<i64>, ms: i64| {
                    found.is_some_and(|found| (found - ms).abs() <= 20)
                };
                let shift = ms as i64;
                assert!(near(found, shift), "{seed}: {found:?} is not {shift}");
                let found = match_up(&loudness(&later, 0.0), &host);
                let covered = ms < 20_000;
                assert_eq!(near(found, -shift), covered, "{seed}: {found:?}, -{shift}");
                let short = &later[..later.len() - 12_000 / FINE];
                let found = match_up(&host, &loudness(short, 0.0));
                assert!(near(found, shift), "{seed}: {found:?}, short");
                // Another way to compress it: louder, and with noise.
                let louder: Vec<f64> = later.iter().map(|p| p * 3.0).collect();
                let found = match_up(&host, &loudness(&louder, 0.15));
                assert!(
                    near(found, shift),
                    "{seed}: {found:?} is not {shift}, noise"
                );
            }
        }
    }

    #[test]
    fn another_version_is_told_apart() {
        for (seed, bpm) in [(1, 92.0), (2, 121.0), (3, 174.0)] {
            let whole = song(seed, bpm, 200);
            let host = loudness(&whole, 0.0);
            let at = |ms: usize| ms / FINE;
            let cut = [&whole[..at(80_000)], &whole[at(104_000)..]].concat();
            let longer = [&whole[..at(120_000)], &whole[at(60_000)..]].concat();
            let middle = song(seed + 10, bpm, 40);
            let solo = [&whole[..at(80_000)], &middle, &whole[at(120_000)..]].concat();
            // Somebody plays it again: the same parts, a little faster.
            let faster = (0..whole.len()).map_while(|n| whole.get(n * 1015 / 1000).copied());
            let hardly: Vec<f64> = (0..whole.len())
                .map_while(|n| whole.get(n * 1002 / 1000).copied())
                .collect();
            let others = [
                ("another song", song(seed + 10, bpm + 8.0, 200)),
                ("another with its beat", song(seed + 10, bpm, 200)),
                ("cut in the middle", cut),
                ("with a part twice", longer),
                ("with another middle", solo),
                ("faster", faster.collect()),
                ("hardly faster", hardly),
                ("half of it", whole[..at(100_000)].to_vec()),
            ];
            for (what, other) in others {
                let found = match_up(&host, &loudness(&other, 0.0));
                assert_eq!(found, None, "{seed}: {what}");
            }
        }
    }

    #[test]
    fn with_nothing_to_compare_only_the_same_is_the_same() {
        assert_eq!(match_up(&[0.0, 0.31], &[0.0, 0.31]), Some(0));
        assert_eq!(match_up(&[], &[]), Some(0));
        let flat = vec![0.5; 2000];
        let host = loudness(&song(1, 100.0, 200), 0.0);
        for (a, b) in [
            (&flat[..], &flat[1..]),
            (&host, &flat),
            (&flat, &host),
            (&host, &[]),
            (&[], &host),
            (&host[..50], &host[..49]),
        ] {
            assert_eq!(match_up(a, b), None, "{} {}", a.len(), b.len());
        }
    }

    /// The longest song there is.
    #[test]
    fn it_does_not_take_long() {
        let whole = loudness(&song(5, 100.0, 1200), 0.0);
        let started = std::time::Instant::now();
        assert!(match_up(&whole, &whole[1..]).is_some_and(|ms| (ms + 100).abs() <= 20));
        assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
    }
}
