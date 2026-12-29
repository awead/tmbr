use clap::{Parser, ValueEnum};
use rodio::{ChannelCount, SampleRate, Source, mixer::Mixer};
use serde::Deserialize;
use std::{
    error::Error, f64::consts::TAU, num::NonZero, path::PathBuf, sync::mpsc::Receiver,
    time::Duration,
};

/// Lowest pitch: about the limit of hearing, and keeps the partial count playable in real time.
const MIN_HZ: f64 = 20.0;
/// Partials at or above this are inaudible and are dropped.
const MAX_HZ: f64 = 24_000.0;
/// Fade at each end, so the tone doesn't start or stop with a click.
const FADE_SECS: f64 = 0.01;
/// Wait before exiting: rodio reports the end when the last buffer is handed over, not played.
const DRAIN: Duration = Duration::from_millis(200);

/// Which harmonics the overtones are taken from: every one, or only the odd or even ones.
///
/// The variants have no documentation of their own because clap would print it in `--help`.
#[derive(Clone, Copy, ValueEnum, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Harmonics {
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

/// Play one or more pitches, each with its harmonic overtone series.
#[derive(Parser, Deserialize, Default)]
#[command(version)]
#[serde(deny_unknown_fields)]
struct Args {
    /// TOML file using the long option names below as keys; command line options override it
    #[arg(short, long)]
    #[serde(skip)]
    config: Option<PathBuf>,

    /// Fundamental pitches in Hz, comma separated, all played at once [default: 440]
    #[arg(short, long, value_delimiter = ',')]
    pitches: Option<Vec<f64>>,

    /// Number of overtones above each fundamental [default: 8]
    #[arg(short, long)]
    overtones: Option<u32>,

    /// Peak volume, 0.0 to 1.0 [default: 0.3]
    #[arg(short, long)]
    volume: Option<f64>,

    /// Length in seconds [default: 2]
    #[arg(short, long)]
    duration: Option<f64>,

    /// How fast overtones fade: harmonic n has amplitude 1/n^rolloff, 0 = all equal [default: 1]
    #[arg(short, long)]
    rolloff: Option<f64>,

    /// Which harmonics the overtones use; the fundamental always plays [default: all]
    #[arg(long)]
    harmonics: Option<Harmonics>,

    /// Relative level of the fundamental, then of each overtone, comma separated; harmonics not
    /// listed don't play. Replaces overtones and rolloff
    #[arg(short, long, value_delimiter = ',', conflicts_with_all = ["overtones", "rolloff"])]
    levels: Option<Vec<f64>>,

    /// Stretch overtones sharp like a stiff string, 0 = exact multiples, 0.0005 = roughly a piano
    /// [default: 0]
    #[arg(short, long)]
    inharmonicity: Option<f64>,

    /// Exact frequency of each partial as a multiple of the pitch, comma separated, e.g. for
    /// bells; include 1 to hear the pitch itself. Replaces overtones, harmonics and inharmonicity
    #[arg(
        long,
        value_delimiter = ',',
        conflicts_with_all = ["overtones", "harmonics", "inharmonicity"]
    )]
    ratios: Option<Vec<f64>>,

    /// Seconds for the fundamental to ring out to silence (-60 dB); a partial at n times the pitch
    /// takes 1/n as long. 0 = steady tone [default: 0]
    #[arg(long)]
    decay: Option<f64>,

    /// Seconds to swell up to full volume, 0 = start at once [default: 0]
    #[arg(short, long)]
    attack: Option<f64>,

    /// Seconds to fade out at the end, within the duration, 0 = stop at once [default: 0]
    #[arg(long)]
    release: Option<f64>,
}

