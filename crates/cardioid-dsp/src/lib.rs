//! Pure DSP modules and the fixed processing chain. No I/O, no OS calls.
//!
//! [`Chain::new`] returns the chain for the audio thread and a [`ChainHandle`] for everyone else.

mod biquad;
mod chain;
mod compressor;
mod gain;
mod gate;
mod limiter;
mod math;
mod meters;
mod params;
mod ramp;
#[cfg(test)]
mod testing;

pub use chain::{Chain, ChainHandle};
pub use limiter::LATENCY;
pub use meters::MeterReadings;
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
