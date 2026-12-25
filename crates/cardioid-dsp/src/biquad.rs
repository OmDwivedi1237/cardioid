//! Second-order filters for the high-pass and the equalizer.

use std::f64::consts::{FRAC_1_SQRT_2, TAU};

use crate::params::{Band, BandKind, EqParams, HighPassParams, Slope};
use crate::{Processor, ramp::fade_length};

/// `[b0, b1, b2, a1, a2]`, normalized so that `a0` is 1.
type Coefficients = [f64; 5];

const PASS_THROUGH: Coefficients = [1.0, 0.0, 0.0, 0.0, 0.0];

/// Filter memory below this is inaudible. Clearing it avoids slow subnormal arithmetic.
const SILENCE: f64 = 1e-20;

/// Up to `N` filters in series. Unused ones pass audio through.
///
/// New settings start in a second set of filters, and the output crossfades to it. Interpolating
/// the coefficients instead would click, because low filters change most in the last few steps.
pub struct Cascade<const N: usize> {
    target: [Coefficients; N],
    current: [Biquad; N],
    next: [Biquad; N],
    /// How far the output has moved from `current` to `next`. Zero when not fading.
    progress: f64,
    step: f64,
}

/// Transposed direct form II, in `f64` because low frequencies need the precision.
#[derive(Clone, Copy)]
struct Biquad {
    coefficients: Coefficients,
    memory: [f64; 2],
}

impl<const N: usize> Cascade<N> {
    pub fn new(sample_rate: f32) -> Self {
        let filters = [Biquad::new(PASS_THROUGH); N];
        Self {
            target: [PASS_THROUGH; N],
            current: filters,
            next: filters,
            progress: 0.0,
            step: 1.0 / f64::from(fade_length(sample_rate)),
        }
    }

    pub fn set(&mut self, sections: impl Iterator<Item = Coefficients>, active: bool) {
        self.target = [PASS_THROUGH; N];
        if active {
            for (target, section) in self.target.iter_mut().zip(sections) {
                *target = section;
            }
        }
    }

    /// Starts a fade if the target changed. A change during a fade waits for its end.
    fn update(&mut self) {
        if self.progress == 0.0 && self.current.map(|filter| filter.coefficients) != self.target {
            self.next = self.target.map(Biquad::new);
            self.progress = self.step;
        }
    }
}

impl<const N: usize> Processor for Cascade<N> {
    fn process(&mut self, block: &mut [f32]) {
        self.update();
        for sample in block {
            let input = f64::from(*sample);
            let mut output = run(&mut self.current, input);
            if self.progress > 0.0 {
                // The S-curve starts slowly, which hides the ringing of the still empty filters.
                let weight = self.progress * self.progress * (3.0 - 2.0 * self.progress);
                output += weight * (run(&mut self.next, input) - output);
                self.progress += self.step;
                if self.progress >= 1.0 {
                    self.current = self.next;
                    self.progress = 0.0;
                }
            }
            *sample = output as f32;
        }
        for filter in self.current.iter_mut().chain(&mut self.next) {
            filter.memory = filter
                .memory
                .map(|s| if s.abs() < SILENCE { 0.0 } else { s });
        }
    }

    fn reset(&mut self) {
        self.current = self.target.map(Biquad::new);
        self.progress = 0.0;
    }
}

fn run(filters: &mut [Biquad], input: f64) -> f64 {
    filters.iter_mut().fold(input, |x, filter| filter.run(x))
}

impl Biquad {
    fn new(coefficients: Coefficients) -> Self {
        Self {
            coefficients,
            memory: [0.0; 2],
        }
    }

    fn run(&mut self, x: f64) -> f64 {
        let [b0, b1, b2, a1, a2] = self.coefficients;
        let [s1, s2] = self.memory;
        let y = b0 * x + s1;
        self.memory = [b1 * x - a1 * y + s2, b2 * x - a2 * y];
        y
    }
}

impl HighPassParams {
    pub(crate) fn sections(&self, sample_rate: f32) -> impl Iterator<Item = Coefficients> {
        // Butterworth responses: maximally flat above the cutoff, -3 dB at it.
        let qs: &[f64] = match self.slope {
            Slope::Db12 => &[FRAC_1_SQRT_2],
            Slope::Db24 => &[0.541_196_100_146_197, 1.306_562_964_876_376_5],
        };
        let frequency = self.frequency_hz;
        qs.iter()
            .map(move |&q| design(BandKind::HighPass, frequency, q, 0.0, sample_rate))
    }
}

