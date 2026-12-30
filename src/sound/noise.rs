//! Noise: a hiss without a pitch, for drums, breath and wind.

use super::{Options, additive::decay_rate};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// How many noises were made, so that each is a different one. Two equal ones at once would add up
/// to a single louder one.
static MADE: AtomicU64 = AtomicU64::new(0);

/// Random numbers from the SplitMix64 generator, which can start from any number.
pub struct Random(pub u64);

impl Random {
    /// Starts a series that no other sound has.
    pub fn new() -> Self {
        Self(MADE.fetch_add(1, Relaxed))
    }

    /// Returns the next number, from -1 to 1.
    pub fn number(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        z as f64 / u64::MAX as f64 * 2.0 - 1.0
    }
}

/// White noise, which has every frequency equally, fading like the fundamental of a tone.
pub struct Noise {
    /// Loudest that a sample can be.
    level: f64,
    /// Exponential decay rate per second.
    decay_rate: f64,
    /// Where the noise comes from. Tests set it to get the same noise again.
    pub random: Random,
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
            random: Random::new(),
        }))
    }

    /// Returns the sample at `secs`.
    pub fn sample(&mut self, secs: f64) -> f64 {
        self.random.number() * self.level * (-self.decay_rate * secs).exp()
    }
}
