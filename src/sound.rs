//! A sound: its options, and the samples generated from them.

mod additive;
mod drive;
mod fm;
mod movement;
mod noise;
mod stereo;
mod string;
mod subtractive;
mod unison;

use additive::{Harmonics, Partial, Series};
use drive::{Drive, MAX_SHARE};
use fm::{Fm, Modulator};
use movement::Movement;
use noise::Noise;
use rodio::{ChannelCount, SampleRate, Source};
use serde::{Deserialize, Serialize};
use std::{f64::consts::TAU, num::NonZero, time::Duration};
use stereo::{Stereo, gains};
use string::{PluckedString, Strings};
use subtractive::{CutoffType, Filter};
use unison::Unison;

/// Lowest pitch: about the limit of hearing. It also keeps a pitch under 1200 harmonics, which
/// usually play in real time, but not with FM at high sample rates or with many unison copies.
pub const MIN_HZ: f64 = 20.0;
/// Partials at or above this are inaudible and are dropped.
const MAX_HZ: f64 = 24_000.0;
/// How many more sine waves an FM modulator is as much work as, rounded up from 1.7 to 1.85, measured
/// on one Mac.
const MODULATOR_SINES: usize = 2;
/// How many sine waves a filter is as much work as, rounded up from measurements on one Mac.
const FILTER_SINES: usize = 3;
/// How many more a filter is that wobbles, measured in the same way.
const WOBBLE_SINES: usize = 2;
/// How many sine waves movement is as much work as, whatever moves, measured in the same way.
const MOVEMENT_SINES: usize = 3;
/// Fade at each end, so the tone doesn't start or stop with a click.
const FADE_SECS: f64 = 0.01;
/// The sounds that come with the program, by name.
pub const BUILT_IN: [(&str, &str); 7] = [
    ("glass", include_str!("../sounds/glass.toml")),
    ("hi-hat", include_str!("../sounds/hi-hat.toml")),
    ("kick", include_str!("../sounds/kick.toml")),
    ("pluck", include_str!("../sounds/pluck.toml")),
    ("round-bass", include_str!("../sounds/round-bass.toml")),
    ("snare", include_str!("../sounds/snare.toml")),
    ("warm-pad", include_str!("../sounds/warm-pad.toml")),
];

/// The options that describe a sound, both on the command line and in a config file.
///
/// An option that is `None` was not given, so its default applies.
#[derive(clap::Args, Clone, Deserialize, Default, PartialEq, Serialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Options {
    /// Fundamental pitches in Hz, comma separated, all played at once [default: 440]
    #[arg(short, long, value_delimiter = ',')]
    pub pitches: Option<Vec<f64>>,

    /// Number of overtones above each fundamental [default: 8]
    #[arg(short, long)]
    pub overtones: Option<u32>,

    /// Peak volume, 0.0 to 1.0 [default: 0.3]
    #[arg(short, long)]
    pub volume: Option<f64>,

    /// Length in seconds [default: 2]
    #[arg(short, long)]
    pub duration: Option<f64>,

    /// How fast overtones fade: harmonic n has amplitude 1/n^rolloff, 0 = all equal [default: 1]
    #[arg(short, long)]
    pub rolloff: Option<f64>,

    /// Which harmonics the overtones use; the fundamental always plays [default: all]
    #[arg(long)]
    pub harmonics: Option<Harmonics>,

    /// Relative level of the fundamental, then of each overtone, comma separated; harmonics not
    /// listed don't play. Replaces overtones and rolloff
    #[arg(short, long, value_delimiter = ',', conflicts_with_all = ["overtones", "rolloff"])]
    pub levels: Option<Vec<f64>>,

    /// Stretch overtones sharp like a stiff string, 0 = exact multiples, 0.0005 = roughly a piano
    /// [default: 0]
    #[arg(short, long)]
    pub inharmonicity: Option<f64>,

    /// Exact frequency of each partial as a multiple of the pitch, comma separated, e.g. for
    /// bells; include 1 to hear the pitch itself. Replaces overtones, harmonics and inharmonicity
    #[arg(
        long,
        value_delimiter = ',',
        conflicts_with_all = ["overtones", "harmonics", "inharmonicity"]
    )]
    pub ratios: Option<Vec<f64>>,

    /// Play this many copies of each pitch, slightly out of tune with each other, 1 to 7
    /// [default: 1]
    #[arg(long)]
    pub unison: Option<u32>,

    /// How far the outer copies are above and below the pitch, in cents, hundredths of a semitone.
    /// Needs unison [default: 10]
    #[arg(long)]
    pub detune: Option<f64>,

    /// Seconds for the fundamental to ring out to silence (-60 dB); a partial at n times the pitch
    /// takes 1/n as long. 0 = steady tone [default: 0]
    #[arg(long)]
    pub decay: Option<f64>,

    /// Seconds to swell up to full volume, 0 = start at once [default: 0]
    #[arg(short, long)]
    pub attack: Option<f64>,

    /// Level that the sound falls to after the attack and then holds, as a share of the volume:
    /// 1 = stay at full volume, 0 = fall to silence [default: 1]
    #[arg(long)]
    pub sustain: Option<f64>,

    /// Seconds the fall to the sustain level takes. Needs sustain [default: 0.2]
    #[arg(long)]
    pub sustain_time: Option<f64>,

    /// Seconds to fade out at the end, within the duration, 0 = stop at once [default: 0]
    #[arg(long)]
    pub release: Option<f64>,

    /// Frequency of the FM modulator as a multiple of the pitch: whole numbers sound harmonic, most
    /// others clangy. Needs fm-depth [default: 1]
    #[arg(long)]
    pub fm_ratio: Option<f64>,

    /// Strength of the FM modulation, which adds overtones of its own; 1 = mild, 5 = bright.
    /// Combine with -o 0 for classic FM. 0 = off [default: 0]
    #[arg(long)]
    pub fm_depth: Option<f64>,

    /// Seconds for the FM modulation to fade away, so the sound mellows as it rings; 0 = constant
    /// [default: 0]
    #[arg(long)]
    pub fm_decay: Option<f64>,

    /// How far the pitch swings up and down, in cents, hundredths of a semitone: 20 = like a singer,
    /// 100 = wobbly. 0 = steady [default: 0]
    #[arg(long)]
    pub vibrato: Option<f64>,

    /// Swings of the vibrato per second. Needs vibrato [default: 5]
    #[arg(long)]
    pub vibrato_rate: Option<f64>,

    /// How far the loudness swings down and back: 0 = steady, 1 = to silence [default: 0]
    #[arg(long)]
    pub tremolo: Option<f64>,

    /// Swings of the tremolo per second. Needs tremolo [default: 5]
    #[arg(long)]
    pub tremolo_rate: Option<f64>,

    /// Start this many semitones above the pitch, or below it if negative, and glide to it. 0 = no
    /// glide [default: 0]
    #[arg(long, allow_negative_numbers = true)]
    pub pitch_start: Option<f64>,

    /// Seconds the pitch takes to glide from pitch-start. Needs pitch-start [default: 0.1]
    #[arg(long)]
    pub pitch_time: Option<f64>,

    /// How much of the volume is noise, a hiss without a pitch, for drums and breath: 0 = none,
    /// 1 = only noise. It fades with decay [default: 0]
    #[arg(long)]
    pub noise: Option<f64>,

    /// How much of the volume is a plucked string, like a guitar or harp: 0 = none, 1 = only the
    /// string. It rings out with decay [default: 0]
    #[arg(long)]
    pub string: Option<f64>,

    /// How bright the string rings: its overtones at this many Hz last half a second, higher ones
    /// less. 1500 = soft, 10000 = metallic. Needs string [default: 4000]
    #[arg(long)]
    pub string_tone: Option<f64>,

    /// Overdrive the whole sound before it is filtered, like an amplifier turned up too far: 1 = warm,
    /// 3 = gritty, 10 = fuzz. 0 = clean [default: 0]
    #[arg(long)]
    pub drive: Option<f64>,

    /// Remove low frequencies from the whole sound: those below this many Hz, increasingly.
    /// 0 = keep them [default: 0]
    #[arg(long)]
    pub low_cut: Option<f64>,

    /// Low-pass filter for the whole sound: frequencies above this many Hz are increasingly
    /// removed. 0 = no filter [default: 0]
    #[arg(long)]
    pub cutoff: Option<f64>,

    /// What the cutoff keeps: low = everything below it, band = only what is around it. Needs cutoff
    /// [default: low]
    #[arg(long)]
    pub cutoff_type: Option<CutoffType>,

    /// How strongly the filter boosts frequencies near the cutoff: 0.7 = no boost, 5 = nasal,
    /// 20 = whistling. Needs cutoff [default: 0.7]
    #[arg(long)]
    pub resonance: Option<f64>,

    /// Glide the filter from cutoff to this many Hz, down or up, then hold it there. Needs cutoff
    /// [default: no glide]
    #[arg(long)]
    pub cutoff_end: Option<f64>,

    /// Seconds the filter takes to glide to cutoff-end [default: the whole duration]
    #[arg(long)]
    pub cutoff_time: Option<f64>,

    /// Sweep the cutoff up and down by this many octaves each way, 0 = keep it still. Needs cutoff
    /// [default: 0]
    #[arg(long)]
    pub cutoff_wobble: Option<f64>,

    /// Sweeps of the cutoff per second. Needs cutoff-wobble [default: 1]
    #[arg(long)]
    pub wobble_rate: Option<f64>,

    /// Play the same sound left and right, without any stereo spread. --mono=false overrides the
    /// config file [default: false]
    #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "true")]
    pub mono: Option<bool>,

    /// How far apart the pitches of a chord are, the first on the left and the last on the right:
    /// 0 = all in the center, 1 = as far as possible [default: 0.5]
    #[arg(long)]
    pub pitch_spread: Option<f64>,

    /// How far overtones are moved left and right of their pitch, some to each side: 0 = not at
    /// all, 1 = as far as possible [default: 0.5]
    #[arg(long)]
    pub overtone_spread: Option<f64>,

    /// How far apart the copies of a pitch are, the lowest on the left: 0 = all in the same place,
    /// 1 = as far as possible. Needs unison [default: 0]
    #[arg(long)]
    pub unison_spread: Option<f64>,
}

