# Plan: Phase 2, DSP Core

## Summary

Build the whole v1 processing chain (all modules except noise suppression) in `cardioid-dsp`, let `cardioid-core` read presets from TOML, and make `cardioid-cli process --preset` run a WAV file through the chain. Settings change without clicks, `process()` never allocates or locks, and a 10 ms block takes about 0.3% of real time at most.

Every file below was built, tested and measured in a scratch workspace on Windows before this plan was written. **Copy the code blocks as they are.** See [Verified and not verified](#verified-and-not-verified).

## Please review first

These choices go beyond the PRD or differ from it. Tasks 4, 8 and 12 write them into the repo, so change them here first if you disagree.

| # | Choice | Why |
|---|---|---|
| 1 | **New license in the allowlist: MPL-2.0**, for the `triple_buffer` crate | It hands settings to the audio thread. MPL-2.0 covers only changes to that crate's own files, so it fits both project licenses you are considering |
| 2 | **Filters crossfade** between old and new settings. The PRD says to interpolate coefficients | The PRD's version was built first, and it clicked: kinks of 1.4 to 3.0% of the signal, against 0.03% with the crossfade |
| 3 | **No `prepare(sample_rate, max_block)`** in the `Processor` trait | Constructors take the sample rate, and no module needs a maximum block size. An unprepared module can't exist |
| 4 | **The limiter ignores every bypass**, including the global one, and its ceiling is fixed at -1 dBFS | The PRD calls it "always-on". True-peak detection is optional there, and is left out |
| 5 | **Reading presets starts now**, in `cardioid-core`. Saving them stays in Phase 5 | The success signal of this phase needs a preset file. The format carries `schema = 1` from the start |
| 6 | **CI gets a coverage job** that requires 80% | NFR-08 asks for it, and this is the first phase with code to measure |

## User Story

As the developer of Cardioid, I want a processing chain that I can prove correct on WAV files, so that the live engine (Phase 5) and the UI (Phase 8) build on sound that already works.

## Problem → Solution

`cardioid-dsp` is empty and `--preset` only prints a warning → a tested chain that turns a quiet, uneven recording into a level one with a single command.

## Metadata

- **Complexity**: Large (31 files, about 1250 lines of Rust plus about 1060 of tests and benchmarks)
- **Source PRD**: `.claude/PRPs/prds/cardioid.prd.md`
- **PRD Phase**: 2, DSP Core (lines 297-302)
- **Estimated Files**: 31 (18 new, 13 updated)

---

## UX Design

The only interface is still the developer command.

### Before

```
cardioid-cli process in.wav out.wav --preset x.toml
warning: presets are not applied yet, output is unprocessed
```

### After

```
cardioid-cli process in.wav out.wav --preset tests/fixtures/dynamic-mic.toml
(no output: out.wav is processed, as long as the input, and lines up with it)
```

### Interaction Changes

| Touchpoint | Before | After |
|---|---|---|
| No `--preset` | Bit-exact copy | Unchanged |
| `--preset` with a valid file | Warning, copy | Audio runs through the chain |
| Typo in the preset | Not noticed | Error with the line and the allowed names |
| Value out of range | Not noticed | `trim.gain_db is 99, but must be from -12 to 30` |
| Newer preset format | Not noticed | `schema 2 is not supported, this version reads schema 1` |
| Stereo input with a preset | Copy | Error: the chain is mono (FR-03). Without a preset, stereo still works |

---

## How it works

```
                 control thread                         audio thread
  ChainHandle::set_params ── validate ── triple buffer ──> Chain::process(block)
  ChainHandle::meters <─────────────── atomics ─────────── │
                                                           ▼
  remove NaN, limit to +18 dBFS → input meter → trim → high-pass → gate → equalizer
      → compressor → output gain → limiter → output meter
```

| Topic | Design | Rejected alternative |
|---|---|---|
| Settings to the audio thread | One complete `ChainParams` through a triple buffer. The newest wins | A queue (`rtrb`): it fills up while no audio runs, and the audio thread would have to free old settings |
| Validation | On the control side, in `Chain::new` and `set_params`. The audio thread trusts what it gets | Clamping inside each module, which hides mistakes |
| Gain changes | 20 ms straight ramp per sample | One-pole smoothing, which never quite arrives |
| Filter changes | Two filter sets and a 20 ms S-curve crossfade | Interpolated coefficients (they click) and a straight fade (it lets the new filter's ringing through) |
| Bypass | The module keeps running, but fades to a neutral gain or filter | Crossfading with a dry copy: extra buffers, and stale levels when it comes back |
| Filter precision | `f64`, transposed direct form II | `f32`: too coarse for 20 Hz filters at 48 kHz |
| Limiter | Needed gain → moving minimum → release → moving average, on audio delayed by 47 samples (0.98 ms) | Plain fast attack, which overshoots or distorts |
| Broken input | NaN and infinity become 0 at the entrance, and the rest is limited to +18 dBFS | Checks in every module. One NaN would otherwise stay in a filter forever |

**Neutral means exact.** With everything off or bypassed, the output is the input delayed by `LATENCY`, bit for bit, as long as it stays below the ceiling.

---

## Mandatory Reading

| Priority | File | Lines | Why |
|---|---|---|---|
| P0 | `.claude/PRPs/prds/cardioid.prd.md` | 297-302 | Scope, tests and success signal of this phase |
| P0 | `CONTRIBUTING.md` | 23-41 | Conventions and the real-time rules that every `process()` follows |
| P0 | `CLAUDE.md` | all | Workflow and hard rules |
| P1 | `crates/cardioid-cli/src/main.rs` | 41-55 | Where the chain plugs in |
| P1 | `crates/cardioid-cli/tests/process.rs` | 1-70 | Test helpers that Task 11 reuses |
| P2 | `.claude/PRPs/prds/cardioid.prd.md` | 153-164, 178-186 | FR-03, 05, 07 to 09 and NFR-02, 05, 06, 08 |

## External Documentation

| Topic | Source | Key takeaway |
|---|---|---|
| Filter formulas | [W3C Audio EQ Cookbook](https://www.w3.org/TR/audio-eq-cookbook/) | Bell, shelf and pass filters from frequency, gain and Q |
| Limiter | [Signalsmith: Designing a limiter](https://signalsmith-audio.co.uk/writing/2022/limiter/) | A moving minimum followed by an average of the same length reaches the needed gain just in time |
| Settings handoff | [triple_buffer 9.0](https://docs.rs/triple_buffer/9.0) | `update()` fetches the newest value, `output_buffer()` borrows it. Neither waits |
| Allocation test | [assert_no_alloc 1.1](https://docs.rs/assert_no_alloc/1.1) | A test allocator that aborts when guarded code allocates or frees |
| Benchmarks | [criterion 0.8](https://docs.rs/criterion/0.8) | `-- --quick` gives a number in seconds |

```
KEY_INSIGHT: Low filters differ only in the last digits of their coefficients
APPLIES_TO: Task 4
GOTCHA: Interpolating coefficients makes most of the change happen in the last few steps, which clicks

KEY_INSIGHT: assert_no_alloc turns itself off in release builds by default
APPLIES_TO: Task 8
GOTCHA: Use default-features = false, or a release test run checks nothing

KEY_INSIGHT: cargo bench also runs the unit-test harness, which rejects criterion's flags
APPLIES_TO: Tasks 9 and 12
GOTCHA: Always pass --bench chain together with --quick

KEY_INSIGHT: The bits of -0.0 are larger than those of any positive float
APPLIES_TO: Task 8
GOTCHA: fetch_max on float bits needs abs() first. Without it, a reduction meter gets stuck at -0.0
```

---

## Patterns to Mirror

### NAMING_CONVENTION

Files are nouns, functions are verbs, and constants say what they limit. Doc comments explain why.

```rust
// SOURCE: crates/cardioid-cli/src/wav.rs:9-14
const MAX_INT_BITS: u16 = 24;

/// Reads a whole file as interleaved samples, with integer formats scaled to -1.0..1.0.
// shortcut: whole file in memory, stream in blocks if inputs grow past a few minutes
pub fn read(path: &Path) -> Result<(WavSpec, Vec<f32>)> {
    let mut reader =
```

### ERROR_HANDLING

Binaries use `anyhow` and name the file. Libraries return typed errors (`CONTRIBUTING.md:26`), here with `thiserror`.

```rust
// SOURCE: crates/cardioid-cli/src/main.rs:47-52
    ensure!(
        !is_same_file(input, output),
        "input and output are the same file: {}",
        input.display()
    );
    let (spec, samples) = wav::read(input)?;
```

### LOGGING_PATTERN

There is none, and this phase adds none. The CLI is silent on success, and the audio thread must never log (`CONTRIBUTING.md:37`).

### DATA_ACCESS

Samples are interleaved `f32`. The chain plugs in between `wav::read` and `wav::write`.

```rust
// SOURCE: crates/cardioid-cli/src/main.rs:52-54
    let (spec, samples) = wav::read(input)?;
    // PRD Phase 2 runs the DSP chain over `samples` here.
    wav::write(output, spec, &samples)
```

### TEST_STRUCTURE

Test names state the behavior. Every test has its own file names, and large comparisons use `assert!` so that a failure stays readable.

```rust
// SOURCE: crates/cardioid-cli/tests/process.rs:56-78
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
```

---

## Files to Change

| File | Action | Justification |
|---|---|---|
| `crates/cardioid-dsp/Cargo.toml`, `src/lib.rs` | UPDATE | Dependencies, `Processor` trait, exports |
| `crates/cardioid-dsp/src/params.rs` | CREATE | Every setting, default and range |
| `crates/cardioid-dsp/src/math.rs`, `ramp.rs`, `gain.rs` | CREATE | Conversions, click-free changes, trim and output |
| `crates/cardioid-dsp/src/biquad.rs` | CREATE | High-pass, equalizer and its curve |
| `crates/cardioid-dsp/src/gate.rs`, `compressor.rs`, `limiter.rs` | CREATE | The level-dependent modules |
| `crates/cardioid-dsp/src/meters.rs`, `chain.rs` | CREATE | Levels for display, fixed order, handoff between threads |
| `crates/cardioid-dsp/src/testing.rs` | CREATE | Shared helpers for unit tests |
| `crates/cardioid-dsp/tests/chain.rs`, `real_time.rs` | CREATE | Behavior of the whole chain, proof that it never allocates |
| `crates/cardioid-dsp/benches/chain.rs` | CREATE | Speed |
| `crates/cardioid-core/Cargo.toml`, `src/lib.rs` | UPDATE | Preset module |
| `crates/cardioid-core/src/preset.rs` | CREATE | TOML to `ChainParams` |
| `crates/cardioid-cli/Cargo.toml`, `src/main.rs`, `tests/process.rs` | UPDATE | Run the chain, end-to-end tests |
| `tests/fixtures/dynamic-mic.toml` | CREATE | Full preset for tests and listening |
| `docs/adr/0001-*.md`, `0002-*.md` | CREATE | Triple buffer, crossfade |
| `deny.toml`, `Cargo.lock`, `.github/workflows/ci.yml` | UPDATE | License, locked versions, benchmark and coverage |
| `CONTRIBUTING.md`, `README.md`, the PRD | UPDATE | Match what exists now |

## NOT Building

- Noise suppression (Phase 7) and any live audio (Phase 3)
- True-peak limiting and a configurable ceiling
- Saving, naming or listing presets, and the built-in ones (Phase 5)
- Reordering modules. The order is fixed by the PRD
- Meter output in the CLI. The meters exist for the engine and the UI
- Stereo processing. The internal format is mono (FR-03)

---

## Step-by-Step Tasks

Do them in order, with one commit per task. Before each commit, run the three gates:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

They pass after every task. When a task adds dependencies, the first `cargo` command updates `Cargo.lock`, which belongs in the same commit.

### Task 1: Start the branch

- **ACTION**: Branch from the merged Phase 1 and commit this plan with the PRD's new status.
- **IMPLEMENT**:

```bash
git fetch origin
git switch -c phase-2-dsp-core --no-track origin/main
git add .claude/PRPs
git commit -m "docs: add the Phase 2 plan"
```

- **MIRROR**: Commit style of Phase 1 (`feat(dsp): …`, `docs: …`).
- **IMPORTS**: None.
- **GOTCHA**: The checkout may still be on `phase-1-foundation`, with this plan uncommitted. `git switch` carries it over, because that branch and `origin/main` have the same content. In every task, add files by name: a Claude Code hook leaves empty files such as `PathBuf` or `f32` in the repo root, and they don't belong in a commit.
- **VALIDATE**: `git status --short --branch` shows `phase-2-dsp-core` and no modified files.

### Task 2: Settings

- **ACTION**: Define every setting with its default and range, and the trait that all modules share.
- **IMPLEMENT**:

**`crates/cardioid-dsp/Cargo.toml`** (replace)

```toml
[package]
name = "cardioid-dsp"
description = "Pure DSP modules and the fixed processing chain"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
publish.workspace = true

[dependencies]
serde = { version = "1.0", features = ["derive"] }
thiserror = "2.0"
```

**`crates/cardioid-dsp/src/lib.rs`** (replace)

```rust
//! Pure DSP modules and the fixed processing chain. No I/O, no OS calls.

// Task 8 removes this, when the chain uses everything
#![allow(dead_code)]

mod params;

pub use params::{
    Band, BandKind, ChainParams, CompressorParams, Detector, EqParams, GainParams, GateParams,
    HighPassParams, MAX_BANDS, ParamError, Slope,
};

/// A stage of the chain. Constructors do the setup, so both methods are safe on the audio thread.
pub trait Processor {
    /// Processes mono samples in place. Any block length works.
    fn process(&mut self, block: &mut [f32]);

    /// Forgets past audio and finishes pending parameter changes.
    fn reset(&mut self);
}
```

**`crates/cardioid-dsp/src/params.rs`** (create)

```rust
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
fn check(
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
```

- **MIRROR**: NAMING_CONVENTION, ERROR_HANDLING (typed errors in libraries).
- **IMPORTS**: `serde` (derive), `thiserror`.
- **GOTCHA**: `#[serde(default)]` on the struct takes missing fields from `Default`, where `enabled` is false. The extra `default = "enabled"` on that one field switches on a module that the preset mentions.
- **VALIDATE**: The three gates. `cargo test -p cardioid-dsp` runs 3 tests.
- **COMMIT**: `feat(dsp): add module settings with checked ranges`

### Task 3: Gain, ramps and test helpers

- **ACTION**: Add the conversions, the click-free ramp, the gain module and the helpers that later unit tests use.
- **IMPLEMENT**:

**`crates/cardioid-dsp/src/lib.rs`** (mods: all `mod` lines after this task)

```rust
mod gain;
mod math;
mod params;
mod ramp;
#[cfg(test)]
mod testing;
```

**`crates/cardioid-dsp/src/math.rs`** (create)

```rust
//! Conversions shared by the modules.

pub fn db_to_gain(db: f32) -> f32 {
    (db * (std::f32::consts::LN_10 / 20.0)).exp()
}

pub fn gain_to_db(gain: f32) -> f32 {
    20.0 * gain.log10()
}

/// Per-sample factor of a one-pole follower that covers 63% of a step in `milliseconds`.
pub fn one_pole(milliseconds: f32, sample_rate: f32) -> f32 {
    -(-1000.0 / (milliseconds * sample_rate)).exp_m1()
}
```

**`crates/cardioid-dsp/src/ramp.rs`** (create)

```rust
//! Click-free parameter changes.

const FADE_SECONDS: f32 = 0.02;

/// Samples that a parameter change takes.
pub fn fade_length(sample_rate: f32) -> u32 {
    ((sample_rate * FADE_SECONDS) as u32).max(1)
}

/// A value that moves to a new target in a straight line instead of jumping.
pub struct Ramp {
    current: f32,
    target: f32,
    step: f32,
    remaining: u32,
    length: u32,
}

impl Ramp {
    pub fn new(sample_rate: f32, value: f32) -> Self {
        Self {
            current: value,
            target: value,
            step: 0.0,
            remaining: 0,
            length: fade_length(sample_rate),
        }
    }

    pub fn set(&mut self, target: f32) {
        if target != self.target {
            self.step = (target - self.current) / self.length as f32;
            self.target = target;
            self.remaining = self.length;
        }
    }

    /// The value for the next sample.
    pub fn advance(&mut self) -> f32 {
        match self.remaining {
            0 => {}
            1 => self.finish(),
            _ => {
                self.current += self.step;
                self.remaining -= 1;
            }
        }
        self.current
    }

    pub fn finish(&mut self) {
        self.current = self.target;
        self.remaining = 0;
    }
}
```

**`crates/cardioid-dsp/src/gain.rs`** (create)

```rust
//! Plain gain, used for the input trim and the output level.

use crate::{Processor, math::db_to_gain, params::GainParams, ramp::Ramp};

pub struct Gain {
    gain: Ramp,
}

impl Gain {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            gain: Ramp::new(sample_rate, 1.0),
        }
    }

    pub fn set(&mut self, params: &GainParams, active: bool) {
        let gain = if active {
            db_to_gain(params.gain_db)
        } else {
            1.0
        };
        self.gain.set(gain);
    }
}

impl Processor for Gain {
    fn process(&mut self, block: &mut [f32]) {
        for sample in block {
            *sample *= self.gain.advance();
        }
    }

    fn reset(&mut self) {
        self.gain.finish();
    }
}
```

**`crates/cardioid-dsp/src/testing.rs`** (create)

```rust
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
```

- **MIRROR**: NAMING_CONVENTION.
- **IMPORTS**: Only `crate` items.
- **GOTCHA**: `Ramp::finish` sets the exact target. Adding up 960 small steps misses it slightly, and then a neutral chain would no longer be bit-exact.
- **VALIDATE**: The three gates. These files have no tests of their own: Task 8 checks levels, exactness and clicks through the chain.
- **COMMIT**: `feat(dsp): add gain with click-free ramps`

### Task 4: High-pass and equalizer

- **ACTION**: Add the filters, their curve for the UI, and the decision record.
- **IMPLEMENT**:

**`crates/cardioid-dsp/src/lib.rs`** (mods: all `mod` lines after this task)

```rust
mod biquad;
mod gain;
mod math;
mod params;
mod ramp;
#[cfg(test)]
mod testing;
```

**`crates/cardioid-dsp/src/biquad.rs`** (create)

```rust
//! Second-order filters for the high-pass and the equalizer.

use std::f64::consts::{FRAC_1_SQRT_2, TAU};

use crate::params::{Band, BandKind, EqParams, HighPassParams, Slope};
use crate::{Processor, ramp::fade_length};

/// `[b0, b1, b2, a1, a2]`, normalized so that `a0` is 1.
type Coefficients = [f64; 5];

const PASS_THROUGH: Coefficients = [1.0, 0.0, 0.0, 0.0, 0.0];

/// Filter memory below this is inaudible. Clearing it avoids slow subnormal arithmetic.
const SILENCE: f64 = 1e-20;

/// Up to `N` filters in series. Unused ones pass audio through.
///
/// New settings start in a second set of filters, and the output crossfades to it. Interpolating
/// the coefficients instead would click, because low filters change most in the last few steps.
pub struct Cascade<const N: usize> {
    target: [Coefficients; N],
    current: [Biquad; N],
    next: [Biquad; N],
    /// How far the output has moved from `current` to `next`. Zero when not fading.
    progress: f64,
    step: f64,
}

/// Transposed direct form II, in `f64` because low frequencies need the precision.
#[derive(Clone, Copy)]
struct Biquad {
    coefficients: Coefficients,
    memory: [f64; 2],
}

impl<const N: usize> Cascade<N> {
    pub fn new(sample_rate: f32) -> Self {
        let filters = [Biquad::new(PASS_THROUGH); N];
        Self {
            target: [PASS_THROUGH; N],
            current: filters,
            next: filters,
            progress: 0.0,
            step: 1.0 / f64::from(fade_length(sample_rate)),
        }
    }

    pub fn set(&mut self, sections: impl Iterator<Item = Coefficients>, active: bool) {
        self.target = [PASS_THROUGH; N];
        if active {
            for (target, section) in self.target.iter_mut().zip(sections) {
                *target = section;
            }
        }
    }

    /// Starts a fade if the target changed. A change during a fade waits for its end.
    fn update(&mut self) {
        if self.progress == 0.0 && self.current.map(|filter| filter.coefficients) != self.target {
            self.next = self.target.map(Biquad::new);
            self.progress = self.step;
        }
    }
}

impl<const N: usize> Processor for Cascade<N> {
    fn process(&mut self, block: &mut [f32]) {
        self.update();
        for sample in block {
            let input = f64::from(*sample);
            let mut output = run(&mut self.current, input);
            if self.progress > 0.0 {
                // The S-curve starts slowly, which hides the ringing of the still empty filters.
                let weight = self.progress * self.progress * (3.0 - 2.0 * self.progress);
                output += weight * (run(&mut self.next, input) - output);
                self.progress += self.step;
                if self.progress >= 1.0 {
                    self.current = self.next;
                    self.progress = 0.0;
                }
            }
            *sample = output as f32;
        }
        for filter in self.current.iter_mut().chain(&mut self.next) {
            filter.memory = filter
                .memory
                .map(|s| if s.abs() < SILENCE { 0.0 } else { s });
        }
    }

    fn reset(&mut self) {
        self.current = self.target.map(Biquad::new);
        self.progress = 0.0;
    }
}

fn run(filters: &mut [Biquad], input: f64) -> f64 {
    filters.iter_mut().fold(input, |x, filter| filter.run(x))
}

impl Biquad {
    fn new(coefficients: Coefficients) -> Self {
        Self {
            coefficients,
            memory: [0.0; 2],
        }
    }

    fn run(&mut self, x: f64) -> f64 {
        let [b0, b1, b2, a1, a2] = self.coefficients;
        let [s1, s2] = self.memory;
        let y = b0 * x + s1;
        self.memory = [b1 * x - a1 * y + s2, b2 * x - a2 * y];
        y
    }
}

impl HighPassParams {
    pub(crate) fn sections(&self, sample_rate: f32) -> impl Iterator<Item = Coefficients> {
        // Butterworth responses: maximally flat above the cutoff, -3 dB at it.
        let qs: &[f64] = match self.slope {
            Slope::Db12 => &[FRAC_1_SQRT_2],
            Slope::Db24 => &[0.541_196_100_146_197, 1.306_562_964_876_376_5],
        };
        let frequency = self.frequency_hz;
        qs.iter()
            .map(move |&q| design(BandKind::HighPass, frequency, q, 0.0, sample_rate))
    }
}

impl EqParams {
    pub(crate) fn sections(&self, sample_rate: f32) -> impl Iterator<Item = Coefficients> {
        self.bands.iter().map(move |band| {
            let &Band {
                kind,
                frequency_hz,
                gain_db,
                q,
            } = band;
            design(kind, frequency_hz, q.into(), gain_db.into(), sample_rate)
        })
    }

    /// Gain of all bands together at one frequency, for drawing the curve.
    pub fn response_db(&self, frequency_hz: f32, sample_rate: f32) -> f32 {
        response_db(self.sections(sample_rate), frequency_hz, sample_rate)
    }
}

pub fn response_db(
    sections: impl Iterator<Item = Coefficients>,
    frequency_hz: f32,
    sample_rate: f32,
) -> f32 {
    let w = TAU * f64::from(frequency_hz) / f64::from(sample_rate);
    let power = |c0: f64, c1: f64, c2: f64| {
        let real = c0 + c1 * w.cos() + c2 * (2.0 * w).cos();
        let imaginary = c1 * w.sin() + c2 * (2.0 * w).sin();
        real * real + imaginary * imaginary
    };
    let total: f64 = sections
        .map(|[b0, b1, b2, a1, a2]| 10.0 * (power(b0, b1, b2) / power(1.0, a1, a2)).log10())
        .sum();
    total as f32
}

/// Formulas from the W3C Audio EQ Cookbook: <https://www.w3.org/TR/audio-eq-cookbook/>
fn design(
    kind: BandKind,
    frequency_hz: f32,
    q: f64,
    gain_db: f64,
    sample_rate: f32,
) -> Coefficients {
    // Above half the sample rate the formulas give unstable filters.
    let w0 = TAU * (f64::from(frequency_hz) / f64::from(sample_rate)).min(0.49);
    let cos = w0.cos();
    let alpha = w0.sin() / (2.0 * q);
    let a = 10_f64.powf(gain_db / 40.0);
    let slope = 2.0 * a.sqrt() * alpha;
    let ([b0, b1, b2], [a0, a1, a2]) = match kind {
        BandKind::Bell => (
            [1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a],
            [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a],
        ),
        BandKind::LowShelf => (
            [
                a * ((a + 1.0) - (a - 1.0) * cos + slope),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                a * ((a + 1.0) - (a - 1.0) * cos - slope),
            ],
            [
                (a + 1.0) + (a - 1.0) * cos + slope,
                -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                (a + 1.0) + (a - 1.0) * cos - slope,
            ],
        ),
        BandKind::HighShelf => (
            [
                a * ((a + 1.0) + (a - 1.0) * cos + slope),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                a * ((a + 1.0) + (a - 1.0) * cos - slope),
            ],
            [
                (a + 1.0) - (a - 1.0) * cos + slope,
                2.0 * ((a - 1.0) - (a + 1.0) * cos),
                (a + 1.0) - (a - 1.0) * cos - slope,
            ],
        ),
        BandKind::LowPass => (
            [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        ),
        BandKind::HighPass => (
            [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        ),
    };
    [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Response, SAMPLE_RATE, assert_near, samples};

    const BUTTERWORTH_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;

    /// Log-spaced from 20 Hz to 20 kHz.
    fn frequencies() -> impl Iterator<Item = f32> {
        (0..=30).map(|i| 20.0 * 1000_f32.powf(i as f32 / 30.0))
    }

    fn band(kind: BandKind, frequency_hz: f32, gain_db: f32, q: f32) -> Band {
        Band {
            kind,
            frequency_hz,
            gain_db,
            q,
        }
    }

    fn cascade(bands: &[Band], sample_rate: f32) -> Cascade<8> {
        let mut cascade = Cascade::new(sample_rate);
        cascade.set(params(bands).sections(sample_rate), true);
        cascade
    }

    fn params(bands: &[Band]) -> EqParams {
        EqParams {
            enabled: true,
            bands: bands.to_vec(),
        }
    }

    fn response(bands: &[Band]) -> Response {
        Response::of(&mut cascade(bands, SAMPLE_RATE))
    }

    #[test]
    fn high_pass_matches_the_butterworth_formula() {
        for (slope, order) in [(Slope::Db12, 2), (Slope::Db24, 4)] {
            for cutoff in [60.0, 80.0, 200.0] {
                let params = HighPassParams {
                    enabled: true,
                    frequency_hz: cutoff,
                    slope,
                };
                let mut cascade = Cascade::<2>::new(SAMPLE_RATE);
                cascade.set(params.sections(SAMPLE_RATE), true);
                let response = Response::of(&mut cascade);
                for frequency in frequencies() {
                    // The bilinear transform maps frequencies through this tangent.
                    let warp = |f: f32| (std::f32::consts::PI * f / SAMPLE_RATE).tan();
                    let ratio = warp(cutoff) / warp(frequency);
                    let expected = -10.0 * (1.0 + ratio.powi(2 * order)).log10();
                    assert_near(response.db(frequency), expected, 0.1);
                }
            }
        }
    }

    #[test]
    fn bands_have_their_textbook_gains() {
        use BandKind::*;
        // Kind and gain, then the expected gain at 20 Hz, at the band's 1 kHz, and at 20 kHz.
        for (kind, gain, low, center, high) in [
            (Bell, 12.0, 0.0, 12.0, 0.0),
            (Bell, -12.0, 0.0, -12.0, 0.0),
            (LowShelf, 12.0, 12.0, 6.0, 0.0),
            (LowShelf, -12.0, -12.0, -6.0, 0.0),
            (HighShelf, 12.0, 0.0, 6.0, 12.0),
            (HighShelf, -12.0, 0.0, -6.0, -12.0),
        ] {
            let response = response(&[band(kind, 1000.0, gain, BUTTERWORTH_Q)]);
            assert_near(response.db(20.0), low, 0.1);
            assert_near(response.db(1000.0), center, 0.1);
            assert_near(response.db(20_000.0), high, 0.1);
        }
    }

    #[test]
    fn pass_bands_cut_12_db_per_octave() {
        use BandKind::*;
        for (kind, passed, two_octaves_out) in
            [(LowPass, 20.0, 4000.0), (HighPass, 20_000.0, 250.0)]
        {
            let response = response(&[band(kind, 1000.0, 0.0, BUTTERWORTH_Q)]);
            assert_near(response.db(passed), 0.0, 0.1);
            assert_near(response.db(1000.0), -3.01, 0.1);
            assert_near(response.db(two_octaves_out), -24.0, 1.0);
        }
    }

    #[test]
    fn bell_width_follows_q() {
        // Q is the center frequency divided by the distance between the points at half the gain.
        let response = response(&[band(BandKind::Bell, 1000.0, 12.0, 2.0)]);
        let half_width = 1.0 / (2.0 * 2.0_f32);
        let middle = (1.0 + half_width * half_width).sqrt();
        assert_near(response.db(1000.0 * (middle - half_width)), 6.0, 0.1);
        assert_near(response.db(1000.0 * (middle + half_width)), 6.0, 0.1);
    }

    #[test]
    fn curve_matches_the_filters_with_every_band_in_use() {
        use BandKind::*;
        let bands = [
            band(HighPass, 30.0, 0.0, 0.7),
            band(LowShelf, 120.0, 4.0, 0.7),
            band(Bell, 300.0, -6.0, 1.5),
            band(Bell, 80.0, 18.0, 5.0),
            band(Bell, 2500.0, 5.0, 0.1),
            band(Bell, 4000.0, 18.0, 10.0),
            band(HighShelf, 9000.0, -18.0, 0.7),
            band(LowPass, 20_000.0, 0.0, 0.7),
        ];
        let response = response(&bands);
        for frequency in frequencies() {
            let curve = params(&bands).response_db(frequency, SAMPLE_RATE);
            assert_near(response.db(frequency), curve, 0.1);
        }
    }

    #[test]
    fn stays_stable_when_a_band_is_above_half_the_sample_rate() {
        let mut cascade = cascade(&[band(BandKind::Bell, 20_000.0, 18.0, 0.1)], 32_000.0);
        let mut block = vec![1.0; 32_000];
        cascade.process(&mut block);
        assert!(block.iter().all(|sample| sample.abs() < 100.0));
    }

    #[test]
    fn changes_during_a_fade_are_not_lost() {
        let mut changed = cascade(&[band(BandKind::Bell, 500.0, 6.0, 1.0)], SAMPLE_RATE);
        changed.process(&mut [0.0; 100]);
        let last = [band(BandKind::Bell, 2000.0, -6.0, 1.0)];
        changed.set(params(&last).sections(SAMPLE_RATE), true);
        for _ in 0..samples(100.0) / 100 {
            changed.process(&mut [0.0; 100]);
        }
        let mut fresh = cascade(&last, SAMPLE_RATE);
        fresh.reset();
        let (mut a, mut b) = ([0.5; 480], [0.5; 480]);
        changed.process(&mut a);
        fresh.process(&mut b);
        assert_eq!(a, b);
    }

    #[test]
    fn memory_reaches_zero_in_silence() {
        let mut cascade = cascade(&[band(BandKind::Bell, 100.0, 6.0, 1.0)], SAMPLE_RATE);
        cascade.process(&mut [1.0; 480]);
        for _ in 0..100 {
            cascade.process(&mut [0.0; 480]);
        }
        assert_eq!(cascade.current[0].memory, [0.0, 0.0]);
    }
}
```

**`docs/adr/0002-crossfade-between-filter-settings.md`** (create)

```markdown
# 2. Crossfade between filter settings instead of interpolating coefficients

Status: accepted

## Context

The PRD planned to interpolate filter coefficients so that equalizer changes don't click. A prototype clicked anyway. The response of a low filter depends on tiny differences between its coefficients, so most of the change happens in the last few steps.

Measured with a 100 Hz tone, as the largest kink relative to the tone's peak. The tone itself has 0.02%.

| Change | Interpolated | Crossfaded |
|---|---|---|
| Bell +18 dB, Q 10, moved from 100 Hz to 5 kHz | 3.0% | 0.03% |
| Bell +18 dB, Q 1, at 100 Hz, switched off | 1.9% | 0.02% |
| High-pass 200 Hz, 12 dB, switched off | 1.4% | 0.02% |
| High shelf +18 dB, Q 10, at 10 kHz, switched on | 0.6% | 0.8% |

## Decision

New settings start in a second set of filters, and the output crossfades to it over 20 ms. A change that arrives during a fade waits for its end.

The fade follows an S-curve. New filters start empty and ring briefly, and a straight fade lets that through: the high shelf in the table then reaches 8.4%.

## Consequences

- The output is always a mix of two stable filters, so it can't overshoot during a change.
- Filters cost twice as much while fading, which made whole blocks 20 to 40% slower in benchmarks.
- High shelves with an extreme Q still tick faintly when switched on: 0.8% at 10 kHz and 2.8% at 20 kHz with a Q of 10. With a Q of 2 it is 0.05%.
```

In `.claude/PRPs/prds/cardioid.prd.md`, change these two phrases:

FR-07 (line 159):

```diff
- (no clicks: smoothed gains, coefficient interpolation
+ (no clicks: smoothed gains, crossfaded filters
```

Phase 2 scope (line 299):

```diff
- `Processor` trait (`prepare(sample_rate, max_block)`, `process(&mut [f32])`, `reset()`); biquad (RBJ cookbook, TDF-II) + coefficient interpolation
+ `Processor` trait (`process(&mut [f32])`, `reset()`; constructors take the sample rate, and any block size works); biquad (RBJ cookbook, TDF-II) + crossfades between settings
```

- **MIRROR**: NAMING_CONVENTION.
- **IMPORTS**: `std::f64::consts`, `crate::params`, `crate::ramp::fade_length`.
- **GOTCHA**: `update()` runs once per block, because comparing 40 coefficients for every sample is wasted work. Keep the S-curve: a straight fade makes a 10 kHz shelf with a Q of 10 tick ten times louder.
- **VALIDATE**: The three gates. The 8 new tests compare measured responses with the textbook values to within 0.1 dB, except for a 1 dB tolerance on the slope two octaves out. The PRD asks for 0.5 dB of the analytic value.
- **COMMIT**: `feat(dsp): add high-pass and equalizer`

### Task 5: Gate

- **ACTION**: Turn the signal down between phrases.
- **IMPLEMENT**:

**`crates/cardioid-dsp/src/lib.rs`** (mods: all `mod` lines after this task)

```rust
mod biquad;
mod gain;
mod gate;
mod math;
mod params;
mod ramp;
#[cfg(test)]
mod testing;
```

**`crates/cardioid-dsp/src/gate.rs`** (create)

```rust
//! Turns the signal down between phrases.

use crate::math::{db_to_gain, one_pole};
use crate::{Processor, params::GateParams, ramp::Ramp};

pub struct Gate {
    sample_rate: f32,
    open_level: f32,
    close_level: f32,
    closed_gain: f32,
    attack: f32,
    release: f32,
    hold: u32,
    /// Samples until an open gate closes. Zero means closed.
    hold_left: u32,
    gain: f32,
    /// 0 when switched off, 1 when on.
    amount: Ramp,
}

impl Gate {
    /// Passes audio through until [`Gate::set`] is called.
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            open_level: 0.0,
            close_level: 0.0,
            closed_gain: 1.0,
            attack: 1.0,
            release: 1.0,
            hold: 0,
            hold_left: 0,
            gain: 1.0,
            amount: Ramp::new(sample_rate, 0.0),
        }
    }

    pub fn set(&mut self, params: &GateParams, active: bool) {
        self.open_level = db_to_gain(params.threshold_db);
        self.close_level = db_to_gain(params.threshold_db - params.hysteresis_db);
        self.closed_gain = db_to_gain(-params.range_db);
        self.attack = one_pole(params.attack_ms, self.sample_rate);
        self.release = one_pole(params.release_ms, self.sample_rate);
        self.hold = (params.hold_ms / 1000.0 * self.sample_rate) as u32;
        self.amount.set(if active { 1.0 } else { 0.0 });
    }

    pub fn is_open(&self) -> bool {
        self.hold_left > 0
    }
}

impl Processor for Gate {
    fn process(&mut self, block: &mut [f32]) {
        for sample in block {
            let level = sample.abs();
            if level >= self.open_level || (self.is_open() && level >= self.close_level) {
                self.hold_left = self.hold;
            } else {
                self.hold_left = self.hold_left.saturating_sub(1);
            }
            let target = if self.is_open() {
                1.0
            } else {
                self.closed_gain
            };
            let speed = if target > self.gain {
                self.attack
            } else {
                self.release
            };
            self.gain += speed * (target - self.gain);
            *sample *= 1.0 + self.amount.advance() * (self.gain - 1.0);
        }
    }

    fn reset(&mut self) {
        self.hold_left = 0;
        self.gain = self.closed_gain;
        self.amount.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{SAMPLE_RATE, assert_near, samples};

    const PARAMS: GateParams = GateParams {
        enabled: true,
        threshold_db: -40.0,
        hysteresis_db: 6.0,
        range_db: 20.0,
        attack_ms: 2.0,
        hold_ms: 50.0,
        release_ms: 100.0,
    };

    fn gate() -> Gate {
        let mut gate = Gate::new(SAMPLE_RATE);
        gate.set(&PARAMS, true);
        gate.reset();
        gate
    }

    /// Feeds a constant level and returns the gain at the last sample.
    fn feed(gate: &mut Gate, level_db: f32, milliseconds: f32) -> f32 {
        let level = db_to_gain(level_db);
        let mut block = vec![level; samples(milliseconds)];
        gate.process(&mut block);
        block.last().unwrap() / level
    }

    #[test]
    fn turns_quiet_signals_down_by_the_range() {
        assert_near(feed(&mut gate(), -41.0, 500.0), 0.1, 0.001);
        assert_near(feed(&mut gate(), -39.0, 500.0), 1.0, 0.001);
    }

    #[test]
    fn opens_within_the_attack_time() {
        // One time constant covers 63% of the way from 0.1 to 1.
        assert_near(feed(&mut gate(), -20.0, PARAMS.attack_ms), 0.67, 0.01);
    }

    #[test]
    fn closes_after_hold_and_release() {
        let mut gate = gate();
        feed(&mut gate, -20.0, 100.0);
        assert_near(feed(&mut gate, -60.0, PARAMS.hold_ms - 1.0), 1.0, 0.001);
        assert!(gate.is_open());
        feed(&mut gate, -60.0, 1.0);
        assert!(!gate.is_open());
        // One time constant covers 63% of the way from 1 to 0.1.
        assert_near(feed(&mut gate, -60.0, PARAMS.release_ms), 0.43, 0.01);
    }

    #[test]
    fn hysteresis_keeps_an_open_gate_open() {
        let mut gate = gate();
        assert_near(feed(&mut gate, -45.0, 500.0), 0.1, 0.001);
        feed(&mut gate, -39.0, 100.0);
        assert_near(feed(&mut gate, -45.0, 500.0), 1.0, 0.001);
        assert_near(feed(&mut gate, -47.0, 2000.0), 0.1, 0.001);
    }
}
```

- **MIRROR**: Structure of `gain.rs`: `new`, `set(params, active)`, `Processor`.
- **IMPORTS**: `crate::math`, `crate::ramp::Ramp`.
- **GOTCHA**: The gate looks at single samples, so every zero crossing of a voice is "quiet". The hold time bridges them, which is why it can't go below 10 ms.
- **VALIDATE**: The three gates, with 4 new tests for level, timing and hysteresis.
- **COMMIT**: `feat(dsp): add gate`

### Task 6: Compressor

- **ACTION**: Even out loud and quiet speech.
- **IMPLEMENT**:

**`crates/cardioid-dsp/src/lib.rs`** (mods: all `mod` lines after this task)

```rust
mod biquad;
mod compressor;
mod gain;
mod gate;
mod math;
mod params;
mod ramp;
#[cfg(test)]
mod testing;
```

**`crates/cardioid-dsp/src/compressor.rs`** (create)

```rust
//! Evens out loud and quiet speech.

use crate::math::{db_to_gain, one_pole};
use crate::params::{CompressorParams, Detector};
use crate::{Processor, ramp::Ramp};

const RMS_WINDOW_MS: f32 = 10.0;

/// -120 dB, added to the measured power so that silence has a logarithm.
const POWER_FLOOR: f32 = 1e-12;

/// Reductions below this are inaudible. Clearing them avoids slow subnormal arithmetic.
const NO_REDUCTION_DB: f32 = 1e-6;

/// Feed-forward: the input level alone decides the reduction, which attack and release smooth.
pub struct Compressor {
    sample_rate: f32,
    curve: Curve,
    detector: f32,
    attack: f32,
    release: f32,
    power: f32,
    reduction_db: f32,
    peak_reduction_db: f32,
    /// 0 when switched off, 1 when on.
    amount: Ramp,
    makeup_db: Ramp,
}

/// How much reduction each input level gets.
struct Curve {
    threshold_db: f32,
    knee_db: f32,
    /// 0 for no compression, 1 for limiting.
    slope: f32,
}

impl Curve {
    fn new(params: &CompressorParams) -> Self {
        Self {
            threshold_db: params.threshold_db,
            knee_db: params.knee_db,
            slope: 1.0 - 1.0 / params.ratio,
        }
    }

    fn reduction_db(&self, level_db: f32) -> f32 {
        let over = level_db - self.threshold_db;
        let half_knee = self.knee_db / 2.0;
        if over <= -half_knee {
            0.0
        } else if over < half_knee {
            self.slope * (over + half_knee).powi(2) / (2.0 * self.knee_db)
        } else {
            self.slope * over
        }
    }
}

impl Compressor {
    /// Passes audio through until [`Compressor::set`] is called.
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            curve: Curve::new(&CompressorParams::default()),
            detector: 1.0,
            attack: 1.0,
            release: 1.0,
            power: 0.0,
            reduction_db: 0.0,
            peak_reduction_db: 0.0,
            amount: Ramp::new(sample_rate, 0.0),
            makeup_db: Ramp::new(sample_rate, 0.0),
        }
    }

    pub fn set(&mut self, params: &CompressorParams, active: bool) {
        self.curve = Curve::new(params);
        self.detector = match params.detector {
            Detector::Peak => 1.0,
            Detector::Rms => one_pole(RMS_WINDOW_MS, self.sample_rate),
        };
        self.attack = one_pole(params.attack_ms, self.sample_rate);
        self.release = one_pole(params.release_ms, self.sample_rate);
        let auto_makeup_db = if params.auto_makeup {
            -params.threshold_db * self.curve.slope / 2.0
        } else {
            0.0
        };
        let makeup_db = params.makeup_db + auto_makeup_db;
        self.amount.set(if active { 1.0 } else { 0.0 });
        self.makeup_db.set(if active { makeup_db } else { 0.0 });
    }

    /// Largest reduction in the last block, without makeup gain.
    pub fn peak_reduction_db(&self) -> f32 {
        self.peak_reduction_db
    }
}

impl Processor for Compressor {
    fn process(&mut self, block: &mut [f32]) {
        self.peak_reduction_db = 0.0;
        for sample in block {
            let power = *sample * *sample + POWER_FLOOR;
            self.power += self.detector * (power - self.power);
            let target = self.curve.reduction_db(10.0 * self.power.log10());
            let speed = if target > self.reduction_db {
                self.attack
            } else {
                self.release
            };
            self.reduction_db += speed * (target - self.reduction_db);

            let reduction_db = self.amount.advance() * self.reduction_db;
            self.peak_reduction_db = self.peak_reduction_db.max(reduction_db);
            *sample *= db_to_gain(self.makeup_db.advance() - reduction_db);
        }
        if self.reduction_db < NO_REDUCTION_DB {
            self.reduction_db = 0.0;
        }
    }

    fn reset(&mut self) {
        self.power = 0.0;
        self.reduction_db = 0.0;
        self.peak_reduction_db = 0.0;
        self.amount.finish();
        self.makeup_db.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::gain_to_db;
    use crate::testing::{SAMPLE_RATE, assert_near, samples, sine};

    const PARAMS: CompressorParams = CompressorParams {
        enabled: true,
        threshold_db: -20.0,
        ratio: 4.0,
        knee_db: 0.0,
        attack_ms: 10.0,
        release_ms: 100.0,
        detector: Detector::Peak,
        makeup_db: 0.0,
        auto_makeup: false,
    };

    fn compressor(params: &CompressorParams) -> Compressor {
        let mut compressor = Compressor::new(SAMPLE_RATE);
        compressor.set(params, true);
        compressor.reset();
        compressor
    }

    /// Feeds a constant level and returns the output level at the last sample.
    fn feed(compressor: &mut Compressor, level_db: f32, milliseconds: f32) -> f32 {
        let mut block = vec![db_to_gain(level_db); samples(milliseconds)];
        compressor.process(&mut block);
        gain_to_db(*block.last().unwrap())
    }

    #[test]
    fn follows_the_static_curve() {
        for (knee_db, input_db, expected_db) in [
            (0.0, -40.0, -40.0),
            (0.0, -20.0, -20.0),
            (0.0, -8.0, -17.0),
            (0.0, 0.0, -15.0),
            // A 12 dB knee reaches from -26 to -14 dB. At its center, the reduction is
            // slope * knee / 8.
            (12.0, -26.0, -26.0),
            (12.0, -20.0, -21.125),
            (12.0, -14.0, -18.5),
            (12.0, 0.0, -15.0),
        ] {
            let mut compressor = compressor(&CompressorParams { knee_db, ..PARAMS });
            assert_near(feed(&mut compressor, input_db, 1000.0), expected_db, 0.05);
        }
    }

    #[test]
    fn attack_and_release_take_one_time_constant() {
        // 20 dB over the threshold means 15 dB of reduction, 63% of which is 9.48 dB.
        let mut compressor = compressor(&PARAMS);
        assert_near(feed(&mut compressor, 0.0, PARAMS.attack_ms), -9.48, 0.1);
        feed(&mut compressor, 0.0, 500.0);
        // The remaining 37% is 5.52 dB.
        assert_near(feed(&mut compressor, -30.0, PARAMS.release_ms), -35.52, 0.1);
    }

    #[test]
    fn rms_detector_measures_a_sine_3_db_below_its_peak() {
        let mut compressor = compressor(&CompressorParams {
            detector: Detector::Rms,
            ..PARAMS
        });
        compressor.process(&mut sine(1000.0, db_to_gain(-8.0), samples(1000.0)));
        // -11.01 dB is 8.99 dB over the threshold.
        assert_near(compressor.peak_reduction_db(), 0.75 * 8.99, 0.1);
    }

    #[test]
    fn adds_both_makeup_gains() {
        let mut compressor = compressor(&CompressorParams {
            makeup_db: 3.0,
            auto_makeup: true,
            ..PARAMS
        });
        // Auto makeup is half of the 15 dB that a full-scale signal would lose.
        assert_near(feed(&mut compressor, -40.0, 500.0), -40.0 + 3.0 + 7.5, 0.05);
    }

    #[test]
    fn reduction_reaches_zero_in_silence() {
        let mut compressor = compressor(&PARAMS);
        feed(&mut compressor, 0.0, 100.0);
        for _ in 0..1000 {
            compressor.process(&mut [0.0; 480]);
        }
        assert_eq!(compressor.reduction_db, 0.0);
    }
}
```

- **MIRROR**: Structure of `gate.rs`.
- **IMPORTS**: `crate::math`, `crate::params::{CompressorParams, Detector}`, `crate::ramp::Ramp`.
- **GOTCHA**: Attack and release smooth the reduction in dB, not the signal level. The times then mean the same at any loudness.
- **VALIDATE**: The three gates, with 5 new tests for the static curve, times, detector and makeup.
- **COMMIT**: `feat(dsp): add compressor`

### Task 7: Limiter

- **ACTION**: Keep every sample at or below -1 dBFS.
- **IMPLEMENT**:

**`crates/cardioid-dsp/src/lib.rs`** (mods: all `mod` lines after this task)

```rust
mod biquad;
mod compressor;
mod gain;
mod gate;
mod limiter;
mod math;
mod params;
mod ramp;
#[cfg(test)]
mod testing;
```

**`crates/cardioid-dsp/src/limiter.rs`** (create)

```rust
//! Keeps every sample at or below -1 dBFS.
//!
//! Each sample asks for the gain it needs. A moving minimum holds that gain for the whole window,
//! and a moving average rounds off its corners. The audio is delayed so that the average has
//! arrived at the needed gain when the peak does. See
//! <https://signalsmith-audio.co.uk/writing/2022/limiter/>.

use crate::Processor;
use crate::math::{gain_to_db, one_pole};

/// -1 dBFS.
const CEILING: f32 = 0.891_250_9;

/// 1 ms at 48 kHz.
const WINDOW: usize = 48;

const RELEASE_MS: f32 = 60.0;

const ONE: u32 = 1.0_f32.to_bits();

/// Samples by which the chain delays audio.
pub const LATENCY: usize = WINDOW - 1;

pub struct Limiter {
    release: f64,
    /// Ring buffers of the last `WINDOW` samples, which share `position`.
    audio: [f32; WINDOW],
    /// Bits of the gains. Positive floats sort like their bits, and an integer minimum is faster.
    needed: [u32; WINDOW],
    /// In `f64` because the recovery would stall just below 1 in `f32`.
    held: [f64; WINDOW],
    position: usize,
    /// Sum of `held`.
    sum: f64,
    lowest_gain: f32,
}

impl Limiter {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            release: one_pole(RELEASE_MS, sample_rate).into(),
            audio: [0.0; WINDOW],
            needed: [ONE; WINDOW],
            held: [1.0; WINDOW],
            position: 0,
            sum: WINDOW as f64,
            lowest_gain: 1.0,
        }
    }

    /// Largest reduction in the last block.
    pub fn peak_reduction_db(&self) -> f32 {
        -gain_to_db(self.lowest_gain)
    }
}

impl Processor for Limiter {
    fn process(&mut self, block: &mut [f32]) {
        self.lowest_gain = 1.0;
        for sample in block {
            let previous = self.position;
            let oldest = (previous + 2) % WINDOW;
            self.position = (previous + 1) % WINDOW;

            self.audio[self.position] = *sample;
            self.needed[self.position] = (CEILING / sample.abs().max(CEILING)).to_bits();
            let minimum = f32::from_bits(self.needed.iter().copied().fold(ONE, u32::min));
            let recovering = self.held[previous] + self.release * (1.0 - self.held[previous]);
            let held = recovering.min(minimum.into());

            self.sum += held - self.held[self.position];
            self.held[self.position] = held;
            let gain = (self.sum / WINDOW as f64) as f32;
            self.lowest_gain = self.lowest_gain.min(gain);
            // The clamp only removes rounding errors.
            *sample = (self.audio[oldest] * gain).clamp(-CEILING, CEILING);
        }
    }

    fn reset(&mut self) {
        self.audio = [0.0; WINDOW];
        self.needed = [ONE; WINDOW];
        self.held = [1.0; WINDOW];
        self.sum = WINDOW as f64;
        self.lowest_gain = 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{SAMPLE_RATE, assert_near, samples, sine};

    #[test]
    fn delays_quiet_audio_without_changing_it() {
        let input = sine(1000.0, 0.89, samples(100.0));
        let mut output = input.clone();
        Limiter::new(SAMPLE_RATE).process(&mut output);
        assert!(output[..LATENCY].iter().all(|&sample| sample == 0.0));
        assert!(output[LATENCY..] == input[..input.len() - LATENCY]);
    }

    #[test]
    fn gain_is_low_enough_before_the_clamp() {
        // Peaks of every height and spacing. The clamp would hide a gain that arrives late.
        let mut limiter = Limiter::new(SAMPLE_RATE);
        let mut state = 1_u32;
        for _ in 0..200_000 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let peak = if state >> 27 == 0 { 100.0 } else { 0.5 };
            let sample = peak * (state as f32 / u32::MAX as f32 * 2.0 - 1.0);
            limiter.process(&mut [sample]);
            let oldest = (limiter.position + 1) % WINDOW;
            let unclamped = limiter.audio[oldest] * limiter.lowest_gain;
            assert!(unclamped.abs() <= CEILING * 1.000_001, "{unclamped}");
        }
    }

    #[test]
    fn holds_a_loud_tone_at_the_ceiling() {
        let mut block = sine(1000.0, 4.0, samples(500.0));
        let mut limiter = Limiter::new(SAMPLE_RATE);
        limiter.process(&mut block);
        let peak = block[samples(100.0)..].iter().copied().fold(0.0, f32::max);
        assert_near(gain_to_db(peak), -1.0, 0.1);
        assert_near(limiter.peak_reduction_db(), gain_to_db(4.0) + 1.0, 0.1);
    }
}
```

- **MIRROR**: Structure of `gate.rs`, but without `set`, because nothing is configurable.
- **IMPORTS**: `crate::math`.
- **GOTCHA**: The running sum and the held gains must stay `f64`. In `f32` the gain stops just below 1, and quiet audio is never exact again. The test `bypass_restores_the_exact_input` in Task 8 catches this.
- **VALIDATE**: The three gates, with 3 new tests. One checks the gain before the final clamp, so the clamp can't hide a mistake.
- **COMMIT**: `feat(dsp): add look-ahead limiter`

### Task 8: Meters and chain

- **ACTION**: Connect the modules in their fixed order, with settings and meters crossing threads safely.
- **IMPLEMENT**:

**`crates/cardioid-dsp/Cargo.toml`** (replace)

```toml
[package]
name = "cardioid-dsp"
description = "Pure DSP modules and the fixed processing chain"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
publish.workspace = true

[dependencies]
serde = { version = "1.0", features = ["derive"] }
thiserror = "2.0"
triple_buffer = "9.0"

[dev-dependencies]
# Its default feature turns the check off in release builds
assert_no_alloc = { version = "1.1", default-features = false }
```

This is the final `lib.rs`. It drops the `allow(dead_code)`, because the chain now uses everything:

**`crates/cardioid-dsp/src/lib.rs`** (replace)

```rust
//! Pure DSP modules and the fixed processing chain. No I/O, no OS calls.
//!
//! [`Chain::new`] returns the chain for the audio thread and a [`ChainHandle`] for everyone else.

mod biquad;
mod chain;
mod compressor;
mod gain;
mod gate;
mod limiter;
mod math;
mod meters;
mod params;
mod ramp;
#[cfg(test)]
mod testing;

pub use chain::{Chain, ChainHandle};
pub use limiter::LATENCY;
pub use meters::MeterReadings;
pub use params::{
    Band, BandKind, ChainParams, CompressorParams, Detector, EqParams, GainParams, GateParams,
    HighPassParams, MAX_BANDS, ParamError, Slope,
};

/// A stage of the chain. Constructors do the setup, so both methods are safe on the audio thread.
pub trait Processor {
    /// Processes mono samples in place. Any block length works.
    fn process(&mut self, block: &mut [f32]);

    /// Forgets past audio and finishes pending parameter changes.
    fn reset(&mut self);
}
```

**`crates/cardioid-dsp/src/meters.rs`** (create)

```rust
//! Levels that the audio thread publishes for display.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use crate::math::{gain_to_db, one_pole};

const RMS_WINDOW_MS: f32 = 300.0;

/// Shown for silence, whose real level is minus infinity.
const FLOOR_DB: f32 = -120.0;

/// Peaks and reductions are the largest since the previous reading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeterReadings {
    /// Before the trim, so it shows what the microphone delivers.
    pub input_peak_db: f32,
    pub input_rms_db: f32,
    pub output_peak_db: f32,
    pub output_rms_db: f32,
    /// Only meaningful while the gate is on.
    pub gate_open: bool,
    pub compressor_reduction_db: f32,
    pub limiter_reduction_db: f32,
}

#[derive(Default)]
pub struct Meters {
    pub input: Level,
    pub output: Level,
    pub gate_open: AtomicBool,
    pub compressor_reduction_db: Peak,
    pub limiter_reduction_db: Peak,
}

#[derive(Default)]
pub struct Level {
    peak: Peak,
    rms: AtomicU32,
}

/// The largest non-negative `f32` since the last read, stored as bits.
#[derive(Default)]
pub struct Peak(AtomicU32);

impl Peak {
    /// Non-negative floats sort in the same order as their bits. `abs` turns -0.0, whose bits sort
    /// above everything else, into 0.0.
    pub fn raise(&self, value: f32) {
        self.0.fetch_max(value.abs().to_bits(), Relaxed);
    }

    fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0, Relaxed))
    }
}

impl Meters {
    pub fn read(&self) -> MeterReadings {
        let db = |gain| gain_to_db(gain).max(FLOOR_DB);
        MeterReadings {
            input_peak_db: db(self.input.peak.take()),
            input_rms_db: db(f32::from_bits(self.input.rms.load(Relaxed))),
            output_peak_db: db(self.output.peak.take()),
            output_rms_db: db(f32::from_bits(self.output.rms.load(Relaxed))),
            gate_open: self.gate_open.load(Relaxed),
            compressor_reduction_db: self.compressor_reduction_db.take(),
            limiter_reduction_db: self.limiter_reduction_db.take(),
        }
    }
}

/// The audio thread's side of a [`Level`].
pub struct LevelMeter {
    speed: f32,
    power: f32,
}

impl LevelMeter {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            speed: one_pole(RMS_WINDOW_MS, sample_rate),
            power: 0.0,
        }
    }

    pub fn measure(&mut self, block: &[f32], level: &Level) {
        let mut peak = 0.0_f32;
        for sample in block {
            peak = peak.max(sample.abs());
            self.power += self.speed * (sample * sample - self.power);
        }
        if self.power < f32::MIN_POSITIVE {
            self.power = 0.0;
        }
        level.peak.raise(peak);
        level.rms.store(self.power.sqrt().to_bits(), Relaxed);
    }

    pub fn reset(&mut self) {
        self.power = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peak_keeps_the_largest_value_until_read() {
        let peak = Peak::default();
        for value in [-0.0, 0.25, 0.5, 0.1] {
            peak.raise(value);
        }
        assert_eq!(peak.take(), 0.5);
        assert_eq!(peak.take(), 0.0);
    }
}
```

**`crates/cardioid-dsp/src/chain.rs`** (create)

```rust
//! The fixed processing chain and the handle that controls it.

use std::sync::{Arc, atomic::Ordering::Relaxed};

use triple_buffer::{Input, Output, triple_buffer};

use crate::meters::{LevelMeter, MeterReadings, Meters};
use crate::params::{ChainParams, MAX_BANDS, ParamError};
use crate::{Processor, biquad::Cascade, compressor::Compressor};
use crate::{gain::Gain, gate::Gate, limiter::Limiter};

/// +18 dBFS. Nothing real is louder, and bounded input keeps every later stage finite.
const MAX_INPUT: f32 = 8.0;

/// Trim, high-pass, gate, equalizer, compressor, output gain and limiter, for the audio thread.
/// Dropping it frees memory, so do that on another thread.
///
/// A module that is off still runs, but its gain or filter fades to neutral. Switching it is
/// therefore click-free, and it comes back with up-to-date levels.
pub struct Chain {
    params: Output<ChainParams>,
    meters: Arc<Meters>,
    sample_rate: f32,
    input_level: LevelMeter,
    trim: Gain,
    high_pass: Cascade<2>,
    gate: Gate,
    eq: Cascade<MAX_BANDS>,
    compressor: Compressor,
    output: Gain,
    limiter: Limiter,
    output_level: LevelMeter,
}

/// Controls a [`Chain`] from any other thread.
pub struct ChainHandle {
    params: Input<ChainParams>,
    meters: Arc<Meters>,
}

impl Chain {
    pub fn new(sample_rate: f32, params: ChainParams) -> Result<(Self, ChainHandle), ParamError> {
        params.validate()?;
        let (params_input, params_output) = triple_buffer(&params);
        let meters = Arc::new(Meters::default());
        let mut chain = Self {
            params: params_output,
            meters: Arc::clone(&meters),
            sample_rate,
            input_level: LevelMeter::new(sample_rate),
            trim: Gain::new(sample_rate),
            high_pass: Cascade::new(sample_rate),
            gate: Gate::new(sample_rate),
            eq: Cascade::new(sample_rate),
            compressor: Compressor::new(sample_rate),
            output: Gain::new(sample_rate),
            limiter: Limiter::new(sample_rate),
            output_level: LevelMeter::new(sample_rate),
        };
        chain.apply_params();
        chain.reset();
        let handle = ChainHandle {
            params: params_input,
            meters,
        };
        Ok((chain, handle))
    }

    fn apply_params(&mut self) {
        let params = self.params.output_buffer();
        let active = |enabled: bool| enabled && !params.bypass;

        self.trim.set(&params.trim, active(params.trim.enabled));
        self.high_pass.set(
            params.high_pass.sections(self.sample_rate),
            active(params.high_pass.enabled),
        );
        self.gate.set(&params.gate, active(params.gate.enabled));
        self.eq.set(
            params.eq.sections(self.sample_rate),
            active(params.eq.enabled),
        );
        self.compressor
            .set(&params.compressor, active(params.compressor.enabled));
        self.output
            .set(&params.output, active(params.output.enabled));
    }
}

impl Processor for Chain {
    fn process(&mut self, block: &mut [f32]) {
        if self.params.update() {
            self.apply_params();
        }
        for sample in &mut *block {
            // NaN or infinity would stay in the filters forever.
            *sample = if sample.is_finite() {
                sample.clamp(-MAX_INPUT, MAX_INPUT)
            } else {
                0.0
            };
        }
        self.input_level.measure(block, &self.meters.input);
        self.trim.process(block);
        self.high_pass.process(block);
        self.gate.process(block);
        self.eq.process(block);
        self.compressor.process(block);
        self.output.process(block);
        self.limiter.process(block);
        self.output_level.measure(block, &self.meters.output);

        self.meters.gate_open.store(self.gate.is_open(), Relaxed);
        self.meters
            .compressor_reduction_db
            .raise(self.compressor.peak_reduction_db());
        self.meters
            .limiter_reduction_db
            .raise(self.limiter.peak_reduction_db());
    }

    fn reset(&mut self) {
        self.input_level.reset();
        self.trim.reset();
        self.high_pass.reset();
        self.gate.reset();
        self.eq.reset();
        self.compressor.reset();
        self.output.reset();
        self.limiter.reset();
        self.output_level.reset();
    }
}

impl ChainHandle {
    /// Takes effect at the next block. The newest settings win if several arrive before that.
    pub fn set_params(&mut self, params: ChainParams) -> Result<(), ParamError> {
        params.validate()?;
        self.params.write(params);
        Ok(())
    }

    pub fn meters(&self) -> MeterReadings {
        self.meters.read()
    }
}
```

**`crates/cardioid-dsp/tests/chain.rs`** (create)

```rust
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
    let bypassed = ChainParams {
        bypass: true,
        ..everything_on()
    };
    for (a, b) in [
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
```

**`crates/cardioid-dsp/tests/real_time.rs`** (create)

```rust
//! Proves that the audio thread never touches the heap. The allocator aborts the test if it does.

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use cardioid_dsp::{Band, BandKind, Chain, ChainParams, EqParams, MAX_BANDS, Processor};

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

#[test]
fn processing_does_not_allocate() {
    let (mut chain, mut handle) = Chain::new(48_000.0, ChainParams::default()).unwrap();
    let mut block = [0.5; 480];
    for i in 0..100 {
        // New settings bring a new list of bands, and replace an old one.
        let band = Band {
            kind: BandKind::Bell,
            frequency_hz: 100.0 + i as f32,
            gain_db: 6.0,
            q: 1.0,
        };
        let params = ChainParams {
            eq: EqParams {
                enabled: true,
                bands: vec![band; i % MAX_BANDS + 1],
            },
            ..Default::default()
        };
        handle.set_params(params).unwrap();
        assert_no_alloc(|| chain.process(&mut block));
    }
    assert_no_alloc(|| chain.reset());
}
```

**`docs/adr/0001-parameters-through-a-triple-buffer.md`** (create)

```markdown
# 1. Send parameters to the audio thread through a triple buffer

Status: accepted

## Context

The control side changes settings at any time. The audio thread must pick them up without locking, waiting, allocating or freeing memory, and it needs only the newest settings. The PRD left the choice open between a queue and atomics.

## Decision

`ChainHandle::set_params` checks the settings and writes all of them to a triple buffer (the `triple_buffer` crate). The audio thread reads the newest version at the start of a block.

Meters go the other way through single atomics, because each value stands on its own.

## Consequences

- The newest settings always win, even if no audio runs for hours. A queue would fill up and reject them.
- Settings may contain a `Vec`. The audio thread only borrows it, and the control side frees it.
- Settings always arrive as a complete set, so the audio thread never sees half of a change.
- `triple_buffer` is licensed under MPL-2.0. That requires sharing changes to the crate itself, but puts no conditions on Cardioid's code. It works with MIT/Apache-2.0 and with GPL-3.0.
```

**`deny.toml`** (edit)

```diff
--- a/deny.toml
+++ b/deny.toml
@@ -1,5 +1,5 @@
 [licenses]
 # Add a license here only after checking its terms.
-allow = ["Apache-2.0", "MIT", "Unicode-3.0"]
+allow = ["Apache-2.0", "MIT", "MPL-2.0", "Unicode-3.0"]
 # Our own crates have no license until the owner picks one (PRD open question).
 private = { ignore = true }
```

- **MIRROR**: TEST_STRUCTURE.
- **IMPORTS**: `triple_buffer::{Input, Output, triple_buffer}`, `std::sync::atomic`.
- **GOTCHA**: The allocation test needs a file of its own, because a global allocator applies to the whole test program. When it fails, the program aborts without a normal test report.
- **VALIDATE**: The three gates. `cargo test -p cardioid-dsp` now runs 24 unit tests, 9 chain tests and 1 allocation test.
- **COMMIT**: `feat(dsp): add processing chain with lock-free settings and meters`

### Task 9: Benchmark

- **ACTION**: Measure the time per 10 ms block with every module on.
- **IMPLEMENT**:

**`crates/cardioid-dsp/Cargo.toml`** (replace)

```toml
[package]
name = "cardioid-dsp"
description = "Pure DSP modules and the fixed processing chain"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
publish.workspace = true

[dependencies]
serde = { version = "1.0", features = ["derive"] }
thiserror = "2.0"
triple_buffer = "9.0"

[dev-dependencies]
# Its default feature turns the check off in release builds
assert_no_alloc = { version = "1.1", default-features = false }
criterion = { version = "0.8", default-features = false, features = ["cargo_bench_support"] }

[[bench]]
name = "chain"
harness = false
```

**`crates/cardioid-dsp/benches/chain.rs`** (create)

```rust
//! Cost of one 10 ms block. Real time allows 10 ms for it.

use std::hint::black_box;

use cardioid_dsp::{
    Band, BandKind, Chain, ChainParams, CompressorParams, EqParams, GainParams, GateParams,
    HighPassParams, MAX_BANDS, Processor, Slope,
};
use criterion::{Criterion, criterion_group, criterion_main};

fn everything_on() -> ChainParams {
    let band = Band {
        kind: BandKind::Bell,
        frequency_hz: 1000.0,
        gain_db: 3.0,
        q: 1.0,
    };
    ChainParams {
        bypass: false,
        trim: GainParams {
            enabled: true,
            gain_db: 12.0,
        },
        high_pass: HighPassParams {
            enabled: true,
            slope: Slope::Db24,
            ..Default::default()
        },
        gate: GateParams {
            enabled: true,
            ..Default::default()
        },
        eq: EqParams {
            enabled: true,
            bands: vec![band; MAX_BANDS],
        },
        compressor: CompressorParams {
            enabled: true,
            ..Default::default()
        },
        output: GainParams {
            enabled: true,
            gain_db: 3.0,
        },
    }
}

fn benchmark(criterion: &mut Criterion) {
    let tone: Vec<f32> = (0..480).map(|n| 0.3 * (n as f32 * 0.131).sin()).collect();
    let silence = vec![0.0; 480];
    // Silence would reveal slow subnormal arithmetic. Constant changes keep the filters fading,
    // which is the most work a block can take.
    for (name, input, changing) in [
        ("tone", &tone, false),
        ("silence", &silence, false),
        ("changing settings", &tone, true),
    ] {
        let mut params = everything_on();
        let (mut chain, mut handle) = Chain::new(48_000.0, params.clone()).unwrap();
        for _ in 0..100 {
            chain.process(&mut tone.clone());
        }
        let mut block = input.clone();
        criterion.bench_function(name, |bencher| {
            bencher.iter(|| {
                if changing {
                    params.eq.bands[0].gain_db *= -1.0;
                    params.high_pass.frequency_hz = 260.0 - params.high_pass.frequency_hz;
                    handle.set_params(params.clone()).unwrap();
                }
                block.copy_from_slice(input);
                chain.process(black_box(&mut block));
            });
        });
    }
}

criterion_group!(benches, benchmark);
criterion_main!(benches);
```

- **MIRROR**: `everything_on()` in `tests/chain.rs`.
- **IMPORTS**: `criterion`, `std::hint::black_box`.
- **GOTCHA**: Criterion needs a C compiler for one small dependency (`alloca`). Windows with the MSVC build tools and GitHub's runners have one.
- **VALIDATE**: `cargo bench -p cardioid-dsp --bench chain -- --quick`. Reference on the owner's PC: 22 µs for a tone, 21 µs for silence, and 26 to 30 µs while settings change all the time. 100 µs would be 1% of real time.
- **COMMIT**: `perf(dsp): add chain benchmark`

### Task 10: Presets

- **ACTION**: Read `ChainParams` from a TOML file with clear errors.
- **IMPLEMENT**:

**`crates/cardioid-core/Cargo.toml`** (replace)

```toml
[package]
name = "cardioid-core"
description = "Settings, presets, device profiles and IPC protocol types"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
publish.workspace = true

[dependencies]
cardioid-dsp = { path = "../cardioid-dsp" }
serde = { version = "1.0", features = ["derive"] }
thiserror = "2.0"
toml = "1.2"
```

**`crates/cardioid-core/src/lib.rs`** (replace)

```rust
//! Settings, presets, device profiles and IPC protocol types. No OS calls.

pub mod preset;
```

**`crates/cardioid-core/src/preset.rs`** (create)

```rust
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
```

**`tests/fixtures/dynamic-mic.toml`** (create)

```toml
# Starting point for a quiet dynamic mic such as the FIFINE AM8. Sets every setting once.
schema = 1

[trim]
gain_db = 18.0

[high_pass]
frequency_hz = 80.0
slope = "24db"

[gate]
threshold_db = -40.0
hysteresis_db = 6.0
range_db = 30.0
attack_ms = 2.0
hold_ms = 200.0
release_ms = 150.0

[eq]
bands = [
    { kind = "bell", frequency_hz = 300.0, gain_db = -3.0, q = 1.0 },
    { kind = "bell", frequency_hz = 4000.0, gain_db = 3.0, q = 0.8 },
]

[compressor]
threshold_db = -24.0
ratio = 3.0
knee_db = 6.0
attack_ms = 10.0
release_ms = 120.0
detector = "rms"
makeup_db = 0.0
auto_makeup = true

[output]
gain_db = 0.0
```

- **MIRROR**: ERROR_HANDLING (typed errors in libraries).
- **IMPORTS**: `cardioid_dsp`, `serde`, `thiserror`, `toml`.
- **GOTCHA**: The file is parsed twice. The first pass reads only `schema`, so a newer format gets "schema 2 is not supported" and not a complaint about an unknown field.
- **VALIDATE**: The three gates, with 3 new tests in `cardioid-core`.
- **COMMIT**: `feat(core): read presets from TOML`

### Task 11: Run the chain in the CLI

- **ACTION**: Apply the preset, remove the chain's delay, and test the result end to end.
- **IMPLEMENT**:

**`crates/cardioid-cli/Cargo.toml`** (replace)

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
cardioid-core = { path = "../cardioid-core" }
cardioid-dsp = { path = "../cardioid-dsp" }
clap = { version = "4.6", features = ["derive"] }
hound = "3.5"
```

**`crates/cardioid-cli/src/main.rs`** (replace)

```rust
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
    ensure!(
        !is_same_file(input, output),
        "input and output are the same file: {}",
        input.display()
    );
    let (spec, mut samples) = wav::read(input)?;
    if let Some(params) = params {
        ensure!(
            spec.channels == 1,
            "{}: the chain is mono, but this file has {} channels",
            input.display(),
            spec.channels
        );
        run_chain(&mut samples, spec.sample_rate, params)?;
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
```

**`crates/cardioid-cli/tests/process.rs`** (replace)

```rust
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
```

- **MIRROR**: ERROR_HANDLING, DATA_ACCESS, TEST_STRUCTURE.
- **IMPORTS**: `cardioid_core::preset`, `cardioid_dsp::{Chain, ChainParams, LATENCY, Processor}`.
- **GOTCHA**: Keep the path without a preset free of the chain. The limiter alone would already change files that are louder than -1 dBFS and break the bit-exact round trip of Phase 1. The old test `preset_must_exist_and_warns_that_it_is_unused` goes away together with the warning it checked.
- **VALIDATE**: The three gates, with 11 tests in `cardioid-cli`. Then compare the two files by ear:

```bash
cargo run -p cardioid-cli -- process tests/fixtures/voice.wav target/voice-out.wav --preset tests/fixtures/dynamic-mic.toml
```

- **COMMIT**: `feat(cli): run WAV files through the chain`

### Task 12: CI and docs

- **ACTION**: Show the speed in CI, require coverage, and update the docs.
- **IMPLEMENT**:

**`.github/workflows/ci.yml`** (edit)

```diff
--- a/.github/workflows/ci.yml
+++ b/.github/workflows/ci.yml
@@ -28,4 +28,16 @@
       - run: cargo clippy ${{ matrix.packages }} --all-targets --locked -- -D warnings
       - run: cargo test ${{ matrix.packages }} --locked
+      # Only shows the numbers. One block may take 10 ms, and 100 µs is 1% of that
+      - run: cargo bench -p cardioid-dsp --bench chain --locked -- --quick
+
+  coverage:
+    runs-on: ubuntu-latest
+    steps:
+      - uses: actions/checkout@v7
+      - run: rustup toolchain install && rustup component add llvm-tools
+      - uses: taiki-e/install-action@v2
+        with:
+          tool: cargo-llvm-cov
+      - run: cargo llvm-cov -p cardioid-dsp -p cardioid-core --locked --fail-under-lines 80
 
   deny:
```

**`CONTRIBUTING.md`** (edit)

````diff
--- a/CONTRIBUTING.md
+++ b/CONTRIBUTING.md
@@ -17,5 +17,7 @@
 ```
 
-CI also runs `cargo deny check` for licenses and security advisories. If it rejects a new dependency's license, check the terms before adding the license to `deny.toml`.
+CI also requires tests to cover 80% of the lines in `cardioid-dsp` and `cardioid-core`, and runs `cargo deny check` for licenses and security advisories. If it rejects a new dependency's license, check the terms before adding the license to `deny.toml`.
+
+After changing DSP code, check its speed with `cargo bench -p cardioid-dsp --bench chain`. One block may take 10 ms, and should stay far below 100 µs.
 
 To move to a newer Rust, change `channel` in `rust-toolchain.toml` and `rust-version` in `Cargo.toml` together, and fix any new clippy findings in the same commit.
@@ -37,5 +39,5 @@
 - make system calls other than the audio API's own, which includes files, the console and logging.
 - panic. Check sizes during setup rather than indexing blindly in `process()`.
-- do work that depends on anything but the block size.
+- do work without a fixed limit. The most that a block can take may depend only on its size.
 
 Parameters reach the audio thread through lock-free queues or atomics, and meters leave it through atomics.
@@ -43,8 +45,9 @@
 ## Test fixtures
 
-`tests/fixtures/` holds short WAV files that every crate can use. Add only your own recordings or CC0 audio, keep each under 1.5 MB, and list it here:
+`tests/fixtures/` holds files that every crate can use. For audio, add only your own recordings or CC0 clips, keep each under 1.5 MB, and list it here:
 
 | File | Content | Source |
 |------|---------|--------|
 | `noise.wav` | 2 s of white noise at -40 dBFS RMS, 48 kHz mono 16-bit | Generated with a fixed seed |
+| `dynamic-mic.toml` | Preset that sets every module | Written for the tests |
 | `voice.wav` | 13 s of normal, quiet and loud speech with pauses, 48 kHz mono 16-bit | Recorded by the owner on a FIFINE AM8 |
````

**`README.md`** (edit)

````diff
--- a/README.md
+++ b/README.md
@@ -3,5 +3,5 @@
 Universal microphone processing for Windows. Any mic in, clean voice out, through a virtual mic that every app can use.
 
-**Status:** early development. The workspace and an offline WAV harness exist; audio processing doesn't yet.
+**Status:** early development. The processing chain works on WAV files. Live audio doesn't exist yet.
 
 ## What it is
@@ -18,8 +18,8 @@
 ## Development
 
-See [CONTRIBUTING.md](CONTRIBUTING.md). To run a WAV file through the chain, which passes audio through unchanged for now:
+See [CONTRIBUTING.md](CONTRIBUTING.md). To run a mono WAV file through the chain:
 
 ```sh
-cargo run -p cardioid-cli -- process in.wav out.wav
+cargo run -p cardioid-cli -- process in.wav out.wav --preset tests/fixtures/dynamic-mic.toml
 ```
 
````

In the PRD's phase table, set Phase 2 to `complete` once CI is green.

- **MIRROR**: Existing steps in `ci.yml`.
- **IMPORTS**: None.
- **GOTCHA**: The benchmark step only prints numbers and has no limit, because shared runners are too noisy for one. Read it once in the log: the success signal asks for far below 1% on CI hardware.
- **VALIDATE**: All commands under [Validation Commands](#validation-commands).
- **COMMIT**: `ci: measure speed and coverage`, then `docs: describe the processing chain`

---

## Testing Strategy

48 tests: 24 unit, 9 chain, 1 allocation, 3 preset and 11 command-line tests.

| PRD requirement | Test | Edge case? |
|---|---|---|
| Frequency response per filter type | `high_pass_matches_the_butterworth_formula`, `bands_have_their_textbook_gains`, `pass_bands_cut_12_db_per_octave`, `bell_width_follows_q` | |
| Curve for the UI | `curve_matches_the_filters_with_every_band_in_use` | 8 bands, extreme Q |
| Compressor static curve | `follows_the_static_curve` | Inside the knee |
| Gate timing | `opens_within_the_attack_time`, `closes_after_hold_and_release` | |
| Limiter ceiling under stress | `output_stays_below_the_ceiling` | Noise, square waves, `f32::MAX`, up to +72 dB of gain, bypass |
| No zipper noise | `parameter_changes_do_not_click` | 9 changes in both directions, limit 0.3% of the peak |
| Denormals | `memory_reaches_zero_in_silence`, `reduction_reaches_zero_in_silence`, and the "silence" benchmark | Yes |
| NaN and infinity | `recovers_from_invalid_samples` | Yes |
| No allocation | `processing_does_not_allocate` | Changes settings on every block |
| Fixed order | `stages_run_in_order` | |
| Bypass and exactness | `neutral_chain_only_delays`, `bypass_restores_the_exact_input` | After heavy limiting |
| Full preset on a WAV | `full_preset_evens_out_the_voice_fixture` | Real speech |

### Edge Cases Checklist

- [ ] Blocks of 1, 7 and 480 samples give identical output
- [ ] Settings that change during a fade are not lost
- [ ] Several changes between two blocks: the newest valid one wins
- [ ] A band above half the sample rate stays stable
- [ ] Unknown field, missing `schema`, newer `schema`, value out of range, NaN as a value
- [ ] Missing preset file and stereo input: clear error, and no output file

---

## Validation Commands

### Static Analysis

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
```
EXPECT: No output from `fmt`, no warnings

### Full Test Suite

```bash
cargo test --workspace --locked
cargo test --release -p cardioid-dsp --locked
```
EXPECT: 48 tests pass in the first run, and 34 in the second. The release run checks the optimized code that will ship

### Speed

```bash
cargo bench -p cardioid-dsp --bench chain --locked -- --quick
```
EXPECT: Every line far below 100 µs

### Licenses and Coverage (optional locally, CI runs both)

```bash
cargo deny --all-features check
cargo llvm-cov -p cardioid-dsp -p cardioid-core --locked --fail-under-lines 80
```
EXPECT: `advisories ok, bans ok, licenses ok, sources ok`, and about 99% of lines

### Manual Validation

- [ ] Listen to `voice.wav` and `target/voice-out.wav`. The quiet phrase should be much closer in loudness to the others, without pumping, clicks or cut-off words
- [ ] Read the benchmark numbers in the CI log

---

## Acceptance Criteria

- [ ] `cardioid-cli process` applies `dynamic-mic.toml` to `voice.wav`, and all tests pass
- [ ] A 10 ms block takes far less than 100 µs on CI
- [ ] CI is green on Windows and Linux, including coverage and licenses
- [ ] Without a preset, files still round-trip bit-exactly

## Completion Checklist

- [ ] No allocation, lock, log or possible panic in any `process()`
- [ ] `cardioid-dsp` and `cardioid-core` make no OS calls
- [ ] Both ADRs exist, and the PRD matches them
- [ ] `allow(dead_code)` is gone from `lib.rs`
- [ ] Nothing from the NOT Building list slipped in
- [ ] The PRD table shows Phase 2 as `complete`

## Risks

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| The preset measures well but sounds wrong | M | L | Listen in Task 11. Only numbers in `dynamic-mic.toml` and in the tests that read it would change |
| The new CI steps fail in a way that can't be seen locally | M | L | The same commands ran locally. Fix on the pull request |
| You don't want an MPL-2.0 dependency | L | M | Only `chain.rs` uses the crate. Decide before Task 8 |
| Peaks between samples exceed -1 dBFS after conversion to analog or MP3 | M | L | The ceiling leaves 1 dB for them. True-peak detection can be added inside `limiter.rs` |
| An extreme shelf (Q of 10 above 4 kHz) ticks when switched on | L | L | Documented in ADR 0002. The UI can limit Q for shelves |

## Notes

### Verified and not verified

Verified on Windows 11 with Rust 1.92.0:

- This plan was replayed task by task on a fresh copy of `main`, using only its own code blocks. All three gates passed after every task.
- The tests catch 30 planted bugs, such as swapped stages, a late limiter, missing hysteresis, straight filter fades and a hidden allocation.
- `voice.wav` with the preset: the loud phrase is 11.7 dB above the quiet one, down from 26.3 dB. The peak is -1.0 dBFS, and the long pause stays below -90 dBFS.
- Speed, coverage (99% of lines) and cargo-deny 0.21.0, with the results shown above.
- The library and CLI code compiles for Linux.

Not verified:

- No test has run on Linux, and the new CI steps haven't run on GitHub.
- The speed on CI hardware is unknown. The owner's PC has a margin of more than 3 to the 1% limit.
- Nobody has listened to the result yet.

Dependency versions tested: `triple_buffer` 9.0.1, `serde` 1.0.230, `toml` 1.2.3+spec-1.1.0, `thiserror` 2.0.24, `assert_no_alloc` 1.1.2, `criterion` 0.8.2.

### For later phases

- **Phases 3 and 5**: Call `Chain::process` with whatever block the device delivers. Drop the `Chain` on a control thread, because dropping frees memory. The delay is always 47 samples, so it is 0.98 ms only at 48 kHz.
- **Phase 5**: `ChainHandle::meters` resets the peaks, so only one place may read them. Forward the readings from there.
- **Phase 7**: Noise suppression becomes one more `Processor`, and its delay adds to `LATENCY`.
- **Phase 8**: `EqParams::response_db` gives the curve at any frequency. It ignores `enabled`, so the UI can draw the curve of an equalizer that is off.
