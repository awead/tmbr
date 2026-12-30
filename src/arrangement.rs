//! An arrangement: a key, a chord sequence and the layers that loop over it.
//!
//! This is only data and knows nothing about audio. Time is counted in bars.

use crate::{
    music::{Key, Step, Tuning},
    notation::Pattern,
    sound::Options,
};
use serde::Deserialize;
use std::collections::BTreeMap;

/// What a layer's steps count from.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Follow {
    /// The current chord, staying in the key.
    #[default]
    Chords,
    /// The key, whatever the chord.
    Key,
    /// Nothing: every step plays the layer's own pitch.
    None,
}

/// One part of the music, which loops until it is changed.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Layer {
    /// Name of the built-in sound to start from; none is the default sound.
    sound: Option<String>,
    /// The sound's options. Once loaded, this is the whole sound, not only what the file changes.
    #[serde(default)]
    pub settings: Options,
    /// What it plays.
    pub pattern: Pattern,
    /// Octave of step 1, numbered as on a piano.
    #[serde(default = "default_octave")]
    octave: i32,
    /// Loudness, 0 to 1.
    #[serde(default = "default_level")]
    pub level: f64,
    /// Whether it is silent.
    #[serde(default)]
    mute: bool,
    /// What its steps count from.
    #[serde(default)]
    follow: Follow,
    /// Pitch in Hz of every step, for a layer that follows nothing.
    pitch: Option<f64>,
}

/// Returns the octave of a layer that doesn't set one.
fn default_octave() -> i32 {
    3
}

/// Returns the level of a layer that doesn't set one, the same as the volume of a single sound.
fn default_level() -> f64 {
    0.3
}

/// Everything that defines the music, in the same form as in a groove file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Arrangement {
    /// Beats per minute.
    tempo: f64,
    /// Beats in a bar.
    #[serde(default = "default_beats")]
    beats: u32,
    /// The key that steps belong to.
    key: Key,
    /// How the key is tuned.
    #[serde(default)]
    tuning: Tuning,
    /// Frequency in Hz of the A above middle C.
    #[serde(default = "default_reference")]
    reference: f64,
    /// Whether notes outside the key are refused.
    #[serde(default)]
    strict: bool,
    /// The chord sequence, as steps of the key.
    #[serde(default = "default_chords")]
    chords: Pattern,
    /// The layers by name.
    pub layers: BTreeMap<String, Layer>,
}

/// Returns the beats in a bar if the file doesn't say.
fn default_beats() -> u32 {
    4
}

/// Returns the usual concert pitch.
fn default_reference() -> f64 {
    440.0
}

/// Returns a chord sequence that stays on the first chord.
fn default_chords() -> Pattern {
    Pattern::try_from("1".to_string()).expect("a valid pattern")
}

/// Notes of one layer that start together and last equally long.
pub struct Note<'a> {
    /// The layer they belong to.
    pub layer: &'a Layer,
    /// When they start, in bars from the start of the bar.
    pub start: f64,
    /// How long they last in bars.
    pub length: f64,
    /// Their pitches in Hz.
    pub pitches: Vec<f64>,
}

