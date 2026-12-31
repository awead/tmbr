//! Music theory: turns steps of a key into frequencies.

use serde::Deserialize;
use std::collections::HashSet;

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

/// The name of a type of chord, the semitones of its steps, and the steps that `chord` plays.
type ChordType = (&'static str, &'static [i32], &'static [u8]);

/// Types of chords: the semitones above the root of steps 1, 3, 5, 7, 9, 11 and 13, as far as the
/// type sets them, and the steps that `chord` plays.
///
/// Those are at most five. The third clashes with the 11th if it is major, so one of them is left
/// out, and the fifth is the first to go otherwise. The 11th of `maj13` is raised, as is usual.
pub const CHORDS: [ChordType; 21] = [
    ("major", &[0, 4, 7], &[1, 3, 5]),
    ("minor", &[0, 3, 7], &[1, 3, 5]),
    ("dim", &[0, 3, 6], &[1, 3, 5]),
    ("aug", &[0, 4, 8], &[1, 3, 5]),
    ("sus2", &[0, 2, 7], &[1, 3, 5]),
    ("sus4", &[0, 5, 7], &[1, 3, 5]),
    ("maj7", &[0, 4, 7, 11], &[1, 3, 5, 7]),
    ("dom7", &[0, 4, 7, 10], &[1, 3, 5, 7]),
    ("min7", &[0, 3, 7, 10], &[1, 3, 5, 7]),
    ("minmaj7", &[0, 3, 7, 11], &[1, 3, 5, 7]),
    ("m7b5", &[0, 3, 6, 10], &[1, 3, 5, 7]),
    ("dim7", &[0, 3, 6, 9], &[1, 3, 5, 7]),
    ("maj9", &[0, 4, 7, 11, 14], &[1, 3, 5, 7, 9]),
    ("dom9", &[0, 4, 7, 10, 14], &[1, 3, 5, 7, 9]),
    ("min9", &[0, 3, 7, 10, 14], &[1, 3, 5, 7, 9]),
    ("maj11", &[0, 4, 7, 11, 14, 17], &[1, 5, 7, 9, 11]),
    ("dom11", &[0, 4, 7, 10, 14, 17], &[1, 5, 7, 9, 11]),
    ("min11", &[0, 3, 7, 10, 14, 17], &[1, 3, 7, 9, 11]),
    ("maj13", &[0, 4, 7, 11, 14, 18, 21], &[1, 3, 7, 9, 13]),
    ("dom13", &[0, 4, 7, 10, 14, 17, 21], &[1, 3, 7, 9, 13]),
    ("min13", &[0, 3, 7, 10, 14, 17, 21], &[1, 3, 7, 9, 13]),
];

/// Notes that can be added to a type of chord: the name, the step and its semitones above the root.
///
/// A flat 11th would be the major third again, and a sharp 13th the seventh of a dominant chord.
pub const ADDED: [(&str, u8, i32); 7] = [
    ("9", 9, 14),
    ("b9", 9, 13),
    ("#9", 9, 15),
    ("11", 11, 17),
    ("#11", 11, 18),
    ("13", 13, 21),
    ("b13", 13, 20),
];

/// Semitones that a voice may move up or down from where it began, so that none drifts away. Every
/// note of a chord is in reach, in at least one octave.
const REACH: i32 = 7;
/// What it costs to double a voice at the same pitch, in semitones of movement.
const UNISON: i32 = 12;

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

/// A chord of the sequence: a step of the key to count from, and what is built on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chord {
    /// The step that the chord is built on.
    pub root: Step,
    /// Semitones of steps 1, 3, 5, 7, 9, 11 and 13 above the root; those without come from the key.
    pub tones: [Option<i32>; 7],
    /// Which of these steps `chord` plays.
    played: [bool; 7],
}

