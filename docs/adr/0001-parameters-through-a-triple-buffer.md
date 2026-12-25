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
