//! Tests of the whole chain through its public interface.

use std::f64::consts::TAU;
use std::thread;

use cardioid_dsp::{
    Band, BandKind, Chain, ChainHandle, ChainParams, CompressorParams, Detector, EqParams,
    GainParams, GateParams, HighPassParams, LATENCY, Processor, Slope,
};

const SAMPLE_RATE: f32 = 48_000.0;
const SECOND: usize = 48_000;
/// -1 dBFS.
const CEILING: f32 = 0.891_250_9;

fn chain(params: &ChainParams) -> (Chain, ChainHandle) {
    Chain::new(SAMPLE_RATE, params.clone()).unwrap()
}

fn sine(frequency_hz: f64, level_db: f32, length: usize) -> Vec<f32> {
    let step = TAU * frequency_hz / f64::from(SAMPLE_RATE);
    let amplitude = 10_f32.powf(level_db / 20.0);
    (0..length)
        .map(|n| amplitude * (step * n as f64).sin() as f32)
        .collect()
}

fn gain(gain_db: f32) -> GainParams {
    GainParams {
        enabled: true,
        gain_db,
    }
}

fn high_pass(frequency_hz: f32) -> HighPassParams {
    HighPassParams {
        enabled: true,
        frequency_hz,
        slope: Slope::Db24,
    }
}

fn eq(kind: BandKind, frequency_hz: f32, gain_db: f32, q: f32) -> EqParams {
    let band = Band {
        kind,
        frequency_hz,
        gain_db,
        q,
    };
    EqParams {
        enabled: true,
        bands: vec![band],
    }
}

fn everything_on() -> ChainParams {
    ChainParams {
        bypass: false,
        trim: gain(12.0),
        high_pass: high_pass(80.0),
        gate: GateParams {
            enabled: true,
            ..Default::default()
        },
        eq: eq(BandKind::Bell, 300.0, 6.0, 1.0),
        compressor: CompressorParams {
            enabled: true,
            ..Default::default()
        },
        output: gain(6.0),
    }
}

#[test]
fn rejects_unusable_sample_rates() {
    for rate in [f32::NAN, f32::INFINITY, -48_000.0, 0.0, 7_999.0, 384_001.0] {
        let error = Chain::new(rate, everything_on()).err();
        assert_eq!(error.expect("an error").name, "sample_rate", "{rate}");
    }
}

#[test]
fn works_at_the_lowest_and_highest_sample_rate() {
    for rate in [8_000.0, 384_000.0] {
        let (mut chain, _handle) = Chain::new(rate, everything_on()).unwrap();
        let mut block = sine(440.0, 0.0, SECOND);
        chain.process(&mut block);
        let peak = block
            .iter()
            .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
        assert!(block.iter().all(|sample| sample.is_finite()), "{rate}");
        assert!(peak > 0.1 && peak <= CEILING, "{peak} at {rate}");
    }
}

#[test]
fn neutral_chain_only_delays() {
    let input = sine(440.0, -6.0, SECOND);
    let mut output = input.clone();
    chain(&ChainParams::default()).0.process(&mut output);
    assert!(output[LATENCY..] == input[..SECOND - LATENCY]);
}

#[test]
fn bypass_restores_the_exact_input() {
    let (mut chain, mut handle) = chain(&everything_on());
    chain.process(&mut sine(440.0, 0.0, SECOND));
    assert!(handle.meters().limiter_reduction_db > 1.0);
    let bypassed = ChainParams {
        bypass: true,
        ..everything_on()
    };
    handle.set_params(bypassed).unwrap();
    chain.process(&mut vec![0.0; 3 * SECOND]);

    let input = sine(440.0, -6.0, SECOND);
    let mut output = input.clone();
    chain.process(&mut output);
    assert!(output[LATENCY..] == input[..SECOND - LATENCY]);
}

#[test]
fn block_size_does_not_matter() {
    let input = sine(440.0, -10.0, SECOND);
    let mut whole = input.clone();
    chain(&everything_on()).0.process(&mut whole);
    for size in [1, 7, 480] {
        let mut blocks = input.clone();
        let (mut chain, _handle) = chain(&everything_on());
        for block in blocks.chunks_mut(size) {
            chain.process(block);
        }
        assert!(blocks == whole, "blocks of {size} differ");
    }
}

