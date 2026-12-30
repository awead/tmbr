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
use toml::{Table, Value};

/// Settings that replace each other: setting the first removes the others, and the other way round.
const REPLACES: [(&str, &[&str]); 2] = [
    ("levels", &["overtones", "rolloff"]),
    ("ratios", &["overtones", "harmonics", "inharmonicity"]),
];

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
#[derive(Clone, Deserialize)]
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
    level: f64,
    /// Whether it is silent.
    #[serde(default)]
    mute: bool,
    /// What its steps count from.
    #[serde(default)]
    follow: Follow,
    /// Pitch in Hz of every step, for a layer that follows nothing.
    pitch: Option<f64>,
    /// The bar in which the pattern begins with its first entry, counted from 0.
    #[serde(skip)]
    since: u64,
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
#[derive(Clone, Deserialize)]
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
    /// The bar in which the chord sequence begins with its first entry, counted from 0.
    #[serde(skip)]
    chords_since: u64,
    /// The layers by name.
    #[serde(default)]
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
    /// The name of the layer they belong to.
    pub name: &'a str,
    /// The layer itself.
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
        let arrangement: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        if arrangement.layers.is_empty() {
            return Err("there must be at least one layer".into());
        }
        arrangement.load()
    }

    /// Reads an arrangement from the content of a groove file, which may have no layers yet.
    ///
    /// # Errors
    ///
    /// As for [`Arrangement::parse`].
    pub fn from_table(table: &Table) -> Result<Self, String> {
        let arrangement: Self = table.clone().try_into().map_err(one_line)?;
        arrangement.load()
    }

    /// Checks everything, and completes the layers with the sounds they start from.
    fn load(mut self) -> Result<Self, String> {
        self.check()?;
        for (name, layer) in &mut self.layers {
            layer
                .load(name, self.strict)
                .map_err(|e| format!("layer {name}: {e}"))?;
        }
        Ok(self)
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
        Ok(())
    }

    /// Lets every pattern and the chord sequence begin in the first bar.
    pub fn rewind(&mut self) {
        self.chords_since = 0;
        self.layers.values_mut().for_each(|layer| layer.since = 0);
    }

    /// Keeps the place of every loop that is the same as before, and begins the others in `bar`.
    pub fn follow_on(&mut self, before: &Self, bar: u64) {
        let same = self.chords == before.chords;
        self.chords_since = if same { before.chords_since } else { bar };
        for (name, layer) in &mut self.layers {
            let old = before.layers.get(name);
            let old = old.filter(|old| old.pattern == layer.pattern);
            layer.since = old.map_or(bar, |old| old.since);
        }
    }

    /// Returns whether a layer plays the same notes with the same sound as before. Its loudness
    /// doesn't matter, but the length of a bar does, because it sets how long notes last.
    pub fn plays_the_same(&self, before: &Self, name: &str) -> bool {
        let (Some(new), Some(old)) = (self.layers.get(name), before.layers.get(name)) else {
            return false;
        };
        let layer = |l: &Layer| (l.follow, l.octave, l.pitch, l.since);
        let key = |a: &Self| (a.key, a.tuning, a.reference);
        let chords = self.chords == before.chords && self.chords_since == before.chords_since;
        self.bar_secs() == before.bar_secs()
            && layer(new) == layer(old)
            && new.pattern == old.pattern
            && new.settings == old.settings
            && (new.follow == Follow::None || key(self) == key(before))
            && (new.follow != Follow::Chords || chords)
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
    /// A note keeps the chord it starts on. In the layers named in `restart`, notes held from an
    /// earlier bar start again.
    pub fn notes(&self, bar: u64, restart: &[String]) -> Vec<Note<'_>> {
        let chords = self.chords.events(bar - self.chords_since);
        let mut notes: Vec<Note> = Vec::new();
        for (name, layer) in &self.layers {
            let first = notes.len();
            for mut event in layer.pattern.events(bar - layer.since) {
                if !event.starts_here() {
                    if !(restart.contains(name) && event.sounds_at(0.0)) {
                        continue;
                    }
                    event.length += event.start;
                    event.start = 0.0;
                }
                let chord = chords.iter().find(|chord| chord.sounds_at(event.start));
                let chord = chord.expect("chords have no rests").step;
                let pitch = self.pitch(layer, event.step, chord);
                let together =
                    |note: &&mut Note| (note.start, note.length) == (event.start, event.length);
                match notes[first..].iter_mut().find(together) {
                    Some(note) => note.pitches.push(pitch),
                    None => notes.push(Note {
                        name,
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

/// Returns an error of the TOML library in one line.
fn one_line(error: toml::de::Error) -> String {
    error.to_string().trim().replace('\n', " ")
}

/// Applies edits to the content of a groove file, in order, and returns the result.
///
/// An edit is either lines of a groove file, which change only what they name, or `remove` and the
/// name of a layer or key, such as `remove layers.bass`. The result still has to be read with
/// [`Arrangement::from_table`], which checks it.
///
/// # Errors
///
/// Returns a message for the user, with the edit, if one can't be understood or removes something
/// that isn't there.
pub fn edited(table: &Table, edits: &[String]) -> Result<Table, String> {
    let mut table = table.clone();
    for edit in edits {
        let result = match edit.trim().strip_prefix("remove ") {
            Some(path) => remove(&mut table, path.trim()),
            None => edit
                .parse()
                .map_err(|e: toml::de::Error| e.message().to_string())
                .map(|changes| change(&mut table, changes)),
        };
        result.map_err(|e| format!("`{edit}`: {e}"))?;
    }
    Ok(table)
}

/// Removes a key, whose path is separated by dots.
fn remove(table: &mut Table, path: &str) -> Result<(), String> {
    let (parents, key) = path.rsplit_once('.').unwrap_or(("", path));
    let mut parents = parents.split('.').filter(|parent| !parent.is_empty());
    let parent = parents.try_fold(table, |table, name| table.get_mut(name)?.as_table_mut());
    let removed = parent.and_then(|table| table.remove(key));
    removed
        .map(|_| ())
        .ok_or_else(|| "it isn't set, so there is nothing to remove".into())
}

/// Changes what `changes` names and leaves the rest.
///
/// A new sound brings its own settings, so those of the layer go, unless they are given with it.
/// Tables are left out of these rules, because a layer may have the same name as a setting.
fn change(table: &mut Table, changes: Table) {
    let sets = |key: &str| changes.get(key).is_some_and(|value| !value.is_table());
    if sets("sound") {
        table.remove("settings");
    }
    for (one, others) in REPLACES {
        if sets(one) {
            table.retain(|key, _| !others.contains(&key));
        }
        if others.iter().any(|other| sets(other)) {
            table.remove(one);
        }
    }
    for (key, value) in changes {
        match (table.get_mut(&key), value) {
            (Some(Value::Table(old)), Value::Table(new)) => change(old, new),
            (_, value) => {
                table.insert(key, value);
            }
        }
    }
}

impl Layer {
    /// Returns what the layer's sound is multiplied with: its level, or 0 if it is muted.
    pub fn gain(&self) -> f64 {
        if self.mute { 0.0 } else { self.level }
    }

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
        arrangement.notes(bar, &[]).iter().map(round).collect()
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

    /// Applies edits to a groove with one layer, `a`, and returns the text of the result.
    fn edit(layer: &str, edits: &[&str]) -> Result<String, String> {
        let groove =
            format!("tempo = 120\nkey = \"A minor\"\n[layers.a]\npattern = \"1\"\n{layer}");
        let edits: Vec<_> = edits.iter().map(|edit| edit.to_string()).collect();
        let table = edited(&groove.parse().unwrap(), &edits)?;
        Arrangement::from_table(&table)?;
        Ok(table.to_string())
    }

    /// An edit changes what it names and nothing else, and later edits see the earlier ones.
    #[test]
    fn edits_change_only_what_they_name() {
        let before = "octave = 2\nsettings = { cutoff = 700, attack = 1 }";
        let changed = edit(before, &["tempo = 90", "layers.a.settings.cutoff = 300"]).unwrap();
        for line in ["tempo = 90", "octave = 2", "cutoff = 300", "attack = 1"] {
            assert!(changed.contains(line), "{line}\n{changed}");
        }
        let removed = edit(before, &["layers.b.pattern = \"5\"", "remove layers.a"]).unwrap();
        assert!(removed.contains("[layers.b]") && !removed.contains("[layers.a]"));
        let shorter = edit(before, &["remove layers.a.settings.cutoff"]).unwrap();
        assert!(!shorter.contains("cutoff") && shorter.contains("attack"));
    }

    /// A new sound doesn't keep settings made for the old one, and settings that replace each other
    /// don't get in each other's way.
    #[test]
    fn edits_replace_what_no_longer_fits() {
        let sound = edit("settings.cutoff = 700", &["layers.a.sound = \"glass\""]).unwrap();
        assert!(!sound.contains("cutoff"));
        let levels = edit(
            "settings.overtones = 3",
            &["layers.a.settings.levels = [1]"],
        )
        .unwrap();
        assert!(!levels.contains("overtones"));
        let back = edit("settings.levels = [1]", &["layers.a.settings.rolloff = 2"]).unwrap();
        assert!(!back.contains("levels"));
        let both = "layers.a.settings = { levels = [1], rolloff = 2 }";
        assert!(edit("", &[both]).is_err());
    }

    /// Errors say which edit or setting is wrong.
    #[test]
    fn bad_edits_are_explained() {
        for (bad, reason) in [
            ("key = E minor", "`key = E minor`"),
            ("remove layers.b", "nothing to remove"),
            ("remove tempo", "tempo"),
            ("tempo = \"fast\"", "tempo"),
            ("layers.a.pattern = \"1 x\"", "layers.a.pattern"),
            ("layers.a.level = 2", "layer a: level"),
            ("layers.b.octave = 2", "layers.b"),
        ] {
            let error = edit("", &["tempo = 90", bad]).unwrap_err();
            assert!(error.contains(reason), "{bad}: {error}");
        }
    }

    /// Loops that don't change keep their place, new ones begin where they land, and only what is
    /// affected counts as changed.
    #[test]
    fn unchanged_loops_keep_their_place() {
        let read = |text: &str| Arrangement::parse(&format!("tempo = 90\n{text}")).unwrap();
        let old = read(
            "key = \"A minor\"\nlayers.a.pattern = \"<1 2 3>\"\nlayers.b.pattern = \"<1 2>\"\n\
             layers.c = { pattern = \"1\", follow = \"none\", pitch = 60 }",
        );
        let mut new = read(
            "key = \"A minor\"\nlayers.a.pattern = \"<1 2 3>\"\nlayers.b.pattern = \"<3 4>\"\n\
             layers.c = { pattern = \"1\", follow = \"none\", pitch = 60 }",
        );
        new.follow_on(&old, 5);
        assert_eq!(pitches(&new, 5), [[262.0], [262.0], [60.0]]);
        let same = |new: &Arrangement| ["a", "b", "c"].map(|name| new.plays_the_same(&old, name));
        assert_eq!(same(&new), [true, false, true]);
        let mut key = old.clone();
        key.key = Key::try_from("E minor".to_string()).unwrap();
        assert_eq!(same(&key), [false, false, true]);
        new.rewind();
        assert_eq!(pitches(&new, 0), [[220.0], [262.0], [60.0]]);
    }

    /// A held note starts again only in a layer that has changed, for the rest of its length.
    #[test]
    fn held_notes_can_start_again() {
        let pad = one_layer("", "pattern = \"<1 _ _>\"").unwrap();
        assert!(pad.notes(1, &[]).is_empty());
        let notes = pad.notes(1, &["a".to_string()]);
        assert_eq!((notes[0].start, notes[0].length), (0.0, 2.0));
    }

    /// A muted layer keeps its notes, so it can come back in the middle of one.
    #[test]
    fn mute_silences_a_layer() {
        let muted = one_layer("", "pattern = \"1\"\nmute = true").unwrap();
        assert_eq!(muted.notes(0, &[]).len(), 1);
        assert_eq!(muted.layers["a"].gain(), 0.0);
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