impl Chord {
    /// Returns the chord with a type from [`CHORDS`] and any number of notes from [`ADDED`], such as
    /// `dom7`, `minoradd9` or `dom7addb9add13`. Without a type, as in `add9`, the key sets the chord.
    ///
    /// There is none if a name is unknown, if the type or another added note has already set the
    /// step, or if the root is not in the key and there is no type.
    pub fn new(root: Step, name: &str) -> Option<Self> {
        let mut names = name.split("add");
        let (tones, played) = match names.next()? {
            "" if root.shift == 0 => (&[][..], &[1, 3, 5][..]),
            name => CHORDS
                .iter()
                .find(|(n, ..)| *n == name)
                .map(|(_, tones, played)| (*tones, *played))?,
        };
        let mut chord = Self {
            root,
            tones: std::array::from_fn(|place| tones.get(place).copied()),
            played: std::array::from_fn(|place| played.contains(&(2 * place as u8 + 1))),
        };
        for name in names {
            let (_, step, tone) = ADDED.iter().find(|(n, ..)| *n == name)?;
            let place = usize::from(step / 2);
            if chord.tones[place].replace(*tone).is_some() {
                return None;
            }
            chord.played[place] = true;
        }
        Some(chord)
    }

    /// Returns the steps that `chord` plays.
    pub fn steps(self) -> impl Iterator<Item = Step> {
        let played = (1..).step_by(2).zip(self.played);
        played.filter_map(|(number, played)| played.then_some(Step { number, shift: 0 }))
    }

    /// Returns whether every note that the chord sets is in the key.
    pub fn is_in(self, key: Key) -> bool {
        let root = self.root.semitones(key);
        let mut notes = self
            .tones
            .iter()
            .flatten()
            .map(|tone| (root + tone).rem_euclid(12));
        notes.all(|note| key.steps.contains(&note))
    }
}

/// The voices of a layer, which move from chord to chord. Each keeps its place in the order.
pub struct Voices {
    /// Where each began, in semitones above the first step of the key.
    began: Vec<i32>,
    /// Where each is now.
    now: Vec<i32>,
}

impl Voices {
    /// Starts a voice on each note of a chord.
    pub fn new(notes: impl Iterator<Item = Step>, key: Key) -> Self {
        let now: Vec<_> = notes.map(|note| note.semitones(key)).collect();
        Self {
            began: now.clone(),
            now,
        }
    }

    /// Returns the lowest and the highest note that they can ever reach.
    pub fn range(&self) -> impl Iterator<Item = Step> {
        let lowest = self.began.iter().min().map(|low| low - REACH);
        let highest = self.began.iter().max().map(|high| high + REACH);
        lowest.into_iter().chain(highest).map(Step::above_first)
    }

    /// Moves to a chord, with the least movement in all that still plays each of its notes, and
    /// returns the notes. If there are too few voices, the last one splits.
    ///
    /// An added note can be the same as another of the chord, only an octave higher, as in
    /// `minoradd#9`. Such a note counts once.
    ///
    /// It goes through the voices in order, and keeps the best way to have played each set of the
    /// chord's notes so far. The bits of a set's index are the notes in it.
    pub fn lead(&mut self, chord: Chord, key: Key) -> Vec<Step> {
        let mut tones: Vec<_> = chord
            .steps()
            .map(|step| step.over(chord, key).semitones(key))
            .collect();
        let mut names = HashSet::new();
        tones.retain(|tone| names.insert(tone.rem_euclid(12)));
        for voices in [&mut self.began, &mut self.now] {
            let last = *voices.last().expect("there is always a voice");
            voices.resize(voices.len().max(tones.len()), last);
        }
        let mut best: Vec<Option<(i32, Vec<i32>)>> = vec![None; 1 << tones.len()];
        best[0] = Some((0, Vec::new()));
        for (&began, &now) in self.began.iter().zip(&self.now) {
            let mut next = vec![None; best.len()];
            for place in began - REACH..=began + REACH {
                let same = |tone: &i32| (place - tone).rem_euclid(12) == 0;
                let Some(tone) = tones.iter().position(same) else {
                    continue;
                };
                for (set, way) in best.iter().enumerate() {
                    let Some((cost, places)) = way else { continue };
                    let doubled = if places.contains(&place) { UNISON } else { 0 };
                    let cost = cost + (place - now).abs() + doubled;
                    let entry: &mut Option<(i32, Vec<i32>)> = &mut next[set | 1 << tone];
                    if entry.as_ref().is_none_or(|(least, _)| cost < *least) {
                        *entry = Some((cost, [&places[..], &[place]].concat()));
                    }
                }
            }
            best = next;
        }
        let (_, places) = best.pop().flatten().expect("every note is in reach");
        self.now = places;
        self.now.iter().copied().map(Step::above_first).collect()
    }
}

