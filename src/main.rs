mod additive;
mod fm;
mod subtractive;

use additive::{Harmonics, Partial, Series};
use clap::Parser;
use fm::{Fm, Modulator};
use rodio::{ChannelCount, SampleRate, Source, mixer::Mixer};
use serde::Deserialize;
use std::{
    error::Error, f64::consts::TAU, num::NonZero, path::PathBuf, sync::mpsc::Receiver,
    time::Duration,
};
use subtractive::Filter;

/// Lowest pitch: about the limit of hearing, and keeps the partial count playable in real time.
const MIN_HZ: f64 = 20.0;
/// Partials at or above this are inaudible and are dropped.
const MAX_HZ: f64 = 24_000.0;
/// Fade at each end, so the tone doesn't start or stop with a click.
const FADE_SECS: f64 = 0.01;
/// Wait before exiting: rodio reports the end when the last buffer is handed over, not played.
const DRAIN: Duration = Duration::from_millis(200);

/// Play one or more pitches, each with its harmonic overtone series.
#[derive(Parser, Deserialize, Default)]
#[command(version)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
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

    /// Frequency of the FM modulator as a multiple of the pitch: whole numbers sound harmonic, most
    /// others clangy. Needs fm-depth [default: 1]
    #[arg(long)]
    fm_ratio: Option<f64>,

    /// Strength of the FM modulation, which adds overtones of its own; 1 = mild, 5 = bright.
    /// Combine with -o 0 for classic FM. 0 = off [default: 0]
    #[arg(long)]
    fm_depth: Option<f64>,

    /// Seconds for the FM modulation to fade away, so the sound mellows as it rings; 0 = constant
    /// [default: 0]
    #[arg(long)]
    fm_decay: Option<f64>,

    /// Low-pass filter for the whole sound: frequencies above this many Hz are increasingly
    /// removed. 0 = no filter [default: 0]
    #[arg(long)]
    cutoff: Option<f64>,

    /// How strongly the filter boosts frequencies near the cutoff: 0.7 = no boost, 5 = nasal,
    /// 20 = whistling. Needs cutoff [default: 0.7]
    #[arg(long)]
    resonance: Option<f64>,

    /// Glide the filter from cutoff to this many Hz, down or up, then hold it there. Needs cutoff
    /// [default: no glide]
    #[arg(long)]
    cutoff_end: Option<f64>,

    /// Seconds the filter takes to glide to cutoff-end [default: the whole duration]
    #[arg(long)]
    cutoff_time: Option<f64>,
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
            fm_ratio: self.fm_ratio.or(file.fm_ratio),
            fm_depth: self.fm_depth.or(file.fm_depth),
            fm_decay: self.fm_decay.or(file.fm_decay),
            cutoff: self.cutoff.or(file.cutoff),
            resonance: self.resonance.or(file.resonance),
            cutoff_end: self.cutoff_end.or(file.cutoff_end),
            cutoff_time: self.cutoff_time.or(file.cutoff_time),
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

