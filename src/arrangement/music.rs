//! Music theory: turns steps of a key into frequencies.

use serde::Deserialize;

/// Semitones of the natural notes above C.
const NATURALS: [(char, i32); 7] = [
    ('C', 0),
    ('D', 2),
    ('E', 4),
    ('F', 5),
    ('G', 7),
    ('A', 9),
    ('B', 11),
];

/// Semitones of each mode's seven steps above its first.
const MODES: [(&str, [i32; 7]); 7] = [
    ("major", [0, 2, 4, 5, 7, 9, 11]),
    ("minor", [0, 2, 3, 5, 7, 8, 10]),
    ("dorian", [0, 2, 3, 5, 7, 9, 10]),
    ("phrygian", [0, 1, 3, 5, 7, 8, 10]),
    ("lydian", [0, 2, 4, 6, 7, 9, 11]),
    ("mixolydian", [0, 2, 4, 5, 7, 9, 10]),
    ("locrian", [0, 1, 3, 5, 6, 8, 10]),
];

/// Pure frequency ratios of the twelve semitones above the first step of the key.
const PURE: [f64; 12] = [
    1.0,
    16.0 / 15.0,
    9.0 / 8.0,
    6.0 / 5.0,
    5.0 / 4.0,
    4.0 / 3.0,
    45.0 / 32.0,
    3.0 / 2.0,
    8.0 / 5.0,
    5.0 / 3.0,
    9.0 / 5.0,
    15.0 / 8.0,
];

/// A key, such as E minor: its first note and the distances to the others.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(try_from = "String")]
pub struct Key {
    /// Semitones from C up to the first step.
    tonic: i32,
    /// Semitones from the first step to each of the seven steps.
    steps: [i32; 7],
}

impl TryFrom<String> for Key {
    type Error = String;

    /// Reads a note name and a mode, such as "E minor" or "F# dorian".
    fn try_from(text: String) -> Result<Self, String> {
        let parse = || {
            let (note, mode) = text.split_once(' ')?;
            let mut letters = note.chars();
            let letter = letters.next()?;
            let (_, natural) = NATURALS.iter().find(|(name, _)| *name == letter)?;
            let shift = match letters.as_str() {
                "" => 0,
                "#" => 1,
                "b" => -1,
                _ => return None,
            };
            let (_, steps) = MODES.iter().find(|(name, _)| *name == mode)?;
            Some(Self {
                tonic: natural + shift,
                steps: *steps,
            })
        };
        parse().ok_or_else(|| {
            let modes = MODES.map(|(name, _)| name).join(", ");
            format!(
                "key must be a note and a mode, like \"E minor\" or \"Bb major\"; modes: {modes}"
            )
        })
    }
}

/// How the steps of a key are tuned.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Tuning {
    /// Twelve equal semitones, like a guitar or piano.
    #[default]
    Equal,
    /// Whole number ratios to the first step of the key.
    Pure,
}

/// A step of the key, moved by `shift` semitones: `b3` is step 3 with a shift of -1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// Position in the key, from 1; 8 is an octave above 1.
    pub number: u8,
    /// Semitones up or down from there.
    pub shift: i32,
}

impl Step {
    /// Returns the step this one becomes over a chord, counting from the chord's own step.
    pub fn over(self, chord: Self) -> Self {
        Self {
            number: self.number.saturating_add(chord.number - 1),
            ..self
        }
    }

    /// Returns the frequency in Hz, where step 1 is the key's first note in the given octave.
    ///
    /// Octaves are numbered as on a piano, so A in octave 4 is `reference` Hz. Pure tuning starts
    /// from the same first note, so both tunings agree on it.
    pub fn hz(self, key: Key, octave: i32, tuning: Tuning, reference: f64) -> f64 {
        let index = i32::from(self.number) - 1;
        let above = key.steps[(index % 7) as usize] + 12 * (index / 7) + self.shift;
        let equal = |semitones: i32| 2f64.powf(f64::from(semitones) / 12.0);
        let first = reference * equal(key.tonic - 9 + 12 * (octave - 4));
        first
            * match tuning {
                Tuning::Equal => equal(above),
                Tuning::Pure => {
                    PURE[above.rem_euclid(12) as usize] * 2f64.powi(above.div_euclid(12))
                }
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the frequency of a step at A = 440, rounded to 0.01 Hz.
    fn hz(key: &str, number: u8, shift: i32, octave: i32, tuning: Tuning) -> f64 {
        let key = Key::try_from(key.to_string()).unwrap();
        let hz = Step { number, shift }.hz(key, octave, tuning, 440.0);
        (hz * 100.0).round() / 100.0
    }

    /// The expected values are standard note frequencies: E2 is a guitar's lowest string.
    #[test]
    fn steps_become_notes_of_the_key() {
        let equal = Tuning::Equal;
        assert_eq!(hz("A minor", 1, 0, 4, equal), 440.0);
        assert_eq!(hz("E minor", 1, 0, 2, equal), 82.41);
        assert_eq!(hz("E minor", 3, 0, 2, equal), 98.0);
        assert_eq!(hz("E minor", 8, 0, 2, equal), 164.81);
        assert_eq!(hz("E minor", 3, 1, 2, equal), 103.83);
        assert_eq!(hz("Bb major", 1, 0, 3, equal), 233.08);
        assert_eq!(hz("D dorian", 6, 0, 4, equal), 493.88);
    }

    /// A pure fifth is 3/2 and a pure major third 5/4, also an octave up or below the first step.
    #[test]
    fn pure_tuning_uses_whole_ratios() {
        let pure = |number, shift| hz("A major", number, shift, 3, Tuning::Pure);
        assert_eq!(pure(1, 0), 220.0);
        assert_eq!(pure(5, 0), 330.0);
        assert_eq!(pure(10, 0), 550.0);
        assert_eq!(pure(1, -1), 206.25);
    }

    /// Misspelt notes and modes are refused rather than guessed.
    #[test]
    fn rejects_unknown_keys() {
        for key in [
            "",
            "E",
            "H minor",
            "e minor",
            "E Minor",
            "E## minor",
            "E minor ",
        ] {
            assert!(Key::try_from(key.to_string()).is_err(), "{key}");
        }
    }
}