impl EqParams {
    pub(crate) fn sections(&self, sample_rate: f32) -> impl Iterator<Item = Coefficients> {
        self.bands.iter().map(move |band| {
            let &Band {
                kind,
                frequency_hz,
                gain_db,
                q,
            } = band;
            design(kind, frequency_hz, q.into(), gain_db.into(), sample_rate)
        })
    }

    /// Gain of all bands together at one frequency, for drawing the curve.
    pub fn response_db(&self, frequency_hz: f32, sample_rate: f32) -> f32 {
        response_db(self.sections(sample_rate), frequency_hz, sample_rate)
    }
}

pub fn response_db(
    sections: impl Iterator<Item = Coefficients>,
    frequency_hz: f32,
    sample_rate: f32,
) -> f32 {
    let w = TAU * f64::from(frequency_hz) / f64::from(sample_rate);
    let power = |c0: f64, c1: f64, c2: f64| {
        let real = c0 + c1 * w.cos() + c2 * (2.0 * w).cos();
        let imaginary = c1 * w.sin() + c2 * (2.0 * w).sin();
        real * real + imaginary * imaginary
    };
    let total: f64 = sections
        .map(|[b0, b1, b2, a1, a2]| 10.0 * (power(b0, b1, b2) / power(1.0, a1, a2)).log10())
        .sum();
    total as f32
}

