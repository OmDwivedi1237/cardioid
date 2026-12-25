//! WAV files to and from the engine's internal `f32` samples.

use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};

/// `f32` has a 24-bit significand, so wider integers would lose low bits.
const MAX_INT_BITS: u16 = 24;

/// Reads a whole file as interleaved samples, with integer formats scaled to -1.0..1.0.
// shortcut: whole file in memory, stream in blocks if inputs grow past a few minutes
pub fn read(path: &Path) -> Result<(WavSpec, Vec<f32>)> {
    let mut reader =
        WavReader::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let spec = reader.spec();
    ensure!(
        spec.sample_rate > 0,
        "{}: the sample rate is 0",
        path.display()
    );
    let samples: hound::Result<Vec<f32>> = match spec.sample_format {
        SampleFormat::Float => reader.samples::<f32>().collect(),
        SampleFormat::Int if spec.bits_per_sample <= MAX_INT_BITS => {
            let scale = full_scale(spec);
            reader
                .samples::<i32>()
                .map(|sample| sample.map(|s| s as f32 / scale))
                .collect()
        }
        SampleFormat::Int => bail!(
            "{}: {}-bit integer WAV is not supported (use up to {MAX_INT_BITS}-bit integer or 32-bit float)",
            path.display(),
            spec.bits_per_sample
        ),
    };
    let samples =
        samples.with_context(|| format!("cannot read samples from {}", path.display()))?;
    Ok((spec, samples))
}

/// Writes interleaved samples in the format `spec` describes, clipping integers at full scale.
pub fn write(path: &Path, spec: WavSpec, samples: &[f32]) -> Result<()> {
    write_samples(path, spec, samples).with_context(|| format!("cannot write {}", path.display()))
}

fn write_samples(path: &Path, spec: WavSpec, samples: &[f32]) -> hound::Result<()> {
    let mut writer = WavWriter::create(path, spec)?;
    match spec.sample_format {
        SampleFormat::Float => {
            for &sample in samples {
                writer.write_sample(sample)?;
            }
        }
        SampleFormat::Int => {
            let scale = full_scale(spec);
            for &sample in samples {
                let scaled = (sample * scale).round().clamp(-scale, scale - 1.0);
                writer.write_sample(scaled as i32)?;
            }
        }
    }
    // Dropping the writer also finalizes the header, but swallows the error.
    writer.finalize()
}

fn full_scale(spec: WavSpec) -> f32 {
    (1_i32 << (spec.bits_per_sample - 1)) as f32
}
