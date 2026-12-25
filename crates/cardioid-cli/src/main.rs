//! Offline WAV harness and debug commands.

mod wav;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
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
        /// Preset file (TOML)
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
    if let Some(preset) = preset {
        fs::read_to_string(preset)
            .with_context(|| format!("cannot read preset {}", preset.display()))?;
        eprintln!("warning: presets are not applied yet, output is unprocessed");
    }
    ensure!(
        !is_same_file(input, output),
        "input and output are the same file: {}",
        input.display()
    );
    let (spec, samples) = wav::read(input)?;
    // PRD Phase 2 runs the DSP chain over `samples` here.
    wav::write(output, spec, &samples)
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}
