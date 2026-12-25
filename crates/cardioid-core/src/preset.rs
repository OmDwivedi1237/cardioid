//! Preset files: module settings in TOML.

use cardioid_dsp::{
    ChainParams, CompressorParams, EqParams, GainParams, GateParams, HighPassParams, ParamError,
};
use serde::Deserialize;

const SCHEMA: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum PresetError {
    #[error(transparent)]
    Syntax(#[from] toml::de::Error),
    #[error("schema {0} is not supported, this version reads schema {SCHEMA}")]
    Schema(u32),
    #[error(transparent)]
    Param(#[from] ParamError),
}

/// Read before the rest, because other schemas may have fields that this one doesn't know.
#[derive(Deserialize)]
struct Header {
    schema: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preset {
    #[serde(rename = "schema")]
    _schema: u32,
    #[serde(default)]
    trim: GainParams,
    #[serde(default)]
    high_pass: HighPassParams,
    #[serde(default)]
    gate: GateParams,
    #[serde(default)]
    eq: EqParams,
    #[serde(default)]
    compressor: CompressorParams,
    #[serde(default)]
    output: GainParams,
}

/// Modules that the preset doesn't mention are off.
pub fn parse(text: &str) -> Result<ChainParams, PresetError> {
    let Header { schema } = toml::from_str(text)?;
    if schema != SCHEMA {
        return Err(PresetError::Schema(schema));
    }
    let preset: Preset = toml::from_str(text)?;
    let params = ChainParams {
        bypass: false,
        trim: preset.trim,
        high_pass: preset.high_pass,
        gate: preset.gate,
        eq: preset.eq,
        compressor: preset.compressor,
        output: preset.output,
    };
    params.validate()?;
    Ok(params)
}

#[cfg(test)]
mod tests {
    use cardioid_dsp::{Band, BandKind, Detector, Slope};

    use super::*;

    fn error(text: &str) -> String {
        parse(text).unwrap_err().to_string()
    }

    #[test]
    fn reads_every_setting() {
        let text = include_str!("../../../tests/fixtures/dynamic-mic.toml");
        let expected = ChainParams {
            bypass: false,
            trim: GainParams {
                enabled: true,
                gain_db: 18.0,
            },
            high_pass: HighPassParams {
                enabled: true,
                frequency_hz: 80.0,
                slope: Slope::Db24,
            },
            gate: GateParams {
                enabled: true,
                threshold_db: -40.0,
                hysteresis_db: 6.0,
                range_db: 30.0,
                attack_ms: 2.0,
                hold_ms: 200.0,
                release_ms: 150.0,
            },
            eq: EqParams {
                enabled: true,
                bands: vec![
                    Band {
                        kind: BandKind::Bell,
                        frequency_hz: 300.0,
                        gain_db: -3.0,
                        q: 1.0,
                    },
                    Band {
                        kind: BandKind::Bell,
                        frequency_hz: 4000.0,
                        gain_db: 3.0,
                        q: 0.8,
                    },
                ],
            },
            compressor: CompressorParams {
                enabled: true,
                threshold_db: -24.0,
                ratio: 3.0,
                knee_db: 6.0,
                attack_ms: 10.0,
                release_ms: 120.0,
                detector: Detector::Rms,
                makeup_db: 0.0,
                auto_makeup: true,
            },
            output: GainParams {
                enabled: true,
                gain_db: 0.0,
            },
        };
        assert_eq!(parse(text).unwrap(), expected);
    }

    #[test]
    fn mentioned_modules_are_on_and_others_off() {
        let params = parse("schema = 1\n[gate]\n[trim]\nenabled = false").unwrap();
        assert!(params.gate.enabled);
        assert!(!params.trim.enabled);
        assert!(!params.compressor.enabled);
    }

    #[test]
    fn errors_say_what_is_wrong() {
        assert!(error("").contains("missing field `schema`"));
        assert!(error("schema = 2\nfuture = true").contains("schema 2 is not supported"));
        let typo = error("schema = 1\n[gate]\ntreshold_db = -40");
        assert!(typo.contains("line 3") && typo.contains("`threshold_db`"));
        assert_eq!(
            error("schema = 1\n[trim]\ngain_db = 99"),
            "trim.gain_db is 99, but must be from -12 to 30"
        );
    }
}