impl Options {
    /// Returns the built-in sound of this name, if there is one.
    pub fn built_in(name: &str) -> Option<Self> {
        let (_, text) = BUILT_IN.iter().find(|(known, _)| *known == name)?;
        Some(toml::from_str(text).expect("built-in sounds are valid"))
    }

    /// Combines command line options with those from the config file; the command line wins.
    ///
    /// `levels` replaces `overtones` and `rolloff`, and `ratios` replaces `overtones`, `harmonics`
    /// and `inharmonicity`. An option on the command line therefore also overrides whatever
    /// replaces it in the file, and the other way round. The result never has both, so it can be
    /// saved as a file.
    ///
    /// # Errors
    ///
    /// Fails if the file itself combines options that replace each other. Clap has already checked
    /// the command line.
    pub fn merge(self, file: Self) -> Result<Self, String> {
        if file.levels.is_some() && (file.overtones.is_some() || file.rolloff.is_some()) {
            return Err("config file: levels cannot be combined with overtones or rolloff".into());
        }
        if file.ratios.is_some()
            && (file.overtones.is_some()
                || file.harmonics.is_some()
                || file.inharmonicity.is_some())
        {
            return Err(
                "config file: ratios cannot be combined with overtones, harmonics or inharmonicity"
                    .into(),
            );
        }
        let replaces_levels = self.overtones.is_some() || self.rolloff.is_some();
        let replaces_ratios =
            self.overtones.is_some() || self.harmonics.is_some() || self.inharmonicity.is_some();
        let ratios = self.ratios.or(file.ratios.filter(|_| !replaces_ratios));
        let levels = self.levels.or(file.levels.filter(|_| !replaces_levels));

        Ok(Self {
            pitches: self.pitches.or(file.pitches),
            overtones: self
                .overtones
                .or(file.overtones)
                .filter(|_| levels.is_none() && ratios.is_none()),
            volume: self.volume.or(file.volume),
            duration: self.duration.or(file.duration),
            rolloff: self.rolloff.or(file.rolloff).filter(|_| levels.is_none()),
            harmonics: self
                .harmonics
                .or(file.harmonics)
                .filter(|_| ratios.is_none()),
            levels,
            inharmonicity: self
                .inharmonicity
                .or(file.inharmonicity)
                .filter(|_| ratios.is_none()),
            ratios,
            unison: self.unison.or(file.unison),
            detune: self.detune.or(file.detune),
            decay: self.decay.or(file.decay),
            attack: self.attack.or(file.attack),
            sustain: self.sustain.or(file.sustain),
            sustain_time: self.sustain_time.or(file.sustain_time),
            release: self.release.or(file.release),
            fm_ratio: self.fm_ratio.or(file.fm_ratio),
            fm_depth: self.fm_depth.or(file.fm_depth),
            fm_decay: self.fm_decay.or(file.fm_decay),
            vibrato: self.vibrato.or(file.vibrato),
            vibrato_rate: self.vibrato_rate.or(file.vibrato_rate),
            tremolo: self.tremolo.or(file.tremolo),
            tremolo_rate: self.tremolo_rate.or(file.tremolo_rate),
            pitch_start: self.pitch_start.or(file.pitch_start),
            pitch_time: self.pitch_time.or(file.pitch_time),
            noise: self.noise.or(file.noise),
            string: self.string.or(file.string),
            string_tone: self.string_tone.or(file.string_tone),
            drive: self.drive.or(file.drive),
            low_cut: self.low_cut.or(file.low_cut),
            cutoff: self.cutoff.or(file.cutoff),
            cutoff_type: self.cutoff_type.or(file.cutoff_type),
            resonance: self.resonance.or(file.resonance),
            cutoff_end: self.cutoff_end.or(file.cutoff_end),
            cutoff_time: self.cutoff_time.or(file.cutoff_time),
            cutoff_wobble: self.cutoff_wobble.or(file.cutoff_wobble),
            wobble_rate: self.wobble_rate.or(file.wobble_rate),
            mono: self.mono.or(file.mono),
            pitch_spread: self.pitch_spread.or(file.pitch_spread),
            overtone_spread: self.overtone_spread.or(file.overtone_spread),
            unison_spread: self.unison_spread.or(file.unison_spread),
        })
    }
}

/// Returns the frequency limit in Hz for a sample rate: partials must stay below it.
///
/// This is [`MAX_HZ`], or half the sample rate if that is lower. At or above half the rate,
/// partials would alias, which means they come out at wrong pitches.
pub fn max_hz(rate: SampleRate) -> f64 {
    MAX_HZ.min(f64::from(rate.get()) / 2.0)
}

/// A sound ready to play: its partials and noise, and the samples generated from them one at a time.
///
/// Samples are computed as they are needed, so long sounds use no extra memory.
pub struct Tone {
    /// The sine waves to add up.
    partials: Vec<Partial>,
    /// The FM modulator of each partial, in the same order.
    modulators: Vec<Modulator>,
    /// The left and right gain of each partial, in the same order.
    gains: Vec<[f64; 2]>,
    /// Seconds that each partial is ahead with its modulator, in the same order: 0 unless there are
    /// copies. Together, because a shift between the two would give each copy another tone, and some a
    /// constant offset.
    starts: Vec<f64>,
    /// How the pitch and the loudness move.
    movement: Movement,
    /// Seconds that the pitch is ahead of the time, which grow while it is raised. A pitch that
    /// doesn't move keeps this at exactly 0.
    ahead: f64,
    /// The noise that is added to the partials, if any.
    noise: Option<Noise>,
    /// The plucked strings that are added too, one for each copy of each pitch.
    strings: Vec<PluckedString>,
    /// The overdrive that the sum goes through, if any.
    drive: Option<Drive>,
    /// The filters that it goes through then, one after the other.
    filters: Vec<Filter>,
    /// The right sample, while it waits for the left one to be played.
    right: Option<rodio::Sample>,
    /// Index of the next pair of left and right samples.
    position: u64,
    /// Total number of pairs.
    length: u64,
    /// Seconds to swell up to full volume.
    attack: f64,
    /// Share of the volume that is held after the attack.
    sustain: f64,
    /// Seconds to fall to that share.
    sustain_time: f64,
    /// Seconds to fade out at the end.
    release: f64,
    /// Pairs of samples per second.
    rate: SampleRate,
}

impl Tone {
    /// Builds the tone from the merged options.
    ///
    /// Options from a file must go through [`Options::merge`] first, which rejects those that
    /// conflict.
    ///
    /// `rate` should be the device's own, because rodio's rate conversion distorts high partials.
    ///
    /// Partials that ever reach [`max_hz`] as the pitch moves are dropped. Amplitudes are then scaled to add up to the
    /// volume in the louder channel, less the shares of the noise and the strings, so the mix can never clip. FM only shifts phases, so it doesn't
    /// change that, and the filter keeps to the volume itself.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if an option is out of range, or if no partial is left to
    /// play.
    pub fn new(options: Options, rate: SampleRate) -> Result<Self, String> {
        let series = Series::new(&options)?;
        let fm = Fm::new(&options)?;
        let movement = Movement::new(&options)?;
        let unison = Unison::new(&options)?;
        let mut stereo = Stereo::new(&options)?;
        let volume = options.volume.unwrap_or(0.3);
        let duration = options.duration.unwrap_or(2.0);
        let noise = Noise::new(&options, volume)?;
        let strings = Strings::new(&options)?;
        let string_share = strings.as_ref().map_or(0.0, |strings| strings.share);
        let tonal = 1.0 - (options.noise.unwrap_or(0.0) + string_share);
        if tonal < 0.0 {
            return Err("noise and string must not add up to more than 1".into());
        }
        let drive = Drive::new(&options, volume, rate)?;
        let low_cut = Filter::low_cut(&options, volume, rate)?;
        let cutoff = Filter::new(&options, volume, duration, rate)?;
        let pitches = options.pitches.unwrap_or(vec![440.0]);
        let attack = options.attack.unwrap_or(0.0);
        let sustain = options.sustain.unwrap_or(1.0);
        let sustain_time = options.sustain_time.unwrap_or(0.2);
        let release = options.release.unwrap_or(0.0);

        let max_hz = match drive {
            Some(_) => max_hz(rate).min(MAX_SHARE * f64::from(rate.get())),
            None => max_hz(rate),
        };
        let max_hz = max_hz / movement.highest();
        let highest_partial = max_hz / unison.highest();
        let highest_pitch = match strings {
            Some(_) => {
                let raised = movement.highest() * unison.highest();
                highest_partial.min(Strings::max_hz(rate) / raised)
            }
            None => highest_partial,
        };
        let raised = movement.highest() * unison.highest() > 1.0;
        let reason = match (highest_pitch < highest_partial, raised) {
            (true, true) => ", because of string, and vibrato, pitch-start or detune",
            (true, false) => ", because of string",
            (false, true) => ", because vibrato, pitch-start or detune raises them",
            (false, false) => "",
        };
        if pitches.is_empty() || !pitches.iter().all(|&hz| hz >= MIN_HZ && hz < highest_pitch) {
            return Err(format!(
                "pitches must be one or more values from {MIN_HZ} to below {highest_pitch:.0} Hz{reason}"
            ));
        }
        if !(0.0..=1.0).contains(&volume) {
            return Err("volume must be between 0.0 and 1.0".into());
        }
        if !(duration.is_finite() && duration > 0.0) {
            return Err("duration must be greater than 0".into());
        }
        if !(attack.is_finite() && attack >= 0.0) {
            return Err("attack must be 0 or greater".into());
        }
        if !(0.0..=1.0).contains(&sustain) {
            return Err("sustain must be between 0.0 and 1.0".into());
        }
        if !(sustain_time.is_finite() && sustain_time > 0.0) {
            return Err("sustain-time must be greater than 0".into());
        }
        if !(release.is_finite() && release >= 0.0) {
            return Err("release must be 0 or greater".into());
        }

        let audible = pitches.iter().enumerate().filter(|_| tonal > 0.0);
        let (mut partials, mut modulators) = (Vec::new(), Vec::new());
        let (mut sides, mut starts) = (Vec::new(), Vec::new());
        let (mut left, mut right) = (0.0, 0.0);
        for (i, &pitch) in audible {
            let pitch_place = stereo.pitch_place(i, pitches.len());
            for (hz, amplitude, decay_rate) in series.partials(pitch, highest_partial) {
                let place = if hz > pitch {
                    stereo.overtone_place(pitch_place, amplitude)
                } else {
                    pitch_place
                };
                for copy in unison.copies() {
                    let side = gains(stereo.copy_place(place, copy.place));
                    left += amplitude * side[0];
                    right += amplitude * side[1];
                    let (pitch, hz) = (pitch * copy.ratio, hz * copy.ratio);
                    partials.push((hz, amplitude, decay_rate));
                    modulators.push(fm.modulator(pitch, hz, max_hz));
                    sides.push(side);
                    starts.push(copy.start / hz);
                }
            }
        }
        let total = f64::max(left, right);
        if tonal > 0.0 && !(total.is_finite() && total > 0.0) {
            return Err(format!(
                "nothing to play: at least one partial below {highest_partial:.0} Hz needs a level above 0{reason}"
            ));
        }
        for (_, amplitude, _) in &mut partials {
            *amplitude *= tonal * volume / total;
        }

        let mut plucked = Vec::new();
        if let Some(strings) = strings {
            let mut sides = Vec::new();
            for (i, pitch) in pitches.iter().enumerate() {
                let place = stereo.pitch_place(i, pitches.len());
                for copy in unison.copies() {
                    let side = gains(stereo.copy_place(place, copy.place));
                    sides.push((pitch * copy.ratio, side));
                }
            }
            let total = |side: usize| sides.iter().map(|(_, gains)| gains[side]).sum::<f64>();
            let loudness = string_share * volume / total(0).max(total(1));
            for (hz, gains) in sides {
                let gains = gains.map(|gain| gain * loudness);
                plucked.push(strings.pluck(hz, movement.lowest(), gains, rate));
            }
        }

        Ok(Self {
            partials,
            modulators,
            gains: sides,
            starts,
            movement,
            ahead: 0.0,
            noise,
            strings: plucked,
            drive,
            filters: low_cut.into_iter().chain(cutoff).collect(),
            right: None,
            position: 0,
            length: (duration * f64::from(rate.get())).ceil() as u64,
            attack,
            sustain,
            sustain_time,
            release,
            rate,
        })
    }

