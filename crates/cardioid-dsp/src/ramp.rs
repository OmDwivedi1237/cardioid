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