/// A sound ready to play: its partials, and the samples generated from them one at a time.
///
/// Samples are computed as they are needed, so long sounds use no extra memory.
struct Tone {
    /// The sine waves to add up.
    partials: Vec<Partial>,
    /// The FM modulator of each partial, in the same order.
    modulators: Vec<Modulator>,
    /// The filter that the sum of the partials goes through, if any.
    filter: Option<Filter>,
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
    /// Partials at or above [`max_hz`] are dropped. Amplitudes are then scaled to add up to the
    /// volume, so the mix can never clip. FM only shifts phases, so it doesn't change that, and the filter
    /// keeps to the volume itself.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if an option is out of range, if options in the config file
    /// conflict, or if no partial is left to play.
    fn new(args: Args, file: Args, rate: SampleRate) -> Result<Self, String> {
        let args = args.merge(file)?;
        let series = Series::new(&args)?;
        let fm = Fm::new(&args)?;
        let volume = args.volume.unwrap_or(0.3);
        let duration = args.duration.unwrap_or(2.0);
        let filter = Filter::new(&args, volume, duration, rate)?;
        let pitches = args.pitches.unwrap_or(vec![440.0]);
        let attack = args.attack.unwrap_or(0.0);
        let release = args.release.unwrap_or(0.0);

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
        if !(attack.is_finite() && attack >= 0.0) {
            return Err("attack must be 0 or greater".into());
        }
        if !(release.is_finite() && release >= 0.0) {
            return Err("release must be 0 or greater".into());
        }

        let (mut partials, modulators): (Vec<_>, Vec<_>) = pitches
            .iter()
            .flat_map(|&pitch| {
                let fm = &fm;
                series
                    .partials(pitch, max_hz)
                    .map(move |partial| (partial, fm.modulator(pitch, partial.0, max_hz)))
            })
            .unzip();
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
            modulators,
            filter,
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

    /// Returns the next sample, the filtered sum of all partials, or `None` at the end.
    ///
    /// The envelope comes after the filter, whose ringing would otherwise end in a click.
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
            .zip(&self.modulators)
            .map(|(&(hz, amplitude, decay_rate), modulator)| {
                let phase = TAU * hz * secs + modulator.phase(secs);
                amplitude * (-decay_rate * secs).exp() * phase.sin()
            })
            .sum();
        let wave = match &mut self.filter {
            Some(filter) => filter.apply(sum, secs),
            None => sum,
        };
        Some((wave * envelope) as rodio::Sample)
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

    /// Builds a tone from command line options and the text of a config file.
    fn tone(cli: &str, file: &str) -> Result<Tone, String> {
        let args = Args::parse_from(format!("tmbr {cli}").split_whitespace());
        Tone::new(args, toml::from_str(file).unwrap(), rate(RATE))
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

    /// Every function in `src/`, tests included, needs a `///` comment above its attributes.
    #[test]
    fn every_function_is_documented() {
        for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
            let path = entry.unwrap().path();
            let source = std::fs::read_to_string(&path).unwrap();
            let mut documented = false;
            for line in source.lines().map(str::trim_start) {
                if line.starts_with("fn ") || line.starts_with("pub fn ") {
                    assert!(documented, "{}: `{line}` needs `///`", path.display());
                }
                documented = line.starts_with("///") || documented && line.starts_with("#[");
            }
        }
    }

    /// `-o 1` replaces the file's 5 overtones, while its pitches and rolloff still apply.
    #[test]
    fn cli_overrides_file() {
        let file = "pitches = [220, 330]\novertones = 5\nrolloff = 0";
        let partials = tone("-o 1", file).unwrap().partials;
        assert_eq!(partials.len(), 4);
        assert_eq!(partials[0].1, partials[1].1);
    }

    /// A chord never goes above the volume, and lasts exactly as long as asked.
    #[test]
    fn stays_within_volume_and_duration() {
        let samples: Vec<_> = tone("-p 220,277,330 -v 0.5 -d 0.5", "").unwrap().collect();
        assert_eq!(samples.len(), RATE as usize / 2);
        assert!(samples.iter().all(|s| s.abs() <= 0.5));
        assert!(samples.iter().any(|s| s.abs() > 0.1));
    }

    /// Of 9 harmonics of 10000 Hz, only the first two are below the limit.
    #[test]
    fn drops_harmonics_above_max_hz() {
        assert_eq!(tone("-p 10000 -o 8", "").unwrap().partials.len(), 2);
    }

    /// A 5 ms sound is shorter than the two normal fades, but still starts and ends quietly.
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
    /// Measuring at 7500 Hz shows that the pitch does not shift.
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
        let samples: Vec<_> = tone.map(f64::from).collect();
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
            assert!((modulator.phase(0.00125) - 1.0).abs() < 1e-9);
        }
    }

    /// The modulator peaks a quarter of the way through each cycle, here after 500.25 cycles, when
    /// the depth is down 30 dB. In the last second only the plain sine is left, at full volume.
    #[test]
    fn fm_decay_fades_the_depth_only() {
        let make = || tone("-p 1000 -o 0 -v 1 -d 2.1 --fm-depth 4", "fm-decay = 1").unwrap();
        let phase = make().modulators[0].phase(0.50025);
        assert!((phase - 4.0 * 0.0316).abs() < 0.001);

        let samples: Vec<_> = make().map(f64::from).collect();
        let second = RATE as usize;
        assert!(level(&samples[..second], 2000.0) > 0.05);
        let end = &samples[second..2 * second];
        assert!(level(end, 1000.0) > 0.99 && level(end, 2000.0) < 0.001);
    }

    /// Sidebands at 25000 and 30000 Hz would alias to 23000 and 18000 Hz.
    #[test]
    fn fm_depth_is_limited_to_prevent_aliasing() {
        let tone = tone("-p 5000 -o 0 -v 1 -d 1 --fm-depth 50", "").unwrap();
        let samples: Vec<_> = tone.map(f64::from).collect();
        assert!(level(&samples, 10_000.0) > 0.3);
        assert!(level(&samples, 23_000.0) < 0.001);
        assert!(level(&samples, 18_000.0) < 0.001);
    }

    /// Returns one second of a sound, starting after 1 second so that the filter has settled.
    fn settled(cli: &str) -> Vec<f64> {
        let samples = tone(&format!("{cli} -d 2.1"), "cutoff = 2000").unwrap();
        let second = RATE as usize;
        samples.map(f64::from).skip(second).take(second).collect()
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
        assert!(tone("", file).unwrap().filter.is_some());
        assert!(tone("--cutoff 0", file).unwrap().filter.is_none());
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
            let samples: Vec<_> = tone(&cli, file).unwrap().collect();
            for (secs, expected) in times.into_iter().zip([0.94, 0.5, 0.06, 0.06]) {
                let peak = peak(&samples, secs);
                assert!((peak - expected).abs() < 0.03, "{cli} at {secs}: {peak}");
            }
        }
    }

    /// Without the limit, a sine at the cutoff would be 20 times too loud.
    #[test]
    fn resonance_stays_within_the_volume() {
        for volume in [0.0, 0.5] {
            let cli = format!("-p 1000 -o 0 -v {volume} --cutoff 1000 --resonance 20 -d 2");
            let samples: Vec<_> = tone(&cli, "").unwrap().map(f64::from).collect();
            assert!(samples.iter().all(|s| s.abs() <= volume + 1e-6));
            assert!(
                (level(&samples[RATE as usize / 2..][..RATE as usize], 1000.0) - volume).abs()
                    < 0.001
            );
        }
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
            "--release inf",
            "--release=-1",
            "--inharmonicity=-1",
            "--fm-ratio 0",
            "--fm-ratio inf",
            "--fm-depth inf",
            "--fm-depth=-1",
            "--fm-decay inf",
            "--fm-decay=-1",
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
        ] {
            assert!(tone(cli, "").is_err(), "{cli}");
        }
        assert!(tone("", "pitches = []").is_err());
    }
}