impl Args {
    /// Combines command line options with those from the config file; the command line wins.
    ///
    /// `levels` replaces `overtones` and `rolloff`, and `ratios` replaces `overtones`, `harmonics`
    /// and `inharmonicity`. An option on the command line therefore also overrides whatever
    /// replaces it in the file, and the other way round.
    ///
    /// # Errors
    ///
    /// Fails if the file itself combines options that replace each other. Clap has already checked
    /// the command line.
    fn merge(self, file: Self) -> Result<Self, String> {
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

        Ok(Self {
            config: self.config,
            pitches: self.pitches.or(file.pitches),
            overtones: self.overtones.or(file.overtones),
            volume: self.volume.or(file.volume),
            duration: self.duration.or(file.duration),
            rolloff: self.rolloff.or(file.rolloff),
            harmonics: self.harmonics.or(file.harmonics),
            levels: self.levels.or(file.levels.filter(|_| !replaces_levels)),
            inharmonicity: self
                .inharmonicity
                .or(file.inharmonicity)
                .filter(|_| ratios.is_none()),
            ratios,
            decay: self.decay.or(file.decay),
            attack: self.attack.or(file.attack),
            release: self.release.or(file.release),
        })
    }
}

/// Returns the frequency limit in Hz for a sample rate: partials must stay below it.
///
/// This is [`MAX_HZ`], or half the sample rate if that is lower. At or above half the rate,
/// partials would alias, which means they come out at wrong pitches.
fn max_hz(rate: SampleRate) -> f64 {
    MAX_HZ.min(f64::from(rate.get()) / 2.0)
}

/// Returns the factor that moves harmonic `n` sharp of an exact multiple of the pitch.
///
/// This is the stiff string formula, scaled so that the fundamental stays on pitch. An
/// `inharmonicity` of 0 gives 1 for every harmonic.
fn stretch(n: f64, inharmonicity: f64) -> f64 {
    ((1.0 + inharmonicity * n * n) / (1.0 + inharmonicity)).sqrt()
}

/// Returns the exponential rate per second that takes a partial to silence in `decay` seconds.
///
/// Silence is -60 dB, a thousandth of the starting amplitude. A `decay` of 0 means a steady tone,
/// so its rate is 0.
fn decay_rate(decay: f64) -> f64 {
    if decay > 0.0 {
        1000f64.ln() / decay
    } else {
        0.0
    }
}

/// A sound ready to play: its partials, and the samples generated from them one at a time.
///
/// Samples are computed as they are needed, so long sounds use no extra memory.
struct Tone {
    /// (frequency in Hz, starting amplitude, exponential decay rate per second)
    partials: Vec<(f64, f64, f64)>,
    /// Index of the next sample.
    position: u64,
    /// Total number of samples.
    length: u64,
    /// Seconds to swell up to full volume.
    attack: f64,
    /// Seconds to fade out at the end.
    release: f64,
    /// Samples per second.
    rate: SampleRate,
}