    /// Returns how many sine waves have to be computed for each sample, which is most of the work.
    /// A modulator is as much as [`MODULATOR_SINES`], noise about as much as one, each filter as
    /// [`FILTER_SINES`], a wobble as [`WOBBLE_SINES`] more, and movement as [`MOVEMENT_SINES`]. The
    /// strings and the drive know their own.
    pub fn sines(&self) -> usize {
        let modulated = self.modulators.iter().filter(|m| m.is_active()).count();
        let noise = usize::from(self.noise.is_some());
        let movement = MOVEMENT_SINES * usize::from(self.movement.is_active());
        let wobbling = self.filters.iter().filter(|f| f.wobbles()).count();
        let filters = FILTER_SINES * self.filters.len() + WOBBLE_SINES * wobbling;
        let drive = self.drive.as_ref().map_or(0, Drive::sines);
        let strings = self.strings.len() * PluckedString::sines(self.movement.moves_pitch());
        let waves = self.partials.len() + MODULATOR_SINES * modulated;
        waves + noise + strings + movement + drive + filters
    }

    /// Returns the volume at the current position, from 0 to 1, as set by attack, sustain and
    /// release.
    ///
    /// The release is multiplied with the fall to the sustain level, so it starts from wherever that
    /// has got to. Each of the three lasts at least [`FADE_SECS`] to prevent clicks. Sounds too short
    /// for that use a quarter of their length, so they still reach full volume.
    fn envelope(&self) -> f64 {
        let rate = f64::from(self.rate.get());
        let secs = self.position as f64 / rate;
        let remaining = (self.length - self.position) as f64 / rate;
        let shortest = FADE_SECS.min(self.length as f64 / rate / 4.0);
        let attack = shortest.max(self.attack);
        let fade_in = secs / attack;
        let fade_out = remaining / shortest.max(self.release);
        let fallen = ((secs - attack) / shortest.max(self.sustain_time)).clamp(0.0, 1.0);
        fade_in.min(fade_out).min(1.0) * (1.0 - (1.0 - self.sustain) * fallen)
    }
}

impl Iterator for Tone {
    type Item = rodio::Sample;

    /// Returns the next sample, the filtered sum of all partials and the noise, or `None` at the end.
    ///
    /// Left and right samples take turns, as rodio expects, and each pair is computed together.
    ///
    /// The envelope comes after the filter, whose ringing would otherwise end in a click. Partials
    /// that don't decay skip the exponential, which takes about a fifth of their time.
    fn next(&mut self) -> Option<Self::Item> {
        if let Some(right) = self.right.take() {
            return Some(right);
        }
        if self.position >= self.length {
            return None;
        }
        let secs = self.position as f64 / f64::from(self.rate.get());
        let clock = secs + self.ahead;
        let mut envelope = self.envelope();
        let mut pitch = 1.0;
        if self.movement.is_active() {
            envelope *= self.movement.loudness(secs);
            pitch = self.movement.pitch(secs);
            self.ahead += (pitch - 1.0) / f64::from(self.rate.get());
        }
        self.position += 1;

        let mut wave = [0.0; 2];
        let places = self.gains.iter().zip(&self.starts);
        let partials = self.partials.iter().zip(&self.modulators).zip(places);
        for ((&(hz, amplitude, decay_rate), modulator), (gains, start)) in partials {
            let clock = clock + start;
            let phase = TAU * hz * clock + modulator.phase(secs, clock);
            let fade = if decay_rate == 0.0 {
                1.0
            } else {
                (-decay_rate * secs).exp()
            };
            let sample = amplitude * fade * phase.sin();
            wave[0] += sample * gains[0];
            wave[1] += sample * gains[1];
        }
        if let Some(noise) = &mut self.noise {
            let sample = noise.sample(secs);
            wave = wave.map(|side| side + sample);
        }
        for string in &mut self.strings {
            let [left, right] = string.sample(pitch);
            wave = [wave[0] + left, wave[1] + right];
        }
        if let Some(drive) = &mut self.drive {
            wave = drive.apply(wave);
        }
        for filter in &mut self.filters {
            wave = filter.apply(wave, secs);
        }
        let [left, right] = wave.map(|sample| (sample * envelope) as rodio::Sample);
        self.right = Some(right);
        Some(left)
    }
}

impl Source for Tone {
    /// Returns `None`, because the channel count and sample rate never change.
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    /// Returns 2, also for mono, where both channels are the same.
    fn channels(&self) -> ChannelCount {
        const { NonZero::new(2).unwrap() }
    }

    /// Returns the rate the tone was built for.
    fn sample_rate(&self) -> SampleRate {
        self.rate
    }

    /// Returns `None`, which rodio takes as unknown. Nothing here needs it.
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Args;
    use clap::Parser;

    /// Sample rate for tests that don't depend on one.
    const RATE: u32 = 48_000;

    /// Returns a sample rate in the type rodio uses.
    fn rate(hz: u32) -> SampleRate {
        NonZero::new(hz).unwrap()
    }

    /// Returns the loudest sample in the 20 ms starting at `secs`.
    fn peak(samples: &[f64], secs: f64) -> f64 {
        let from = (secs * f64::from(RATE)) as usize;
        let window = &samples[from..from + RATE as usize / 50];
        window.iter().fold(0.0, |max, s| max.max(s.abs()))
    }

    /// Returns the amplitude of the sine wave at `hz` in one second of samples, whatever its phase.
    fn level(samples: &[f64], hz: f64) -> f64 {
        let rate = samples.len() as f64;
        let (mut x, mut y) = (0.0, 0.0);
        for (i, s) in samples.iter().enumerate() {
            let (sin, cos) = (TAU * hz * i as f64 / rate).sin_cos();
            x += s * sin;
            y += s * cos;
        }
        2.0 * x.hypot(y) / rate
    }

    /// Returns the left channel of a tone.
    fn left(tone: Tone) -> Vec<f64> {
        tone.step_by(2).map(f64::from).collect()
    }

    /// Builds a tone from command line options and the text of a config file.
    fn tone(cli: &str, file: &str) -> Result<Tone, String> {
        let args = Args::parse_from(format!("tmbr {cli}").split_whitespace());
        Tone::new(
            args.options.merge(toml::from_str(file).unwrap())?,
            rate(RATE),
        )
    }

    /// The built-in sounds never change, whatever is added. Each is summed up in one number, in which
    /// every sample has another weight than its neighbors. They play for 0.1 seconds, where even the
    /// shortest is still heard as it ends, and for 5, longer than any attack and release. If this
    /// fails, fix the code and not the numbers.
    #[test]
    fn built_in_sounds_never_change() {
        let sum = |name: &str, secs: f64| {
            let options = Options {
                pitches: Some(vec![220.0, 330.0]),
                duration: Some(secs),
                volume: Some(1.0),
                ..Options::built_in(name).unwrap()
            };
            let mut tone = Tone::new(options, rate(RATE)).unwrap();
            if let Some(noise) = &mut tone.noise {
                noise.random.0 = 1;
            }
            for string in &mut tone.strings {
                string.random.0 = 1;
            }
            let samples = tone.zip(0..);
            let weighted = samples.map(|(s, i)| f64::from(s) * f64::from(i % 101));
            weighted.sum::<f64>()
        };
        for (name, short, long) in [
            ("glass", 121.7294, 1281.7936),
            ("hi-hat", -82.7162, -87.0577),
            ("kick", 760.9360, 655.8956),
            ("pluck", -175.8488, -8919.0611),
            ("round-bass", -68.5138, 52.6449),
            ("snare", 595.0625, 577.7296),
            ("warm-pad", 0.1614, 0.2782),
        ] {
            for (secs, expected) in [(0.1, short), (5.0, long)] {
                let sum = sum(name, secs);
                assert!((sum - expected).abs() < 0.001, "{name}, {secs} s: {sum}");
            }
        }
    }

