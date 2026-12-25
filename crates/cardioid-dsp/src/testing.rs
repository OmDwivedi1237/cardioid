//! Signals and measurements for the unit tests.

use std::f64::consts::TAU;

use crate::Processor;

pub const SAMPLE_RATE: f32 = 48_000.0;

pub fn samples(milliseconds: f32) -> usize {
    (milliseconds / 1000.0 * SAMPLE_RATE).round() as usize
}

pub fn sine(frequency_hz: f32, amplitude: f32, length: usize) -> Vec<f32> {
    let step = TAU * f64::from(frequency_hz) / f64::from(SAMPLE_RATE);
    (0..length)
        .map(|n| amplitude * (step * n as f64).sin() as f32)
        .collect()
}

/// Everything that can be known about a linear filter.
pub struct Response(Vec<f32>);

impl Response {
    pub fn of(processor: &mut impl Processor) -> Self {
        let mut impulse = vec![0.0; samples(1500.0)];
        impulse[0] = 1.0;
        processor.reset();
        processor.process(&mut impulse);
        Self(impulse)
    }

    pub fn db(&self, frequency_hz: f32) -> f32 {
        let step = TAU * f64::from(frequency_hz) / f64::from(SAMPLE_RATE);
        let (mut real, mut imaginary) = (0.0, 0.0);
        for (n, &sample) in self.0.iter().enumerate() {
            let (sin, cos) = (step * n as f64).sin_cos();
            real += f64::from(sample) * cos;
            imaginary -= f64::from(sample) * sin;
        }
        (10.0 * (real * real + imaginary * imaginary).log10()) as f32
    }
}

#[track_caller]
pub fn assert_near(actual: f32, expected: f32, tolerance: f32) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} is not within {tolerance} of {expected}"
    );
}
