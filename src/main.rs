mod arrangement;
mod command;
mod engine;
mod library;
mod session;
mod sound;

use arrangement::Arrangement;
use clap::{Parser, Subcommand};
use command::{Reply, Request, Volume};
use engine::Player;
use library::Library;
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

    /// Start a live session in this terminal window, for the commands below to play
    Session,

    /// Change the music of the session: on the next bar, or at once while it is stopped
    Edit {
        /// Lines of a groove file, or `remove` and what to remove, each in quotes, such as
        /// 'layers.bass.level = 0.2' 'remove layers.pad'. They land together or not at all
        #[arg(required = true)]
        edits: Vec<String>,

        /// Wait for this many bars [default: 1]
        #[arg(long = "in", value_name = "BARS")]
        bars: Option<u32>,
    },

    /// Take back the last change to the session's music; again takes back the one before
    Undo,

    /// Save the session's music under a new name, without what is still planned
    Keep {
        /// Name in lowercase letters, digits and hyphens
        name: String,
    },

    /// Change the session's music to a saved groove
    Load {
        /// Name it was kept under, or `last` for the music that was played last
        name: String,

        /// Wait for this many bars [default: 1]
        #[arg(long = "in", value_name = "BARS")]
        bars: Option<u32>,
    },

    /// Start the music of the session from its first bar
    Play,

    /// Fade out the music of the session at once
    Stop,

    /// Change the loudness of the session at once
    Volume {
        /// up, down, or a number from 0.0 to 1.0
        volume: Volume,
    },

    /// Show the session's music as a groove file, with the bar and what is planned
    Status,

    /// Print the guide to playing a session, written for an LLM
    Guide,
}