    /// Every option reaches the sound from the file and from the command line. This names all fields,
    /// so that a new one doesn't compile until it is here. `levels` and `ratios` are apart, because
    /// they replace others.
    #[test]
    fn merge_keeps_every_option() {
        let lists = Options {
            levels: Some(vec![1.0]),
            ratios: Some(vec![2.0]),
            ..Options::default()
        };
        let others = Options {
            pitches: Some(vec![220.0]),
            overtones: Some(3),
            volume: Some(0.5),
            duration: Some(1.0),
            rolloff: Some(2.0),
            harmonics: Some(Harmonics::Odd),
            levels: None,
            inharmonicity: Some(0.1),
            ratios: None,
            unison: Some(3),
            detune: Some(20.0),
            decay: Some(1.0),
            attack: Some(1.0),
            sustain: Some(0.5),
            sustain_time: Some(1.0),
            release: Some(1.0),
            fm_ratio: Some(2.0),
            fm_depth: Some(1.0),
            fm_decay: Some(1.0),
            vibrato: Some(20.0),
            vibrato_rate: Some(6.0),
            tremolo: Some(0.5),
            tremolo_rate: Some(6.0),
            pitch_start: Some(1.0),
            pitch_time: Some(1.0),
            noise: Some(0.5),
            string: Some(0.2),
            string_tone: Some(3000.0),
            drive: Some(2.0),
            low_cut: Some(100.0),
            cutoff: Some(500.0),
            cutoff_type: Some(CutoffType::Band),
            resonance: Some(1.0),
            cutoff_end: Some(300.0),
            cutoff_time: Some(1.0),
            cutoff_wobble: Some(1.0),
            wobble_rate: Some(2.0),
            mono: Some(true),
            pitch_spread: Some(1.0),
            overtone_spread: Some(1.0),
            unison_spread: Some(1.0),
        };
        for options in [lists, others] {
            let from_file = Options::default().merge(options.clone()).unwrap();
            let from_cli = options.clone().merge(Options::default()).unwrap();
            assert!(from_file == options && from_cli == options);
        }
    }

    /// Harmonics are whole multiples of the pitch, and harmonic n has 1/n of its amplitude.
    #[test]
    fn builds_decreasing_harmonic_series() {
        let partials = tone("-p 440 -o 2 -v 1", "").unwrap().partials;
        let hz: Vec<_> = partials.iter().map(|p| p.0).collect();
        assert_eq!(hz, [440.0, 880.0, 1320.0]);
        assert!((partials[0].1 / partials[1].1 - 2.0).abs() < 1e-9);
        assert!((partials[0].1 / partials[2].1 - 3.0).abs() < 1e-9);
    }

    /// Even harmonics keep the fundamental, and the command line overrides the file.
    #[test]
    fn selects_odd_or_even_harmonics() {
        let hz = |cli, file| -> Vec<f64> {
            let partials = tone(cli, file).unwrap().partials;
            partials.iter().map(|p| p.0).collect()
        };
        let odd = "harmonics = \"odd\"";
        assert_eq!(hz("-p 100 -o 3", odd), [100.0, 300.0, 500.0, 700.0]);
        let even = hz("-p 100 -o 3 --harmonics even", odd);
        assert_eq!(even, [100.0, 200.0, 400.0, 600.0]);
    }

    /// The expected values are 200 * sqrt(1.04 / 1.01) and 300 * sqrt(1.09 / 1.01).
    #[test]
    fn inharmonicity_stretches_overtones_only() {
        let partials = tone("-p 100 -o 2", "inharmonicity = 0.01")
            .unwrap()
            .partials;
        assert_eq!(partials[0].0, 100.0);
        assert!((partials[1].0 - 202.948).abs() < 0.001);
        assert!((partials[2].0 - 311.655).abs() < 0.001);
    }

    /// Levels set each amplitude, unless the command line asks for the formula with `-o` or `-r`.
    #[test]
    fn custom_levels_replace_the_formula() {
        let file = "volume = 1\nmono = true\nlevels = [2, 0, 6]";
        let partials = |cli| tone(cli, file).unwrap().partials;
        assert_eq!(
            partials("-p 100"),
            [(100.0, 0.25, 0.0), (200.0, 0.0, 0.0), (300.0, 0.75, 0.0)]
        );
        assert_eq!(partials("-p 100 --harmonics odd")[2], (500.0, 0.75, 0.0));
        assert_eq!(partials("-l 1,1"), [(440.0, 0.5, 0.0), (880.0, 0.5, 0.0)]);
        assert_eq!(partials("-o 4").len(), 5);
        assert_eq!(partials("-r 2").len(), 9);
    }

    /// `-p 20000 -l 0,1` fails because its only audible level is above the frequency limit.
    #[test]
    fn rejects_bad_levels() {
        for cli in [
            "-l 0,0",
            "-l NaN",
            "-l inf",
            "--levels=-1",
            "-l 1000001",
            "-p 20000 -l 0,1",
        ] {
            assert!(tone(cli, "").is_err(), "{cli}");
        }
        assert!(tone("", "levels = []").is_err());
        assert!(tone("", "levels = [1]\nrolloff = 1").is_err());
        assert!(Args::try_parse_from(["tmbr", "-l", "1", "-o", "2"]).is_err());
    }

    /// Half way through its decay the fundamental is at -30 dB, and an octave up is already at -60 dB.
    #[test]
    fn higher_partials_decay_faster() {
        let level = |cli: &str, secs: f64| {
            let samples = left(tone(cli, "decay = 1\nmono = true").unwrap());
            peak(&samples, secs)
        };
        assert!((level("-v 1 --ratios 1", 0.5) - 0.0316).abs() < 0.001);
        assert!((level("-v 1 --ratios 2", 0.5) - 0.001).abs() < 0.0001);
        assert!(level("-v 1 --ratios 1 --decay 0", 0.5) > 0.99);
    }

    /// With the default rolloff, the bell's levels are 0.5, 2 and 1, scaled to add up to 1.
    ///
    /// Partials above the limit are dropped wherever they are in the list, and the command line wins
    /// whether the ratios are there or in the file.
    #[test]
    fn ratios_set_exact_frequencies() {
        let partials = |cli, file| tone(cli, file).unwrap().partials;
        let bell = "volume = 1\nmono = true\npitches = [100]\nratios = [2, 0.5, 1]";
        let expected = [
            (200.0, 0.5 / 3.5, 0.0),
            (50.0, 2.0 / 3.5, 0.0),
            (100.0, 1.0 / 3.5, 0.0),
        ];
        assert_eq!(partials("", bell), expected);
        assert_eq!(partials("-l 0,1,1", bell)[1], (50.0, 0.5, 0.0));
        assert_eq!(partials("--ratios 1,500,2", bell).len(), 2);
        assert_eq!(partials("-o 4", bell).len(), 5);
        assert_eq!(partials("-i 0", bell).len(), 9);
        assert_eq!(
            partials("--ratios 1,2", "overtones = 5\ninharmonicity = 0.1")[1].0,
            880.0
        );
    }

    /// `--ratios 100` fails because its only partial is above the frequency limit.
    #[test]
    fn rejects_bad_ratios() {
        for cli in [
            "--ratios 0",
            "--ratios inf",
            "--ratios 100",
            "--ratios 1,2 -l 1",
        ] {
            assert!(tone(cli, "").is_err(), "{cli}");
        }
        assert!(tone("", "ratios = []").is_err());
        assert!(tone("", "ratios = [1]\nharmonics = \"odd\"").is_err());
        assert!(Args::try_parse_from(["tmbr", "--ratios", "1", "-i", "0"]).is_err());
    }

    /// `-o 1` replaces the file's 5 overtones, while its pitches and rolloff still apply.
    #[test]
    fn cli_overrides_file() {
        let file = "pitches = [220, 330]\novertones = 5\nrolloff = 0";
        let partials = tone("-o 1", file).unwrap().partials;
        assert_eq!(partials.len(), 4);
        assert_eq!(partials[0].1, partials[1].1);
    }

    /// A chord never goes above the volume, and lasts exactly as long as asked. Neither does a sound
    /// that is much louder on one side, where the louder side reaches the volume.
    #[test]
    fn stays_within_volume_and_duration() {
        let samples: Vec<_> = tone("-p 220,277,330 -v 0.5 -d 0.5", "").unwrap().collect();
        assert_eq!(samples.len(), RATE as usize);
        assert!(samples.iter().all(|s| s.abs() <= 0.5));
        assert!(samples.iter().any(|s| s.abs() > 0.1));

        let lopsided = tone("-p 220 --ratios 2 -v 0.5", "").unwrap();
        let loudest = lopsided.fold(0.0, |max, s| s.abs().max(max));
        assert!((loudest - 0.5).abs() < 0.001);
    }

    /// Of 9 harmonics of 10000 Hz, only the first two are below the limit.
    #[test]
    fn drops_harmonics_above_max_hz() {
        assert_eq!(tone("-p 10000 -o 8", "").unwrap().partials.len(), 2);
    }

    /// A 5 ms sound is shorter than the two normal fades, but still starts and ends quietly.
    #[test]
    fn short_sounds_reach_full_volume() {
        let samples = left(tone("-o 0 -v 1 -d 0.005", "").unwrap());
        assert!(samples.iter().any(|&s| s > 0.99));
        assert!(samples[0] == 0.0 && samples[samples.len() - 1].abs() < 0.05);
    }

    /// The volume rises for 1 second, holds full for 1 second and falls for 2.
    #[test]
    fn attack_and_release_shape_the_volume() {
        let file = "attack = 1\nrelease = 2";
        let samples = left(tone("-o 0 -v 1 -d 4", file).unwrap());
        let level = |secs| peak(&samples, secs);
        assert!(level(0.0) < 0.03);
        assert!((level(0.5) - 0.51).abs() < 0.02);
        assert!(level(1.0) > 0.99 && level(1.97) > 0.99);
        assert!((level(3.0) - 0.5).abs() < 0.02);
        assert!(level(3.98) < 0.02);
    }

