//! An arrangement: a key, a chord sequence and the layers that loop over it.
//!
//! This is only data and knows nothing about audio. Time is counted in bars.

mod music;
pub mod notation;

use crate::sound::Options;
use music::{Chord, Key, Step, Tuning, Voices};
use notation::{EPSILON, Event, Pattern, Play, common_multiple};
use serde::Deserialize;
use std::collections::BTreeMap;
use toml::{Table, Value};

/// Settings that replace each other: setting the first removes the others, and the other way round.
const REPLACES: [(&str, &[&str]); 2] = [
    ("levels", &["overtones", "rolloff"]),
    ("ratios", &["overtones", "harmonics", "inharmonicity"]),
];

/// The most bars over which voices are led before they begin again, so that a bar is quick to find.
const MAX_LED: u64 = 64;

/// The share of a pair of notes that the first one gets without swing.
const STRAIGHT: f64 = 0.5;

/// Finds the sound that a layer starts from, given the names of both.
pub type FindSound<'a> = &'a dyn Fn(&str, &str) -> Result<Options, String>;

/// What a layer's steps count from.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Follow {
    /// The current chord.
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
    /// Name of the sound to start from; none is the default sound.
    sound: Option<String>,
    /// The options of that sound, as they were when the layer got it.
    #[serde(skip)]
    base: Options,
    /// The sound's options. Once loaded, this is the whole sound, not only what the file changes.
    #[serde(default)]
    pub settings: Options,
    /// What it plays.
    pub pattern: Pattern,
    /// What the loudness of each note is multiplied with, in a loop of its own.
    #[serde(default = "default_accents")]
    accents: Pattern<f64>,
    /// Octave of step 1, numbered as on a piano.
    #[serde(default = "default_octave")]
    octave: i32,
    /// Loudness, 0 to 1.
    #[serde(default = "default_level")]
    level: f64,
    /// Whether it is silent.
    #[serde(default)]
    mute: bool,
    /// Its own swing, in place of that of the arrangement.
    swing: Option<f64>,
    /// Its own swing grid, in place of that of the arrangement.
    swing_grid: Option<u32>,
    /// What its steps count from.
    #[serde(default)]
    follow: Follow,
    /// Pitch in Hz of every step, for a layer that follows nothing.
    pitch: Option<f64>,
    /// The bar in which the pattern begins with its first entry, counted from 0.
    #[serde(skip)]
    since: u64,
    /// The bar in which the accents begin with their first entry, counted from 0.
    #[serde(skip)]
    accents_since: u64,
}

