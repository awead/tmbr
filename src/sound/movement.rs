//! Movement: vibrato and a glide move the pitch while a sound plays, and tremolo its loudness.
//!
//! Everything in a sound that has a pitch moves together, on both sides, so chords stay in tune.

use super::{MIN_HZ, Options};
use std::f64::consts::TAU;

/// Most cents of vibrato: an octave each way.
const MAX_VIBRATO: f64 = 1200.0;
/// Most semitones that a glide may start above or below the pitch: four octaves.
const MAX_START: f64 = 48.0;

/// The movement settings, the same for every pitch in the sound.
pub struct Movement {
    /// How far vibrato goes up and down, in octaves; 0 turns it off.
    vibrato: f64,
    /// Swings of the vibrato per second.
    vibrato_rate: f64,
    /// Share of the loudness that tremolo takes away at its quietest; 0 turns it off.
    tremolo: f64,
    /// Swings of the tremolo per second.
    tremolo_rate: f64,
    /// Where the glide starts, in octaves above the pitch, or below it if negative; 0 turns it off.
    start: f64,
    /// Length of the glide in seconds.
    glide_secs: f64,
}

impl Movement {
    /// Reads the settings from the merged options.
    ///
    /// Swings must be slower than the lowest pitch. Faster ones would be heard as frequencies of
    /// their own, which nothing here keeps below the limit.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if one of them is out of range.
    pub fn new(options: &Options) -> Result<Self, String> {
        let vibrato = options.vibrato.unwrap_or(0.0);
        let vibrato_rate = options.vibrato_rate.unwrap_or(5.0);
        let tremolo = options.tremolo.unwrap_or(0.0);
        let tremolo_rate = options.tremolo_rate.unwrap_or(5.0);
        let start = options.pitch_start.unwrap_or(0.0);
        let glide_secs = options.pitch_time.unwrap_or(0.1);
        if !(0.0..=MAX_VIBRATO).contains(&vibrato) {
            return Err(format!("vibrato must be between 0 and {MAX_VIBRATO} cents"));
        }
        for (name, rate) in [
            ("vibrato-rate", vibrato_rate),
            ("tremolo-rate", tremolo_rate),
        ] {
            if !(rate > 0.0 && rate <= MIN_HZ) {
                return Err(format!("{name} must be above 0, up to {MIN_HZ} Hz"));
            }
        }
        if !(0.0..=1.0).contains(&tremolo) {
            return Err("tremolo must be between 0.0 and 1.0".into());
        }
        if !(-MAX_START..=MAX_START).contains(&start) {
            return Err(format!(
                "pitch-start must be between -{MAX_START} and {MAX_START} semitones"
            ));
        }
        if !(glide_secs.is_finite() && glide_secs > 0.0) {
            return Err("pitch-time must be greater than 0".into());
        }
        Ok(Self {
            vibrato: vibrato / 1200.0,
            vibrato_rate,
            tremolo,
            tremolo_rate,
            start: start / 12.0,
            glide_secs,
        })
    }

    /// Returns whether it changes the sound at all.
    pub fn is_active(&self) -> bool {
        self.moves_pitch() || self.tremolo != 0.0
    }

    /// Returns whether it moves the pitch.
    pub fn moves_pitch(&self) -> bool {
        self.vibrato != 0.0 || self.start != 0.0
    }

    /// Returns a multiple of the pitch that [`Self::pitch`] never goes above, at least 1.
    pub fn highest(&self) -> f64 {
        (self.vibrato + self.start.max(0.0)).exp2()
    }

    /// Returns a multiple of the pitch that [`Self::pitch`] never goes below, at most 1.
    pub fn lowest(&self) -> f64 {
        (self.start.min(0.0) - self.vibrato).exp2()
    }

    /// Returns where the pitch is at `secs`, as a multiple of what it was set to.
    ///
    /// The glide covers equal musical intervals in equal times, then stays on the pitch. Vibrato
    /// starts there too, going up first.
    pub fn pitch(&self, secs: f64) -> f64 {
        let glide = self.start * (1.0 - secs / self.glide_secs).max(0.0);
        let swing = self.vibrato * (TAU * self.vibrato_rate * secs).sin();
        (glide + swing).exp2()
    }

    /// Returns what tremolo multiplies the sound with at `secs`. It is at most 1, where it starts.
    pub fn loudness(&self, secs: f64) -> f64 {
        let swing = (TAU * self.tremolo_rate * secs).cos();
        1.0 - self.tremolo * (1.0 - swing) / 2.0
    }
}