    /// After an attack of 1 second the volume falls for 2, holds for 1 and fades out from there for 1.
    /// A sound that ends during the fall still ends in silence, and one without an attack falls from
    /// full volume at once.
    #[test]
    fn sustain_holds_a_lower_level() {
        let file = "attack = 1\nsustain = 0.4\nsustain-time = 2\nrelease = 1";
        for (cli, levels) in [
            (
                "-d 5",
                [
                    (1.0, 1.0),
                    (1.99, 0.7),
                    (3.5, 0.4),
                    (4.49, 0.2),
                    (4.98, 0.0),
                ]
                .as_slice(),
            ),
            ("-d 2.5", &[(1.0, 1.0), (1.99, 0.35), (2.48, 0.0)]),
            (
                "-d 2 -a 0 --release 0 --sustain 0",
                &[(0.01, 1.0), (1.0, 0.5), (1.9, 0.05)],
            ),
        ] {
            let samples = left(tone(&format!("-p 1000 -o 0 -v 1 {cli}"), file).unwrap());
            for &(secs, expected) in levels {
                let peak = peak(&samples, secs);
                assert!((peak - expected).abs() < 0.03, "{cli} at {secs}: {peak}");
            }
        }
    }

    /// However short the fall to the sustain level is, neighboring samples stay as close as in the
    /// fades at the ends, so it doesn't click. It waits for the fade at the start, so the sound still
    /// reaches full volume.
    #[test]
    fn sustain_falls_without_a_click() {
        let samples =
            left(tone("-p 20 -o 0 -v 1 -d 1 --sustain 0 --sustain-time 1e-9", "").unwrap());
        assert!(samples.iter().any(|&s| s > 0.9));
        let steps = samples.windows(2).map(|pair| (pair[1] - pair[0]).abs());
        assert!(steps.fold(0.0, f64::max) < 0.01);
    }

    /// The limit is 22050 Hz on the slow device, and 24000 Hz however fast the device is.
    ///
    /// Measuring at 7500 Hz shows that the pitch does not shift.
    #[test]
    fn follows_the_device_rate() {
        let at = |hz| {
            let args = Args::parse_from(["tmbr", "-p", "7500", "-o", "8", "-d", "1"]);
            Tone::new(args.options, rate(hz)).unwrap()
        };
        assert_eq!(at(44_100).partials.len(), 2);
        assert_eq!(at(96_000).partials.len(), 3);
        for hz in [44_100, 96_000] {
            assert_eq!(at(hz).sample_rate().get(), hz);
            let samples = left(at(hz));
            assert_eq!(samples.len(), hz as usize);
            assert!(level(&samples, 7500.0) > 0.1 && level(&samples, 7600.0) < 0.001);
        }
    }

    /// The expected levels are the Bessel functions J0(1), J1(1) and J2(1).
    ///
    /// The lower sideband at -400 Hz is heard at 400 Hz. The command line overrides the file.
    #[test]
    fn fm_adds_sidebands() {
        let file = "fm-ratio = 1.4\nfm-depth = 9";
        let tone = tone("-p 1000 -o 0 -v 1 -d 1 --fm-depth 1", file).unwrap();
        let samples = left(tone);
        for (hz, expected) in [
            (1000.0, 0.765),
            (2400.0, 0.440),
            (400.0, 0.440),
            (3800.0, 0.115),
            (2000.0, 0.0),
        ] {
            assert!((level(&samples, hz) - expected).abs() < 0.01, "{hz}");
        }
    }

    /// Modulators follow the pitch, not the partial. Each phase is read a quarter of the way through
    /// a 200 Hz cycle, where it equals the depth.
    #[test]
    fn fm_modulates_every_overtone_at_the_same_rate() {
        let tone = tone("-p 100 -o 2 --fm-ratio 2 --fm-depth 1", "").unwrap();
        assert_eq!(tone.modulators.len(), 3);
        for modulator in &tone.modulators {
            assert!((modulator.phase(0.00125, 0.00125) - 1.0).abs() < 1e-9);
        }
    }

    /// The modulator peaks a quarter of the way through each cycle, here after 500.25 cycles, when
    /// the depth is down 30 dB. In the last second only the plain sine is left, at full volume.
    #[test]
    fn fm_decay_fades_the_depth_only() {
        let make = || tone("-p 1000 -o 0 -v 1 -d 2.1 --fm-depth 4", "fm-decay = 1").unwrap();
        let phase = make().modulators[0].phase(0.50025, 0.50025);
        assert!((phase - 4.0 * 0.0316).abs() < 0.001);

        let samples = left(make());
        let second = RATE as usize;
        assert!(level(&samples[..second], 2000.0) > 0.05);
        let end = &samples[second..2 * second];
        assert!(level(end, 1000.0) > 0.99 && level(end, 2000.0) < 0.001);
    }

    /// Sidebands at 25000 and 30000 Hz would alias to 23000 and 18000 Hz.
    #[test]
    fn fm_depth_is_limited_to_prevent_aliasing() {
        let tone = tone("-p 5000 -o 0 -v 1 -d 1 --fm-depth 50", "").unwrap();
        let samples = left(tone);
        assert!(level(&samples, 10_000.0) > 0.3);
        assert!(level(&samples, 23_000.0) < 0.001);
        assert!(level(&samples, 18_000.0) < 0.001);
    }

    /// Returns how often the samples between two moments go up through 0, per second. That is the
    /// frequency of a sine wave.
    fn frequency(samples: &[f64], from: f64, to: f64) -> f64 {
        let index = |secs: f64| (secs * f64::from(RATE)) as usize;
        let pairs = samples[index(from)..index(to)].windows(2);
        pairs.filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count() as f64 / (to - from)
    }

    /// At one swing in 2 seconds, vibrato of an octave is near the octave above after half a second
    /// and near the one below a second later. Whole swings leave the ends where they were.
    #[test]
    fn vibrato_swings_around_the_pitch() {
        let make = |cli| left(tone(&format!("-p 1000 -o 0 -d 2.1 {cli}"), "").unwrap());
        let samples = make("--vibrato 1200 --vibrato-rate 0.5");
        assert!((frequency(&samples, 0.45, 0.55) - 1990.0).abs() < 20.0);
        assert!((frequency(&samples, 1.45, 1.55) - 502.0).abs() < 20.0);
        assert!((frequency(&make("--vibrato 0"), 0.45, 0.55) - 1000.0).abs() < 20.0);
    }

    /// Half way through a glide from two octaves above, the pitch is one octave above. Then it stays.
    /// The command line overrides the file.
    #[test]
    fn pitch_glides_and_then_holds() {
        for (start, half_way) in [(24, 2000.0), (-24, 500.0)] {
            let cli = format!("-p 1000 -o 0 -d 2 --pitch-start {start}");
            let file = "pitch-time = 1\npitch-start = 3";
            let samples = left(tone(&cli, file).unwrap());
            assert!((frequency(&samples, 0.45, 0.55) - half_way).abs() < 25.0);
            assert!((frequency(&samples, 1.0, 1.9) - 1000.0).abs() < 2.0);
        }
    }

    /// The overtones and the FM move with the pitch. Two octaves up, the sound has the samples of
    /// one that was set there, apart from the last bits.
    #[test]
    fn all_pitches_move_together() {
        let sound = "-o 3 --fm-ratio 1.4 --fm-depth 1 -d 0.2";
        let moved = tone(
            &format!("-p 300 --pitch-start 24 --pitch-time 1e12 {sound}"),
            "",
        );
        let high = tone(&format!("-p 1200 {sound}"), "");
        for (moved, high) in moved.unwrap().zip(high.unwrap()) {
            assert!((moved - high).abs() < 1e-4);
        }
    }

    /// Movement counts as work only when it is used, and the same whatever moves.
    #[test]
    fn movement_counts_as_work() {
        let sines = |cli| tone(cli, "").unwrap().sines();
        assert_eq!(sines("-o 0"), 1);
        assert_eq!(sines("-o 0 --vibrato 20"), 4);
        assert_eq!(sines("-o 0 --vibrato 20 --tremolo 1 --pitch-start 1"), 4);
    }

    /// Overtones that would go above the limit on the way are left out, so nothing aliases.
    #[test]
    fn movement_stays_below_the_limit() {
        let count = |cli| tone(cli, "").unwrap().partials.len();
        assert_eq!(count("-p 3000 -o 8 --pitch-start 24"), 1);
        assert_eq!(count("-p 3000 -o 8 --pitch-start -24"), 7);
        assert_eq!(count("-p 3000 -o 8 --vibrato 1200"), 3);
    }

    /// While the pitch is an octave up, FM may only be as deep as in a sound that was set there. Each
    /// depth is read a quarter of the way through a cycle of the modulator.
    #[test]
    fn movement_limits_the_fm_depth() {
        let depth = |pitch: f64, cli: &str| {
            let cli = format!("-p {pitch} -o 0 --fm-depth 50 {cli}");
            tone(&cli, "").unwrap().modulators[0].phase(0.0, 0.25 / pitch)
        };
        let raised = depth(5000.0, "--pitch-start 12");
        assert!((raised - depth(10_000.0, "")).abs() < 1e-9);
        assert!(raised < depth(5000.0, ""));
    }

    /// Tremolo starts at the volume, and half a swing later has taken its share away.
    #[test]
    fn tremolo_swings_below_the_volume() {
        let cli = "-p 1000 -o 0 -v 0.8 -d 2 --tremolo 0.75 --tremolo-rate 1";
        let samples = left(tone(cli, "").unwrap());
        assert!(samples.iter().all(|s| s.abs() <= 0.8));
        for (secs, expected) in [(0.99, 0.8), (0.24, 0.5), (0.49, 0.2)] {
            let peak = peak(&samples, secs);
            assert!((peak - expected).abs() < 0.03, "{secs}: {peak}");
        }
    }