/// What `tmbr guide` prints: how to play, then the groove format that edits use.
const GUIDE: &str = concat!(
    include_str!("../docs/playing.md"),
    "\n",
    include_str!("../docs/grooves.md")
);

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
/// A stopped device never reaches the end of the tone, so [`run`] would wait forever. A session has
/// changed the terminal, which must be put back first.
fn stream_error(error: cpal::Error) {
    eprintln!("audio stream error: {error}");
    if stops_playback(error.kind()) {
        session::window::restore();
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
    if !(0.0..=1.0).contains(&volume) {
        return Err("volume must be between 0.0 and 1.0".into());
    }
    let library = Library::new(library::directory()?);
    let sounds = |_: &str, name: &str| library.sound(name);
    let arrangement = Arrangement::parse(&read(path)?, &sounds).map_err(error)?;
    let (_sink, mut player) = open_player()?;
    player.controls().change_volume(|_| volume);
    player.play(player.check(arrangement).map_err(error)?);
    loop {
        std::thread::park();
    }
}

/// Opens the default audio device for music that can change. It plays as long as the first part of
/// the result is kept.
///
/// # Errors
///
/// Fails if no audio device opens.
fn open_player() -> Result<(MixerDeviceSink, Player), Box<dyn Error>> {
    let sink = open_device()?;
    let rate = sink.config().sample_rate();
    let player = Player::new(sink.mixer(), rate, needs_mono(&sink));
    Ok((sink, player))
}

/// Runs a live session until the user ends it.
///
/// # Errors
///
/// Fails if a session is already running, or if the socket or an audio device doesn't open.
fn run_session() -> Result<(), Box<dyn Error>> {
    let socket = command::socket()?;
    let listener = session::open_socket(&socket)?;
    let (_sink, player) = open_player()?;
    session::run(player, &library::directory()?, listener);
    std::thread::sleep(DRAIN);
    std::fs::remove_file(socket)?;
    Ok(())
}

/// Sends a request to the running session and prints the answer.
///
/// # Errors
///
/// Fails if there is no session, or it refuses.
fn ask(request: &Request) -> Result<(), Box<dyn Error>> {
    match command::send(&command::socket()?, request)? {
        Reply::Ok(done) => println!("{done}"),
        Reply::Status(status) => print!("{status}"),
        Reply::Error(e) => return Err(e.into()),
    }
    Ok(())
}

/// Runs a subcommand.
///
/// # Errors
///
/// Fails if the subcommand does.
fn run_command(command: Command) -> Result<(), Box<dyn Error>> {
    match command {
        Command::Groove { file, volume } => play_groove(&file, volume),
        Command::Session => run_session(),
        Command::Edit { edits, bars } => ask(&Request::Edit { edits, bars }),
        Command::Undo => ask(&Request::Undo),
        Command::Keep { name } => ask(&Request::Keep(name)),
        Command::Load { name, bars } => ask(&Request::Load { name, bars }),
        Command::Play => ask(&Request::Play),
        Command::Stop => ask(&Request::Stop),
        Command::Volume { volume } => ask(&Request::Volume(volume)),
        Command::Status => ask(&Request::Status),
        Command::Guide => {
            print!("{GUIDE}");
            Ok(())
        }
    }
}

/// Reads the command line, and runs a subcommand, or plays a single sound to its end.
///
/// The wait for the end is also over if rodio drops the tone early, since there is nothing left to
/// hear.
///
/// # Errors
///
/// Fails if a file cannot be read, an option is invalid, or no audio device opens.
fn run() -> Result<(), Box<dyn Error>> {
    let mut args = Args::parse();
    if let Some(command) = args.command {
        return run_command(command);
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
    use arrangement::tests::built_in;
    use clap::CommandFactory;
    use rodio::SampleRate;
    use std::num::NonZero;

    /// Sample rate for tests that don't depend on one.
    const RATE: u32 = 48_000;

    /// Returns a sample rate in the type rodio uses.
    fn rate(hz: u32) -> SampleRate {
        NonZero::new(hz).unwrap()
    }

    /// Returns a player without a device.
    fn player() -> Player {
        let (mixer, _) = rodio::mixer::mixer(NonZero::new(2).unwrap(), rate(RATE));
        Player::new(&mixer, rate(RATE), false)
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
                let result = Args::try_parse_from(words(example))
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
            let checked =
                Arrangement::parse(&groove, &built_in).and_then(|groove| player().check(groove));
            assert!(checked.is_ok(), "{groove}\n{:?}", checked.err());
        }
        for (name, _) in sound::BUILT_IN {
            assert!(page.contains(&format!("| `{name}` |")), "{name}");
        }
        for command in page.lines().filter(|line| line.starts_with("    tmbr")) {
            let args = Args::try_parse_from(words(command));
            let Some(Command::Groove { file, .. }) = args.unwrap().command else {
                panic!("not a groove: {command}");
            };
            assert!(read(&file).is_ok(), "{command}");
        }
    }

    /// Returns the words of an example command, as a shell would split them: single quotes keep
    /// words together, and `#` outside them starts a comment.
    fn words(example: &str) -> Vec<String> {
        let mut words = Vec::new();
        for (i, part) in example.split('\'').enumerate() {
            if i % 2 == 1 {
                words.push(part.to_string());
                continue;
            }
            let code = part.split('#').next().unwrap();
            words.extend(code.split_whitespace().map(str::to_string));
            if code != part {
                break;
            }
        }
        words
    }

    /// A session must accept every command of the guide, one after the other. The guide must name
    /// every subcommand for playing one.
    #[test]
    fn guide_matches_the_code() {
        let page = include_str!("../docs/playing.md");
        let directory = library::tests::directory();
        let library = Library::new(directory.clone());
        let remote = session::Session::new(player(), library).start();
        for example in page.lines().filter(|line| line.starts_with("    tmbr")) {
            let args = Args::try_parse_from(words(example)).map_err(|e| e.to_string());
            let request = match args.unwrap().command.unwrap() {
                Command::Edit { edits, bars } => Request::Edit { edits, bars },
                Command::Undo => Request::Undo,
                Command::Keep { name } => Request::Keep(name),
                Command::Load { name, bars } => Request::Load { name, bars },
                Command::Play => Request::Play,
                Command::Stop => Request::Stop,
                Command::Volume { volume } => Request::Volume(volume),
                Command::Status => Request::Status,
                _ => continue,
            };
            let reply = remote.ask(request);
            assert!(!matches!(reply, Reply::Error(_)), "{example}\n{reply:?}");
        }
        for command in Args::command().get_subcommands() {
            let name = format!("tmbr {}", command.get_name());
            assert!(page.contains(&name), "playing.md needs `{name}`");
        }
        std::fs::remove_dir_all(directory).unwrap();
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
            include_str!("../docs/playing.md"),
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
        let mut paths = vec![PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
        while let Some(path) = paths.pop() {
            if path.is_dir() {
                let entries = std::fs::read_dir(path).unwrap();
                paths.extend(entries.map(|entry| entry.unwrap().path()));
                continue;
            }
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