impl Arrangement {
    /// Reads an arrangement from the text of a groove file.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if anything in the file is wrong, except for what depends on
    /// the audio device.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut arrangement: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        arrangement.check()?;
        for (name, layer) in &mut arrangement.layers {
            layer
                .load(name, arrangement.strict)
                .map_err(|e| format!("layer {name}: {e}"))?;
        }
        Ok(arrangement)
    }

    /// Checks everything but the layers.
    fn check(&self) -> Result<(), String> {
        if !(20.0..=400.0).contains(&self.tempo) {
            return Err("tempo must be between 20 and 400".into());
        }
        if !(1..=32).contains(&self.beats) {
            return Err("beats must be between 1 and 32".into());
        }
        if !(400.0..=480.0).contains(&self.reference) {
            return Err("reference must be between 400 and 480 Hz".into());
        }
        if !self.chords.is_chord_sequence() {
            return Err("chords can't use ~ , b or #".into());
        }
        if self.layers.is_empty() {
            return Err("there must be at least one layer".into());
        }
        Ok(())
    }

    /// Returns the length of a bar in seconds.
    pub fn bar_secs(&self) -> f64 {
        f64::from(self.beats) * 60.0 / self.tempo
    }

    /// Returns the pitch in Hz of a layer's step over a chord.
    fn pitch(&self, layer: &Layer, step: Step, chord: Step) -> f64 {
        let step = match layer.follow {
            Follow::Chords => step.over(chord),
            Follow::Key | Follow::None => step,
        };
        let hz = || step.hz(self.key, layer.octave, self.tuning, self.reference);
        layer.pitch.unwrap_or_else(hz)
    }

    /// Returns every pitch in Hz that a layer can play, over any of the chords.
    pub fn pitches(&self, layer: &Layer) -> Vec<f64> {
        let chords = self.chords.steps();
        let steps = layer.pattern.steps().into_iter();
        steps
            .flat_map(|step| chords.iter().map(move |&chord| (step, chord)))
            .map(|(step, chord)| self.pitch(layer, step, chord))
            .collect()
    }

    /// Returns the notes that start in a bar, counted from 0.
    ///
    /// A note keeps the chord it starts on.
    pub fn notes(&self, bar: u64) -> Vec<Note<'_>> {
        let chords = self.chords.events(bar);
        let mut notes: Vec<Note> = Vec::new();
        for layer in self.layers.values().filter(|layer| !layer.mute) {
            let first = notes.len();
            for event in layer.pattern.events(bar) {
                if !event.starts_here() {
                    continue;
                }
                let chord = chords.iter().find(|chord| chord.sounds_at(event.start));
                let chord = chord.expect("chords have no rests").step;
                let pitch = self.pitch(layer, event.step, chord);
                let together =
                    |note: &&mut Note| (note.start, note.length) == (event.start, event.length);
                match notes[first..].iter_mut().find(together) {
                    Some(note) => note.pitches.push(pitch),
                    None => notes.push(Note {
                        layer,
                        start: event.start,
                        length: event.length,
                        pitches: vec![pitch],
                    }),
                }
            }
        }
        notes
    }
}

