//! Levels that the audio thread publishes for display.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use crate::math::{gain_to_db, one_pole};

const RMS_WINDOW_MS: f32 = 300.0;

/// Shown for silence, whose real level is minus infinity.
const FLOOR_DB: f32 = -120.0;

/// Peaks and reductions are the largest since the previous reading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeterReadings {
    /// Before the trim, so it shows what the microphone delivers.
    pub input_peak_db: f32,
    pub input_rms_db: f32,
    pub output_peak_db: f32,
    pub output_rms_db: f32,
    /// Only meaningful while the gate is on.
    pub gate_open: bool,
    pub compressor_reduction_db: f32,
    pub limiter_reduction_db: f32,
}

#[derive(Default)]
pub struct Meters {
    pub input: Level,
    pub output: Level,
    pub gate_open: AtomicBool,
    pub compressor_reduction_db: Peak,
    pub limiter_reduction_db: Peak,
}

#[derive(Default)]
pub struct Level {
    peak: Peak,
    rms: AtomicU32,
}

/// The largest non-negative `f32` since the last read, stored as bits.
#[derive(Default)]
pub struct Peak(AtomicU32);

impl Peak {
    /// Non-negative floats sort in the same order as their bits. `abs` turns -0.0, whose bits sort
    /// above everything else, into 0.0.
    pub fn raise(&self, value: f32) {
        self.0.fetch_max(value.abs().to_bits(), Relaxed);
    }

    fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0, Relaxed))
    }
}

impl Meters {
    pub fn read(&self) -> MeterReadings {
        let db = |gain| gain_to_db(gain).max(FLOOR_DB);
        MeterReadings {
            input_peak_db: db(self.input.peak.take()),
            input_rms_db: db(f32::from_bits(self.input.rms.load(Relaxed))),
            output_peak_db: db(self.output.peak.take()),
            output_rms_db: db(f32::from_bits(self.output.rms.load(Relaxed))),
            gate_open: self.gate_open.load(Relaxed),
            compressor_reduction_db: self.compressor_reduction_db.take(),
            limiter_reduction_db: self.limiter_reduction_db.take(),
        }
    }
}

/// The audio thread's side of a [`Level`].
pub struct LevelMeter {
    speed: f32,
    power: f32,
}

impl LevelMeter {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            speed: one_pole(RMS_WINDOW_MS, sample_rate),
            power: 0.0,
        }
    }

    pub fn measure(&mut self, block: &[f32], level: &Level) {
        let mut peak = 0.0_f32;
        for sample in block {
            peak = peak.max(sample.abs());
            self.power += self.speed * (sample * sample - self.power);
        }
        if self.power < f32::MIN_POSITIVE {
            self.power = 0.0;
        }
        level.peak.raise(peak);
        level.rms.store(self.power.sqrt().to_bits(), Relaxed);
    }

    pub fn reset(&mut self) {
        self.power = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peak_keeps_the_largest_value_until_read() {
        let peak = Peak::default();
        for value in [-0.0, 0.25, 0.5, 0.1] {
            peak.raise(value);
        }
        assert_eq!(peak.take(), 0.5);
        assert_eq!(peak.take(), 0.0);
    }
}
