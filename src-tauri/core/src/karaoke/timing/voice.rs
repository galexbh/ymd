//! Where somebody sings, out of the samples of the voice alone: how loud it is and where the notes
//! begin.

use std::f64::consts::PI;

/// A sample, as it is in the file: 20 minutes of them take 40 MB.
type Sample = [u8; 2];

/// Samples in a second. The audio has one channel.
const RATE: usize = 16_000;
/// Samples in a step.
const STEP: usize = RATE / 1000 * super::FRAME as usize;

/// Decibels below the loud parts at which half of what sounds is voice, and how gently it changes
/// around them.
const QUIETER: f64 = 28.0;
const SOFT: f64 = 4.0;
/// How many of the steps are not loud, and how many of the attacks are not the strongest.
const LOUD: f64 = 0.9;
const STRONG: f64 = 0.97;

/// Samples of each look at the notes, and between two of them.
const WINDOW: usize = 512;
const HOP: usize = 320;
/// The sound goes in this many parts, from low to high. The first one begins at 125 Hz, and the last
/// one ends at 6 kHz.
const BANDS: i32 = 24;
const LOWEST: f64 = 4.0;
const HIGHEST: f64 = 200.0;

/// Looks between two questions of whether it is still wanted.
const OFTEN: usize = 4096;

/// How much voice there is in each step, and how much of an attack, with one more of these. In
/// thousandths. Nothing if it is no longer `wanted`.
pub fn listen(audio: &[u8], wanted: &dyn Fn() -> bool) -> Option<(Vec<u16>, Vec<u16>)> {
    let (samples, _) = audio.as_chunks();
    let voice = loudness(samples);
    let attacks = attacks(samples, voice.len(), wanted)?;
    Some((voice, attacks))
}

/// From -1 to 1.
fn value(sample: &Sample) -> f64 {
    f64::from(i16::from_le_bytes(*sample)) / 32768.0
}

fn thousandths(share: f64) -> u16 {
    (share * 1000.0).round() as u16
}

/// The one that `share` of them are not over.
fn at(share: f64, of: &[f64]) -> Option<f64> {
    let mut sorted = of.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted
        .get((sorted.len() as f64 * share).floor() as usize)
        .copied()
}

fn loudness(samples: &[Sample]) -> Vec<u16> {
    let (steps, _) = samples.as_chunks::<STEP>();
    let decibels: Vec<f64> = steps
        .iter()
        .map(|step| {
            let power: f64 = step.iter().map(|sample| value(sample).powi(2)).sum();
            10.0 * ((power + 1e-9) / STEP as f64).log10()
        })
        .collect();
    let half = at(LOUD, &decibels).unwrap_or_default() - QUIETER;
    let voice = |decibels: &f64| 1.0 / (1.0 + ((half - decibels) / SOFT).exp());
    decibels.iter().map(voice).map(thousandths).collect()
}

/// Where something new sounds: how much louder each part of the sound is than two looks before.
fn attacks(samples: &[Sample], steps: usize, wanted: &dyn Fn() -> bool) -> Option<Vec<u16>> {
    let edges: Vec<usize> = (0..=BANDS)
        .map(|n| LOWEST * (HIGHEST / LOWEST).powf(f64::from(n) / f64::from(BANDS)))
        .map(|edge| edge.round() as usize)
        .collect();
    let transform = Transform::new();
    let mut earlier: [Option<Vec<f64>>; 2] = [None, None];
    let mut news = Vec::with_capacity(samples.len() / HOP);
    // As many as fit, but for the last one.
    let looks = samples.len().saturating_sub(WINDOW) / HOP;
    for (n, look) in samples.windows(WINDOW).step_by(HOP).take(looks).enumerate() {
        if n % OFTEN == 0 && !wanted() {
            return None;
        }
        let power = transform.power(look);
        let bands: Vec<f64> = edges
            .windows(2)
            .filter_map(|edge| {
                let (from, to) = (edge.first()?, edge.last()?);
                let band = power.get(*from..(from + 1).max(*to))?;
                let mean = band.iter().sum::<f64>() / band.len() as f64;
                Some((1e-3 + mean).log10())
            })
            .collect();
        let [before, last] = earlier;
        news.push(before.map_or(0.0, |before| {
            let more = bands.iter().zip(&before);
            more.map(|(now, before)| (now - before).max(0.0))
                .sum::<f64>()
                / f64::from(BANDS)
        }));
        earlier = [last, Some(bands)];
    }
    let strong = at(STRONG, &news).filter(|strong| *strong > 0.0);
    let mut attacks = vec![0; steps + 1];
    for (n, much) in news.iter().enumerate() {
        // It is told when it begins to be heard, not in the middle of the look.
        let sample = (n * HOP + WINDOW / 2).saturating_sub(HOP);
        let step = (sample + STEP / 2) / STEP;
        if let Some(attack) = attacks.get_mut(step) {
            let much = (much / strong.unwrap_or(1.0)).min(1.0);
            *attack = thousandths(much).max(*attack);
        }
    }
    Some(attacks)
}

/// The Fourier transform of a [`WINDOW`], with what it needs every time.
struct Transform {
    /// The window of Hann.
    window: Vec<f64>,
    /// The place that each sample goes to first: its number read backwards in binary.
    order: Vec<usize>,
    /// `e^(-2πi n / WINDOW)`, for the first half.
    turns: Vec<(f64, f64)>,
}

impl Transform {
    fn new() -> Self {
        let angle = |n: usize| 2.0 * PI * n as f64 / WINDOW as f64;
        Self {
            window: (0..WINDOW).map(|n| 0.5 - 0.5 * angle(n).cos()).collect(),
            order: (0..WINDOW)
                .map(|n| n.reverse_bits() >> (usize::BITS - WINDOW.ilog2()))
                .collect(),
            turns: (0..WINDOW / 2)
                .map(|n| (angle(n).cos(), -angle(n).sin()))
                .collect(),
        }
    }

    /// How much there is of each frequency.
    fn power(&self, samples: &[Sample]) -> Vec<f64> {
        let sample = |at: &usize| {
            let (sample, window) = (samples.get(*at), self.window.get(*at));
            let sample = sample.map_or(0.0, value);
            (sample * window.copied().unwrap_or_default(), 0.0)
        };
        let mut values: Vec<(f64, f64)> = self.order.iter().map(sample).collect();
        self.transform(&mut values);
        values.iter().map(|(re, im)| re * re + im * im).collect()
    }

    /// Cooley and Tukey: pairs of parts, already done, make one twice as long, from those of one
    /// value to the whole.
    fn transform(&self, values: &mut [(f64, f64)]) {
        let mut half = 1;
        while half < values.len() {
            let turns = self.turns.iter().step_by(self.turns.len() / half);
            for part in values.chunks_exact_mut(half * 2) {
                let (low, high) = part.split_at_mut(half);
                for ((low, high), turn) in low.iter_mut().zip(high).zip(turns.clone()) {
                    let turned = (
                        high.0 * turn.0 - high.1 * turn.1,
                        high.0 * turn.1 + high.1 * turn.0,
                    );
                    *high = (low.0 - turned.0, low.1 - turned.1);
                    *low = (low.0 + turned.0, low.1 + turned.1);
                }
            }
            half *= 2;
        }
    }
}
