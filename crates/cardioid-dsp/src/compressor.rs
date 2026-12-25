//! Evens out loud and quiet speech.

use crate::math::{db_to_gain, one_pole};
use crate::params::{CompressorParams, Detector};
use crate::{Processor, ramp::Ramp};

const RMS_WINDOW_MS: f32 = 10.0;

/// -120 dB, added to the measured power so that silence has a logarithm.
const POWER_FLOOR: f32 = 1e-12;

/// Reductions below this are inaudible. Clearing them avoids slow subnormal arithmetic.
const NO_REDUCTION_DB: f32 = 1e-6;

/// Feed-forward: the input level alone decides the reduction, which attack and release smooth.
pub struct Compressor {
    sample_rate: f32,
    curve: Curve,
    detector: f32,
    attack: f32,
    release: f32,
    power: f32,
    reduction_db: f32,
    peak_reduction_db: f32,
    /// 0 when switched off, 1 when on.
    amount: Ramp,
    makeup_db: Ramp,
}

/// How much reduction each input level gets. Its settings ramp, because a fast attack would let a
/// jump through as a click.
struct Curve {
    threshold_db: Ramp,
    knee_db: Ramp,
    /// 0 for no compression, 1 for limiting.
    slope: Ramp,
}

impl Curve {
    fn new(sample_rate: f32) -> Self {
        Self {
            threshold_db: Ramp::new(sample_rate, 0.0),
            knee_db: Ramp::new(sample_rate, 0.0),
            slope: Ramp::new(sample_rate, 0.0),
        }
    }

    /// The reduction for the next sample.
    fn advance(&mut self, level_db: f32) -> f32 {
        let slope = self.slope.advance();
        let knee_db = self.knee_db.advance();
        let over = level_db - self.threshold_db.advance();
        let half_knee = knee_db / 2.0;
        if over <= -half_knee {
            0.0
        } else if over < half_knee {
            slope * (over + half_knee).powi(2) / (2.0 * knee_db)
        } else {
            slope * over
        }
    }

    fn finish(&mut self) {
        self.threshold_db.finish();
        self.knee_db.finish();
        self.slope.finish();
    }
}

impl Compressor {
    /// Passes audio through until [`Compressor::set`] is called.
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            curve: Curve::new(sample_rate),
            detector: 1.0,
            attack: 1.0,
            release: 1.0,
            power: 0.0,
            reduction_db: 0.0,
            peak_reduction_db: 0.0,
            amount: Ramp::new(sample_rate, 0.0),
            makeup_db: Ramp::new(sample_rate, 0.0),
        }
    }

    pub fn set(&mut self, params: &CompressorParams, active: bool) {
        let slope = 1.0 - 1.0 / params.ratio;
        self.curve.threshold_db.set(params.threshold_db);
        self.curve.knee_db.set(params.knee_db);
        self.curve.slope.set(slope);
        self.detector = match params.detector {
            Detector::Peak => 1.0,
            Detector::Rms => one_pole(RMS_WINDOW_MS, self.sample_rate),
        };
        self.attack = one_pole(params.attack_ms, self.sample_rate);
        self.release = one_pole(params.release_ms, self.sample_rate);
        let auto_makeup_db = if params.auto_makeup {
            -params.threshold_db * slope / 2.0
        } else {
            0.0
        };
        let makeup_db = params.makeup_db + auto_makeup_db;
        self.amount.set(if active { 1.0 } else { 0.0 });
        self.makeup_db.set(if active { makeup_db } else { 0.0 });
    }

    /// Largest reduction in the last block, without makeup gain.
    pub fn peak_reduction_db(&self) -> f32 {
        self.peak_reduction_db
    }
}

impl Processor for Compressor {
    fn process(&mut self, block: &mut [f32]) {
        self.peak_reduction_db = 0.0;
        for sample in block {
            let power = *sample * *sample + POWER_FLOOR;
            self.power += self.detector * (power - self.power);
            let target = self.curve.advance(10.0 * self.power.log10());
            let speed = if target > self.reduction_db {
                self.attack
            } else {
                self.release
            };
            self.reduction_db += speed * (target - self.reduction_db);

            let reduction_db = self.amount.advance() * self.reduction_db;
            self.peak_reduction_db = self.peak_reduction_db.max(reduction_db);
            *sample *= db_to_gain(self.makeup_db.advance() - reduction_db);
        }
        if self.reduction_db < NO_REDUCTION_DB {
            self.reduction_db = 0.0;
        }
    }