#[test]
fn output_stays_below_the_ceiling() {
    let loudest = ChainParams {
        trim: gain(30.0),
        eq: eq(BandKind::Bell, 1000.0, 18.0, 0.1),
        output: gain(24.0),
        ..Default::default()
    };
    let bypassed = ChainParams {
        bypass: true,
        ..loudest.clone()
    };
    for params in [ChainParams::default(), loudest, bypassed] {
        let (mut chain, _handle) = chain(&params);
        let mut state = 1_u32;
        let mut block: Vec<f32> = (0..2 * SECOND)
            .map(|n| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = state as f32 / u32::MAX as f32 * 2.0 - 1.0;
                match n / 4800 % 4 {
                    0 => 2.0 * noise,
                    1 => (n / 50 % 2) as f32 * 2.0 - 1.0,
                    2 if n % 1000 == 0 => f32::MAX,
                    _ => 0.0,
                }
            })
            .collect();
        chain.process(&mut block);
        let peak = block
            .iter()
            .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
        assert!(peak > 0.8 && peak <= CEILING, "{peak}");
    }
}

#[test]
fn recovers_from_invalid_samples() {
    let input = sine(440.0, -20.0, SECOND);
    let (mut clean, _handle) = chain(&everything_on());
    let mut expected = input.clone();
    clean.process(&mut expected);

    let (mut chain, _handle) = chain(&everything_on());
    let mut invalid = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN,
    ];
    chain.process(&mut invalid);
    chain.process(&mut vec![0.0; 3 * SECOND]);
    let mut output = input;
    chain.process(&mut output);
    for (output, expected) in output.iter().zip(expected) {
        assert!((output - expected).abs() < 1e-4);
    }
}

#[test]
fn parameter_changes_do_not_click() {
    let off = ChainParams::default();
    let with_trim = |gain_db| ChainParams {
        trim: gain(gain_db),
        ..off.clone()
    };
    let with_high_pass = |frequency_hz| ChainParams {
        high_pass: high_pass(frequency_hz),
        ..off.clone()
    };
    let with_eq = |kind, frequency_hz, q| ChainParams {
        eq: eq(kind, frequency_hz, 18.0, q),
        ..off.clone()
    };
    let compressed = ChainParams {
        compressor: everything_on().compressor,
        ..off.clone()
    };
    let with_compressor = |threshold_db, ratio| ChainParams {
        compressor: CompressorParams {
            enabled: true,
            threshold_db,
            ratio,
            attack_ms: 1.0,
            ..Default::default()
        },
        ..off.clone()
    };
    let with_closed_gate = |range_db| ChainParams {
        gate: GateParams {
            enabled: true,
            threshold_db: -20.0,
            range_db,
            attack_ms: 0.5,
            ..Default::default()
        },
        ..off.clone()
    };
    let bypassed = ChainParams {
        bypass: true,
        ..everything_on()
    };
    for (a, b) in [
        (with_compressor(-10.0, 2.0), with_compressor(-40.0, 4.0)),
        (with_closed_gate(0.0), with_closed_gate(40.0)),
        (with_trim(-12.0), with_trim(18.0)),
        (off.clone(), with_high_pass(200.0)),
        (with_high_pass(60.0), with_high_pass(200.0)),
        (off.clone(), with_eq(BandKind::Bell, 100.0, 1.0)),
        (off.clone(), with_eq(BandKind::HighShelf, 10_000.0, 2.0)),
        (
            with_eq(BandKind::Bell, 100.0, 10.0),
            with_eq(BandKind::Bell, 5000.0, 10.0),
        ),
        (
            with_eq(BandKind::LowShelf, 200.0, 0.7),
            with_eq(BandKind::LowPass, 100.0, 10.0),
        ),
        (off, compressed),
        (everything_on(), bypassed),
    ] {
        for (before, after) in [(&a, &b), (&b, &a)] {
            let (mut chain, mut handle) = chain(before);
            // A click shows up as a kink in a low tone, which is smooth by itself.
            let mut tone = sine(100.0, -26.0, 2 * SECOND);
            let (first, second) = tone.split_at_mut(SECOND + 137);
            chain.process(first);
            handle.set_params(after.clone()).unwrap();
            chain.process(second);
            let kink = tone[SECOND..]
                .windows(3)
                .map(|w| (w[0] - 2.0 * w[1] + w[2]).abs())
                .fold(0.0, f32::max);
            let peak = tone[SECOND..].iter().copied().fold(0.0, f32::max);
            // Switching without a fade gives a kink almost as high as the tone itself.
            assert!(
                kink < 0.003 * peak,
                "{kink} at {peak} from {before:?} to {after:?}"
            );
        }
    }
}

