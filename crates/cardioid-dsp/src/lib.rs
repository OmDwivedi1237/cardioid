//! Pure DSP modules and the fixed processing chain. No I/O, no OS calls.

// Task 8 removes this, when the chain uses everything
#![allow(dead_code)]

mod biquad;
mod compressor;
mod gain;
mod gate;
mod limiter;
mod math;
mod params;
mod ramp;
#[cfg(test)]
mod testing;

pub use params::{
    Band, BandKind, ChainParams, CompressorParams, Detector, EqParams, GainParams, GateParams,
    HighPassParams, MAX_BANDS, ParamError, Slope,
};

/// A stage of the chain. Constructors do the setup, so both methods are safe on the audio thread.
pub trait Processor {
    /// Processes mono samples in place. Any block length works.
    fn process(&mut self, block: &mut [f32]);

    /// Forgets past audio and finishes pending parameter changes.
    fn reset(&mut self);
}
