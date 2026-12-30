//! Stereo: places every partial between the left and right speakers.
//!
//! Only loudness differs between the two sides, never timing, so nothing cancels out if the two are
//! mixed together again. The pitch is also the same on both, so chords stay in tune, unless
//! `unison-spread` asks for a wider sound.

use super::Options;

/// The stereo settings, and what is needed to keep the two sides equally loud.
///
/// Places run from -1, only on the left, through 0, the center, to 1, only on the right.
pub struct Stereo {
    /// How far apart the pitches are.
    pitch_spread: f64,
    /// How far overtones are from their pitch.
    overtone_spread: f64,
    /// How far apart the copies of a pitch are.
    unison_spread: f64,
    /// Total level of the overtones moved right so far, minus that of those moved left.
    balance: f64,
}

impl Stereo {
    /// Reads the settings from the merged options. Mono is stereo without any spread.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if one of them is out of range.
    pub fn new(options: &Options) -> Result<Self, String> {
        let pitch_spread = options.pitch_spread.unwrap_or(0.5);
        let overtone_spread = options.overtone_spread.unwrap_or(0.5);
        if !(0.0..=1.0).contains(&pitch_spread) {
            return Err("pitch-spread must be between 0.0 and 1.0".into());
        }
        if !(0.0..=1.0).contains(&overtone_spread) {
            return Err("overtone-spread must be between 0.0 and 1.0".into());
        }
        let unison_spread = options.unison_spread.unwrap_or(0.0);
        if !(0.0..=1.0).contains(&unison_spread) {
            return Err("unison-spread must be between 0.0 and 1.0".into());
        }
        let width = if options.mono == Some(true) { 0.0 } else { 1.0 };
        Ok(Self {
            pitch_spread: width * pitch_spread,
            overtone_spread: width * overtone_spread,
            unison_spread: width * unison_spread,
            balance: 0.0,
        })
    }

    /// Returns the place of a pitch: the first is on the left, the last on the right, and the
    /// others evenly between them. A single pitch is in the center.
    pub fn pitch_place(&self, index: usize, count: usize) -> f64 {
        if count == 1 {
            return 0.0;
        }
        self.pitch_spread * (2.0 * index as f64 / (count - 1) as f64 - 1.0)
    }

    /// Returns the place of an overtone, on whichever side of its pitch has been quieter so far.
    pub fn overtone_place(&mut self, pitch_place: f64, level: f64) -> f64 {
        let side = if self.balance > 0.0 { -1.0 } else { 1.0 };
        self.balance += side * level;
        (pitch_place + side * self.overtone_spread).clamp(-1.0, 1.0)
    }

    /// Returns the place of a copy of a partial, given where the partial is and where the copy is
    /// among the others, from -1 to 1.
    pub fn copy_place(&self, partial_place: f64, copy: f64) -> f64 {
        (partial_place + copy * self.unison_spread).clamp(-1.0, 1.0)
    }
}

/// Returns the left and right gain for a place. Both are 1 in the center.
///
/// Their squares always add up to 2, so a partial sounds equally loud wherever it is.
pub fn gains(place: f64) -> [f64; 2] {
    [(1.0 - place).sqrt(), (1.0 + place).sqrt()]
}