/// Formulas from the W3C Audio EQ Cookbook: <https://www.w3.org/TR/audio-eq-cookbook/>
fn design(
    kind: BandKind,
    frequency_hz: f32,
    q: f64,
    gain_db: f64,
    sample_rate: f32,
) -> Coefficients {
    // Above half the sample rate the formulas give unstable filters.
    let w0 = TAU * (f64::from(frequency_hz) / f64::from(sample_rate)).min(0.49);
    let cos = w0.cos();
    let alpha = w0.sin() / (2.0 * q);
    let a = 10_f64.powf(gain_db / 40.0);
    let slope = 2.0 * a.sqrt() * alpha;
    let ([b0, b1, b2], [a0, a1, a2]) = match kind {
        BandKind::Bell => (
            [1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a],
            [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a],
        ),
        BandKind::LowShelf => (
            [
                a * ((a + 1.0) - (a - 1.0) * cos + slope),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                a * ((a + 1.0) - (a - 1.0) * cos - slope),
            ],
            [
                (a + 1.0) + (a - 1.0) * cos + slope,
                -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                (a + 1.0) + (a - 1.0) * cos - slope,
            ],
        ),
        BandKind::HighShelf => (
            [
                a * ((a + 1.0) + (a - 1.0) * cos + slope),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                a * ((a + 1.0) + (a - 1.0) * cos - slope),
            ],
            [
                (a + 1.0) - (a - 1.0) * cos + slope,
                2.0 * ((a - 1.0) - (a + 1.0) * cos),
                (a + 1.0) - (a - 1.0) * cos - slope,
            ],
        ),
        BandKind::LowPass => (
            [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        ),
        BandKind::HighPass => (
            [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        ),
    };
    [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Response, SAMPLE_RATE, assert_near, samples};

    const BUTTERWORTH_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;

    /// Log-spaced from 20 Hz to 20 kHz.
    fn frequencies() -> impl Iterator<Item = f32> {
        (0..=30).map(|i| 20.0 * 1000_f32.powf(i as f32 / 30.0))
    }

    fn band(kind: BandKind, frequency_hz: f32, gain_db: f32, q: f32) -> Band {
        Band {
            kind,
            frequency_hz,
            gain_db,
            q,
        }
    }

    fn cascade(bands: &[Band], sample_rate: f32) -> Cascade<8> {
        let mut cascade = Cascade::new(sample_rate);
        cascade.set(params(bands).sections(sample_rate), true);
        cascade
    }

    fn params(bands: &[Band]) -> EqParams {
        EqParams {
            enabled: true,
            bands: bands.to_vec(),
        }
    }

    fn response(bands: &[Band]) -> Response {
        Response::of(&mut cascade(bands, SAMPLE_RATE))
    }

    #[test]
    fn high_pass_matches_the_butterworth_formula() {
        for (slope, order) in [(Slope::Db12, 2), (Slope::Db24, 4)] {
            for cutoff in [60.0, 80.0, 200.0] {
                let params = HighPassParams {
                    enabled: true,
                    frequency_hz: cutoff,
                    slope,
                };
                let mut cascade = Cascade::<2>::new(SAMPLE_RATE);
                cascade.set(params.sections(SAMPLE_RATE), true);
                let response = Response::of(&mut cascade);
                for frequency in frequencies() {
                    // The bilinear transform maps frequencies through this tangent.
                    let warp = |f: f32| (std::f32::consts::PI * f / SAMPLE_RATE).tan();
                    let ratio = warp(cutoff) / warp(frequency);
                    let expected = -10.0 * (1.0 + ratio.powi(2 * order)).log10();
                    assert_near(response.db(frequency), expected, 0.1);
                }
            }
        }
    }

    #[test]
    fn bands_have_their_textbook_gains() {
        use BandKind::*;
        // Kind and gain, then the expected gain at 20 Hz, at the band's 1 kHz, and at 20 kHz.
        for (kind, gain, low, center, high) in [
            (Bell, 12.0, 0.0, 12.0, 0.0),
            (Bell, -12.0, 0.0, -12.0, 0.0),
            (LowShelf, 12.0, 12.0, 6.0, 0.0),
            (LowShelf, -12.0, -12.0, -6.0, 0.0),
            (HighShelf, 12.0, 0.0, 6.0, 12.0),
            (HighShelf, -12.0, 0.0, -6.0, -12.0),
        ] {
            let response = response(&[band(kind, 1000.0, gain, BUTTERWORTH_Q)]);
            assert_near(response.db(20.0), low, 0.1);
            assert_near(response.db(1000.0), center, 0.1);
            assert_near(response.db(20_000.0), high, 0.1);
        }
    }

    #[test]
    fn pass_bands_cut_12_db_per_octave() {
        use BandKind::*;
        for (kind, passed, two_octaves_out) in
            [(LowPass, 20.0, 4000.0), (HighPass, 20_000.0, 250.0)]
        {
            let response = response(&[band(kind, 1000.0, 0.0, BUTTERWORTH_Q)]);
            assert_near(response.db(passed), 0.0, 0.1);
            assert_near(response.db(1000.0), -3.01, 0.1);
            assert_near(response.db(two_octaves_out), -24.0, 1.0);
        }
    }

    #[test]
    fn bell_width_follows_q() {
        // Q is the center frequency divided by the distance between the points at half the gain.
        let response = response(&[band(BandKind::Bell, 1000.0, 12.0, 2.0)]);
        let half_width = 1.0 / (2.0 * 2.0_f32);
        let middle = (1.0 + half_width * half_width).sqrt();
        assert_near(response.db(1000.0 * (middle - half_width)), 6.0, 0.1);
        assert_near(response.db(1000.0 * (middle + half_width)), 6.0, 0.1);
    }

    #[test]
    fn curve_matches_the_filters_with_every_band_in_use() {
        use BandKind::*;
        let bands = [
            band(HighPass, 30.0, 0.0, 0.7),
            band(LowShelf, 120.0, 4.0, 0.7),
            band(Bell, 300.0, -6.0, 1.5),
            band(Bell, 80.0, 18.0, 5.0),
            band(Bell, 2500.0, 5.0, 0.1),
            band(Bell, 4000.0, 18.0, 10.0),
            band(HighShelf, 9000.0, -18.0, 0.7),
            band(LowPass, 20_000.0, 0.0, 0.7),
        ];
        let response = response(&bands);
        for frequency in frequencies() {
            let curve = params(&bands).response_db(frequency, SAMPLE_RATE);
            assert_near(response.db(frequency), curve, 0.1);
        }
    }

    #[test]
    fn stays_stable_when_a_band_is_above_half_the_sample_rate() {
        let mut cascade = cascade(&[band(BandKind::Bell, 20_000.0, 18.0, 0.1)], 32_000.0);
        let mut block = vec![1.0; 32_000];
        cascade.process(&mut block);
        assert!(block.iter().all(|sample| sample.abs() < 100.0));
    }

    #[test]
    fn changes_during_a_fade_are_not_lost() {
        let mut changed = cascade(&[band(BandKind::Bell, 500.0, 6.0, 1.0)], SAMPLE_RATE);
        changed.process(&mut [0.0; 100]);
        let last = [band(BandKind::Bell, 2000.0, -6.0, 1.0)];
        changed.set(params(&last).sections(SAMPLE_RATE), true);
        for _ in 0..samples(100.0) / 100 {
            changed.process(&mut [0.0; 100]);
        }
        let mut fresh = cascade(&last, SAMPLE_RATE);
        fresh.reset();
        let (mut a, mut b) = ([0.5; 480], [0.5; 480]);
        changed.process(&mut a);
        fresh.process(&mut b);
        assert_eq!(a, b);
    }

    #[test]
    fn memory_reaches_zero_in_silence() {
        let mut cascade = cascade(&[band(BandKind::Bell, 100.0, 6.0, 1.0)], SAMPLE_RATE);
        cascade.process(&mut [1.0; 480]);
        for _ in 0..100 {
            cascade.process(&mut [0.0; 480]);
        }
        assert_eq!(cascade.current[0].memory, [0.0, 0.0]);
    }
}
