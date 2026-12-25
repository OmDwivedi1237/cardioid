//! Plain gain, used for the input trim and the output level.

use crate::{Processor, math::db_to_gain, params::GainParams, ramp::Ramp};

pub struct Gain {
    gain: Ramp,
}

impl Gain {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            gain: Ramp::new(sample_rate, 1.0),
        }
    }

    pub fn set(&mut self, params: &GainParams, active: bool) {
        let gain = if active {
            db_to_gain(params.gain_db)
        } else {
            1.0
        };
        self.gain.set(gain);
    }
}

impl Processor for Gain {
    fn process(&mut self, block: &mut [f32]) {
        for sample in block {
            *sample *= self.gain.advance();
        }
    }

    fn reset(&mut self) {
        self.gain.finish();
    }
}