    /// Between any two samples in the middle, no frequency gets louder. That is only proven for fewer
    /// taps, so it is tried out here.
    #[test]
    fn strings_cannot_build_up() {
        for place in 0..=100 {
            let taps = string::lagrange(3.0 + f64::from(place) / 100.0);
            for angle in (0..=1000).map(|i| f64::from(i) * TAU / 2000.0) {
                let (mut x, mut y) = (0.0, 0.0);
                for (i, tap) in taps.iter().enumerate() {
                    x += tap * (angle * i as f64).cos();
                    y += tap * (angle * i as f64).sin();
                }
                assert!(x.hypot(y) < 1.0 + 1e-12, "{place}, {angle}: {}", x.hypot(y));
            }
        }
    }

    /// A string is in tune within about a cent at every rate, also after a glide.
    #[test]
    fn strings_are_in_tune() {
        for hz in [44_100, 48_000, 192_000] {
            for (pitch, more) in [
                (55.0, ""),
                (440.0, "--string-tone 1000"),
                (3000.0, ""),
                (220.0, "--pitch-start -12 --pitch-time 0.1"),
            ] {
                let cli = format!("tmbr -p {pitch} --string 1 -d 1.3 {more}");
                let args = Args::parse_from(cli.split_whitespace());
                let samples = left(Tone::new(args.options, rate(hz)).unwrap());
                let samples = &samples[hz as usize / 5..][..hz as usize];
                let level = |cents: f64| level(samples, pitch * (cents / 1200.0).exp2());
                let off = 600.0 / pitch;
                let (flat, sharp) = (level(-off), level(off));
                assert!(
                    (flat / sharp - 1.0).abs() < 0.05,
                    "{hz}, {cli}: {flat} {sharp}"
                );
            }
        }
    }

    /// A string moves in step with the partials, so the two don't cancel out, neither during vibrato
    /// nor after a glide.
    #[test]
    fn strings_stay_in_step_with_partials() {
        for movement in ["--vibrato 100", "--pitch-start -17", "--pitch-start 24"] {
            let cli = "-p 440 -o 0 --string 0.5 --string-tone 8000 -v 1 -d 2 --mono";
            let samples = left(tone(&format!("{cli} {movement}"), "").unwrap());
            let held = &samples[RATE as usize / 2..samples.len() - RATE as usize / 10];
            for part in held.as_chunks::<{ RATE as usize / 20 }>().0 {
                let level = (part.iter().map(|s| s * s).sum::<f64>() / part.len() as f64).sqrt();
                assert!(level > 0.44, "{movement}: {level}");
            }
        }
    }

    /// A dark string far above its pitch would need a loop too short to read. It still plays.
    #[test]
    fn strings_survive_long_glides() {
        for (pitch, string_tone, start) in [
            (312, 250, 48),
            (441, 225, 42),
            (801, 125, 30),
            (1100, 100, 24),
        ] {
            let string = format!("--string 1 --string-tone {string_tone}");
            let cli = format!("-p {pitch} {string} --pitch-start {start} -d 0.3");
            assert!(tone(&cli, "").unwrap().all(|s| s.abs() <= 0.3));
        }
    }

    /// The strings get their share of the volume in the louder channel, wherever they are. They count
    /// as work, more so when the pitch moves, and need a rate of 8 times their pitch.
    #[test]
    fn strings_share_the_volume() {
        for (cli, expected) in [("--string 0.4", 0.4), ("--string 1", 1.0)] {
            let cli = format!("-p 220,331,440 {cli} --pitch-spread 1 -a 0 -v 1 -d 0.2");
            let mut sound = tone(&cli, "").unwrap();
            let gains = sound.strings.iter().map(|string| string.gains);
            let [left, right] = gains.fold([0.0, 0.0], |sum, g| [sum[0] + g[0], sum[1] + g[1]]);
            assert!((left.max(right) - expected).abs() < 1e-9, "{left} {right}");
            assert!((left - right).abs() < 1e-9);
            assert!(sound.all(|s| s.abs() <= 1.0 + 1e-6));
        }
        let sines = |cli: &str| tone(cli, "").unwrap().sines();
        assert_eq!(sines("-p 220,330 --string 1 --unison 2"), 12);
        assert_eq!(sines("-p 220 --string 1 --vibrato 20"), 5 + MOVEMENT_SINES);
        for (pitch, fits) in [(999, true), (1000, false)] {
            let cli = format!("tmbr -p {pitch} --string 1");
            let args = Args::parse_from(cli.split_whitespace());
            assert_eq!(Tone::new(args.options, rate(8000)).is_ok(), fits);
        }
    }

    /// Reading between samples raises the peaks of a bright string, but never above the volume, and
    /// a string that doesn't glide has no offset to speak of.
    #[test]
    fn strings_keep_to_the_volume() {
        for (cli, steady) in [
            ("-p 21 --pitch-start -48", false),
            ("-p 147.3", true),
            ("-p 147.3 --unison 3", true),
        ] {
            let cli = format!("{cli} --string 1 --string-tone 20000 -v 1 -a 0 -d 1 --mono");
            let samples = left(tone(&cli, "").unwrap());
            let loudest = samples.iter().fold(0.0, |max: f64, s| s.abs().max(max));
            assert!(loudest <= 1.0 + 1e-6 && loudest > 0.4, "{cli}: {loudest}");
            let offset = samples.iter().sum::<f64>() / samples.len() as f64;
            assert!(!steady || offset.abs() < 0.01, "{cli}: {offset}");
        }
    }

    /// The string rings as `decay` and `string-tone` say, at any rate: 1 / time is 1 / decay, plus
    /// twice the square of the frequency as a multiple of the tone.
    #[test]
    fn strings_ring_out() {
        for hz in [44_100, 192_000] {
            for (harmonic, expected) in [(1.0, 1.97), (10.0, 0.87), (20.0, 0.32)] {
                let cli = "tmbr -p 200 --string 1 --string-tone 3500 --decay 2 -d 1 -v 1";
                let args = Args::parse_from(cli.split_whitespace());
                let samples = left(Tone::new(args.options, rate(hz)).unwrap());
                let waves = |from: f64| {
                    let from = (from * f64::from(hz)) as usize;
                    let part = &samples[from..from + hz as usize / 10];
                    let (mut x, mut y) = (0.0, 0.0);
                    for (i, s) in part.iter().enumerate() {
                        let secs = i as f64 / f64::from(hz);
                        let (sin, cos) = (TAU * 200.0 * harmonic * secs).sin_cos();
                        let window = 1.0 - (TAU * 10.0 * secs).cos();
                        x += s * sin * window;
                        y += s * cos * window;
                    }
                    x.hypot(y)
                };
                let secs = 1000f64.ln() * 0.1 / (waves(0.05) / waves(0.15)).ln();
                assert!(
                    (secs / expected - 1.0).abs() < 0.12,
                    "{hz}, {harmonic}: {secs}"
                );
            }
        }
    }

    /// The expected levels are those of a sine through x / sqrt(1 + x^2), calculated separately. The
    /// volume doesn't change them, and the peak stays at the volume.
    #[test]
    fn drive_adds_odd_harmonics() {
        for (drive, expected) in [(1, [0.08, 0.01]), (3, [0.22, 0.08]), (10, [0.31, 0.17])] {
            for volume in [1.0, 0.1] {
                let cli = format!("-p 1000 -o 0 --drive {drive} -v {volume}");
                let [left, right] = sides(&cli, "drive = 5");
                assert_eq!(left, right);
                let level = |harmonic: f64| level(&left, 1000.0 * harmonic) / level(&left, 1000.0);
                assert!(
                    (level(3.0) - expected[0]).abs() < 0.02,
                    "{drive}: {}",
                    level(3.0)
                );
                assert!(
                    (level(5.0) - expected[1]).abs() < 0.02,
                    "{drive}: {}",
                    level(5.0)
                );
                assert!(level(2.0) < 0.001 && level(4.0) < 0.001);
                let loudest = left.iter().fold(0.0, |max, s| s.abs().max(max));
                assert!(loudest <= volume + 1e-6 && loudest > 0.97 * volume);
            }
        }
    }

    /// Everything but the harmonics of a high pitch is 60 dB below it, whatever the rate of the
    /// device: for a sine at most drive, where tones that alias would be only about 15 dB below without
    /// care, and for a pitch whose overtones reach up to half the rate.
    #[test]
    fn drive_does_not_alias() {
        let sines = [44_100, 48_000, 96_000, 192_000].map(|hz| (hz, 4999, "-o 0"));
        let rich = [(48_000, 4719, "-o 8"), (44_100, 4343, "-o 8")];
        for (hz, pitch_hz, overtones) in sines.into_iter().chain(rich) {
            let cli = format!("tmbr -p {pitch_hz} {overtones} -v 1 -d 1.1 --drive 20 --mono");
            let args = Args::parse_from(cli.split_whitespace());
            let samples = left(Tone::new(args.options, rate(hz)).unwrap());
            let samples = &samples[hz as usize / 20..][..hz as usize];
            let pitch = level(samples, f64::from(pitch_hz));
            for harmonic in 5..=45 {
                let alias = (pitch_hz * harmonic) % hz;
                let alias = f64::from(alias.min(hz - alias));
                let wanted = (alias / f64::from(pitch_hz)).fract() == 0.0;
                if !wanted && (20.0..20_000.0).contains(&alias) {
                    let level = level(samples, alias);
                    assert!(level < 0.001 * pitch, "{hz}, {harmonic}: {}", level / pitch);
                }
            }
        }
    }

    /// The sides are driven separately, and the noise goes through the drive too, which raises its
    /// average level. That is checked at a rate without the filter, which would turn it down again.
    #[test]
    fn drive_keeps_the_sides_and_includes_noise() {
        let both = sides("-p 220,331 -o 0 --pitch-spread 1 --drive 3", "");
        assert!(level(&both[0], 220.0) > 3.0 * level(&both[1], 220.0));
        assert!(level(&both[1], 331.0) > 3.0 * level(&both[0], 331.0));
        let level = |cli: &str| {
            let args = Args::parse_from(format!("tmbr -d 0.5 -v 1 {cli}").split_whitespace());
            let noise = left(Tone::new(args.options, rate(192_000)).unwrap());
            (noise.iter().map(|s| s * s).sum::<f64>() / noise.len() as f64).sqrt()
        };
        assert!(level("--noise 1 --drive 20") > 1.1 * level("--noise 1"));
    }

