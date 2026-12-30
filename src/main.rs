mod additive;
mod arrangement;
mod engine;
mod fm;
mod music;
mod notation;
mod sound;
mod stereo;
mod subtractive;

use arrangement::Arrangement;
use clap::{Parser, Subcommand};
use engine::Engine;
use rodio::{
    DeviceSinkBuilder, MixerDeviceSink,
    cpal::{self, ErrorKind},
    mixer::Mixer,
};
use sound::{Options, Tone};
use std::{
    error::Error,
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
    time::Duration,
};

/// Wait before exiting: rodio reports the end when the last buffer is handed over, not played.
const DRAIN: Duration = Duration::from_millis(200);

/// Play one or more pitches, each with its harmonic overtone series.
#[derive(Parser)]
#[command(version, args_conflicts_with_subcommands = true)]
struct Args {
    /// What to do instead of playing a single sound.
    #[command(subcommand)]
    command: Option<Command>,

    /// TOML file using the long option names below as keys; command line options override it
    #[arg(short, long)]
    config: Option<PathBuf>,

    /// The options for the sound.
    #[command(flatten)]
    options: Options,
}

/// The subcommands. Their documentation is their `--help` text.
#[derive(Subcommand)]
enum Command {
    /// Play looping layers over a chord sequence, from a groove file, until stopped with Ctrl-C
    Groove {
        /// TOML file with the tempo, key, chords and layers
        file: PathBuf,

        /// Loudness of the whole mix, 0.0 to 1.0
        #[arg(short, long, default_value_t = 1.0)]
        volume: f64,
    },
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

/// Returns whether the device stops playing for good after an error of this kind.
fn stops_playback(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated
    )
}

/// Prints an error from the device while it plays, and exits with status 1 if it has stopped.
///
/// A stopped device never reaches the end of the tone, so [`run`] would wait forever.
fn stream_error(error: cpal::Error) {
    eprintln!("audio stream error: {error}");
    if stops_playback(error.kind()) {
        std::process::exit(1);
    }
}

/// Opens the default audio device.
///
/// If the default device doesn't open, rodio looks for another one. That one can't be given
/// [`stream_error`], so losing it still leaves the program waiting.
///
/// # Errors
///
/// Fails if no audio device opens.
fn open_device() -> Result<MixerDeviceSink, Box<dyn Error>> {
    let mut sink = DeviceSinkBuilder::from_default_device()
        .and_then(|device| device.with_error_callback(stream_error).open_stream())
        .or_else(|_| DeviceSinkBuilder::open_default_sink())?;
    sink.log_on_drop(false);
    Ok(sink)
}

/// Returns whether the device has only one channel. It must get mono, because rodio would play only
/// the left side of a stereo sound.
fn needs_mono(sink: &MixerDeviceSink) -> bool {
    sink.config().channel_count().get() == 1
}

/// Returns the text of a file.
///
/// # Errors
///
/// Returns a message for the user, with the file's name, if it cannot be read.
fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

/// Plays a groove file until the program is stopped.
///
/// # Errors
///
/// Fails if the file cannot be read or played, or no audio device opens.
fn play_groove(path: &Path, volume: f64) -> Result<(), Box<dyn Error>> {
    let error = |e| format!("{}: {e}", path.display());
    let arrangement = Arrangement::parse(&read(path)?).map_err(error)?;
    let sink = open_device()?;
    let rate = sink.config().sample_rate();
    let engine = Engine::new(arrangement, volume, rate, needs_mono(&sink)).map_err(error)?;
    engine.play(sink.mixer());
    Ok(())
}

