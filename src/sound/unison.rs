//! Unison: several copies of every pitch, slightly out of tune with each other, for a thick sound.

use super::Options;

/// Where in a wave the copies start, for each number of them, as parts of the second number.
///
/// If all began together, every note would start with a burst, and with evenly spread points some
/// overtones would cancel out and start silent. These are perfect difference sets: every distance
/// between two points is there once, so all overtones start at the same level, a little below their
/// average. Only at multiples of the second number are they in step. There is no such set for 7, so
/// that is the one for 8 without a point, where the level varies.
const STARTS: [(&[u32], u32); 7] = [
    (&[0], 1),
    (&[0, 1], 3),
    (&[0, 1, 3], 7),
    (&[0, 1, 3, 9], 13),
    (&[0, 1, 4, 14, 16], 21),
    (&[0, 1, 3, 8, 12, 18], 31),
    (&[0, 1, 3, 32, 36, 43, 52], 57),
];
/// Most cents that a copy may be out of tune: a semitone.
const MAX_DETUNE: f64 = 100.0;

/// One of the copies that a pitch is played with.
pub struct UnisonCopy {
    /// Where it is among the others, from -1 for the lowest to 1 for the highest, or 0 if it is alone.
    pub place: f64,
    /// Its frequencies as a multiple of those of the pitch.
    pub ratio: f64,
    /// How much of a wave each of its partials is ahead by, from 0 to 1.
    pub start: f64,
}

/// The unison settings, the same for every pitch in the sound.
pub struct Unison {
    /// Number of copies, at least 1.
    copies: usize,
    /// How far the outer copies are from the pitch, in octaves.
    detune: f64,
}

impl Unison {
    /// Reads the settings from the merged options.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if one of them is out of range.
    pub fn new(options: &Options) -> Result<Self, String> {
        let copies = options.unison.unwrap_or(1) as usize;
        let detune = options.detune.unwrap_or(10.0);
        if !(1..=STARTS.len()).contains(&copies) {
            return Err(format!("unison must be from 1 to {} copies", STARTS.len()));
        }
        if !(0.0..=MAX_DETUNE).contains(&detune) {
            return Err(format!("detune must be between 0 and {MAX_DETUNE} cents"));
        }
        Ok(Self {
            copies,
            detune: detune / 1200.0,
        })
    }

    /// Returns the frequencies of the highest copy as a multiple of those of the pitch.
    pub fn highest(&self) -> f64 {
        self.copies().map(|copy| copy.ratio).fold(1.0, f64::max)
    }

    /// Returns the copies, from the lowest to the highest and evenly tuned between them.
    pub fn copies(&self) -> impl Iterator<Item = UnisonCopy> {
        let (starts, parts) = STARTS[self.copies - 1];
        starts.iter().enumerate().map(move |(i, &start)| {
            let place = if self.copies == 1 {
                0.0
            } else {
                2.0 * i as f64 / (self.copies - 1) as f64 - 1.0
            };
            UnisonCopy {
                place,
                ratio: (place * self.detune).exp2(),
                start: f64::from(start) / f64::from(parts),
            }
        })
    }
}
