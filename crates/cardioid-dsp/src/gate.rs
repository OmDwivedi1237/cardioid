//! Turns the signal down between phrases.

use crate::math::{db_to_gain, one_pole};
use crate::{Processor, params::GateParams, ramp::Ramp};

pub struct Gate {
    sample_rate: f32,
    open_level: f32,
    close_level: f32,
    closed_gain: Ramp,
    attack: f32,
    release: f32,
    hold: u32,
    /// Samples until an open gate closes. Zero means closed.
    hold_left: u32,
    gain: f32,
    /// 0 when switched off, 1 when on.
    amount: Ramp,
}

impl Gate {
    /// Passes audio through until [`Gate::set`] is called.
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            open_level: 0.0,
            close_level: 0.0,
            closed_gain: Ramp::new(sample_rate, 1.0),
            attack: 1.0,
            release: 1.0,
            hold: 0,
            hold_left: 0,
            gain: 1.0,
            amount: Ramp::new(sample_rate, 0.0),
        }
    }

    pub fn set(&mut self, params: &GateParams, active: bool) {
        self.open_level = db_to_gain(params.threshold_db);
        self.close_level = db_to_gain(params.threshold_db - params.hysteresis_db);
        self.closed_gain.set(db_to_gain(-params.range_db));
        self.attack = one_pole(params.attack_ms, self.sample_rate);
        self.release = one_pole(params.release_ms, self.sample_rate);
        self.hold = (params.hold_ms / 1000.0 * self.sample_rate) as u32;
        self.amount.set(if active { 1.0 } else { 0.0 });
    }

    pub fn is_open(&self) -> bool {
        self.hold_left > 0
    }
}

impl Processor for Gate {
    fn process(&mut self, block: &mut [f32]) {
        for sample in block {
            let level = sample.abs();
            if level >= self.open_level || (self.is_open() && level >= self.close_level) {
                self.hold_left = self.hold;
            } else {
                self.hold_left = self.hold_left.saturating_sub(1);
            }
            let closed_gain = self.closed_gain.advance();
            let target = if self.is_open() { 1.0 } else { closed_gain };
            let speed = if target > self.gain {
                self.attack
            } else {
                self.release
            };
            self.gain += speed * (target - self.gain);
            *sample *= 1.0 + self.amount.advance() * (self.gain - 1.0);
        }
    }

    fn reset(&mut self) {
        self.hold_left = 0;
        self.closed_gain.finish();
        self.gain = self.closed_gain.advance();
        self.amount.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{SAMPLE_RATE, assert_near, samples};

    const PARAMS: GateParams = GateParams {
        enabled: true,
        threshold_db: -40.0,
        hysteresis_db: 6.0,
        range_db: 20.0,
        attack_ms: 2.0,
        hold_ms: 50.0,
        release_ms: 100.0,
    };

    fn gate() -> Gate {
        let mut gate = Gate::new(SAMPLE_RATE);
        gate.set(&PARAMS, true);
        gate.reset();
        gate
    }

    /// Feeds a constant level and returns the gain at the last sample.
    fn feed(gate: &mut Gate, level_db: f32, milliseconds: f32) -> f32 {
        let level = db_to_gain(level_db);
        let mut block = vec![level; samples(milliseconds)];
        gate.process(&mut block);
        block.last().unwrap() / level
    }

    #[test]
    fn turns_quiet_signals_down_by_the_range() {
        assert_near(feed(&mut gate(), -41.0, 500.0), 0.1, 0.001);
        assert_near(feed(&mut gate(), -39.0, 500.0), 1.0, 0.001);
    }

    #[test]
    fn opens_within_the_attack_time() {
        // One time constant covers 63% of the way from 0.1 to 1.
        assert_near(feed(&mut gate(), -20.0, PARAMS.attack_ms), 0.67, 0.01);
    }

    #[test]
    fn closes_after_hold_and_release() {
        let mut gate = gate();
        feed(&mut gate, -20.0, 100.0);
        assert_near(feed(&mut gate, -60.0, PARAMS.hold_ms - 1.0), 1.0, 0.001);
        assert!(gate.is_open());
        feed(&mut gate, -60.0, 1.0);
        assert!(!gate.is_open());
        // One time constant covers 63% of the way from 1 to 0.1.
        assert_near(feed(&mut gate, -60.0, PARAMS.release_ms), 0.43, 0.01);
    }

    #[test]
    fn hysteresis_keeps_an_open_gate_open() {
        let mut gate = gate();
        assert_near(feed(&mut gate, -45.0, 500.0), 0.1, 0.001);
        feed(&mut gate, -39.0, 100.0);
        assert_near(feed(&mut gate, -45.0, 500.0), 1.0, 0.001);
        assert_near(feed(&mut gate, -47.0, 2000.0), 0.1, 0.001);
    }
}
