# Cardioid

Universal microphone processing for Windows. Any mic in, clean voice out, through a virtual mic that every app can use.

**Status:** early development. The processing chain works on WAV files. Live audio doesn't exist yet.

## What it is

- One fixed, opinionated chain: Trim → High-pass → Noise suppression → Gate → Parametric EQ → Compressor → Output → Limiter
- Output to a virtual input ("Cardioid Mic") for Discord, OBS, games and browsers
- Device profiles that recognize your mic and give it good defaults plus whatever hardware controls it really exposes
- A headless engine in the tray, with a single-screen UI you can close completely

## What it isn't

No accounts, telemetry, overlays, RGB, output mixer or plugin host. See the PRD's "What We're NOT Building."

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md). To run a mono WAV file through the chain:

```sh
cargo run -p cardioid-cli -- process in.wav out.wav --preset tests/fixtures/dynamic-mic.toml
```

## Planning

- PRD: [`.claude/PRPs/prds/cardioid.prd.md`](.claude/PRPs/prds/cardioid.prd.md)
- Per-phase implementation plans go in `.claude/PRPs/plans/` (created with `/prp-plan`)

Reference hardware: FIFINE AmpliGame AM8 (USB).