    /// The filters come after the drive, so they remove what it added. It counts as work, less at high
    /// rates, where the curve needs fewer samples between those of the device.
    #[test]
    fn cutoff_tames_the_drive() {
        let [open, _] = sides("-p 1000 -o 0 --drive 10", "");
        let [tamed, _] = sides("-p 1000 -o 0 --drive 10 --cutoff 1000", "");
        assert!(level(&tamed, 5000.0) < 0.1 * level(&open, 5000.0));
        for (hz, sines) in [(44_100, 33), (48_000, 33), (96_000, 17), (192_000, 9)] {
            let args = Args::parse_from(["tmbr", "-o", "0", "--drive", "1"]);
            assert_eq!(Tone::new(args.options, rate(hz)).unwrap().sines(), sines);
        }
    }

    /// Returns one second of a sound, starting after 1 second so that the filter has settled.
    fn settled(cli: &str) -> Vec<f64> {
        let samples = left(tone(&format!("{cli} --mono -d 2.1"), "cutoff = 2000").unwrap());
        let second = RATE as usize;
        samples[second..2 * second].to_vec()
    }

    /// The filter multiplies the level at the cutoff by the resonance, and an octave above it with
    /// a resonance of 1 by about 1 / sqrt(3^2 + 2^2). The command line overrides the file.
    #[test]
    fn cutoff_removes_high_partials() {
        let samples = settled("-p 1000 -v 1 -l 1,1,0,1 --resonance 1");
        for (hz, gain) in [(1000.0, 1.109), (2000.0, 1.0), (4000.0, 0.267)] {
            let expected = gain / 3.0;
            assert!((level(&samples, hz) - expected).abs() < 0.002, "{hz}");
        }
        let samples = settled("-p 1000 -v 1 -o 0 --cutoff 1000 --resonance 0.5");
        assert!((level(&samples, 1000.0) - 0.5).abs() < 0.001);
    }

    /// A cutoff of 0 turns off the filter and the glide that the file asks for.
    #[test]
    fn cutoff_of_zero_overrides_the_file() {
        let file = "cutoff = 500\ncutoff-end = 300";
        assert!(!tone("", file).unwrap().filters.is_empty());
        assert!(tone("--cutoff 0", file).unwrap().filters.is_empty());
    }

    /// The sideband at 3000 Hz has the level J2(1) = 0.115 before the filter.
    #[test]
    fn cutoff_removes_fm_sidebands() {
        let samples = settled("-p 1000 -v 1 -o 0 --fm-depth 1 --cutoff 1000");
        let sideband = level(&samples, 3000.0);
        assert!(sideband > 0.005 && sideband < 0.02);
    }

    /// With a resonance of 0.5, a sine at x times the cutoff has the level 1 / (1 + x^2).
    ///
    /// Gliding 4 octaves, the cutoff passes the sine's 1000 Hz half way. It holds after the glide,
    /// and without a time it takes the whole duration.
    #[test]
    fn cutoff_glides_and_then_holds() {
        let file = "cutoff = 4000\ncutoff-end = 250\nresonance = 0.5";
        for (cli, times) in [
            ("-d 3 --cutoff-time 2", [0.05, 1.0, 2.0, 2.9]),
            ("-d 1", [0.02, 0.49, 0.97, 0.97]),
            (
                "-d 3 --cutoff-time 2 --cutoff 250 --cutoff-end 4000",
                [2.9, 1.0, 0.02, 0.02],
            ),
        ] {
            let cli = format!("-p 1000 -o 0 -v 1 {cli}");
            let samples = left(tone(&cli, file).unwrap());
            for (secs, expected) in times.into_iter().zip([0.94, 0.5, 0.06, 0.06]) {
                let peak = peak(&samples, secs);
                assert!((peak - expected).abs() < 0.03, "{cli} at {secs}: {peak}");
            }
        }
    }

    /// A band keeps all of a partial at the cutoff. With a resonance of 2, half of the cutoff and twice
    /// the cutoff are left at about 1 / sqrt(1 + 3^2). These are the exact values at 48000 Hz, where
    /// the filter squeezes high frequencies together a little.
    #[test]
    fn cutoff_type_band_keeps_the_middle() {
        let samples = settled("-p 1000 -v 1 -l 1,1,0,1 --cutoff-type band --resonance 2");
        for (hz, gain) in [(1000.0, 0.314), (2000.0, 1.0), (4000.0, 0.308)] {
            assert!((level(&samples, hz) - gain / 3.0).abs() < 0.002, "{hz}");
        }
    }

    /// With a resonance of 0.5, a sine at x times the cutoff has the level 1 / (1 + x^2). The cutoff
    /// starts at the sine, is two octaves above it after a quarter of a sweep and two below after
    /// three quarters. It counts as more work. A wobble without a cutoff does nothing.
    #[test]
    fn cutoff_wobbles_around_its_place() {
        let cli = "-p 1000 -o 0 -v 1 -d 2.1 --cutoff-wobble 2 --wobble-rate 0.5";
        let samples = left(tone(cli, "cutoff = 1000\nresonance = 0.5").unwrap());
        for (secs, expected) in [(0.49, 0.94), (0.99, 0.5), (1.49, 0.06), (1.99, 0.5)] {
            let peak = peak(&samples, secs);
            assert!((peak - expected).abs() < 0.03, "{secs}: {peak}");
        }
        assert_eq!(tone(cli, "cutoff = 1000").unwrap().sines(), 6);
        assert!(tone(cli, "").unwrap().filters.is_empty());
    }

    /// The glide has the cutoff at the sine after 1 second, where the wobble adds an octave. After 3,
    /// it holds two octaves below, where the wobble takes one more away. All of it can be in a file.
    #[test]
    fn cutoff_wobbles_around_its_glide() {
        let file = "cutoff = 4000\ncutoff-end = 250\ncutoff-time = 2\ncutoff-type = \"low\"\n\
                    cutoff-wobble = 1\nwobble-rate = 0.25\nresonance = 0.5";
        let samples = left(tone("-p 1000 -o 0 -v 1 -d 4", file).unwrap());
        for (secs, expected) in [(0.99, 0.8), (2.99, 0.015)] {
            let peak = peak(&samples, secs);
            assert!((peak - expected).abs() < 0.01, "{secs}: {peak}");
        }
        assert!(tone("", "cutoff-type = \"band\"").is_ok());
    }

    /// Without the limit, a sine at the cutoff would be 20 times too loud.
    #[test]
    fn resonance_stays_within_the_volume() {
        for volume in [0.0, 0.5] {
            let cli = format!("-p 1000 -o 0 -v {volume} --cutoff 1000 --resonance 20 -d 2");
            let samples = left(tone(&cli, "").unwrap());
            assert!(samples.iter().all(|s| s.abs() <= volume + 1e-6));
            assert!(
                (level(&samples[RATE as usize / 2..][..RATE as usize], 1000.0) - volume).abs()
                    < 0.001
            );
        }
    }

    /// A sine at the low-cut is at 70%, and an octave below it at 1 / sqrt(1 + (3 / 1.4)^2 + 2^2),
    /// worked out from the filter's formula. The top stays.
    #[test]
    fn low_cut_removes_low_partials() {
        let cli = "-p 500 -v 1 --ratios 1,2,16 -r 0 --mono -d 2.1 --low-cut 1000";
        let samples = left(tone(cli, "").unwrap());
        let samples = &samples[RATE as usize..2 * RATE as usize];
        for (hz, gain) in [(500.0, 0.241), (1000.0, 0.7), (8000.0, 1.0)] {
            assert!((level(samples, hz) - gain / 3.0).abs() < 0.003, "{hz}");
        }
    }

    /// Both filters work at once, so only the middle stays, and both count as work.
    #[test]
    fn low_cut_and_cutoff_leave_the_middle() {
        let cli = "-p 100 -v 1 --ratios 1,10,100 -r 0 --mono -d 2.1";
        let tone = tone(cli, "low-cut = 400\ncutoff = 2500").unwrap();
        assert_eq!(tone.sines(), 9);
        let samples = left(tone);
        let samples = &samples[RATE as usize..2 * RATE as usize];
        let middle = level(samples, 1000.0);
        assert!(middle > 0.3);
        for hz in [100.0, 10_000.0] {
            assert!(level(samples, hz) < 0.1 * middle, "{hz}");
        }
    }

    /// Noise takes its share of the volume from the partials, is the same on both sides, has all
    /// frequencies and is never the same twice.
    #[test]
    fn noise_shares_the_volume() {
        let mix = tone("-p 1000 -o 0 -v 0.8 -d 1 --noise 0.25", "").unwrap();
        let samples: Vec<_> = mix.map(f64::from).collect();
        assert!(samples.chunks(2).all(|pair| pair[0] == pair[1]));
        assert!(samples.iter().all(|s| s.abs() <= 0.8));
        let samples: Vec<_> = samples.into_iter().step_by(2).collect();
        assert!((level(&samples, 1000.0) - 0.6).abs() < 0.02);

        let noise = || left(tone("-v 1 -d 1 --noise 1", "").unwrap());
        let one = noise();
        assert!(peak(&one, 0.5) > 0.98);
        assert_ne!(one, noise());
        let band = |from: usize| -> f64 {
            let hz = (from..from + 1000).step_by(20);
            hz.map(|hz| level(&one, hz as f64).powi(2)).sum()
        };
        for from in [100, 5000, 20_000] {
            let ratio = band(from) / band(10_000);
            assert!((0.4..2.5).contains(&ratio), "{from}: {ratio}");
        }
    }

    /// Noise alone fades like a fundamental, and needs no partials.
    #[test]
    fn noise_decays() {
        let make = || tone("-v 1 -d 2 --noise 1", "decay = 1").unwrap();
        assert_eq!(make().sines(), 1);
        assert!((peak(&left(make()), 0.5) - 0.0316).abs() < 0.004);
    }

    /// Returns one second of the left and the right channel, without the fades at the ends.
    fn sides(cli: &str, file: &str) -> [Vec<f64>; 2] {
        let samples: Vec<_> = tone(&format!("{cli} -d 1.1"), file).unwrap().collect();
        [0, 1].map(|side| {
            let channel = samples.iter().skip(side).step_by(2);
            let steady = channel.skip(RATE as usize / 20).take(RATE as usize);
            steady.map(|&s| f64::from(s)).collect()
        })
    }

