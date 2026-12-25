//! Settings of every module, with their allowed ranges.
//!
//! In a preset file, a module that is mentioned is enabled unless it says otherwise.

use std::ops::RangeInclusive;

use serde::Deserialize;

pub const MAX_BANDS: usize = 8;

const FREQUENCY_HZ: RangeInclusive<f32> = 20.0..=20_000.0;

/// The whole chain. The default passes audio through unchanged, except for the limiter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChainParams {
    /// Turns every module off, apart from the limiter.
    pub bypass: bool,
    pub trim: GainParams,
    pub high_pass: HighPassParams,
    pub gate: GateParams,
    pub eq: EqParams,
    pub compressor: CompressorParams,
    pub output: GainParams,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GainParams {
    #[serde(default = "enabled")]
    pub enabled: bool,
    pub gain_db: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HighPassParams {
    #[serde(default = "enabled")]
    pub enabled: bool,
    pub frequency_hz: f32,
    pub slope: Slope,
}

/// Steepness per octave.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub enum Slope {
    #[serde(rename = "12db")]
    Db12,
    #[serde(rename = "24db")]
    Db24,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GateParams {
    #[serde(default = "enabled")]
    pub enabled: bool,
    /// Opens at this peak level.
    pub threshold_db: f32,
    /// Stays open until the level is this far below the threshold.
    pub hysteresis_db: f32,
    /// How much a closed gate turns the signal down.
    pub range_db: f32,
    pub attack_ms: f32,
    pub hold_ms: f32,
    pub release_ms: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EqParams {
    #[serde(default = "enabled")]
    pub enabled: bool,
    /// At most [`MAX_BANDS`].
    pub bands: Vec<Band>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Band {
    pub kind: BandKind,
    pub frequency_hz: f32,
    /// Ignored by low-pass and high-pass bands.
    #[serde(default)]
    pub gain_db: f32,
    #[serde(default = "butterworth_q")]
    pub q: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BandKind {
    Bell,
    LowShelf,
    HighShelf,
    LowPass,
    HighPass,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CompressorParams {
    #[serde(default = "enabled")]
    pub enabled: bool,
    pub threshold_db: f32,
    pub ratio: f32,
    pub knee_db: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub detector: Detector,
    pub makeup_db: f32,
    /// Adds half of the reduction that a full-scale signal would get.
    pub auto_makeup: bool,
}

/// What the compressor measures.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Detector {
    Peak,
    Rms,
}

impl Default for HighPassParams {
    fn default() -> Self {
        Self {
            enabled: false,
            frequency_hz: 80.0,
            slope: Slope::Db12,
        }
    }
}

impl Default for GateParams {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_db: -50.0,
            hysteresis_db: 6.0,
            range_db: 30.0,
            attack_ms: 2.0,
            hold_ms: 150.0,
            release_ms: 100.0,
        }
    }
}

impl Default for CompressorParams {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_db: -24.0,
            ratio: 3.0,
            knee_db: 6.0,
            attack_ms: 10.0,
            release_ms: 120.0,
            detector: Detector::Rms,
            makeup_db: 0.0,
            auto_makeup: true,
        }
    }
}

fn enabled() -> bool {
    true
}

fn butterworth_q() -> f32 {
    std::f32::consts::FRAC_1_SQRT_2
}

/// A setting is outside its allowed range.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[error("{name} is {value}, but must be from {min} to {max}")]
pub struct ParamError {
    pub name: String,
    pub value: f32,
    pub min: f32,
    pub max: f32,
}

impl ChainParams {
    /// Checks every range, whether or not the module is enabled.
    pub fn validate(&self) -> Result<(), ParamError> {
        check("trim.gain_db", self.trim.gain_db, -12.0..=30.0)?;

        check(
            "high_pass.frequency_hz",
            self.high_pass.frequency_hz,
            60.0..=200.0,
        )?;

        let gate = &self.gate;
        check("gate.threshold_db", gate.threshold_db, -80.0..=0.0)?;
        check("gate.hysteresis_db", gate.hysteresis_db, 0.0..=24.0)?;
        check("gate.range_db", gate.range_db, 0.0..=80.0)?;
        check("gate.attack_ms", gate.attack_ms, 0.5..=100.0)?;
        // The hold also bridges the zero crossings of low voices.
        check("gate.hold_ms", gate.hold_ms, 10.0..=1000.0)?;
        check("gate.release_ms", gate.release_ms, 5.0..=2000.0)?;

        check(
            "number of eq.bands",
            self.eq.bands.len() as f32,
            0.0..=MAX_BANDS as f32,
        )?;
        for (i, band) in self.eq.bands.iter().enumerate() {
            let name = |field| format!("eq.bands[{i}].{field}");
            check(name("frequency_hz"), band.frequency_hz, FREQUENCY_HZ)?;
            check(name("gain_db"), band.gain_db, -18.0..=18.0)?;
            check(name("q"), band.q, 0.1..=10.0)?;
        }

        let compressor = &self.compressor;
        check(
            "compressor.threshold_db",
            compressor.threshold_db,
            -60.0..=0.0,
        )?;
        check("compressor.ratio", compressor.ratio, 1.0..=20.0)?;
        check("compressor.knee_db", compressor.knee_db, 0.0..=24.0)?;
        check("compressor.attack_ms", compressor.attack_ms, 0.1..=200.0)?;
        check("compressor.release_ms", compressor.release_ms, 5.0..=2000.0)?;
        check("compressor.makeup_db", compressor.makeup_db, 0.0..=24.0)?;

        check("output.gain_db", self.output.gain_db, -24.0..=24.0)
    }
}

/// Also rejects NaN, which no range contains.
pub(crate) fn check(
    name: impl Into<String>,
    value: f32,
    range: RangeInclusive<f32>,
) -> Result<(), ParamError> {
    if range.contains(&value) {
        return Ok(());
    }
    Err(ParamError {
        name: name.into(),
        value,
        min: *range.start(),
        max: *range.end(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        assert_eq!(ChainParams::default().validate(), Ok(()));
    }

    #[test]
    fn errors_name_the_setting_and_its_range() {
        let band = Band {
            kind: BandKind::Bell,
            frequency_hz: 1000.0,
            gain_db: 0.0,
            q: 1.0,
        };
        let mut params = ChainParams::default();
        params.eq.bands = vec![
            band.clone(),
            Band {
                q: 0.0,
                ..band.clone()
            },
        ];
        assert_eq!(
            params.validate().unwrap_err().to_string(),
            "eq.bands[1].q is 0, but must be from 0.1 to 10"
        );
        params.eq.bands = vec![band; MAX_BANDS + 1];
        assert_eq!(params.validate().unwrap_err().name, "number of eq.bands");
    }

    #[test]
    fn rejects_nan() {
        let mut params = ChainParams::default();
        params.trim.gain_db = f32::NAN;
        assert!(params.validate().is_err());
    }
}