/// Returns accents that leave every note at the layer's level.
fn default_accents() -> Pattern<f64> {
    Pattern::try_from("1".to_string()).expect("a valid pattern")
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
    /// The share of each pair of notes that the first one gets.
    #[serde(default = "default_swing")]
    swing: f64,
    /// Which notes swing: 8 for eighths or 16 for sixteenths, if a beat is a quarter.
    #[serde(default = "default_swing_grid")]
    swing_grid: u32,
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
    /// The chord sequence, as steps of the key and types of chords.
    #[serde(default = "default_chords")]
    chords: Pattern<Chord>,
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

/// Returns no swing.
fn default_swing() -> f64 {
    STRAIGHT
}

/// Returns the swing grid if the file doesn't say.
fn default_swing_grid() -> u32 {
    8
}

/// Checks a swing and its grid.
fn check_swing(swing: f64, grid: u32) -> Result<(), String> {
    if !(STRAIGHT..=0.75).contains(&swing) {
        return Err("swing must be between 0.5, which is none, and 0.75".into());
    }
    if ![8, 16].contains(&grid) {
        return Err("swing-grid must be 8 or 16".into());
    }
    Ok(())
}

/// Returns the usual concert pitch.
fn default_reference() -> f64 {
    440.0
}

/// Returns a chord sequence that stays on the first chord.
fn default_chords() -> Pattern<Chord> {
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
    /// What their loudness is multiplied with, 0 to 1.
    pub accent: f64,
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
    pub fn parse(text: &str, sounds: FindSound) -> Result<Self, String> {
        let arrangement: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        if arrangement.layers.is_empty() {
            return Err("there must be at least one layer".into());
        }
        arrangement.load(sounds)
    }

    /// Reads an arrangement from the content of a groove file, which may have no layers yet.
    ///
    /// # Errors
    ///
    /// As for [`Arrangement::parse`].
    pub fn from_table(table: &Table, sounds: FindSound) -> Result<Self, String> {
        let arrangement: Self = table.clone().try_into().map_err(one_line)?;
        arrangement.load(sounds)
    }

    /// Checks everything, and completes the layers with the sounds they start from.
    fn load(mut self, sounds: FindSound) -> Result<Self, String> {
        self.check()?;
        for (name, layer) in &mut self.layers {
            layer
                .load(name, self.strict, sounds)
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
        if !self.chords.is_single() {
            return Err("chords can't use ~ or ,".into());
        }
        if self.strict && !self.chords.steps().iter().all(|c| c.is_in(self.key)) {
            return Err("strict is on, so chords can't have notes outside the key".into());
        }
        check_swing(self.swing, self.swing_grid)
    }

    /// Lets every pattern and the chord sequence begin in a bar.
    pub fn begin(&mut self, bar: u64) {
        self.chords_since = bar;
        for layer in self.layers.values_mut() {
            (layer.since, layer.accents_since) = (bar, bar);
        }
    }

    /// Returns the options of the sound that a layer started from, if it has this name.
    pub fn sound(&self, layer: &str, name: &str) -> Option<Options> {
        let layer = self.layers.get(layer)?;
        (layer.sound.as_deref() == Some(name)).then(|| layer.base.clone())
    }

    /// Returns the content of the groove file that this was read from, with the full settings of
    /// each sound instead of its name. It then plays the same whatever happens to the sounds.
    pub fn complete(&self, groove: &Table) -> Table {
        let mut groove = groove.clone();
        let layers = groove.get_mut("layers").and_then(Value::as_table_mut);
        for (name, layer) in layers.into_iter().flatten() {
            let layer = layer.as_table_mut().expect("the groove has been read");
            if layer.remove("sound").is_none() {
                continue;
            }
            let own = layer.remove("settings").map(Value::try_into::<Options>);
            let own = own.unwrap_or(Ok(Options::default()));
            let base = self.layers[name].base.clone();
            let full = own.expect("the groove has been read").merge(base);
            let full = Value::try_from(full.expect("the sound has been merged before"));
            layer.insert("settings".into(), full.expect("options are valid TOML"));
        }
        groove
    }

    /// Keeps the place of every loop that is the same as before, and begins the others in `bar`.
    pub fn follow_on(&mut self, before: &Self, bar: u64) {
        let same = self.chords == before.chords;
        self.chords_since = if same { before.chords_since } else { bar };
        for (name, layer) in &mut self.layers {
            let old = before.layers.get(name);
            let pattern = old.filter(|old| old.pattern == layer.pattern);
            layer.since = pattern.map_or(bar, |old| old.since);
            let accents = old.filter(|old| old.accents == layer.accents);
            layer.accents_since = accents.map_or(bar, |old| old.accents_since);
        }
    }

    /// Returns whether a layer plays the same notes with the same sound as before. Its loudness
    /// doesn't matter, nor do its accents, which only count when a note starts. The length of a bar
    /// does, because it sets how long notes last.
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
            && self.swings_the_same(before, new, old)
            && (new.follow == Follow::None || key(self) == key(before))
            && (new.follow != Follow::Chords || chords)
    }

    /// Returns whether a layer's notes come at the same times as before, if its pattern is the same.
    /// Swing doesn't move what is on the beat, so a change needs a look at each note.
    fn swings_the_same(&self, before: &Self, new: &Layer, old: &Layer) -> bool {
        let same = |event: &Event| {
            let (new, old) = (self.times(new, event), before.times(old, event));
            (new.0 - old.0).abs() < EPSILON && (new.1 - old.1).abs() < EPSILON
        };
        self.swing(new) == before.swing(old)
            || (0..new.pattern.period()).all(|bar| new.pattern.events(bar).iter().all(same))
    }

    /// Returns the swing of a layer and how many pairs of notes in a bar it moves, or `None` if it
    /// has none.
    fn swing(&self, layer: &Layer) -> Option<(f64, f64)> {
        let swing = layer.swing.unwrap_or(self.swing);
        let grid = layer.swing_grid.unwrap_or(self.swing_grid);
        (swing != STRAIGHT).then(|| (swing, f64::from(self.beats * (grid / 8))))
    }

    /// Returns when a note of a layer starts and how long it lasts, in bars, once it swings.
    ///
    /// Swing stretches the first half of each pair and squeezes the second, with everything in them.
    /// So notes stay in order, those that follow each other still do, and the beat never moves.
    pub fn times(&self, layer: &Layer, event: &Event) -> (f64, f64) {
        let Some((swing, pairs)) = self.swing(layer) else {
            return (event.start, event.length);
        };
        let swung = |time: f64| {
            let pair = (time * pairs).floor();
            let into = time * pairs - pair;
            let into = if into < 0.5 {
                into * 2.0 * swing
            } else {
                1.0 - (1.0 - into) * 2.0 * (1.0 - swing)
            };
            (pair + into) / pairs
        };
        let start = swung(event.start);
        (start, swung(event.start + event.length) - start)
    }

    /// Returns the length of a bar in seconds.
    pub fn bar_secs(&self) -> f64 {
        f64::from(self.beats) * 60.0 / self.tempo
    }

    /// Returns the pitch in Hz of a layer's step over a chord.
    fn pitch(&self, layer: &Layer, step: Step, chord: Chord) -> f64 {
        let step = match layer.follow {
            Follow::Chords => step.over(chord, self.key),
            Follow::Key | Follow::None => step,
        };
        self.hz(layer, step)
    }

    /// Returns the pitch in Hz of a layer's step, wherever the chord is.
    fn hz(&self, layer: &Layer, step: Step) -> f64 {
        let hz = || step.hz(self.key, layer.octave, self.tuning, self.reference);
        layer.pitch.unwrap_or_else(hz)
    }

    /// Returns every pitch in Hz that a layer can play, over any of the chords.
    ///
    /// Of the pitches that led voices can reach, these are the outermost, or some beyond them.
    pub fn pitches(&self, layer: &Layer) -> Vec<f64> {
        let chords = self.chords.steps();
        let steps = layer.pattern.steps();
        let mut pitches = Vec::new();
        for chord in chords {
            let written = steps.iter().filter_map(|step| match step {
                Play::Step(step) => Some(*step),
                Play::Chord => None,
            });
            pitches.extend(written.clone().map(|step| self.pitch(layer, step, chord)));
            if steps.contains(&Play::Chord) {
                let written = written.map(|step| step.over(chord, self.key));
                let began = Voices::new(self.home().chain(written), self.key);
                pitches.extend(began.range().map(|step| self.hz(layer, step)));
            }
        }
        pitches
    }

    /// Returns where voices begin if no chord is written out: on the key's own chord, with as many
    /// notes as the largest chord of the sequence.
    fn home(&self) -> impl Iterator<Item = Step> {
        let sizes = self
            .chords
            .steps()
            .into_iter()
            .map(|chord| chord.steps().count());
        let count = sizes.max().expect("a pattern has entries");
        let numbers = [1, 3, 5, 8, 10, 12, 15].into_iter().take(count);
        numbers.map(|number| Step { number, shift: 0 })
    }

    /// Returns the most notes that `chord` can play in a layer.
    pub fn most_voices(&self, layer: &Layer) -> usize {
        let written = (0..layer.pattern.period()).flat_map(|bar| {
            let events = together(self.starting(layer, layer.since + bar, false));
            events.into_iter().map(|events| events.len())
        });
        written.fold(self.home().count(), usize::max)
    }

    /// Returns the entries of a layer that start in a bar. With `restart`, those held from an earlier
    /// bar start again.
    fn starting(&self, layer: &Layer, bar: u64, restart: bool) -> Vec<Event> {
        let mut events = layer.pattern.events(bar - layer.since);
        events.retain_mut(|event| {
            let held = restart && !event.starts_here() && event.sounds_at(0.0);
            if held {
                event.length += event.start;
                event.start = 0.0;
            }
            held || event.starts_here()
        });
        events
    }

    /// Returns the chord at a time in a bar.
    fn chord_at(&self, bar: u64, time: f64) -> Chord {
        let chords = self.chords.events(bar - self.chords_since);
        let chord = chords.iter().find(|chord| chord.sounds_at(time));
        chord.expect("chords have no rests").step
    }

    /// Returns the notes of each `chord` that starts in a bar, and when it does.
    ///
    /// The voices are led there from the bar in which the pattern and the chords last began together,
    /// so a loop sounds the same each time. A chord that is written out sets the voices.
    fn led(&self, layer: &Layer, bar: u64, restart: bool) -> Vec<(f64, Vec<Step>)> {
        let mut found = Vec::new();
        if !layer.pattern.steps().contains(&Play::Chord) {
            return found;
        }
        let began = layer.since.max(self.chords_since);
        let bars = common_multiple(layer.pattern.period(), self.chords.period());
        let mut voices = Voices::new(self.home(), self.key);
        for now in bar - (bar - began) % bars % MAX_LED..=bar {
            for events in together(self.starting(layer, now, restart && now == bar)) {
                let start = events[0].start;
                let chord = self.chord_at(now, start);
                if events.iter().any(|event| event.step == Play::Chord) {
                    let notes = voices.lead(chord, self.key);
                    if now == bar {
                        found.push((start, notes));
                    }
                } else if events.len() > 1 {
                    let written = events.iter().filter_map(|event| match event.step {
                        Play::Step(step) => Some(step.over(chord, self.key)),
                        Play::Chord => None,
                    });
                    voices = Voices::new(written, self.key);
                }
            }
        }
        found
    }

    /// Returns the notes that start in a bar, counted from 0.
    ///
    /// A note keeps the chord and the accent it starts on. In the layers named in `restart`, notes
    /// held from an earlier bar start again. Swing comes last, so it moves no note to another chord
    /// or accent.
    pub fn notes(&self, bar: u64, restart: &[String]) -> Vec<Note<'_>> {
        let mut notes: Vec<Note> = Vec::new();
        for (name, layer) in &self.layers {
            let first = notes.len();
            let accents = layer.accents.events(bar - layer.accents_since);
            let restart = restart.contains(name);
            let led = self.led(layer, bar, restart);
            for event in self.starting(layer, bar, restart) {
                let pitches = match event.step {
                    Play::Step(step) => {
                        vec![self.pitch(layer, step, self.chord_at(bar, event.start))]
                    }
                    Play::Chord => {
                        let led = led.iter().find(|(start, _)| at_once(*start, event.start));
                        let (_, steps) = led.expect("every chord is led");
                        steps.iter().map(|&step| self.hz(layer, step)).collect()
                    }
                };
                let accent = accents.iter().find(|accent| accent.sounds_at(event.start));
                let (start, length) = self.times(layer, &event);
                let together = |note: &&mut Note| (note.start, note.length) == (start, length);
                match notes[first..].iter_mut().find(together) {
                    Some(note) => note.pitches.extend(pitches),
                    None => notes.push(Note {
                        name,
                        layer,
                        start,
                        length,
                        accent: accent.expect("accents have no rests").step,
                        pitches,
                    }),
                }
            }
        }
        notes
    }
}

