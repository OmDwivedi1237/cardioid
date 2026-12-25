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

CI also requires tests to cover 80% of the lines in `cardioid-dsp` and `cardioid-core`, and runs `cargo deny check` for licenses and security advisories. If it rejects a new dependency's license, check the terms before adding the license to `deny.toml`.

After changing DSP code, check its speed with `cargo bench -p cardioid-dsp --bench chain`. One block may take 10 ms, and should stay far below 100 µs.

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
- do work without a fixed limit. The most that a block can take may depend only on its size.

Parameters reach the audio thread through lock-free queues or atomics, and meters leave it through atomics.

## Test fixtures

`tests/fixtures/` holds files that every crate can use. For audio, add only your own recordings or CC0 clips, keep each under 1.5 MB, and list it here:

| File | Content | Source |
|------|---------|--------|
| `noise.wav` | 2 s of white noise at -40 dBFS RMS, 48 kHz mono 16-bit | Generated with a fixed seed |
| `dynamic-mic.toml` | Preset that sets every module | Written for the tests |
| `voice.wav` | 13 s of normal, quiet and loud speech with pauses, 48 kHz mono 16-bit | Recorded by the owner on a FIFINE AM8 |