impl Tone {
    /// Builds the tone from the command line options and the config file.
    ///
    /// `rate` should be the device's own, because rodio's rate conversion distorts high partials.
    ///
    /// Partials at or above [`max_hz`] are dropped. A harmonic series only rises, so it ends at the
    /// first one that is too high, but ratios can be in any order, so each is checked. Amplitudes
    /// are then scaled to add up to the volume, so the mix can never clip.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if an option is out of range, if options in the config file
    /// conflict, or if no partial is left to play.
    fn new(args: Args, file: Args, rate: SampleRate) -> Result<Self, String> {
        let args = args.merge(file)?;
        let (levels, ratios) = (args.levels, args.ratios);
        let pitches = args.pitches.unwrap_or(vec![440.0]);
        let overtones = args.overtones.unwrap_or(8);
        let volume = args.volume.unwrap_or(0.3);
        let duration = args.duration.unwrap_or(2.0);
        let rolloff = args.rolloff.unwrap_or(1.0);
        let decay = args.decay.unwrap_or(0.0);
        let attack = args.attack.unwrap_or(0.0);
        let release = args.release.unwrap_or(0.0);
        let harmonics = args.harmonics.unwrap_or(Harmonics::All);
        let inharmonicity = args.inharmonicity.unwrap_or(0.0);

        let max_hz = max_hz(rate);
        if pitches.is_empty() || !pitches.iter().all(|&hz| hz >= MIN_HZ && hz < max_hz) {
            return Err(format!(
                "pitches must be one or more values from {MIN_HZ} to below {max_hz} Hz"
            ));
        }
        if !(0.0..=1.0).contains(&volume) {
            return Err("volume must be between 0.0 and 1.0".into());
        }
        if !(duration.is_finite() && duration > 0.0) {
            return Err("duration must be greater than 0".into());
        }
        if !(rolloff.is_finite() && rolloff >= 0.0) {
            return Err("rolloff must be 0 or greater".into());
        }
        if !(decay.is_finite() && decay >= 0.0) {
            return Err("decay must be 0 or greater".into());
        }
        if !(attack.is_finite() && attack >= 0.0) {
            return Err("attack must be 0 or greater".into());
        }
        if !(release.is_finite() && release >= 0.0) {
            return Err("release must be 0 or greater".into());
        }
        if !(inharmonicity.is_finite() && inharmonicity >= 0.0) {
            return Err("inharmonicity must be 0 or greater".into());
        }
        if let Some(levels) = &levels
            && (levels.is_empty() || !levels.iter().all(|&level| level >= 0.0))
        {
            return Err("levels must be one or more values of 0 or greater".into());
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

        let decay_rate = decay_rate(decay);
        let (levels, ratios) = (levels.as_deref(), ratios.as_deref());
        let count = levels
            .or(ratios)
            .map_or(u64::from(overtones) + 1, |list| list.len() as u64);

        let mut partials: Vec<_> = pitches
            .iter()
            .flat_map(|&hz| {
                (0..count)
                    .map(move |i| {
                        let n =
                            ratios.map_or_else(|| harmonics.number(i), |ratios| ratios[i as usize]);
                        let level = levels.map_or(n.powf(-rolloff), |levels| levels[i as usize]);
                        let ratio = n * stretch(n, inharmonicity);
                        (hz * ratio, level, decay_rate * ratio)
                    })
                    .take_while(move |&(hz, ..)| ratios.is_some() || hz < max_hz)
                    .filter(move |&(hz, ..)| hz < max_hz)
            })
            .collect();
        let total: f64 = partials.iter().map(|&(_, amplitude, _)| amplitude).sum();
        if !(total.is_finite() && total > 0.0) {
            return Err(format!(
                "nothing to play: at least one partial below {max_hz} Hz needs a level above 0"
            ));
        }
        for (_, amplitude, _) in &mut partials {
            *amplitude *= volume / total;
        }

        Ok(Self {
            partials,
            position: 0,
            length: (duration * f64::from(rate.get())).ceil() as u64,
            attack,
            release,
            rate,
        })
    }

    /// Returns the volume at the current position, from 0 to 1, as set by attack and release.
    ///
    /// Both last at least [`FADE_SECS`] to prevent clicks. Sounds too short for that use a quarter
    /// of their length, so they still reach full volume.
    fn envelope(&self) -> f64 {
        let rate = f64::from(self.rate.get());
        let secs = self.position as f64 / rate;
        let remaining = (self.length - self.position) as f64 / rate;
        let shortest = FADE_SECS.min(self.length as f64 / rate / 4.0);
        let fade_in = secs / shortest.max(self.attack);
        let fade_out = remaining / shortest.max(self.release);
        fade_in.min(fade_out).min(1.0)
    }
}

impl Iterator for Tone {
    type Item = rodio::Sample;