#[test]
fn stages_run_in_order() {
    let gate = GateParams {
        enabled: true,
        threshold_db: -40.0,
        range_db: 80.0,
        ..Default::default()
    };
    let compressor = CompressorParams {
        enabled: true,
        threshold_db: -30.0,
        ratio: 2.0,
        knee_db: 0.0,
        detector: Detector::Rms,
        ..Default::default()
    };
    let base = ChainParams {
        gate,
        compressor,
        ..Default::default()
    };
    let run = |params: &ChainParams, frequency_hz, level_db| {
        let (mut chain, handle) = chain(params);
        chain.process(&mut sine(frequency_hz, level_db, SECOND));
        let meters = handle.meters();
        (meters.gate_open, meters.compressor_reduction_db)
    };
    let (open, reduction) = run(&base, 100.0, -20.0);
    assert!(open);

    // Trim → gate
    let trimmed = ChainParams {
        trim: gain(20.0),
        ..base.clone()
    };
    assert!(!run(&base, 100.0, -50.0).0);
    assert!(run(&trimmed, 100.0, -50.0).0);
    // High-pass → gate
    let filtered = ChainParams {
        high_pass: high_pass(200.0),
        ..base.clone()
    };
    assert!(!run(&filtered, 50.0, -20.0).0);
    // Gate → equalizer → compressor
    let boosted = ChainParams {
        eq: eq(BandKind::Bell, 100.0, 12.0, 1.0),
        ..base.clone()
    };
    assert!(!run(&boosted, 100.0, -45.0).0);
    let louder = run(&boosted, 100.0, -20.0).1;
    assert!(
        (louder - reduction - 6.0).abs() < 0.1,
        "{louder} {reduction}"
    );
    // Compressor → output gain
    let turned_up = ChainParams {
        output: gain(12.0),
        ..base
    };
    assert_eq!(run(&turned_up, 100.0, -20.0).1, reduction);
}

#[test]
fn meters_show_levels_and_reset_peaks() {
    let params = ChainParams {
        trim: gain(6.0),
        ..Default::default()
    };
    let (mut chain, handle) = chain(&params);
    chain.process(&mut sine(1000.0, -20.0, 3 * SECOND));
    let near = |actual: f32, expected: f32| {
        assert!((actual - expected).abs() < 0.1, "{actual}, not {expected}");
    };
    let loud = handle.meters();
    near(loud.input_peak_db, -20.0);
    near(loud.input_rms_db, -23.0);
    near(loud.output_peak_db, -14.0);
    near(loud.output_rms_db, -17.0);
    assert_eq!(loud.limiter_reduction_db, 0.0);

    chain.process(&mut vec![0.0; 10 * SECOND]);
    handle.meters();
    chain.process(&mut [0.0; 480]);
    let silent = handle.meters();
    assert_eq!(silent.input_peak_db, -120.0);
    assert_eq!(silent.output_rms_db, -120.0);

    chain.process(&mut sine(1000.0, 0.0, SECOND));
    near(handle.meters().limiter_reduction_db, 7.0);
}

#[test]
fn reset_applies_waiting_settings() {
    let (mut chain, mut handle) = chain(&ChainParams::default());
    handle.set_params(everything_on()).unwrap();
    chain.reset();
    let mut output = sine(440.0, -20.0, SECOND);
    let mut expected = output.clone();
    chain.process(&mut output);
    let (mut fresh, _handle) = self::chain(&everything_on());
    fresh.process(&mut expected);
    assert!(output == expected, "settings differ");
}

#[test]
fn newest_valid_settings_win() {
    let with_trim = |gain_db| ChainParams {
        trim: gain(gain_db),
        ..Default::default()
    };
    let (mut chain, mut handle) = chain(&with_trim(0.0));
    handle.set_params(with_trim(20.0)).unwrap();
    handle.set_params(with_trim(10.0)).unwrap();
    assert!(handle.set_params(with_trim(99.0)).is_err());
    // The audio runs on another thread than the controls.
    thread::spawn(move || chain.process(&mut sine(1000.0, -40.0, SECOND)))
        .join()
        .unwrap();
    let peak = handle.meters().output_peak_db;
    assert!((peak + 30.0).abs() < 0.1, "{peak}");
}
