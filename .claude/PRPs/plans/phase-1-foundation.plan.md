# Plan: Phase 1, Foundation

## Summary

Set up the Cargo workspace with seven compiling crates, a CI pipeline that enforces formatting, lints, tests, licenses and advisories, and `cardioid-cli process`, which reads a WAV and writes it back bit-exactly. No DSP and no audio I/O. Later phases add their code to this structure without touching the gates.

Every file below was built and run in a scratch workspace on Windows before this plan was written. **Copy the code blocks as they are.** See [Verified and not verified](#verified-and-not-verified).

## User Story

As the developer of Cardioid, I want a workspace where every change is linted, tested and license-checked automatically, so that phases 2, 3 and 4 can proceed in parallel without breaking each other.

## Problem → Solution

The repo holds only the PRD and notes → a workspace that builds on Windows and Linux, with an offline WAV harness that Phase 2 plugs its DSP chain into.

## Metadata

- **Complexity**: Large by file count (28 files), small by code (about 130 lines of Rust plus about 175 of tests)
- **Source PRD**: `.claude/PRPs/prds/cardioid.prd.md`
- **PRD Phase**: 1, Foundation (lines 291-295)
- **Estimated Files**: 28 (25 new, 3 updated)

---

## UX Design

N/A: internal change. The only interface is a developer command:

```
cardioid-cli process <INPUT> <OUTPUT> [--preset <PRESET>]
```

| Situation | Behavior |
|---|---|
| Success | No output, exit code 0 |
| Output already exists | Replaced |
| Output is the input file | Refused, exit code 1, input untouched |
| `--preset x.toml` | File must be readable; prints a warning that presets are not applied yet |
| Unreadable, truncated or non-WAV input | Error naming the file, exit code 1, no output file created |
| 32-bit integer WAV | Refused with a message listing the supported formats |
| Bad arguments | clap usage text, exit code 2 |

---

## Mandatory Reading

| Priority | File | Lines | Why |
|---|---|---|---|
| P0 | `.claude/PRPs/prds/cardioid.prd.md` | 291-295 | Scope and success signal of this phase |
| P0 | `CLAUDE.md` | 13-17 | Hard rules; CONTRIBUTING expands on them |
| P1 | `.claude/PRPs/prds/cardioid.prd.md` | 206-216 | Crate responsibilities and which are OS-specific |
| P1 | `.claude/PRPs/prds/cardioid.prd.md` | 297-302 | Phase 2, the first consumer of this harness |
| P2 | `.claude/PRPs/prds/cardioid.prd.md` | 174-186 | NFR-02 (real-time safety), NFR-03 (no network), NFR-05 (portable DSP) |

## External Documentation

| Topic | Source | Key takeaway |
|---|---|---|
| WAV I/O | [hound 3.5](https://docs.rs/hound/3.5) | Handles 8 to 32-bit integers and 32-bit float. `WavWriter` finalizes the header on drop but swallows errors, so call `finalize()` |
| Workspace resolver | [Cargo book](https://doc.rust-lang.org/cargo/reference/resolver.html) | A virtual workspace has no edition, so set `resolver` explicitly. Resolver 3 respects `rust-version` when picking dependency versions |
| Integration tests | [Cargo env vars](https://doc.rust-lang.org/cargo/reference/environment-variables.html) | `CARGO_BIN_EXE_<name>` and `CARGO_TARGET_TMPDIR` make `assert_cmd` and `tempfile` unnecessary |
| Pinned toolchain | [rustup book](https://rust-lang.github.io/rustup/overrides.html) | `rustup toolchain install` without arguments (rustup 1.28+) installs what `rust-toolchain.toml` asks for |
| License checks | [cargo-deny](https://embarkstudios.github.io/cargo-deny/) | Unlicensed workspace crates fail unless they are `publish = false` and `private.ignore` is set |

```
KEY_INSIGHT: f32 has a 24-bit significand, so integers up to 24 bits survive int → f32 → int exactly when scaled by a power of two.
APPLIES_TO: wav.rs
GOTCHA: 32-bit integer WAV can't be bit-exact through f32, so it is rejected. Scaling by 32767 instead of 32768 breaks the round trip.

KEY_INSIGHT: `-D warnings` with a floating toolchain fails CI whenever a Rust release adds a lint.
APPLIES_TO: rust-toolchain.toml
GOTCHA: rustup treats "1.92.0" as a separate toolchain from "stable", even at the same version.

KEY_INSIGHT: cargo-deny 0.22 needs Rust 1.95 to compile, newer than the pinned toolchain.
APPLIES_TO: local license checks
GOTCHA: CI uses the prebuilt action. Locally, install 0.21.0 (see Validation Commands).
```

---

## Patterns to Mirror

The repo has no source code yet, so nothing exists to mirror. This phase sets the patterns, and the sources below are the project's written rules.

| Pattern | Rule | Source |
|---|---|---|
| Naming | Crates are `cardioid-<area>` under `crates/`; standard Rust naming inside | PRD 206-216 |
| Errors | Binaries use `anyhow` with context naming the file or device. Libraries return typed errors, introduced with their first real failure | Set here, in `wav.rs` |
| Logging | The CLI prints errors and warnings to stderr. No logging framework until the engine needs one | PRD 318 |
| Data access | WAV files go through `wav::read` and `wav::write` only | Set here, in `wav.rs` |
| Tests | End-to-end tests in `crates/<crate>/tests/`, shared audio in `tests/fixtures/` | PRD 293, set here |
| Portability | `cardioid-dsp` and `cardioid-core` make no OS calls; the Linux CI job enforces it | `CLAUDE.md:15` |

Reference for error handling, from Task 5:

```rust
WavReader::open(path).with_context(|| format!("cannot open {}", path.display()))?;
```

---

## Files to Change

| File | Action | Justification |
|---|---|---|
| `Cargo.toml` | CREATE | Workspace definition and shared package fields |
| `Cargo.lock` | CREATE (generated) | CI builds with `--locked` |
| `rust-toolchain.toml` | CREATE | Same compiler and lints everywhere |
| `crates/cardioid-{dsp,core,audio,devices}/Cargo.toml`, `src/lib.rs` | CREATE (8) | Library skeletons |
| `crates/cardioid-{engine,ui}/Cargo.toml`, `src/main.rs` | CREATE (4) | Binary skeletons |
| `crates/cardioid-cli/Cargo.toml` | CREATE | CLI manifest with the phase's only dependencies |
| `crates/cardioid-cli/src/main.rs` | CREATE | Argument parsing and the `process` command |
| `crates/cardioid-cli/src/wav.rs` | CREATE | WAV to and from `f32` |
| `crates/cardioid-cli/tests/process.rs` | CREATE | End-to-end tests |
| `tests/fixtures/noise.wav` | CREATE (generated) | Noise fixture |
| `tests/fixtures/voice.wav` | CREATE (**owner records it**) | Voice fixture |
| `.gitattributes` | CREATE | Git must never convert bytes inside a WAV |
| `deny.toml` | CREATE | License policy |
| `.github/workflows/ci.yml` | CREATE | Quality gates |
| `CONTRIBUTING.md` | CREATE | Conventions and real-time safety rules (PRD scope) |
| `README.md` | UPDATE | Status line and a pointer to CONTRIBUTING |
| `CLAUDE.md` | UPDATE | Commands that match CI |
| `.claude/PRPs/prds/cardioid.prd.md` | UPDATE | Phase status |

## NOT Building

- DSP of any kind, including the `Processor` trait (Phase 2)
- Audio device access (Phase 3)
- Preset parsing. No schema exists yet, so `--preset` only checks that the file is readable
- Tauri, Svelte or Node in `cardioid-ui`. Phase 8 replaces the placeholder
- Dependencies between our own crates, until one actually uses another
- 32-bit integer WAV, WAV metadata, other audio formats
- A coverage gate for NFR-08. There is no DSP or engine code to measure; add it in Phase 2
- CI caching and release builds. Dependencies compile in seconds today; add caching when Tauri arrives
- `rustfmt.toml` or `clippy.toml`. The defaults are the config, and CI passes `-D warnings`
- A `LICENSE` file. That is the owner's decision (PRD line 65)

---

## Step-by-Step Tasks

Work on a branch named `phase-1-foundation`. Commit only when the owner asks, under the owner's name, without AI co-author lines.

### Task 1: Workspace and toolchain

- **ACTION**: Create `Cargo.toml` and `rust-toolchain.toml` in the repo root.
- **IMPLEMENT**:

`Cargo.toml`
```toml
[workspace]
resolver = "3" # a virtual workspace doesn't inherit this from `edition`
members = ["crates/*"]

[workspace.package]
version = "0.1.0"
edition = "2024"
rust-version = "1.92"
publish = false
```

`rust-toolchain.toml`
```toml
[toolchain]
channel = "1.92.0" # pinned: new clippy lints must not break CI by themselves
components = ["clippy", "rustfmt"]
profile = "minimal"
```

- **MIRROR**: Naming.
- **IMPORTS**: None.
- **GOTCHA**: Keep `rust-version` and `channel` in step, because resolver 3 uses `rust-version` to avoid dependencies that need a newer compiler. `publish = false` is also what lets cargo-deny skip our unlicensed crates.
- **VALIDATE**: `rustup show active-toolchain` prints `1.92.0-x86_64-pc-windows-msvc`. Cargo itself fails until Task 2 adds members.

### Task 2: Crate skeletons

- **ACTION**: Create the seven crates.
- **IMPLEMENT**: Each manifest follows this template:

`crates/cardioid-dsp/Cargo.toml`
```toml
[package]
name = "cardioid-dsp"
description = "Pure DSP modules and the fixed processing chain"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
publish.workspace = true
```

| Crate | `description` | Source file |
|---|---|---|
| `cardioid-dsp` | Pure DSP modules and the fixed processing chain | `src/lib.rs` |
| `cardioid-core` | Settings, presets, device profiles and IPC protocol types | `src/lib.rs` |
| `cardioid-audio` | Audio backend trait and its WASAPI implementation | `src/lib.rs` |
| `cardioid-devices` | Hardware controls: USB Audio Class volume and mute | `src/lib.rs` |
| `cardioid-engine` | Headless engine that runs the chain on the live mic | `src/main.rs` |
| `cardioid-ui` | Desktop UI | `src/main.rs` |
| `cardioid-cli` | Offline WAV harness and debug commands | `src/main.rs` |

`crates/cardioid-dsp/src/lib.rs`
```rust
//! Pure DSP modules and the fixed processing chain. No I/O, no OS calls.
```

`crates/cardioid-core/src/lib.rs`
```rust
//! Settings, presets, device profiles and IPC protocol types. No OS calls.
```

`crates/cardioid-audio/src/lib.rs`
```rust
//! Audio backend trait and its WASAPI implementation.
```

`crates/cardioid-devices/src/lib.rs`
```rust
//! Hardware controls: USB Audio Class volume and mute.
```

`crates/cardioid-engine/src/main.rs`
```rust
//! Headless engine that runs the chain on the live mic. Implemented in PRD Phase 5.

fn main() {}
```

`crates/cardioid-ui/src/main.rs`
```rust
//! Desktop UI. Placeholder until PRD Phase 8 turns this into a Tauri app.

fn main() {}
```

`crates/cardioid-cli/Cargo.toml`
```toml
[package]
name = "cardioid-cli"
description = "Offline WAV harness and debug commands"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
publish.workspace = true

[dependencies]
anyhow = "1.0"
clap = { version = "4.6", features = ["derive"] }
hound = "3.5"
```

`crates/cardioid-cli/src/main.rs` (temporary, replaced in Task 5)
```rust
//! Offline WAV harness and debug commands.

fn main() {}
```

- **MIRROR**: Naming, Portability.
- **IMPORTS**: `anyhow`, `clap` and `hound`, in the CLI only.
- **GOTCHA**: `members = ["crates/*"]` makes every directory under `crates/` a crate, so don't leave other folders there.
- **VALIDATE**: `cargo check --workspace` succeeds and creates `Cargo.lock`. Keep that file; `.gitignore` doesn't exclude it.

### Task 3: Noise fixture

- **ACTION**: Create `.gitattributes`, then generate `tests/fixtures/noise.wav`.
- **IMPLEMENT**:

`.gitattributes`
```
*.wav binary
```

Run once from the repo root (Git Bash). Don't commit the script:
```bash
mkdir -p tests/fixtures && python -c "
import random, struct, wave
rng = random.Random(0)
with wave.open('tests/fixtures/noise.wav', 'wb') as w:
    w.setnchannels(1); w.setsampwidth(2); w.setframerate(48000)
    w.writeframes(b''.join(struct.pack('<h', round(rng.gauss(0, 328))) for _ in range(96000)))
"
```

- **MIRROR**: Tests.
- **IMPORTS**: Python standard library.
- **GOTCHA**: `core.autocrlf` is `true` on the owner's machine, so `.gitattributes` must exist before the WAV is added.
- **VALIDATE**: The file is 192,044 bytes, and `git check-attr binary tests/fixtures/noise.wav` prints `binary: set`.

### Task 4: Tests first

- **ACTION**: Create `crates/cardioid-cli/tests/process.rs`.
- **IMPLEMENT**:

```rust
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
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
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
```

- **MIRROR**: Tests.
- **IMPORTS**: `hound`, already a dependency of the crate. No dev-dependencies.
- **GOTCHA**: `CARGO_TARGET_TMPDIR` is shared and survives between runs, so every test needs its own file names.
- **VALIDATE**: `cargo test -p cardioid-cli` reports **0 passed, 9 failed**. A test that passes now isn't testing anything.

### Task 5: `cardioid-cli process`

- **ACTION**: Create `wav.rs` and replace `main.rs`.
- **IMPLEMENT**:

`crates/cardioid-cli/src/wav.rs`
```rust
//! WAV files to and from the engine's internal `f32` samples.

use std::path::Path;

use anyhow::{Context, Result, bail};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};

/// `f32` has a 24-bit significand, so wider integers would lose low bits.
const MAX_INT_BITS: u16 = 24;

/// Reads a whole file as interleaved samples, with integer formats scaled to -1.0..1.0.
// shortcut: whole file in memory, stream in blocks if inputs grow past a few minutes
pub fn read(path: &Path) -> Result<(WavSpec, Vec<f32>)> {
    let mut reader =
        WavReader::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let spec = reader.spec();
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
```

`crates/cardioid-cli/src/main.rs`
```rust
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
```

- **MIRROR**: Errors, Logging, Data access.
- **IMPORTS**: Shown in the code.
- **GOTCHA**:
  - The input is read completely before the output is created, so a bad input never leaves a partial output file.
  - The scale is `2^(bits-1)`. Full-scale negative maps to exactly -1.0, and the clamp stops at `scale - 1.0` because +1.0 has no integer value.
  - Float samples aren't clamped. Clipping is the limiter's job in Phase 2.
- **VALIDATE**: `cargo test -p cardioid-cli` reports **9 passed**.

### Task 6: License and advisory policy

- **ACTION**: Create `deny.toml`.
- **IMPLEMENT**:

```toml
[licenses]
# Add a license here only after checking its terms.
allow = ["Apache-2.0", "MIT", "Unicode-3.0"]
# Our own crates have no license until the owner picks one (PRD open question).
private = { ignore = true }
```

- **MIRROR**: None.
- **IMPORTS**: None.
- **GOTCHA**: `Unicode-3.0` is required by `unicode-ident`, which `clap`'s derive macro pulls in. Don't add licenses in advance; cargo-deny warns about unused entries. Phase 7 will probably need `BSD-3-Clause` for `nnnoiseless`.
- **VALIDATE**: `cargo deny --all-features check` prints `advisories ok, bans ok, licenses ok, sources ok`.

### Task 7: CI

- **ACTION**: Create `.github/workflows/ci.yml`.
- **IMPLEMENT**:

```yaml
name: CI

on:
  push:
    branches: [main]
  pull_request:

permissions:
  contents: read

jobs:
  test:
    strategy:
      fail-fast: false
      matrix:
        include:
          - os: windows-latest
            packages: --workspace
          # Only the crates that must stay OS-independent
          - os: ubuntu-latest
            packages: -p cardioid-dsp -p cardioid-core -p cardioid-cli
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v7
      # Without arguments, this installs what rust-toolchain.toml asks for
      - run: rustup toolchain install
      - run: cargo fmt --all --check
      - run: cargo clippy ${{ matrix.packages }} --all-targets --locked -- -D warnings
      - run: cargo test ${{ matrix.packages }} --locked

  deny:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - uses: EmbarkStudios/cargo-deny-action@v2
```

- **MIRROR**: Portability.
- **IMPORTS**: `actions/checkout@v7`, `EmbarkStudios/cargo-deny-action@v2`.
- **GOTCHA**:
  - Linux names its three crates explicitly. When Phase 3 makes the CLI depend on `cardioid-audio`, put that under `[target.'cfg(windows)'.dependencies]`, or the Linux job breaks.
  - `--locked` fails if `Cargo.lock` is out of date, so commit it with every dependency change.
- **VALIDATE**: Run both package sets locally (see Validation Commands). The real check is Task 10.

### Task 8: Docs

- **ACTION**: Create `CONTRIBUTING.md`; update `README.md` and `CLAUDE.md`.
- **IMPLEMENT**:

`CONTRIBUTING.md`
````markdown
# Contributing

The [PRD](.claude/PRPs/prds/cardioid.prd.md) decides scope. A feature that isn't in its capability table needs a PRD change first.

## Setup

Install [rustup](https://rustup.rs) and, on Windows, the Visual Studio C++ build tools. The first `cargo` command installs the Rust version pinned in `rust-toolchain.toml`.

## Before you commit

CI runs these on Windows, and on Linux for `cardioid-dsp`, `cardioid-core` and `cardioid-cli`:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI also runs `cargo deny check` for licenses and security advisories. If it rejects a new dependency's license, check the terms before adding the license to `deny.toml`.

To move to a newer Rust, change `channel` in `rust-toolchain.toml` and `rust-version` in `Cargo.toml` together, and fix any new clippy findings in the same commit.

## Conventions

- `cardioid-dsp` and `cardioid-core` never call the OS. Windows code belongs in `cardioid-audio`, `cardioid-devices`, `cardioid-engine` and `cardioid-ui`.
- Binaries report errors with `anyhow` and name the file or device involved. Libraries return typed errors.
- Nothing accesses the network by default, and there is no telemetry.
- Every DSP module ships with tests of its frequency response or levels.
- Architectural decisions are recorded in `docs/adr/NNNN-title.md`.

## Real-time safety

The audio thread has a few milliseconds per block, and missing one is audible. Code that runs on it, including every `process()` in `cardioid-dsp`, must not:

- allocate or free memory. Allocate during setup, and remember that dropping a `Vec`, `Box` or `String` frees it, and that `push` and `format!` can allocate.
- lock, wait or block. That rules out `Mutex`, `RwLock`, channels that can block, and sleeping.
- make system calls other than the audio API's own, which includes files, the console and logging.
- panic. Check sizes during setup rather than indexing blindly in `process()`.
- do work that depends on anything but the block size.

Parameters reach the audio thread through lock-free queues or atomics, and meters leave it through atomics.

## Test fixtures

`tests/fixtures/` holds short WAV files that every crate can use. Add only your own recordings or CC0 audio, keep each under 1 MB, and list it here:

| File | Content | Source |
|------|---------|--------|
| `noise.wav` | 2 s of white noise at -40 dBFS RMS, 48 kHz mono 16-bit | Generated with a fixed seed |
````

`README.md` line 5, replace with:
```markdown
**Status:** early development. The workspace and an offline WAV harness exist; audio processing doesn't yet.
```

`README.md`, insert before `## Planning`:
````markdown
## Development

See [CONTRIBUTING.md](CONTRIBUTING.md). To run a WAV file through the chain, which passes audio through unchanged for now:

```sh
cargo run -p cardioid-cli -- process in.wav out.wav
```
````

`CLAUDE.md` line 10: change `## Stack (planned)` to `## Stack`.

`CLAUDE.md` line 17, replace with:
```markdown
- Every DSP module ships with response/level tests. Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` before committing. Conventions: `CONTRIBUTING.md`.
```

- **MIRROR**: `CLAUDE.md:13-17`. CONTRIBUTING must not contradict it.
- **IMPORTS**: None.
- **GOTCHA**: The old clippy command skipped test code; CI doesn't.
- **VALIDATE**: The README command works with `tests/fixtures/noise.wav` as input.

### Task 9: Voice fixture (owner)

- **ACTION**: The owner records `tests/fixtures/voice.wav`. An agent can't do this step. Everything else, including CI, works without it.
- **IMPLEMENT**: Record 5 to 8 seconds on the AM8: a normal sentence, a pause of about a second, a quiet phrase, then a loud one. Phase 2 uses the pause to test the gate and the level changes to test the compressor. Save as 48 kHz mono 16-bit PCM WAV, then add this row to the table in `CONTRIBUTING.md`:

```markdown
| `voice.wav` | Normal, quiet and loud speech with a pause, 48 kHz mono 16-bit | Recorded by the owner on a FIFINE AM8 |
```

- **MIRROR**: Tests.
- **IMPORTS**: None.
- **GOTCHA**: The recording stays in git history. The repo is private today, but the voice becomes public if the repo does. Say nothing personal, or use a CC0 clip instead.
- **VALIDATE**: `cargo test -p cardioid-cli round_trips_fixtures` passes; it picks up every `.wav` in the folder.

### Task 10: Confirm on GitHub and close the phase

- **ACTION**: With the owner's go-ahead, commit, push the branch and open a pull request.
- **IMPLEMENT**: When all three jobs are green and `voice.wav` is in, set Phase 1 to `complete` in the PRD table (line 278).
- **MIRROR**: `CLAUDE.md:6`.
- **IMPORTS**: None.
- **GOTCHA**: CI runs for pull requests and for pushes to `main`, so pushing the branch alone starts nothing.
- **VALIDATE**: `test (windows-latest, …)`, `test (ubuntu-latest, …)` and `deny` pass on the pull request.

---

## Testing Strategy

| Test | Input | Expected output | Edge case? |
|---|---|---|---|
| `round_trips_every_16_bit_value` | All 65,536 values, stereo | Same format and samples | Full-scale negative |
| `round_trips_24_bit_values` | Every 251st value, plus -1, 0, 1 and both ends | Same | Limit of `f32` precision |
| `round_trips_float_values_unclipped` | -0.0, 2.5, subnormal, infinity, NaN | Same bits | Yes |
| `round_trips_empty_file` | Header, no samples | Same | Yes |
| `round_trips_fixtures` | Every WAV in `tests/fixtures` | Same; fails if the folder has none | No |
| `rejects_32_bit_integer_input` | 32-bit integer WAV | Error, no output file | Yes |
| `rejects_input_that_is_not_wav` | Text file | Error, no output file | Yes |
| `refuses_to_overwrite_its_input` | Same path twice | Error, input unchanged | Yes |
| `preset_must_exist_and_warns_that_it_is_unused` | Missing preset, then an empty one | Error, then success with a warning | Yes |

"Bit-exact" means the format and every sample. The file bytes also match for a plain WAV such as `noise.wav`, but extra metadata chunks aren't copied.

### Edge Cases Checklist

- [x] Empty input
- [x] Invalid input types
- [x] Missing file, missing output folder, truncated file (checked by hand)
- [ ] Very large input: the file is held in memory, noted in `wav.rs`
- N/A: concurrent access, network

---

## Validation Commands

Everything except cargo-deny finishes in seconds.

### Static analysis
```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
```
EXPECT: Exit code 0, no output from `fmt`

### Tests
```bash
cargo test --workspace --locked
```
EXPECT: 9 passed, 0 failed

### Linux CI package set
```bash
cargo clippy -p cardioid-dsp -p cardioid-core -p cardioid-cli --all-targets --locked -- -D warnings
cargo test -p cardioid-dsp -p cardioid-core -p cardioid-cli --locked
```
EXPECT: Same result

### Licenses and advisories
```bash
cargo install --locked cargo-deny --version 0.21.0   # once; compiles for a few minutes
cargo deny --all-features check
```
EXPECT: `advisories ok, bans ok, licenses ok, sources ok`. This downloads the advisory database. Installing it locally is optional, because CI runs the same check.

### Manual validation
```bash
cargo run -q -p cardioid-cli -- process tests/fixtures/noise.wav target/out.wav
cmp tests/fixtures/noise.wav target/out.wav
```
- [ ] `cmp` prints nothing: the files are identical
- [ ] `target/out.wav` plays as quiet noise

---

## Acceptance Criteria

- [ ] All seven crates compile on Windows; dsp, core and cli also compile on Linux
- [ ] CI is green on both systems, including `deny`
- [ ] `cardioid-cli process` round-trips a WAV bit-exactly
- [ ] `voice.wav` and `noise.wav` are in `tests/fixtures/` and listed in CONTRIBUTING
- [ ] CONTRIBUTING contains the real-time safety rules
- [ ] The PRD table shows Phase 1 as `complete`

## Risks

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| CI fails in a way that can't be seen locally | M | L | Commands were run locally with the same flags; fix on the pull request |
| A new advisory turns `deny` red without a code change | M | L | Update the crate, or add an `ignore` entry with a reason |
| `voice.wav` holds up the phase | M | L | Only Phase 2 listening tests need it; phases 3 and 4 can start without it |
| Phase 3 needs a newer Rust than 1.92 | M | L | Bump both version fields together, as described in CONTRIBUTING |

## Notes

### Verified and not verified

Verified on Windows 11 with Rust 1.92.0:

- `fmt`, `clippy` and all nine tests pass, and all nine fail before Task 5.
- The tests catch three planted bugs: wrong scale factor, truncating instead of rounding, and a missing overwrite guard.
- cargo-deny 0.21.0 passes, and fails when a needed license is removed or `private.ignore` is off.
- The workflow file is valid YAML.
- The code blocks in this document, extracted into an empty folder, pass the format, lint, test and license checks.

Not verified:

- Nothing has run on Linux or on GitHub Actions.
- The CI action bundles cargo-deny 0.22.2, a newer version than the one tested.

Dependency versions tested: `anyhow` 1.0.105, `clap` 4.6.10, `hound` 3.5.1.

### For later phases

- **Phase 2** runs its chain at the marked comment in `main.rs`. Samples there are interleaved, so handle or reject stereo input.
- **Phase 4's** driver spike touches no code in this workspace and can start today. The PRD calls it the biggest unknown (line 354).
- **Rust version:** 1.92.0 is what the owner had installed. The newest stable was 1.101.0 on 2026-12-24.

### Open question that doesn't block this phase

**Project license** (PRD line 65). Until it is decided, the crates stay unpublished and unlicensed. Decide before making the repo public or accepting contributions. The current allowlist works with MIT/Apache-2.0 and with GPL-3.0.
