//! The fixed processing chain and the handle that controls it.

use std::ops::RangeInclusive;
use std::sync::{Arc, atomic::Ordering::Relaxed};

use triple_buffer::{Input, Output, triple_buffer};

use crate::meters::{LevelMeter, MeterReadings, Meters};
use crate::params::{ChainParams, MAX_BANDS, ParamError, check};
use crate::{Processor, biquad::Cascade, compressor::Compressor};
use crate::{gain::Gain, gate::Gate, limiter::Limiter};

/// +18 dBFS. Nothing real is louder, and bounded input keeps every later stage finite.
const MAX_INPUT: f32 = 8.0;

/// From telephone audio to the fastest audio interfaces.
const SAMPLE_RATE_HZ: RangeInclusive<f32> = 8_000.0..=384_000.0;

/// Trim, high-pass, gate, equalizer, compressor, output gain and limiter, for the audio thread.
/// Dropping it frees memory, so do that on another thread.
///
/// A module that is off still runs, but its gain or filter fades to neutral. Switching it is
/// therefore click-free, and it comes back with up-to-date levels.
pub struct Chain {
    params: Output<ChainParams>,
    meters: Arc<Meters>,
    sample_rate: f32,
    input_level: LevelMeter,
    trim: Gain,
    high_pass: Cascade<2>,
    gate: Gate,
    eq: Cascade<MAX_BANDS>,
    compressor: Compressor,
    output: Gain,
    limiter: Limiter,
    output_level: LevelMeter,
}

/// Controls a [`Chain`] from any other thread.
pub struct ChainHandle {
    params: Input<ChainParams>,
    meters: Arc<Meters>,
}

impl Chain {
    pub fn new(sample_rate: f32, params: ChainParams) -> Result<(Self, ChainHandle), ParamError> {
        check("sample_rate", sample_rate, SAMPLE_RATE_HZ)?;
        params.validate()?;
        let (params_input, params_output) = triple_buffer(&params);
        let meters = Arc::new(Meters::default());
        let mut chain = Self {
            params: params_output,
            meters: Arc::clone(&meters),
            sample_rate,
            input_level: LevelMeter::new(sample_rate),
            trim: Gain::new(sample_rate),
            high_pass: Cascade::new(sample_rate),
            gate: Gate::new(sample_rate),
            eq: Cascade::new(sample_rate),
            compressor: Compressor::new(sample_rate),
            output: Gain::new(sample_rate),
            limiter: Limiter::new(sample_rate),
            output_level: LevelMeter::new(sample_rate),
        };
        chain.apply_params();
        chain.reset();
        let handle = ChainHandle {
            params: params_input,
            meters,
        };
        Ok((chain, handle))
    }

    fn fetch_params(&mut self) {
        if self.params.update() {
            self.apply_params();
        }
    }

    fn apply_params(&mut self) {
        let params = self.params.output_buffer();
        let active = |enabled: bool| enabled && !params.bypass;

        self.trim.set(&params.trim, active(params.trim.enabled));
        self.high_pass.set(
            params.high_pass.sections(self.sample_rate),
            active(params.high_pass.enabled),
        );
        self.gate.set(&params.gate, active(params.gate.enabled));
        self.eq.set(
            params.eq.sections(self.sample_rate),
            active(params.eq.enabled),
        );
        self.compressor
            .set(&params.compressor, active(params.compressor.enabled));
        self.output
            .set(&params.output, active(params.output.enabled));
    }
}

impl Processor for Chain {
    fn process(&mut self, block: &mut [f32]) {
        self.fetch_params();
        for sample in &mut *block {
            // NaN or infinity would stay in the filters forever.
            *sample = if sample.is_finite() {
                sample.clamp(-MAX_INPUT, MAX_INPUT)
            } else {
                0.0
            };
        }
        self.input_level.measure(block, &self.meters.input);
        self.trim.process(block);
        self.high_pass.process(block);
        self.gate.process(block);
        self.eq.process(block);
        self.compressor.process(block);
        self.output.process(block);
        self.limiter.process(block);
        self.output_level.measure(block, &self.meters.output);

        self.meters.gate_open.store(self.gate.is_open(), Relaxed);
        self.meters
            .compressor_reduction_db
            .raise(self.compressor.peak_reduction_db());
        self.meters
            .limiter_reduction_db
            .raise(self.limiter.peak_reduction_db());
    }

    fn reset(&mut self) {
        self.fetch_params();
        self.input_level.reset();
        self.trim.reset();
        self.high_pass.reset();
        self.gate.reset();
        self.eq.reset();
        self.compressor.reset();
        self.output.reset();
        self.limiter.reset();
        self.output_level.reset();
    }
}

impl ChainHandle {
    /// Takes effect at the next block. The newest settings win if several arrive before that.
    pub fn set_params(&mut self, params: ChainParams) -> Result<(), ParamError> {
        params.validate()?;
        self.params.write(params);
        Ok(())
    }

    pub fn meters(&self) -> MeterReadings {
        self.meters.read()
    }
}
