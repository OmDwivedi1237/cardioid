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