impl Layer {
    /// Checks the layer, and completes its settings with those of the sound it starts from.
    fn load(&mut self, name: &str, strict: bool) -> Result<(), String> {
        let valid = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if name.is_empty() || !name.chars().all(valid) {
            return Err("its name can only have lowercase letters, digits and hyphens".into());
        }
        let own = &self.settings;
        if own.pitches.is_some() || own.duration.is_some() || own.volume.is_some() {
            return Err(
                "settings can't have pitches, duration or volume; use pattern and level".into(),
            );
        }
        if !(0..=9).contains(&self.octave) {
            return Err("octave must be between 0 and 9".into());
        }
        if !(0.0..=1.0).contains(&self.level) {
            return Err("level must be between 0.0 and 1.0".into());
        }
        if self.pitch.is_some() != (self.follow == Follow::None) {
            return Err("pitch and follow = \"none\" need each other".into());
        }
        if strict && self.pattern.steps().iter().any(|step| step.shift != 0) {
            return Err("strict doesn't allow b or # in a pattern".into());
        }
        let base = match &self.sound {
            Some(sound) => Options::built_in(sound)?,
            None => Options::default(),
        };
        let own = Options::default().merge(std::mem::take(&mut self.settings))?;
        self.settings = own.merge(base)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns an arrangement in A minor with one layer, given more of the layer's lines.
    fn one_layer(top: &str, layer: &str) -> Result<Arrangement, String> {
        Arrangement::parse(&format!(
            "tempo = 120\nkey = \"A minor\"\n{top}\n[layers.a]\n{layer}"
        ))
    }

    /// Returns the rounded pitches of the notes in a bar.
    fn pitches(arrangement: &Arrangement, bar: u64) -> Vec<Vec<f64>> {
        let round = |note: &Note| note.pitches.iter().map(|hz| hz.round()).collect();
        arrangement.notes(bar).iter().map(round).collect()
    }

    /// Over the chord on step 6 of A minor, F, step 1 is F and step 3 is A. A layer that follows
    /// the key, or nothing, doesn't move.
    #[test]
    fn layers_follow_the_chords() {
        let chords = "chords = \"<1 6>\"";
        let pattern = "pattern = \"[1,3]\"";
        let chord = one_layer(chords, pattern).unwrap();
        assert_eq!(pitches(&chord, 0), [[220.0, 262.0]]);
        assert_eq!(pitches(&chord, 1), [[349.0, 440.0]]);
        let key = one_layer(chords, &format!("{pattern}\nfollow = \"key\"")).unwrap();
        assert_eq!(pitches(&key, 1), [[220.0, 262.0]]);
        let none = format!("{pattern}\nfollow = \"none\"\npitch = 60");
        assert_eq!(
            pitches(&one_layer(chords, &none).unwrap(), 1),
            [[60.0, 60.0]]
        );
    }

    /// The second note starts as the chord changes, and the held note keeps its chord.
    #[test]
    fn a_note_takes_the_chord_it_starts_on() {
        let moving = one_layer("chords = \"1 6\"", "pattern = \"[1 1, 1]\"").unwrap();
        assert_eq!(pitches(&moving, 0), [[220.0], [349.0], [220.0]]);
        let held = one_layer("chords = \"<1 _ 6>\"", "pattern = \"1\"").unwrap();
        assert_eq!(pitches(&held, 1), [[220.0]]);
        assert_eq!(pitches(&held, 2), [[349.0]]);
    }

    /// The file's settings win over the named sound, whose other settings stay.
    #[test]
    fn settings_override_the_named_sound() {
        let layer = "pattern = \"1\"\nsound = \"warm-pad\"\nsettings.cutoff = 300";
        let pad = one_layer("", layer).unwrap();
        let settings = &pad.layers["a"].settings;
        assert_eq!((settings.cutoff, settings.attack), (Some(300.0), Some(2.0)));
    }

    /// A muted layer has no notes.
    #[test]
    fn mute_silences_a_layer() {
        let muted = one_layer("", "pattern = \"1\"\nmute = true").unwrap();
        assert!(muted.notes(0).is_empty());
    }

    /// Covers each check of the arrangement and of its layers.
    #[test]
    fn rejects_bad_grooves() {
        let fine = "pattern = \"1 b3\"";
        assert!(one_layer("", fine).is_ok());
        for top in [
            "strict = true",
            "beats = 0",
            "reference = 300",
            "chords = \"1 ~\"",
            "tuning = \"odd\"",
            "nonsense = 1",
        ] {
            assert!(one_layer(top, fine).is_err(), "{top}");
        }
        for layer in [
            "sound = \"warm-pad\"",
            "pattern = \"1\"\nsound = \"nothing\"",
            "pattern = \"1\"\noctave = 10",
            "pattern = \"1\"\nlevel = 1.1",
            "pattern = \"1\"\npitch = 60",
            "pattern = \"1\"\nfollow = \"none\"",
            "pattern = \"1\"\nsettings.volume = 1",
            "pattern = \"1\"\nsettings = { levels = [1], rolloff = 1 }",
        ] {
            assert!(one_layer("", layer).is_err(), "{layer}");
        }
        for text in [
            "tempo = 10\nkey = \"A minor\"\nlayers.a.pattern = \"1\"",
            "tempo = 90\nkey = \"A minor\"\nlayers = {}",
            "tempo = 90\nkey = \"A minor\"\nlayers.Bad.pattern = \"1\"",
        ] {
            assert!(Arrangement::parse(text).is_err(), "{text}");
        }
    }
}