/// Returns whether two times in bars are the same, apart from rounding.
fn at_once(a: f64, b: f64) -> bool {
    (a - b).abs() < EPSILON
}

/// Returns the entries that start together, in the order they are written, for each time in turn.
fn together(mut events: Vec<Event>) -> Vec<Vec<Event>> {
    events.sort_by(|a, b| a.start.total_cmp(&b.start));
    let groups = events.chunk_by(|a, b| at_once(a.start, b.start));
    groups.map(<[Event]>::to_vec).collect()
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

/// Returns whether any of some edits sets the sound of a layer, be it to the same one.
pub fn sets_sound(edits: &[String], layer: &str) -> bool {
    let tables = edits.iter().filter_map(|edit| edit.parse::<Table>().ok());
    tables.into_iter().any(|table| {
        let layer = table.get("layers").and_then(|layers| layers.get(layer));
        layer.is_some_and(|layer| layer.get("sound").is_some())
    })
}

/// Checks the name of a layer, sound or groove.
///
/// # Errors
///
/// Returns a message for the user if it has other characters than those allowed, or none.
pub fn check_name(name: &str) -> Result<(), String> {
    let valid = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if name.is_empty() || !name.chars().all(valid) {
        return Err(format!(
            "the name `{name}` can only have lowercase letters, digits and hyphens"
        ));
    }
    Ok(())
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
    fn load(&mut self, name: &str, strict: bool, sounds: FindSound) -> Result<(), String> {
        check_name(name)?;
        if !(0..=9).contains(&self.octave) {
            return Err("octave must be between 0 and 9".into());
        }
        if !(0.0..=1.0).contains(&self.level) {
            return Err("level must be between 0.0 and 1.0".into());
        }
        check_swing(self.swing.unwrap_or(STRAIGHT), self.swing_grid.unwrap_or(8))?;
        if !self.accents.is_single() {
            return Err("accents can't use ~ or , ; use 0 for a silent note".into());
        }
        if self.pitch.is_some() != (self.follow == Follow::None) {
            return Err("pitch and follow = \"none\" need each other".into());
        }
        let steps = self.pattern.steps();
        if self.follow != Follow::Chords && steps.contains(&Play::Chord) {
            return Err("`chord` in a pattern needs follow = \"chords\"".into());
        }
        let shifted = |step: &Play| matches!(step, Play::Step(step) if step.shift != 0);
        if strict && steps.iter().any(shifted) {
            return Err("strict doesn't allow b or # in a pattern".into());
        }
        if let Some(sound) = &self.sound {
            self.base = sounds(name, sound)?;
        }
        let own = Options::default().merge(std::mem::take(&mut self.settings))?;
        self.settings = own.merge(self.base.clone())?;
        let full = &self.settings;
        if full.pitches.is_some() || full.duration.is_some() || full.volume.is_some() {
            return Err(
                "settings can't have pitches, duration or volume; use pattern and level".into(),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Finds a built-in sound for any layer.
    pub fn built_in(_: &str, name: &str) -> Result<Options, String> {
        Options::built_in(name).ok_or("there is no such sound".into())
    }

    /// Returns an arrangement in A minor with one layer, given more of the layer's lines.
    fn one_layer(top: &str, layer: &str) -> Result<Arrangement, String> {
        let text = format!("tempo = 120\nkey = \"A minor\"\n{top}\n[layers.a]\n{layer}");
        Arrangement::parse(&text, &built_in)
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

    /// Steps 1, 3, 5 and 7 are the notes of the chord, in the key or not, and the steps between them
    /// stay in the key. `b` and `#` count from there, and other layers don't notice.
    #[test]
    fn chords_can_leave_the_key() {
        let chords = "chords = \"<5 5dom7 b2major 1sus4 b1dim7>\"";
        let read = |layer: &str| one_layer(chords, layer).unwrap();
        let seventh = read("pattern = \"[1,3,5,7,10]\"");
        assert_eq!(pitches(&seventh, 0), [[330.0, 392.0, 494.0, 587.0, 784.0]]);
        assert_eq!(pitches(&seventh, 1), [[330.0, 415.0, 494.0, 587.0, 831.0]]);
        assert_eq!(pitches(&seventh, 2), [[233.0, 294.0, 349.0, 440.0, 587.0]]);
        assert_eq!(pitches(&seventh, 3), [[220.0, 294.0, 330.0, 392.0, 587.0]]);
        assert_eq!(pitches(&seventh, 4), [[208.0, 247.0, 294.0, 349.0, 494.0]]);
        let between = read("pattern = \"[2,4,6,b3]\"");
        assert_eq!(pitches(&between, 2), [[262.0, 330.0, 392.0, 277.0]]);
        let key = read("pattern = \"[1,3]\"\nfollow = \"key\"");
        assert_eq!(pitches(&key, 2), [[220.0, 262.0]]);
    }

    /// Each voice goes to the nearest note of the next chord, and the loop begins the same each time.
    /// A seventh anywhere in the sequence gives it a fourth voice.
    #[test]
    fn chords_are_led() {
        let led = one_layer("chords = \"<1 6 3 7>\"", "pattern = \"chord\"").unwrap();
        let am = [[220.0, 262.0, 330.0]];
        assert_eq!(pitches(&led, 0), am);
        assert_eq!(pitches(&led, 1), [[220.0, 262.0, 349.0]]);
        assert_eq!(pitches(&led, 2), [[196.0, 262.0, 330.0]]);
        assert_eq!(pitches(&led, 3), [[196.0, 247.0, 294.0]]);
        assert_eq!(pitches(&led, 4), am);
        let sevenths = one_layer("chords = \"<1 5dom7>\"", "pattern = \"chord\"").unwrap();
        assert_eq!(pitches(&sevenths, 0), [[220.0, 262.0, 330.0, 440.0]]);
        assert_eq!(pitches(&sevenths, 1), [[247.0, 294.0, 330.0, 415.0]]);
    }

    /// Twelve chords under a pattern of seven bars repeat after 84, which is more than voices are led
    /// for at once, and still sound the same each time.
    #[test]
    fn long_loops_repeat() {
        let chords = "chords = \"<1 4 7 3 6 2 5 1 4 7 3 6>\"";
        let pattern = "pattern = \"<chord [5,8,10] chord chord chord chord chord>\"";
        let led = one_layer(chords, pattern).unwrap();
        for bar in 0..84 {
            assert_eq!(pitches(&led, bar), pitches(&led, bar + 84), "{bar}");
        }
    }

    /// A chord that is written out plays as it is, and its notes are the voices of those after it,
    /// in the same order. Single notes and other layers don't change that.
    #[test]
    fn written_chords_set_the_voices() {
        let top = "chords = \"<1 6>\"";
        let read = |pattern: &str| one_layer(top, &format!("pattern = \"{pattern}\"")).unwrap();
        let led = read("<[10,1,5] chord>");
        assert_eq!(pitches(&led, 0), [[523.0, 220.0, 330.0]]);
        assert_eq!(pitches(&led, 1), [[523.0, 220.0, 349.0]]);
        let melody = read("<[[10,1,5] 8] chord>");
        assert_eq!(pitches(&melody, 1), pitches(&led, 1));
        let written = read("<[1,3,5] [1,3,5]>");
        assert_eq!(pitches(&written, 1), [[349.0, 440.0, 523.0]]);
        let both = read("<[1,3,5] [chord,8]>");
        assert_eq!(pitches(&both, 1), [[220.0, 262.0, 349.0, 698.0]]);
    }

    /// A held chord that starts again, and one whose loops began in different bars, can be found.
    #[test]
    fn led_chords_can_start_again() {
        let mut led = one_layer("chords = \"<1 6>\"", "pattern = \"<chord _ chord>\"").unwrap();
        led.chords_since = 3;
        led.layers.get_mut("a").unwrap().since = 2;
        assert_eq!(led.notes(3, &["a".to_string()])[0].pitches.len(), 3);
        assert!((3..200).all(|bar| led.notes(bar, &[]).iter().all(|n| n.pitches.len() == 3)));
    }

    /// A type sets 9, 11 and 13 too, and so 2, 4 and 6. `chord` plays five notes: it leaves out the
    /// third of a major 11th, and the fifth and 11th of a 13th.
    #[test]
    fn chords_can_have_more_than_sevenths() {
        let chords = "chords = \"<5dom9 b2maj13 1dom11>\"";
        let read = |pattern: &str| one_layer(chords, &format!("pattern = \"{pattern}\"")).unwrap();
        let steps = read("[2,4,6,9,11,13,16]");
        let ninth = [370.0, 440.0, 523.0, 740.0, 880.0, 1047.0, 1480.0];
        assert_eq!(pitches(&steps, 0), [ninth]);
        let thirteenth = [262.0, 330.0, 392.0, 523.0, 659.0, 784.0, 1047.0];
        assert_eq!(pitches(&steps, 1), [thirteenth]);
        let led = read("chord");
        let names = |bar| -> Vec<i32> {
            let hz = pitches(&led, bar).concat();
            let above = hz
                .iter()
                .map(|hz| (12.0 * (hz / 220.0).log2()).round() as i32);
            let mut names: Vec<_> = above.map(|above| above.rem_euclid(12)).collect();
            names.sort();
            names
        };
        assert_eq!(names(0), [2, 5, 7, 9, 11]);
        assert_eq!(names(1), [0, 1, 3, 5, 10]);
        assert_eq!(names(2), [0, 2, 5, 7, 10]);
    }

    /// An added note is played by `chord` too, and brings no seventh. Without a type, the rest comes
    /// from the key, and so does a step that isn't set.
    #[test]
    fn chords_can_have_added_notes() {
        let chords = "chords = \"<1add9 4majoradd13 5dom7addb9>\"";
        let read = |pattern: &str| one_layer(chords, &format!("pattern = \"{pattern}\"")).unwrap();
        let steps = read("[1,3,5,7,9,13]");
        assert_eq!(
            pitches(&steps, 0),
            [[220.0, 262.0, 330.0, 392.0, 494.0, 698.0]]
        );
        assert_eq!(
            pitches(&steps, 1),
            [[294.0, 370.0, 440.0, 523.0, 659.0, 988.0]]
        );
        assert_eq!(
            pitches(&steps, 2),
            [[330.0, 415.0, 494.0, 587.0, 698.0, 1047.0]]
        );
        let heard = |bar| pitches(&read("chord"), bar).concat().len();
        assert_eq!([heard(0), heard(1), heard(2)], [5; 3]);
        let four = one_layer("chords = \"1add9\"", "pattern = \"chord\"").unwrap();
        assert_eq!(four.notes(0, &[])[0].pitches.len(), 4);
        let all = one_layer("chords = \"1dom7addb9add#11addb13\"", "pattern = \"chord\"").unwrap();
        assert_eq!(all.notes(0, &[])[0].pitches.len(), 7);
    }

    /// Strict allows a type of chord if all of its notes are in the key.
    #[test]
    fn strict_checks_the_chords() {
        let strict = |chords: &str| {
            let top = format!("strict = true\nchords = \"{chords}\"");
            one_layer(&top, "pattern = \"[1,3,5,7]\"").is_ok()
        };
        assert!(strict("<1 1min7 7dom7 5sus4>"));
        assert!(!strict("5major") && !strict("b2maj7"));
        assert!(strict("<7dom9 4min13 6maj13>") && !strict("5min9"));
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

    /// A completed groove sounds the same without the sounds it was made from, also where the
    /// layer's settings replace some of the sound's.
    #[test]
    fn complete_grooves_need_no_sounds() {
        let text = "tempo = 90\nkey = \"A minor\"\nlayers.plain.pattern = \"1\"\n\
                    layers.bell = { pattern = \"1\", sound = \"glass\" }\n\
                    layers.bass = { pattern = \"1\", sound = \"round-bass\", settings.levels = [1, 0.5] }\n\
                    layers.pad = { pattern = \"1\", sound = \"warm-pad\", settings.ratios = [1, 2.7] }";
        let before = Arrangement::parse(text, &built_in).unwrap();
        let complete = before.complete(&text.parse().unwrap()).to_string();
        let none = |_: &str, _: &str| Err("no sounds".to_string());
        let after = Arrangement::parse(&complete, &none).unwrap();
        for name in ["plain", "bell", "bass", "pad"] {
            assert!(after.plays_the_same(&before, name), "{complete}");
        }
    }

    /// Applies edits to a groove with one layer, `a`, and returns the text of the result.
    fn edit(layer: &str, edits: &[&str]) -> Result<String, String> {
        let groove =
            format!("tempo = 120\nkey = \"A minor\"\n[layers.a]\npattern = \"1\"\n{layer}");
        let edits: Vec<_> = edits.iter().map(|edit| edit.to_string()).collect();
        let table = edited(&groove.parse().unwrap(), &edits)?;
        Arrangement::from_table(&table, &built_in)?;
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
        let read =
            |text: &str| Arrangement::parse(&format!("tempo = 90\n{text}"), &built_in).unwrap();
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
        new.begin(0);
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

    /// A note takes the accent that it starts on, whatever the two loops' lengths, and so does a
    /// chord. A held note that starts again takes the one of that moment.
    #[test]
    fn notes_take_their_accents() {
        let accents = |layer: &str, bar, restart: &[String]| -> Vec<f64> {
            let arrangement = one_layer("", layer).unwrap();
            let notes = arrangement.notes(bar, restart);
            notes.iter().map(|note| note.accent).collect()
        };
        let all = |layer: &str, bar| accents(layer, bar, &[]);
        assert_eq!(all("pattern = \"1 1\"", 0), [1.0, 1.0]);
        let hat = "pattern = \"1 1 1 1 1 1\"\naccents = \"1 0.5 <0.2 0>\"";
        assert_eq!(all(hat, 0), [1.0, 1.0, 0.5, 0.5, 0.2, 0.2]);
        assert_eq!(all(hat, 1), [1.0, 1.0, 0.5, 0.5, 0.0, 0.0]);
        let chord = "pattern = \"~ [1,3]\"\naccents = \"1 0.5\"";
        assert_eq!(all(chord, 0), [0.5]);
        let held = "pattern = \"<1 _>\"\naccents = \"<1 0.5>\"";
        assert_eq!(accents(held, 1, &["a".to_string()]), [0.5]);
    }

    /// New accents begin where they land and leave the notes alone, and new notes leave them alone.
    #[test]
    fn accents_loop_by_themselves() {
        let read = |layer: &str| one_layer("", layer).unwrap();
        let old = read("pattern = \"<1 2>\"\naccents = \"<1 0.5>\"");
        let at = |new: &Arrangement, bar| {
            let note = &new.notes(bar, &[])[0];
            (note.pitches[0].round(), note.accent)
        };
        let mut accents = read("pattern = \"<1 2>\"\naccents = \"<0.8 0.3>\"");
        accents.follow_on(&old, 3);
        assert_eq!(at(&accents, 3), (247.0, 0.8));
        assert!(accents.plays_the_same(&old, "a"));
        let mut pattern = read("pattern = \"<3 1>\"\naccents = \"<0.8 0.3>\"");
        pattern.follow_on(&accents, 4);
        assert_eq!(at(&pattern, 4), (262.0, 0.3));
    }

    /// Returns the starts and lengths of the notes in a bar, in twelfths of a beat of four.
    fn times(arrangement: &Arrangement, bar: u64) -> Vec<(f64, f64)> {
        let twelfths = |time: f64| (time * 48.0 * 1e6).round() / 1e6;
        let notes = arrangement.notes(bar, &[]);
        notes
            .iter()
            .map(|note| (twelfths(note.start), twelfths(note.length)))
            .collect()
    }

    /// Swing moves what is between the beats, or between the eighths with the finer grid, and the
    /// notes still follow each other. A layer can have its own.
    #[test]
    fn swing_moves_the_offbeats() {
        let eighths = "pattern = \"1 1 ~ 1 1 _ ~ ~\"";
        let read = |top: &str, layer: &str| times(&one_layer(top, layer).unwrap(), 0);
        let straight = [(0.0, 6.0), (6.0, 6.0), (18.0, 6.0), (24.0, 12.0)];
        let swung = [(0.0, 9.0), (9.0, 3.0), (21.0, 3.0), (24.0, 12.0)];
        assert_eq!(read("", eighths), straight);
        assert_eq!(read("swing = 0.75", eighths), swung);
        assert_eq!(read("swing = 0.75\nswing-grid = 16", eighths), straight);
        assert_eq!(read("", &format!("{eighths}\nswing = 0.75")), swung);
        assert_eq!(
            read("swing = 0.75", &format!("{eighths}\nswing = 0.5")),
            straight
        );
        let sixteenths = "pattern = \"[1 1 1 1] ~ ~ ~\"\nswing-grid = 16";
        let swung = [(0.0, 4.5), (4.5, 1.5), (6.0, 4.5), (10.5, 1.5)];
        assert_eq!(read("swing = 0.75", sixteenths), swung);
    }

    /// A swung note keeps the chord and the accent it was written on, and a chord stays together.
    #[test]
    fn swing_keeps_chords_and_accents() {
        let layer = "pattern = \"~ [1,3] ~ 1 ~ 1 ~ 1\"\naccents = \"1 1 1 0.5 1 1 1 1\"";
        let top = "swing = 0.75\nchords = \"[1 6 6 6 6 6 6 6] 1 1 1\"";
        let swung = one_layer(top, layer).unwrap();
        let straight = one_layer(&top.replace("0.75", "0.5"), layer).unwrap();
        assert_eq!(pitches(&swung, 0), pitches(&straight, 0));
        let accents: Vec<_> = swung.notes(0, &[]).iter().map(|note| note.accent).collect();
        assert_eq!(accents, [1.0, 0.5, 1.0, 1.0]);
    }

    /// New swing changes only the layers whose notes it moves, so a pad on the beat rings on.
    #[test]
    fn swing_leaves_the_beat_alone() {
        let read =
            |top: &str, pattern: &str| one_layer(top, &format!("pattern = \"{pattern}\"")).unwrap();
        let same =
            |pattern: &str| read("swing = 0.6", pattern).plays_the_same(&read("", pattern), "a");
        assert!(same("<[1,3,5] _>") && same("1 ~ 1 1"));
        assert!(!same("1 1 1 1 1 1 1 1") && !same("<1 1 [1 1 1]>"));
        let finer = read("swing-grid = 16", "1 1 1 1 1 1 1 1");
        assert!(finer.plays_the_same(&read("", "1 1 1 1 1 1 1 1"), "a"));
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
            "chords = \"[1,3]\"",
            "chords = \"b7\"",
            "tuning = \"odd\"",
            "nonsense = 1",
            "swing = 0.4",
            "swing = 0.8",
            "swing = nan",
            "swing-grid = 4",
        ] {
            assert!(one_layer(top, fine).is_err(), "{top}");
        }
        for layer in [
            "sound = \"warm-pad\"",
            "pattern = \"1\"\nsound = \"nothing\"",
            "pattern = \"1\"\noctave = 10",
            "pattern = \"1\"\nlevel = 1.1",
            "pattern = \"1\"\naccents = \"2\"",
            "pattern = \"1\"\nswing = 1",
            "pattern = \"1\"\nswing-grid = 12",
            "pattern = \"1\"\naccents = \"1 ~\"",
            "pattern = \"1\"\naccents = \"[1,0.5]\"",
            "pattern = \"1\"\npitch = 60",
            "pattern = \"1\"\nfollow = \"none\"",
            "pattern = \"chord\"\nfollow = \"key\"",
            "pattern = \"chord\"\nfollow = \"none\"\npitch = 60",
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
            assert!(Arrangement::parse(text, &built_in).is_err(), "{text}");
        }
    }
}
