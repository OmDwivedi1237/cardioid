//! Offline WAV harness and debug commands.

mod wav;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use cardioid_core::preset;
use cardioid_dsp::{Chain, ChainParams, LATENCY, Processor};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run a WAV file through the processing chain
    Process {
        input: PathBuf,
        /// Written in the input's sample format; replaced if it exists
        output: PathBuf,
        /// Preset file (TOML). Without one, the audio is copied unchanged
        #[arg(long)]
        preset: Option<PathBuf>,
    },
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Process {
            input,
            output,
            preset,
        } => process(&input, &output, preset.as_deref()),
    }
}

fn process(input: &Path, output: &Path, preset: Option<&Path>) -> Result<()> {
    let params = preset.map(read_preset).transpose()?;
    for (name, source) in [("input", Some(input)), ("preset", preset)] {
        ensure!(
            !source.is_some_and(|source| is_same_file(source, output)),
            "{name} and output are the same file: {}",
            output.display()
        );
    }
    let (spec, mut samples) = wav::read(input)?;
    if let Some(params) = params {
        ensure!(
            spec.channels == 1,
            "{}: the chain is mono, but this file has {} channels",
            input.display(),
            spec.channels
        );
        run_chain(&mut samples, spec.sample_rate, params)
            .with_context(|| format!("cannot process {}", input.display()))?;
    }
    wav::write(output, spec, &samples)
}

fn read_preset(path: &Path) -> Result<ChainParams> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("cannot read preset {}", path.display()))?;
    preset::parse(&text).with_context(|| format!("invalid preset {}", path.display()))
}

/// Removes the chain's delay, so that the output lines up with the input.
fn run_chain(samples: &mut Vec<f32>, sample_rate: u32, params: ChainParams) -> Result<()> {
    let (mut chain, _handle) = Chain::new(sample_rate as f32, params)?;
    samples.resize(samples.len() + LATENCY, 0.0);
    chain.process(samples);
    samples.drain(..LATENCY);
    Ok(())
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}
