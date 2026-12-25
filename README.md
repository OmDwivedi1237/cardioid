# Cardioid

Universal microphone processing for Windows. Any mic in, clean voice out, through a virtual mic that every app can use.

**Status:** early development. The workspace and an offline WAV harness exist; audio processing doesn't yet.

## What it is

- One fixed, opinionated chain: Trim → High-pass → Noise suppression → Gate → Parametric EQ → Compressor → Output → Limiter
- Output to a virtual input ("Cardioid Mic") for Discord, OBS, games and browsers
- Device profiles that recognize your mic and give it good defaults plus whatever hardware controls it really exposes
- A headless engine in the tray, with a single-screen UI you can close completely

## What it isn't

No accounts, telemetry, overlays, RGB, output mixer or plugin host. See the PRD's "What We're NOT Building."

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md). To run a WAV file through the chain, which passes audio through unchanged for now:

```sh
cargo run -p cardioid-cli -- process in.wav out.wav
```

## Planning

- PRD: [`.claude/PRPs/prds/cardioid.prd.md`](.claude/PRPs/prds/cardioid.prd.md)
- Per-phase implementation plans go in `.claude/PRPs/plans/` (created with `/prp-plan`)

Reference hardware: FIFINE AmpliGame AM8 (USB).