    /// Fully spread, the outer pitches are on one side each, and the middle one is on both.
    ///
    /// Either side then has the level sqrt(2) + 1 before scaling, and the scaled levels add up to
    /// the volume.
    #[test]
    fn pitch_spread_places_pitches_from_left_to_right() {
        let chord = "-p 200,300,500 -o 0 -v 1";
        let [left, right] = sides(chord, "pitch-spread = 1");
        let (outer, middle) = (2f64.sqrt() / (2f64.sqrt() + 1.0), 1.0 / (2f64.sqrt() + 1.0));
        for (hz, expected) in [
            (200.0, [outer, 0.0]),
            (300.0, [middle; 2]),
            (500.0, [0.0, outer]),
        ] {
            assert!((level(&left, hz) - expected[0]).abs() < 0.001, "{hz} left");
            assert!(
                (level(&right, hz) - expected[1]).abs() < 0.001,
                "{hz} right"
            );
        }
        let [left, right] = sides(&format!("{chord} --pitch-spread 0"), "pitch-spread = 1");
        assert_eq!(left, right);
    }

    /// The pitch and what is below it stay in the center. Of the overtones, the first goes right and
    /// the next two left to balance it. The silent one doesn't count.
    #[test]
    fn overtone_spread_balances_the_sides() {
        let cli = "-p 200 --ratios 0.5,1,2,3,4,5 -l 1,1,0.9,0,0.5,0.4 --overtone-spread 1";
        let [left, right] = sides(cli, "");
        for hz in [100.0, 200.0] {
            assert!((level(&left, hz) - level(&right, hz)).abs() < 0.001, "{hz}");
        }
        assert!(level(&left, 400.0) < 0.001 && level(&right, 400.0) > 0.05);
        for hz in [800.0, 1000.0] {
            assert!(level(&left, hz) > 0.02 && level(&right, hz) < 0.001, "{hz}");
        }
    }

    /// The sides differ unless mono is on, and the command line can turn it on or off.
    #[test]
    fn mono_makes_both_sides_equal() {
        let same = |cli, file| {
            let [left, right] = sides(cli, file);
            left == right
        };
        assert!(!same("", ""));
        assert!(same("--mono", "pitch-spread = 1\novertone-spread = 1"));
        assert!(same("-p 220,330 --cutoff 500", "mono = true"));
        assert!(!same("--mono=false", "mono = true"));
    }

    /// Only the right side is boosted, but both are turned down by the same factor.
    ///
    /// The left pitch is far below the cutoff, so without the limit it would play at full volume.
    #[test]
    fn resonance_limit_keeps_the_balance() {
        let cli = "-p 50,1000 -o 0 -v 1 --pitch-spread 1 --cutoff 1000 --resonance 10";
        let [left, right] = sides(cli, "");
        assert!(left.iter().chain(&right).all(|s| s.abs() <= 1.0 + 1e-6));
        assert!((level(&left, 50.0) - 0.1).abs() < 0.002);
        assert!((level(&right, 1000.0) - 1.0).abs() < 0.002);
    }

    /// Three copies are a semitone below, on the pitch and a semitone above, equally loud, and share
    /// the volume. Overtones are copied too, and both sides are the same. FM is copied in tune: with a
    /// depth of 1 and a ratio of 2, each copy has a sideband at 3 times its pitch, of the level J1(1) - J2(1).
    #[test]
    fn unison_adds_detuned_copies() {
        let file = "unison = 3\ndetune = 100\novertones = 0\nvolume = 0.9";
        let [left, right] = sides("-p 1000", file);
        assert_eq!(left, right);
        let ratio = 2f64.powf(1.0 / 12.0);
        for (hz, expected) in [(1000.0 / ratio, 0.3), (1000.0, 0.3), (1000.0 * ratio, 0.3)] {
            assert!((level(&left, hz) - expected).abs() < 0.01, "{hz}");
        }
        assert_eq!(tone("-o 4 --fm-depth 1", file).unwrap().sines(), 45);
        let [left, _] = sides("-p 1000 --fm-depth 1 --fm-ratio 2", file);
        assert!((level(&left, 3000.0 * ratio) - 0.3 * 0.325).abs() < 0.01);
        assert_eq!(tone("-o 4 --unison 1", file).unwrap().sines(), 5);
    }

    /// Copies of an overtone are in one place, although overtones are spread, unless the copies are
    /// spread themselves. Then the lowest is on the left and the highest on the right.
    #[test]
    fn unison_spread_separates_the_copies() {
        let cli = "-p 1000 -v 1 --unison 2 --detune 100";
        let gains = |cli: String| tone(&cli, "overtone-spread = 0.5").unwrap().gains;
        let together = gains(format!("{cli} -o 1"));
        assert!(together[0] == together[1] && together[2] == together[3]);
        assert_ne!(together[0], together[2]);
        let apart = gains(format!("{cli} -o 0 --unison-spread 1"));
        assert_eq!(apart, [super::gains(-1.0), super::gains(1.0)]);
        let mono = gains(format!("{cli} -o 1 --unison-spread 1 --mono"));
        assert!(mono.iter().all(|&gains| gains == [1.0; 2]));
    }

    /// Whatever their number, copies start near the level that they have on average, 1 / sqrt(n), so a
    /// note has no burst at its start. That goes for every overtone, or some would be silent there,
    /// and also for those from FM, which has no constant offset either. Without detuning they keep
    /// that level. Harmonics 3, 6 and so on of two copies are in step.
    #[test]
    fn unison_starts_near_its_average_level() {
        for sound in ["-o 9 -r 0", "-o 0 --fm-depth 2"] {
            let make = |copies: u32| {
                let cli = format!("-p 200 -v 1 --mono --unison {copies} --detune 0 {sound}");
                let [left, _] = sides(&cli, "");
                left
            };
            let one = make(1);
            for copies in 2..=7 {
                let samples = make(copies);
                let offset = samples.iter().sum::<f64>() / samples.len() as f64;
                assert!(offset.abs() < 1e-6, "{sound}, {copies}: {offset}");
                let average = 1.0 / f64::from(copies).sqrt();
                for harmonic in (1..=5).filter(|k| copies != 2 || k % 3 != 0) {
                    let hz = 200.0 * f64::from(harmonic);
                    let ratio = level(&samples, hz) / level(&one, hz) / average;
                    assert!(
                        (0.6..1.4).contains(&ratio),
                        "{sound}, {copies}, {harmonic}: {ratio}"
                    );
                }
            }
        }
    }

    /// The highest copy decides which overtones are below the limit, so that all copies have the same.
    #[test]
    fn unison_stays_below_the_limit() {
        let count = |cli| tone(cli, "").unwrap().partials.len();
        assert_eq!(count("-p 11900 -o 1"), 2);
        assert_eq!(count("-p 11900 -o 1 --unison 2 --detune 100"), 2);
        assert_eq!(count("-p 11900 -o 1 --unison 2 --detune 1"), 4);
    }

    /// Covers values outside the range of each option, infinity, NaN and an empty list.
    #[test]
    fn rejects_bad_values() {
        for cli in [
            "-p 0",
            "-p 19.9",
            "-p NaN",
            "-p 30000",
            "-v 1.5",
            "-d 0",
            "-d inf",
            "--rolloff=-1",
            "-i inf",
            "--decay inf",
            "--decay=-1",
            "-a inf",
            "--attack=-1",
            "--sustain 1.1",
            "--sustain=-0.1",
            "--sustain NaN",
            "--sustain-time 0",
            "--sustain-time inf",
            "--release inf",
            "--release=-1",
            "--inharmonicity=-1",
            "--fm-ratio 0",
            "--fm-ratio inf",
            "--fm-depth inf",
            "--fm-depth=-1",
            "--fm-decay inf",
            "--fm-decay=-1",
            "--vibrato=-1",
            "--vibrato 1201",
            "--vibrato NaN",
            "--vibrato-rate 0",
            "--vibrato-rate 21",
            "--tremolo 1.1",
            "--tremolo NaN",
            "--tremolo-rate 0",
            "--tremolo-rate inf",
            "--pitch-start 49",
            "--pitch-start -49",
            "--pitch-start NaN",
            "--pitch-time 0",
            "--pitch-time inf",
            "-p 20000 --pitch-start 12",
            "--unison 0",
            "--unison 8",
            "--detune=-1",
            "--detune 101",
            "--detune NaN",
            "-p 23900 --unison 2",
            "--unison-spread 1.1",
            "--unison-spread NaN",
            "--noise 1.1",
            "--noise NaN",
            "--string=-0.1",
            "--string 1.1",
            "--string 0.6 --noise 0.5",
            "--string 1 --string-tone 99",
            "--string 1 --string-tone 20001",
            "--string 1 -p 5000",
            "--string 1 -p 4900 --vibrato 100",
            "--drive=-1",
            "--drive 20.1",
            "--drive NaN",
            "--low-cut 19",
            "--low-cut 24000",
            "--cutoff 19",
            "--cutoff 24000",
            "--cutoff NaN",
            "--resonance 0",
            "--resonance inf",
            "--cutoff-end 19",
            "--cutoff-end 24000",
            "--cutoff 500 --cutoff-end 0",
            "--cutoff-time 0",
            "--cutoff-time inf",
            "--cutoff-wobble=-1",
            "--cutoff-wobble inf",
            "--cutoff 1000 --cutoff-wobble 4.6",
            "--cutoff 40 --cutoff-wobble 1.1",
            "--cutoff 1000 --cutoff-end 8000 --cutoff-wobble 2",
            "--cutoff 1000 --cutoff-end 30 --cutoff-wobble 1",
            "--wobble-rate 0",
            "--wobble-rate 21",
            "--pitch-spread 1.1",
            "--pitch-spread NaN",
            "--overtone-spread=-0.1",
            "--overtone-spread NaN",
        ] {
            assert!(tone(cli, "").is_err(), "{cli}");
        }
        assert!(tone("", "pitches = []").is_err());
    }
}