    fn reset(&mut self) {
        self.power = 0.0;
        self.reduction_db = 0.0;
        self.peak_reduction_db = 0.0;
        self.curve.finish();
        self.amount.finish();
        self.makeup_db.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::gain_to_db;
    use crate::testing::{SAMPLE_RATE, assert_near, samples, sine};

    const PARAMS: CompressorParams = CompressorParams {
        enabled: true,
        threshold_db: -20.0,
        ratio: 4.0,
        knee_db: 0.0,
        attack_ms: 10.0,
        release_ms: 100.0,
        detector: Detector::Peak,
        makeup_db: 0.0,
        auto_makeup: false,
    };

    fn compressor(params: &CompressorParams) -> Compressor {
        let mut compressor = Compressor::new(SAMPLE_RATE);
        compressor.set(params, true);
        compressor.reset();
        compressor
    }

    /// Feeds a constant level and returns the output level at the last sample.
    fn feed(compressor: &mut Compressor, level_db: f32, milliseconds: f32) -> f32 {
        let mut block = vec![db_to_gain(level_db); samples(milliseconds)];
        compressor.process(&mut block);
        gain_to_db(*block.last().unwrap())
    }

    #[test]
    fn follows_the_static_curve() {
        for (knee_db, input_db, expected_db) in [
            (0.0, -40.0, -40.0),
            (0.0, -20.0, -20.0),
            (0.0, -8.0, -17.0),
            (0.0, 0.0, -15.0),
            // A 12 dB knee reaches from -26 to -14 dB. At its center, the reduction is
            // slope * knee / 8.
            (12.0, -26.0, -26.0),
            (12.0, -20.0, -21.125),
            (12.0, -14.0, -18.5),
            (12.0, 0.0, -15.0),
        ] {
            let mut compressor = compressor(&CompressorParams { knee_db, ..PARAMS });
            assert_near(feed(&mut compressor, input_db, 1000.0), expected_db, 0.05);
        }
    }

    #[test]
    fn attack_and_release_take_one_time_constant() {
        // 20 dB over the threshold means 15 dB of reduction, 63% of which is 9.48 dB.
        let mut compressor = compressor(&PARAMS);
        assert_near(feed(&mut compressor, 0.0, PARAMS.attack_ms), -9.48, 0.1);
        feed(&mut compressor, 0.0, 500.0);
        // The remaining 37% is 5.52 dB.
        assert_near(feed(&mut compressor, -30.0, PARAMS.release_ms), -35.52, 0.1);
    }

    #[test]
    fn rms_detector_measures_a_sine_3_db_below_its_peak() {
        let mut compressor = compressor(&CompressorParams {
            detector: Detector::Rms,
            ..PARAMS
        });
        compressor.process(&mut sine(1000.0, db_to_gain(-8.0), samples(1000.0)));
        // -11.01 dB is 8.99 dB over the threshold.
        assert_near(compressor.peak_reduction_db(), 0.75 * 8.99, 0.1);
    }

    #[test]
    fn adds_both_makeup_gains() {
        let mut compressor = compressor(&CompressorParams {
            makeup_db: 3.0,
            auto_makeup: true,
            ..PARAMS
        });
        // Auto makeup is half of the 15 dB that a full-scale signal would lose.
        assert_near(feed(&mut compressor, -40.0, 500.0), -40.0 + 3.0 + 7.5, 0.05);
    }

    #[test]
    fn reduction_reaches_zero_in_silence() {
        let mut compressor = compressor(&PARAMS);
        feed(&mut compressor, 0.0, 100.0);
        for _ in 0..1000 {
            compressor.process(&mut [0.0; 480]);
        }
        assert_eq!(compressor.reduction_db, 0.0);
    }
}
