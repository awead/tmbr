//! Additive synthesis: each pitch is a sum of sine waves, called partials.

use super::Options;
use clap::ValueEnum;
use serde::{Deserialize, Serialize};

/// One sine wave: frequency in Hz, starting amplitude, and exponential decay rate per second.
pub type Partial = (f64, f64, f64);

/// Highest level. Levels are relative, so it limits nothing useful, but far greater ones would add
/// up to infinity in a chord, although each note can be played alone. A steep rolloff
/// reaches it too, at ratios below 1.
const MAX_LEVEL: f64 = 1e6;

/// Which harmonics the overtones are taken from: every one, or only the odd or even ones.
///
/// The variants have no documentation of their own because clap would print it in `--help`.
#[derive(Clone, Copy, ValueEnum, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Harmonics {
    All,
    Odd,
    Even,
}

impl Harmonics {
    /// Returns the harmonic number of the given overtone, where overtone 0 is the fundamental.
    ///
    /// `Even` keeps the fundamental as harmonic 1. Without it, the tone would just sound an octave
    /// higher.
    fn number(self, overtone: u64) -> f64 {
        let k = overtone as f64;
        match self {
            Self::All => k + 1.0,
            Self::Odd => 2.0 * k + 1.0,
            Self::Even => (2.0 * k).max(1.0),
        }
    }
}

/// Returns the factor that moves harmonic `n` sharp of an exact multiple of the pitch.
///
/// This is the stiff string formula, scaled so that the fundamental stays on pitch. An
/// `inharmonicity` of 0 gives 1 for every harmonic.
fn stretch(n: f64, inharmonicity: f64) -> f64 {
    ((1.0 + inharmonicity * n * n) / (1.0 + inharmonicity)).sqrt()
}

/// Returns the exponential rate per second that fades a value to nothing in `decay` seconds.
///
/// Nothing is -60 dB, a thousandth of the starting value. A `decay` of 0 means no fade, so its rate
/// is 0.
pub fn decay_rate(decay: f64) -> f64 {
    if decay > 0.0 {
        1000f64.ln() / decay
    } else {
        0.0
    }
}

/// The recipe for the partials of a pitch, the same for every pitch in the sound.
pub struct Series {
    /// Number of partials, including the fundamental.
    count: u64,
    /// Harmonic n has amplitude 1/n^rolloff, unless there are levels.
    rolloff: f64,
    /// Which harmonics to use, unless there are ratios.
    harmonics: Harmonics,
    /// How far overtones are stretched sharp.
    inharmonicity: f64,
    /// Relative level of each partial, in place of the rolloff.
    levels: Option<Vec<f64>>,
    /// Frequency of each partial as a multiple of the pitch, in place of the harmonics.
    ratios: Option<Vec<f64>>,
    /// Exponential decay rate per second of the fundamental.
    decay_rate: f64,
}

impl Series {
    /// Builds the recipe from the merged options.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if one of the options it uses is out of range.
    pub fn new(options: &Options) -> Result<Self, String> {
        let (levels, ratios) = (options.levels.clone(), options.ratios.clone());
        let overtones = options.overtones.unwrap_or(8);
        let rolloff = options.rolloff.unwrap_or(1.0);
        let decay = options.decay.unwrap_or(0.0);
        let harmonics = options.harmonics.unwrap_or(Harmonics::All);
        let inharmonicity = options.inharmonicity.unwrap_or(0.0);

        if !(rolloff.is_finite() && rolloff >= 0.0) {
            return Err("rolloff must be 0 or greater".into());
        }
        if !(decay.is_finite() && decay >= 0.0) {
            return Err("decay must be 0 or greater".into());
        }
        if !(inharmonicity.is_finite() && inharmonicity >= 0.0) {
            return Err("inharmonicity must be 0 or greater".into());
        }
        if let Some(levels) = &levels
            && (levels.is_empty() || !levels.iter().all(|level| (0.0..=MAX_LEVEL).contains(level)))
        {
            return Err(format!(
                "levels must be one or more values from 0 to {MAX_LEVEL}"
            ));
        }
        if let Some(ratios) = &ratios {
            if ratios.is_empty() || !ratios.iter().all(|&r| r.is_finite() && r > 0.0) {
                return Err("ratios must be one or more values above 0".into());
            }
            if let Some(levels) = &levels
                && levels.len() != ratios.len()
            {
                return Err(format!(
                    "levels and ratios must be the same length, but there are {} levels and {} ratios",
                    levels.len(),
                    ratios.len()
                ));
            }
        }

        Ok(Self {
            count: levels
                .as_ref()
                .or(ratios.as_ref())
                .map_or(u64::from(overtones) + 1, |list| list.len() as u64),
            rolloff,
            harmonics,
            inharmonicity,
            levels,
            ratios,
            decay_rate: decay_rate(decay),
        })
    }

    /// Returns the partials of a pitch that are below `max_hz`, at relative amplitudes.
    ///
    /// A harmonic series only rises, so it ends at the first partial that is too high, but ratios
    /// can be in any order, so each is checked.
    pub fn partials(&self, pitch: f64, max_hz: f64) -> impl Iterator<Item = Partial> {
        (0..self.count)
            .map(move |i| {
                let n = match &self.ratios {
                    Some(ratios) => ratios[i as usize],
                    None => self.harmonics.number(i),
                };
                let level = match &self.levels {
                    Some(levels) => levels[i as usize],
                    None => n.powf(-self.rolloff).min(MAX_LEVEL),
                };
                let ratio = n * stretch(n, self.inharmonicity);
                (pitch * ratio, level, self.decay_rate * ratio)
            })
            .take_while(move |&(hz, ..)| self.ratios.is_some() || hz < max_hz)
            .filter(move |&(hz, ..)| hz < max_hz)
    }
}
