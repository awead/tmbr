//! Noise: a hiss without a pitch, for drums, breath and wind.

use super::{Options, additive::decay_rate};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// How many noises were made, so that each is a different one. Two equal ones at once would add up
/// to a single louder one.
static MADE: AtomicU64 = AtomicU64::new(0);

/// White noise, which has every frequency equally, fading like the fundamental of a tone.
pub struct Noise {
    /// Loudest that a sample can be.
    level: f64,
    /// Exponential decay rate per second.
    decay_rate: f64,
    /// Where the random numbers are. Tests set it to get the same noise again.
    pub state: u64,
}

impl Noise {
    /// Reads the settings from the merged options. Noise takes its share of the volume.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if the share is out of range.
    pub fn new(options: &Options, volume: f64) -> Result<Option<Self>, String> {
        let share = options.noise.unwrap_or(0.0);
        if !(0.0..=1.0).contains(&share) {
            return Err("noise must be between 0.0 and 1.0".into());
        }
        Ok((share > 0.0).then(|| Self {
            level: share * volume,
            decay_rate: decay_rate(options.decay.unwrap_or(0.0)),
            state: MADE.fetch_add(1, Relaxed),
        }))
    }

    /// Returns the sample at `secs`. The random numbers are from the SplitMix64 generator, which can
    /// start from any number.
    pub fn sample(&mut self, secs: f64) -> f64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        let random = z as f64 / u64::MAX as f64 * 2.0 - 1.0;
        random * self.level * (-self.decay_rate * secs).exp()
    }
}
