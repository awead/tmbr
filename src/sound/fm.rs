//! FM synthesis: a second sine wave, the modulator, shifts the phase of a partial back and forth.
//!
//! This adds new frequencies, called sidebands, at every multiple of the modulator's frequency
//! above and below the partial.

use super::{Options, additive::decay_rate};
use std::f64::consts::{E, TAU};

/// Loudest a sideband above the frequency limit may be, relative to its partial: -60 dB.
const MAX_STRAY_LEVEL: f64 = 0.001;

/// Returns the greatest depth that keeps sideband `k`, and all above it, below [`MAX_STRAY_LEVEL`].
///
/// Sideband `k` has the level of the Bessel function J_k(depth), which is at most
/// (depth/2)^k / k!. This solves that for the depth, with Stirling's formula in place of k!.
fn max_depth(k: f64) -> f64 {
    2.0 * k / E * (MAX_STRAY_LEVEL * (TAU * k).sqrt()).powf(1.0 / k)
}

/// The modulation settings, the same for every partial in the sound.
pub struct Fm {
    /// Frequency of the modulator as a multiple of the pitch.
    ratio: f64,
    /// Greatest phase shift in radians at the start; 0 turns FM off.
    depth: f64,
    /// Exponential decay rate per second of the depth.
    decay_rate: f64,
}

impl Fm {
    /// Reads the settings from the merged options.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if one of them is out of range.
    pub fn new(options: &Options) -> Result<Self, String> {
        let ratio = options.fm_ratio.unwrap_or(1.0);
        let depth = options.fm_depth.unwrap_or(0.0);
        let decay = options.fm_decay.unwrap_or(0.0);
        if !(ratio.is_finite() && ratio > 0.0) {
            return Err("fm-ratio must be greater than 0".into());
        }
        if !(depth.is_finite() && depth >= 0.0) {
            return Err("fm-depth must be 0 or greater".into());
        }
        if !(decay.is_finite() && decay >= 0.0) {
            return Err("fm-decay must be 0 or greater".into());
        }
        Ok(Self {
            ratio,
            depth,
            decay_rate: decay_rate(decay),
        })
    }

    /// Returns the modulator for a partial at `hz` that belongs to `pitch`.
    ///
    /// The depth is lowered if sidebands would otherwise go above `max_hz`, where they could alias
    /// to wrong pitches.
    pub fn modulator(&self, pitch: f64, hz: f64, max_hz: f64) -> Modulator {
        let modulator_hz = pitch * self.ratio;
        let first_too_high = ((max_hz - hz) / modulator_hz).ceil();
        Modulator {
            hz: modulator_hz,
            depth: self.depth.min(max_depth(first_too_high)),
            decay_rate: self.decay_rate,
        }
    }
}

/// The sine wave that modulates one partial.
pub struct Modulator {
    /// Frequency in Hz.
    hz: f64,
    /// Greatest phase shift in radians at the start.
    depth: f64,
    /// Exponential decay rate per second of the depth.
    decay_rate: f64,
}

impl Modulator {
    /// Returns whether it changes the partial at all.
    pub fn is_active(&self) -> bool {
        self.depth != 0.0
    }

    /// Returns how far to shift the partial's phase at `secs`, in radians.
    ///
    /// `clock` is the time that the pitch goes by, which runs faster while the pitch is raised, so
    /// that the modulator keeps its distance from the pitch. The depth fades in real time.
    ///
    /// Without FM this skips the sine, so plain additive sounds cost no more to play.
    pub fn phase(&self, secs: f64, clock: f64) -> f64 {
        if !self.is_active() {
            return 0.0;
        }
        self.depth * (-self.decay_rate * secs).exp() * (TAU * self.hz * clock).sin()
    }
}