impl Step {
    /// Returns the note this many semitones above the first step of any key.
    fn above_first(shift: i32) -> Self {
        Self { number: 1, shift }
    }

    /// Returns the step this one becomes over a chord, counting from the chord's own step.
    ///
    /// The steps that the chord sets are its notes, in every octave, so 2 is the 9 an octave lower.
    /// The others are those of the key.
    pub fn over(self, chord: Chord, key: Key) -> Self {
        let plain = Self {
            number: self.number.saturating_add(chord.root.number - 1),
            shift: 0,
        };
        let above = usize::from(self.number) - 1;
        let place = (above % 7 + above % 7 % 2 * 7) as i32;
        let tone = chord.tones[place as usize / 2];
        let moved = tone.map_or(0, |tone| {
            let octaves = (above as i32 - place) / 7;
            chord.root.semitones(key) + tone + 12 * octaves - plain.semitones(key)
        });
        Self {
            shift: self.shift + moved,
            ..plain
        }
    }

    /// Returns the semitones from the first step of the key up to this one.
    fn semitones(self, key: Key) -> i32 {
        let index = i32::from(self.number) - 1;
        key.steps[(index % 7) as usize] + 12 * (index / 7) + self.shift
    }

    /// Returns the frequency in Hz, where step 1 is the key's first note in the given octave.
    ///
    /// Octaves are numbered as on a piano, so A in octave 4 is `reference` Hz. Pure tuning starts
    /// from the same first note, so both tunings agree on it.
    pub fn hz(self, key: Key, octave: i32, tuning: Tuning, reference: f64) -> f64 {
        let above = self.semitones(key);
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

    /// Whatever the voices and the chords, each note of a chord is played, no voice goes out of its
    /// reach, and the range covers them all.
    #[test]
    fn voices_play_whole_chords_in_reach() {
        for key in ["C major", "F# locrian"] {
            let key = Key::try_from(key.to_string()).unwrap();
            for written in [&[1, 5][..], &[8, 3, 5], &[1, 5, 10, 14, 17]] {
                let notes = written.iter().map(|&number| Step { number, shift: 0 });
                let mut voices = Voices::new(notes, key);
                for i in 0..200 {
                    let (number, shift) = ((i * 5 % 7 + 1) as u8, i % 3 - 1);
                    let (name, ..) = CHORDS[i as usize % CHORDS.len()];
                    let (added, ..) = ADDED[i as usize / CHORDS.len() % ADDED.len()];
                    let root = Step { number, shift };
                    let more = Chord::new(root, &format!("{name}add{added}"));
                    let chord = more.or(Chord::new(root, name)).unwrap();
                    let notes = voices.lead(chord, key);
                    let class = |semitones: i32| semitones.rem_euclid(12);
                    let mut heard: Vec<_> = notes.iter().map(|n| class(n.shift)).collect();
                    heard.sort();
                    heard.dedup();
                    let root = root.semitones(key);
                    let steps = chord.steps().map(|step| usize::from(step.number / 2));
                    let mut wanted: Vec<_> = steps
                        .map(|place| class(root + chord.tones[place].unwrap()))
                        .collect();
                    wanted.sort();
                    wanted.dedup();
                    assert_eq!(heard, wanted);
                    assert!(notes.len() >= written.len());
                    let range: Vec<_> = voices.range().map(|step| step.shift).collect();
                    let far = |(now, began): (&Step, &i32)| (now.shift - began).abs() > REACH;
                    assert!(!notes.iter().zip(&voices.began).any(far));
                    assert!(
                        notes
                            .iter()
                            .all(|n| (range[0]..=range[1]).contains(&n.shift))
                    );
                }
            }
        }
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
