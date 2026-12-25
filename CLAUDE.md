# Cardioid: agent notes

Source of truth for scope: `.claude/PRPs/prds/cardioid.prd.md`. Implementation plans: `.claude/PRPs/plans/` (one per PRD phase).

## Workflow
- Work one PRD phase at a time: `/prp-plan` → `/prp-implement`. Update the phase's Status and PRP Plan columns in the PRD when you do.
- Anything not in the PRD's MoSCoW table, or on the "NOT Building" list, needs a PRD change first. Don't add it quietly.
- Record architectural decisions as ADRs in `docs/adr/NNNN-title.md`.

## Stack
Rust workspace (`cardioid-dsp`, `-core`, `-audio`, `-devices`, `-engine`, `-cli`), Tauri 2 + Svelte/TS for `cardioid-ui`. Windows 10/11 first.

## Hard rules
- Audio thread: no allocation, no locks, no blocking I/O, no logging. Parameters arrive via lock-free queues/atomics; meters leave via atomics.
- `cardioid-dsp` and `cardioid-core` stay OS-independent.
- No network access by default, no telemetry.
- Every DSP module ships with response/level tests. Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` before committing. Conventions: `CONTRIBUTING.md`.