    /// Returns the next sample, the sum of all partials at this moment, or `None` at the end.
    fn next(&mut self) -> Option<Self::Item> {
        if self.position >= self.length {
            return None;
        }
        let secs = self.position as f64 / f64::from(self.rate.get());
        let envelope = self.envelope();
        self.position += 1;

        let sum: f64 = self
            .partials
            .iter()
            .map(|&(hz, amplitude, decay_rate)| {
                amplitude * (-decay_rate * secs).exp() * (TAU * hz * secs).sin()
            })
            .sum();
        Some((sum * envelope) as rodio::Sample)
    }
}

impl Source for Tone {
    /// Returns `None`, because the channel count and sample rate never change.
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    /// Returns 1: the tone is mono, and rodio copies it to the left and right speakers.
    fn channels(&self) -> ChannelCount {
        NonZero::<u16>::MIN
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

/// Runs the program, and prints any error and exits with status 1.
fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

/// Starts the tone and returns a receiver that is signalled at its end.
///
/// The tone is queued before the device sees it. rodio's `Player` starts with silence at another
/// sample rate, and converts the first 12 ms of the tone along with it.
fn start(tone: Tone, mixer: &Mixer) -> Receiver<()> {
    let (queue, output) = rodio::queue::queue(false);
    let ended = queue.append_with_signal(tone);
    mixer.add(output);
    ended
}

/// Reads the options, plays the tone on the default audio device and waits for it to finish.
///
/// The wait also ends if rodio drops the tone early, since there is nothing left to hear.
///
/// # Errors
///
/// Fails if the config file cannot be read, an option is invalid, or no audio device opens.
fn run() -> Result<(), Box<dyn Error>> {
    let args = Args::parse();
    let file = match &args.config {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
        }
        None => Args::default(),
    };

    let mut sink = rodio::DeviceSinkBuilder::open_default_sink()?;
    sink.log_on_drop(false);
    let tone = Tone::new(args, file, sink.config().sample_rate())?;
    let _ = start(tone, sink.mixer()).recv();
    std::thread::sleep(DRAIN);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    /// Sample rate for tests that don't depend on one.
    const RATE: u32 = 48_000;

    /// Returns a sample rate in the type rodio uses.
    fn rate(hz: u32) -> SampleRate {
        NonZero::new(hz).unwrap()
    }

    /// Returns the loudest sample in the 20 ms starting at `secs`.
    fn peak(samples: &[rodio::Sample], secs: f64) -> f64 {
        let from = (secs * f64::from(RATE)) as usize;
        let window = &samples[from..from + RATE as usize / 50];
        window
            .iter()
            .fold(0.0, |max, &s| max.max(f64::from(s).abs()))
    }

    /// Builds a tone from command line options and the text of a config file.
    fn tone(cli: &str, file: &str) -> Result<Tone, String> {
        let args = Args::parse_from(format!("tmbr {cli}").split_whitespace());
        Tone::new(args, toml::from_str(file).unwrap(), rate(RATE))
    }

    #[test]
    fn builds_decreasing_harmonic_series() {
        let partials = tone("-p 440 -o 2 -v 1", "").unwrap().partials;
        let hz: Vec<_> = partials.iter().map(|p| p.0).collect();
        assert_eq!(hz, [440.0, 880.0, 1320.0]);
        assert!((partials[0].1 / partials[1].1 - 2.0).abs() < 1e-9);
        assert!((partials[0].1 / partials[2].1 - 3.0).abs() < 1e-9);
    }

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
        let file = "volume = 1\nlevels = [2, 0, 6]";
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
            let samples: Vec<_> = tone(cli, "decay = 1").unwrap().collect();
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
        let bell = "volume = 1\npitches = [100]\nratios = [2, 0.5, 1]";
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

    /// Every option needs a section in settings.md, and every documented example must be valid.
    ///
    /// Examples with `--config` are checked with the first config shown on the same page.
    #[test]
    fn docs_match_the_code() {
        let settings = include_str!("../docs/settings.md");
        for option in Args::command().get_arguments() {
            let name = option.get_long().unwrap();
            let heading = format!("## {name}");
            let found = |line: &str| line.to_lowercase().starts_with(&heading);
            assert!(settings.lines().any(found), "settings.md needs `{heading}`");
        }

        let sounds = include_str!("../docs/sounds.md");
        for doc in [include_str!("../README.md"), settings, sounds] {
            let configs: Vec<_> = doc
                .split("```toml\n")
                .skip(1)
                .map(|rest| rest.split("```").next().unwrap())
                .collect();
            for config in &configs {
                let result = toml::from_str(config)
                    .map_err(|e| e.to_string())
                    .and_then(|file| Tone::new(Args::default(), file, rate(RATE)));
                assert!(result.is_ok(), "{config}\n{:?}", result.err());
            }

            let examples: Vec<_> = doc.lines().filter(|l| l.starts_with("    tmbr")).collect();
            assert!(!examples.is_empty());
            for example in examples {
                let command = example.split('#').next().unwrap();
                let result = Args::try_parse_from(command.split_whitespace())
                    .map_err(|e| e.to_string())
                    .and_then(|args| {
                        let file = match args.config {
                            Some(_) => toml::from_str(configs[0]).unwrap(),
                            None => Args::default(),
                        };
                        Tone::new(args, file, rate(RATE))
                    });
                assert!(result.is_ok(), "{example}\n{:?}", result.err());
            }
        }
    }

    #[test]
    fn cli_overrides_file() {
        let file = "pitches = [220, 330]\novertones = 5\nrolloff = 0";
        let partials = tone("-o 1", file).unwrap().partials;
        assert_eq!(partials.len(), 4);
        assert_eq!(partials[0].1, partials[1].1);
    }

    #[test]
    fn stays_within_volume_and_duration() {
        let samples: Vec<_> = tone("-p 220,277,330 -v 0.5 -d 0.5", "").unwrap().collect();
        assert_eq!(samples.len(), RATE as usize / 2);
        assert!(samples.iter().all(|s| s.abs() <= 0.5));
        assert!(samples.iter().any(|s| s.abs() > 0.1));
    }

    #[test]
    fn drops_harmonics_above_max_hz() {
        assert_eq!(tone("-p 10000 -o 8", "").unwrap().partials.len(), 2);
    }

    #[test]
    fn short_sounds_reach_full_volume() {
        let samples: Vec<_> = tone("-o 0 -v 1 -d 0.005", "").unwrap().collect();
        assert!(samples.iter().any(|&s| s > 0.99));
        assert!(samples[0] == 0.0 && samples[samples.len() - 1].abs() < 0.05);
    }

    /// The volume rises for 1 second, holds full for 1 second and falls for 2.
    #[test]
    fn attack_and_release_shape_the_volume() {
        let file = "attack = 1\nrelease = 2";
        let samples: Vec<_> = tone("-o 0 -v 1 -d 4", file).unwrap().collect();
        let level = |secs| peak(&samples, secs);
        assert!(level(0.0) < 0.03);
        assert!((level(0.5) - 0.51).abs() < 0.02);
        assert!(level(1.0) > 0.99 && level(1.97) > 0.99);
        assert!((level(3.0) - 0.5).abs() < 0.02);
        assert!(level(3.98) < 0.02);
    }

    /// Stands in for a stereo device by reading up to one second from the mixer.
    #[test]
    fn device_gets_exactly_what_was_generated() {
        for hz in [44_100, 48_000, 96_000] {
            let make = || {
                let args = Args::parse_from(["tmbr", "-d", "0.1"]);
                Tone::new(args, Args::default(), rate(hz)).unwrap()
            };
            let (mixer, output) = rodio::mixer::mixer(NonZero::new(2).unwrap(), rate(hz));
            let ended = start(make(), &mixer);
            assert!(ended.try_recv().is_err());
            let sent: Vec<_> = output.take(2 * hz as usize).collect();
            assert!(ended.try_recv().is_ok());

            let expected: Vec<_> = make().flat_map(|s| [s, s]).collect();
            assert!(sent.starts_with(&expected), "{hz}");
            assert!(sent[expected.len()..].iter().all(|&s| s == 0.0));
        }
    }

    /// The limit is 22050 Hz on the slow device, and 24000 Hz however fast the device is.
    ///
    /// `level` measures the amplitude at one frequency, to show that the pitch does not shift.
    #[test]
    fn follows_the_device_rate() {
        let at = |hz| {
            let args = Args::parse_from(["tmbr", "-p", "7500", "-o", "8", "-d", "1"]);
            Tone::new(args, Args::default(), rate(hz)).unwrap()
        };
        assert_eq!(at(44_100).partials.len(), 2);
        assert_eq!(at(96_000).partials.len(), 3);
        for hz in [44_100, 96_000] {
            assert_eq!(at(hz).sample_rate().get(), hz);
            let samples: Vec<_> = at(hz).map(f64::from).collect();
            assert_eq!(samples.len(), hz as usize);
            let level = |f: f64| -> f64 {
                let step = TAU * f / f64::from(hz);
                let wave = samples.iter().enumerate();
                2.0 * wave.map(|(i, s)| s * (step * i as f64).sin()).sum::<f64>() / f64::from(hz)
            };
            assert!(level(7500.0) > 0.1 && level(7600.0).abs() < 0.001);
        }
    }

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
            "--release inf",
            "--release=-1",
            "--inharmonicity=-1",
        ] {
            assert!(tone(cli, "").is_err(), "{cli}");
        }
        assert!(tone("", "pitches = []").is_err());
    }
}
