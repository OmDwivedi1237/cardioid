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
