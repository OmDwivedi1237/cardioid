//! End-to-end tests of `cardioid-cli process`.

use std::fs;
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
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let mut count = 0;
    for entry in fs::read_dir(dir).unwrap() {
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
fn preset_must_exist_and_warns_that_it_is_unused() {
    let (input, output) = (tmp("preset-in.wav"), tmp("preset-out.wav"));
    write_ints(&input, spec(1, 16, SampleFormat::Int), [1, 2, 3]);
    let flag = Path::new("--preset");
    assert_fails(
        &[&input, &output, flag, &tmp("missing.toml")],
        "cannot read preset",
    );

    let preset = tmp("preset.toml");
    fs::write(&preset, "").unwrap();
    let result = process(&[&input, &output, flag, &preset]);
    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("not applied"));
    assert!(contents(&input) == contents(&output));
}
