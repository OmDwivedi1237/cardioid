//! Keeps every sample at or below -1 dBFS.
//!
//! Each sample asks for the gain it needs. A moving minimum holds that gain for the whole window,
//! and a moving average rounds off its corners. The audio is delayed so that the average has
//! arrived at the needed gain when the peak does. See
//! <https://signalsmith-audio.co.uk/writing/2022/limiter/>.

use crate::Processor;
use crate::math::{gain_to_db, one_pole};

/// -1 dBFS.
const CEILING: f32 = 0.891_250_9;

/// 1 ms at 48 kHz.
const WINDOW: usize = 48;

const RELEASE_MS: f32 = 60.0;

const ONE: u32 = 1.0_f32.to_bits();

/// Samples by which the chain delays audio.
pub const LATENCY: usize = WINDOW - 1;

pub struct Limiter {
    release: f64,
    /// Ring buffers of the last `WINDOW` samples, which share `position`.
    audio: [f32; WINDOW],
    /// Bits of the gains. Positive floats sort like their bits, and an integer minimum is faster.
    needed: [u32; WINDOW],
    /// In `f64` because the recovery would stall just below 1 in `f32`.
    held: [f64; WINDOW],
    position: usize,
    /// Sum of `held`.
    sum: f64,
    lowest_gain: f32,
}

impl Limiter {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            release: one_pole(RELEASE_MS, sample_rate).into(),
            audio: [0.0; WINDOW],
            needed: [ONE; WINDOW],
            held: [1.0; WINDOW],
            position: 0,
            sum: WINDOW as f64,
            lowest_gain: 1.0,
        }
    }

    /// Largest reduction in the last block.
    pub fn peak_reduction_db(&self) -> f32 {
        -gain_to_db(self.lowest_gain)
    }
}

impl Processor for Limiter {
    fn process(&mut self, block: &mut [f32]) {
        self.lowest_gain = 1.0;
        for sample in block {
            let previous = self.position;
            let oldest = (previous + 2) % WINDOW;
            self.position = (previous + 1) % WINDOW;

            self.audio[self.position] = *sample;
            self.needed[self.position] = (CEILING / sample.abs().max(CEILING)).to_bits();
            let minimum = f32::from_bits(self.needed.iter().copied().fold(ONE, u32::min));
            let recovering = self.held[previous] + self.release * (1.0 - self.held[previous]);
            let held = recovering.min(minimum.into());

            self.sum += held - self.held[self.position];
            self.held[self.position] = held;
            let gain = (self.sum / WINDOW as f64) as f32;
            self.lowest_gain = self.lowest_gain.min(gain);
            // The clamp only removes rounding errors.
            *sample = (self.audio[oldest] * gain).clamp(-CEILING, CEILING);
        }
    }

    fn reset(&mut self) {
        self.audio = [0.0; WINDOW];
        self.needed = [ONE; WINDOW];
        self.held = [1.0; WINDOW];
        self.sum = WINDOW as f64;
        self.lowest_gain = 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{SAMPLE_RATE, assert_near, samples, sine};

    #[test]
    fn delays_quiet_audio_without_changing_it() {
        let input = sine(1000.0, 0.89, samples(100.0));
        let mut output = input.clone();
        Limiter::new(SAMPLE_RATE).process(&mut output);
        assert!(output[..LATENCY].iter().all(|&sample| sample == 0.0));
        assert!(output[LATENCY..] == input[..input.len() - LATENCY]);
    }

    #[test]
    fn gain_is_low_enough_before_the_clamp() {
        // Peaks of every height and spacing. The clamp would hide a gain that arrives late.
        let mut limiter = Limiter::new(SAMPLE_RATE);
        let mut state = 1_u32;
        for _ in 0..200_000 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let peak = if state >> 27 == 0 { 100.0 } else { 0.5 };
            let sample = peak * (state as f32 / u32::MAX as f32 * 2.0 - 1.0);
            limiter.process(&mut [sample]);
            let oldest = (limiter.position + 1) % WINDOW;
            let unclamped = limiter.audio[oldest] * limiter.lowest_gain;
            assert!(unclamped.abs() <= CEILING * 1.000_001, "{unclamped}");
        }
    }

    #[test]
    fn holds_a_loud_tone_at_the_ceiling() {
        let mut block = sine(1000.0, 4.0, samples(500.0));
        let mut limiter = Limiter::new(SAMPLE_RATE);
        limiter.process(&mut block);
        let peak = block[samples(100.0)..].iter().copied().fold(0.0, f32::max);
        assert_near(gain_to_db(peak), -1.0, 0.1);
        assert_near(limiter.peak_reduction_db(), gain_to_db(4.0) + 1.0, 0.1);
    }
}