/// Reads the command line, and plays a groove, or a single sound to its end.
///
/// The wait for the end is also over if rodio drops the tone early, since there is nothing left to
/// hear.
///
/// # Errors
///
/// Fails if a file cannot be read, an option is invalid, or no audio device opens.
fn run() -> Result<(), Box<dyn Error>> {
    let mut args = Args::parse();
    if let Some(Command::Groove { file, volume }) = &args.command {
        return play_groove(file, *volume);
    }
    let file = match &args.config {
        Some(path) => {
            toml::from_str(&read(path)?).map_err(|e| format!("{}: {e}", path.display()))?
        }
        None => Options::default(),
    };

    let sink = open_device()?;
    if needs_mono(&sink) {
        args.options.mono = Some(true);
    }
    let tone = Tone::new(args.options.merge(file)?, sink.config().sample_rate())?;
    let _ = start(tone, sink.mixer()).recv();
    std::thread::sleep(DRAIN);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;
    use rodio::SampleRate;
    use std::num::NonZero;

    /// Sample rate for tests that don't depend on one.
    const RATE: u32 = 48_000;

    /// Returns a sample rate in the type rodio uses.
    fn rate(hz: u32) -> SampleRate {
        NonZero::new(hz).unwrap()
    }

    /// Every option needs a section in settings.md, and every documented example must be valid.
    ///
    /// Examples with `--config` are checked with the first config shown on the same page, and those
    /// that play a groove must name a file that exists.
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
                    .and_then(|file| Tone::new(Options::default().merge(file)?, rate(RATE)));
                assert!(result.is_ok(), "{config}\n{:?}", result.err());
            }

            let examples: Vec<_> = doc.lines().filter(|l| l.starts_with("    tmbr")).collect();
            assert!(!examples.is_empty());
            for example in examples {
                let command = example.split('#').next().unwrap();
                let result = Args::try_parse_from(command.split_whitespace())
                    .map_err(|e| e.to_string())
                    .and_then(|args| {
                        if let Some(Command::Groove { file, .. }) = &args.command {
                            read(file)?;
                        }
                        let file = match args.config {
                            Some(_) => toml::from_str(configs[0]).unwrap(),
                            None => Options::default(),
                        };
                        Tone::new(args.options.merge(file)?, rate(RATE))
                    });
                assert!(result.is_ok(), "{example}\n{:?}", result.err());
            }
        }
    }

    /// Every groove in `grooves/` and `docs/grooves.md` must play, and the page must name every sound.
    #[test]
    fn grooves_match_the_code() {
        let page = include_str!("../docs/grooves.md");
        let mut grooves: Vec<_> =
            std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/grooves"))
                .unwrap()
                .map(|entry| read(&entry.unwrap().path()).unwrap())
                .collect();
        let blocks = page.split("```toml\n").skip(1);
        grooves.extend(blocks.map(|rest| rest.split("```").next().unwrap().to_string()));
        assert!(grooves.len() > 2);
        for groove in grooves {
            let engine = Arrangement::parse(&groove)
                .and_then(|arrangement| Engine::new(arrangement, 1.0, rate(RATE), false));
            assert!(engine.is_ok(), "{groove}\n{:?}", engine.err());
        }
        for (name, _) in sound::BUILT_IN {
            assert!(page.contains(&format!("| `{name}` |")), "{name}");
        }
        for command in page.lines().filter(|line| line.starts_with("    tmbr")) {
            let args = Args::try_parse_from(command.split('#').next().unwrap().split_whitespace());
            let Some(Command::Groove { file, .. }) = args.unwrap().command else {
                panic!("not a groove: {command}");
            };
            assert!(read(&file).is_ok(), "{command}");
        }
    }

    /// Every web link in the other pages must be listed with the references.
    #[test]
    fn links_are_in_the_references() {
        let references = include_str!("../docs/references.md");
        for page in [
            include_str!("../README.md"),
            include_str!("../docs/settings.md"),
            include_str!("../docs/sounds.md"),
            include_str!("../docs/grooves.md"),
        ] {
            for link in page.split("](http").skip(1) {
                let link = format!("](http{})", link.split(')').next().unwrap());
                assert!(references.contains(&link), "references.md needs {link}");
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

    /// Stands in for a device by reading up to one second from the mixer.
    ///
    /// The left and right channels go to the first two outputs, and any others stay silent.
    #[test]
    fn device_gets_exactly_what_was_generated() {
        for (hz, outputs) in [(44_100, 2), (48_000, 2), (96_000, 2), (44_100, 4)] {
            let make = || {
                let args = Args::parse_from(["tmbr", "-d", "0.1"]);
                Tone::new(args.options, rate(hz)).unwrap()
            };
            let (mixer, output) = rodio::mixer::mixer(NonZero::new(outputs).unwrap(), rate(hz));
            let ended = start(make(), &mixer);
            assert!(ended.try_recv().is_err());
            let sent: Vec<_> = output.take(usize::from(outputs) * hz as usize).collect();
            assert!(ended.try_recv().is_ok());

            let mut expected = Vec::new();
            for pair in make().collect::<Vec<_>>().chunks(2) {
                expected.extend_from_slice(pair);
                expected.resize(expected.len() + usize::from(outputs) - 2, 0.0);
            }
            assert!(sent.starts_with(&expected), "{hz}");
            assert!(sent[expected.len()..].iter().all(|&s| s == 0.0));
        }
    }

    /// A lost device ends the program, but a short dropout or a switch to another device doesn't.
    #[test]
    fn only_a_stopped_device_ends_playback() {
        assert!(stops_playback(ErrorKind::DeviceNotAvailable));
        assert!(stops_playback(ErrorKind::StreamInvalidated));
        assert!(!stops_playback(ErrorKind::Xrun));
        assert!(!stops_playback(ErrorKind::DeviceChanged));
    }
}
