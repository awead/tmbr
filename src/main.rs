mod additive;
mod fm;
mod sound;
mod stereo;
mod subtractive;

use clap::Parser;
use rodio::{
    DeviceSinkBuilder,
    cpal::{self, ErrorKind},
    mixer::Mixer,
};
use sound::{Options, Tone};
use std::{error::Error, path::PathBuf, sync::mpsc::Receiver, time::Duration};

/// Wait before exiting: rodio reports the end when the last buffer is handed over, not played.
const DRAIN: Duration = Duration::from_millis(200);

/// Play one or more pitches, each with its harmonic overtone series.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// TOML file using the long option names below as keys; command line options override it
    #[arg(short, long)]
    config: Option<PathBuf>,

    /// The options for the sound.
    #[command(flatten)]
    options: Options,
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

/// Reads the options, plays the tone on the default audio device and waits for it to finish.
///
/// The wait also ends if rodio drops the tone early, since there is nothing left to hear. A device
/// with one channel gets mono, because rodio would play only the left side of a stereo sound.
///
/// If the default device doesn't open, rodio looks for another one. That one can't be given
/// [`stream_error`], so losing it still leaves the program waiting.
///
/// # Errors
///
/// Fails if the config file cannot be read, an option is invalid, or no audio device opens.
fn run() -> Result<(), Box<dyn Error>> {
    let mut args = Args::parse();
    let file = match &args.config {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
        }
        None => Options::default(),
    };

    let mut sink = DeviceSinkBuilder::from_default_device()
        .and_then(|device| device.with_error_callback(stream_error).open_stream())
        .or_else(|_| DeviceSinkBuilder::open_default_sink())?;
    sink.log_on_drop(false);
    if sink.config().channel_count().get() == 1 {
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
