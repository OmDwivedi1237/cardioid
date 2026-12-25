//! End-to-end tests of `cardioid-cli process`.

use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use hound::{SampleFormat, WavReader, WavSpec, WavWriter};

fn process(args: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cardioid-cli"))
        .arg("process")
        .args(args)
        .output()
        .expect("cardioid-cli starts")
}

/// Every test uses its own file names, because tests run in parallel.
fn tmp(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    // The folder survives between runs, so an earlier failure could leave this file behind.
    let _ = fs::remove_file(&path);
    path
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn spec(channels: u16, bits_per_sample: u16, sample_format: SampleFormat) -> WavSpec {
    WavSpec {
        channels,
        sample_rate: 48_000,
        bits_per_sample,
        sample_format,
    }
}

fn write_ints(path: &Path, spec: WavSpec, samples: impl IntoIterator<Item = i32>) {
    let mut writer = WavWriter::create(path, spec).unwrap();
    for sample in samples {
        writer.write_sample(sample).unwrap();
    }
    writer.finalize().unwrap();
}

/// Format and raw sample bits, so that NaN and -0.0 compare exactly.
fn contents(path: &Path) -> (WavSpec, Vec<u32>) {
    let mut reader = WavReader::open(path).unwrap();
    let spec = reader.spec();
    let bits = match spec.sample_format {
        SampleFormat::Float => reader
            .samples::<f32>()
            .map(|s| s.unwrap().to_bits())
            .collect(),
        SampleFormat::Int => reader.samples::<i32>().map(|s| s.unwrap() as u32).collect(),
    };
    (spec, bits)
}

fn assert_round_trips(input: &Path, output: &Path) {
    let result = process(&[input, output]);
    assert!(result.status.success(), "{result:?}");
    let (input, output) = (contents(input), contents(output));
    assert_eq!(input.0, output.0);
    // Not assert_eq: a failure would print every sample.
    assert!(input.1 == output.1, "samples differ");
}

fn assert_fails(args: &[&Path], message: &str) {
    let result = process(args);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(!result.status.success());
    assert!(stderr.contains(message), "unexpected stderr: {stderr}");
}

#[test]
fn round_trips_every_16_bit_value() {
    let input = tmp("i16-in.wav");
    let samples = i32::from(i16::MIN)..=i32::from(i16::MAX);
    write_ints(&input, spec(2, 16, SampleFormat::Int), samples);
    assert_round_trips(&input, &tmp("i16-out.wav"));
}

#[test]
fn round_trips_24_bit_values() {
    let input = tmp("i24-in.wav");
    let (min, max) = (-(1 << 23), (1 << 23) - 1);
    // A prime step covers odd low bits across the range without 16M samples.
    let samples = (min..=max).step_by(251).chain([-1, 0, 1, max - 1, max]);
    write_ints(&input, spec(1, 24, SampleFormat::Int), samples);
    assert_round_trips(&input, &tmp("i24-out.wav"));
}

#[test]
fn round_trips_float_values_unclipped() {
    let input = tmp("f32-in.wav");
    let mut writer = WavWriter::create(&input, spec(1, 32, SampleFormat::Float)).unwrap();
    for sample in [
        0.0,
        -0.0,
        1.0,
        -1.0,
        2.5,
        0.1,
        f32::MIN_POSITIVE / 2.0,
        f32::INFINITY,
        f32::NAN,
    ] {
        writer.write_sample(sample).unwrap();
    }
    writer.finalize().unwrap();
    assert_round_trips(&input, &tmp("f32-out.wav"));
}

#[test]
fn round_trips_empty_file() {
    let input = tmp("empty-in.wav");
    write_ints(&input, spec(1, 16, SampleFormat::Int), []);
    assert_round_trips(&input, &tmp("empty-out.wav"));
}

#[test]
fn round_trips_fixtures() {
    let mut count = 0;
    for entry in fs::read_dir(fixture("")).unwrap() {
        let input = entry.unwrap().path();
        if input
            .extension()
            .is_some_and(|extension| extension == "wav")
        {
            let name = input.file_name().unwrap().to_str().unwrap();
            assert_round_trips(&input, &tmp(&format!("fixture-{name}")));
            count += 1;
        }
    }
    assert!(count > 0, "no fixtures found");
}

#[test]
fn rejects_32_bit_integer_input() {
    let (input, output) = (tmp("i32-in.wav"), tmp("i32-out.wav"));
    write_ints(&input, spec(1, 32, SampleFormat::Int), [0]);
    assert_fails(&[&input, &output], "32-bit integer WAV is not supported");
    assert!(!output.exists());
}

#[test]
fn rejects_input_that_is_not_wav() {
    let (input, output) = (tmp("garbage-in.wav"), tmp("garbage-out.wav"));
    fs::write(&input, "not a wav file").unwrap();
    assert_fails(&[&input, &output], "cannot open");
    assert!(!output.exists());
}

#[test]
fn refuses_to_overwrite_its_input() {
    let input = tmp("same.wav");
    write_ints(&input, spec(1, 16, SampleFormat::Int), [1, 2, 3]);
    let before = fs::read(&input).unwrap();
    assert_fails(&[&input, &input], "same file");
    assert_eq!(fs::read(&input).unwrap(), before);
}

#[test]
fn refuses_to_overwrite_its_preset() {
    let (input, preset) = (tmp("own-preset-in.wav"), tmp("own-preset.toml"));
    write_ints(&input, spec(1, 16, SampleFormat::Int), [1, 2, 3]);
    fs::write(&preset, "schema = 1").unwrap();
    let args = [&*input, &*preset, Path::new("--preset"), &*preset];
    assert_fails(&args, "preset and output are the same file");
    assert_eq!(fs::read_to_string(&preset).unwrap(), "schema = 1");
}

#[test]
fn rejects_sample_rate_zero_and_keeps_the_old_output() {
    let (input, output) = (tmp("rate-in.wav"), tmp("rate-out.wav"));
    write_ints(&input, spec(1, 16, SampleFormat::Int), [1, 2, 3]);
    let mut bytes = fs::read(&input).unwrap();
    // Sample rate and byte rate.
    bytes[24..32].fill(0);
    fs::write(&input, bytes).unwrap();
    fs::write(&output, "earlier result").unwrap();
    assert_fails(&[&input, &output], "sample rate is 0");
    assert_eq!(fs::read_to_string(&output).unwrap(), "earlier result");
}

#[test]
fn names_the_file_when_the_chain_rejects_its_sample_rate() {
    let (input, output) = (tmp("low-rate-in.wav"), tmp("low-rate-out.wav"));
    let low_rate = WavSpec {
        sample_rate: 4000,
        ..spec(1, 16, SampleFormat::Int)
    };
    write_ints(&input, low_rate, [1, 2, 3]);
    let preset = tmp("low-rate.toml");
    fs::write(&preset, "schema = 1").unwrap();
    fs::write(&output, "earlier result").unwrap();
    let args = [&*input, &*output, Path::new("--preset"), &*preset];
    assert_fails(&args, "low-rate-in.wav");
    assert_fails(
        &args,
        "sample_rate is 4000, but must be from 8000 to 384000",
    );
    assert_eq!(fs::read_to_string(&output).unwrap(), "earlier result");
}

fn read_samples(path: &Path) -> Vec<f32> {
    let mut reader = WavReader::open(path).unwrap();
    match reader.spec().sample_format {
        SampleFormat::Float => reader.samples::<f32>().map(Result::unwrap).collect(),
        SampleFormat::Int => reader
            .samples::<i16>()
            .map(|s| f32::from(s.unwrap()) / 32_768.0)
            .collect(),
    }
}

/// Processes `input` with a preset and returns the output samples.
fn process_with(input: &Path, preset: &Path, output: &Path) -> Vec<f32> {
    let result = process(&[input, output, Path::new("--preset"), preset]);
    assert!(result.status.success(), "{result:?}");
    read_samples(output)
}

fn rms_db(samples: &[f32]) -> f32 {
    let power: f32 = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
    10.0 * power.log10()
}

#[test]
fn preset_changes_levels_as_configured() {
    let (input, preset) = (tmp("tone-in.wav"), tmp("tone.toml"));
    let mut writer = WavWriter::create(&input, spec(1, 32, SampleFormat::Float)).unwrap();
    for n in 0..48_000 {
        let phase = std::f32::consts::TAU * (n % 48) as f32 / 48.0;
        writer.write_sample(0.01 * phase.sin()).unwrap();
    }
    writer.finalize().unwrap();
    let text = r#"
        schema = 1
        trim = { gain_db = 10 }
        eq = { bands = [{ kind = "bell", frequency_hz = 1000, gain_db = 6 }] }
    "#;
    fs::write(&preset, text).unwrap();
    let output = process_with(&input, &preset, &tmp("tone-out.wav"));
    assert_eq!(output.len(), 48_000);
    // A 1 kHz sine with a peak of -40 dBFS has an RMS level of -43 dBFS.
    let level = rms_db(&output[24_000..]);
    assert!((level + 43.0 - 16.0).abs() < 0.1, "{level}");
}

#[test]
fn preset_output_lines_up_with_the_input() {
    let (input, preset) = (tmp("aligned-in.wav"), tmp("aligned.toml"));
    let ramp = (0..1000).map(|n| n * 20);
    write_ints(&input, spec(1, 16, SampleFormat::Int), ramp);
    fs::write(&preset, "schema = 1").unwrap();
    let output = process_with(&input, &preset, &tmp("aligned-out.wav"));
    assert!(output == read_samples(&input), "samples differ");
}

#[test]
fn full_preset_evens_out_the_voice_fixture() {
    let voice = fixture("voice.wav");
    let input = read_samples(&voice);
    let preset = fixture("dynamic-mic.toml");
    let output = process_with(&voice, &preset, &tmp("voice-out.wav"));
    assert_eq!(output.len(), input.len());

    // Where the recording has a pause, the quiet phrase and the loud phrase.
    let [pause, quiet, loud] = [6.5..8.0, 9.0..10.0, 11.0..12.5]
        .map(|seconds: Range<f32>| (seconds.start * 48e3) as usize..(seconds.end * 48e3) as usize);
    let before = rms_db(&input[loud.clone()]) - rms_db(&input[quiet.clone()]);
    let after = rms_db(&output[loud]) - rms_db(&output[quiet]);
    assert!(
        before > 24.0 && after < 14.0,
        "{before} dB, then {after} dB"
    );
    let pause = rms_db(&output[pause]);
    assert!(pause < -85.0, "{pause}");
    let peak = output.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
    // -1 dBFS, rounded to 16 bits.
    assert!((0.5..0.891_27).contains(&peak), "{peak}");
}

#[test]
fn rejects_bad_presets_and_stereo() {
    let (input, output) = (tmp("preset-in.wav"), tmp("preset-out.wav"));
    write_ints(&input, spec(2, 16, SampleFormat::Int), [1, 2, 3, 4]);
    let (flag, preset) = (Path::new("--preset"), tmp("preset.toml"));
    let args = [&*input, &*output, flag, &*preset];
    assert_fails(&args, "cannot read preset");
    fs::write(&preset, "schema = 1\n[trim]\ngain_db = 99").unwrap();
    assert_fails(&args, "trim.gain_db is 99, but must be from -12 to 30");
    fs::write(&preset, "schema = 1").unwrap();
    assert_fails(&args, "the chain is mono, but this file has 2 channels");
    assert!(!output.exists());
}
