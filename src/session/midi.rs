//! Pedals: turns MIDI messages into commands, as the user's file says.
//!
//! Any pedal works, because the file names the messages it sends, and the session shows them.

use crate::command::{Request, Volume};
use midir::{Ignore, MidiInput, MidiInputConnection, MidiInputPort};
use serde::Deserialize;
use std::{
    error::Error,
    fmt, fs,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

/// How often to look for pedals that were plugged in or out.
const LOOK: Duration = Duration::from_secs(1);
/// The lowest value of a control that means it is pressed.
const PRESSED: u8 = 64;
/// The highest value of a control.
const HIGHEST: u8 = 127;

/// The last message that a pedal sent and what it did, for the status.
pub type Heard = Arc<Mutex<Option<String>>>;

/// Something a pedal sent. Its text is how the file names it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Message {
    /// A control and its value.
    Control(u8, u8),
    /// A note that starts.
    Note(u8),
    /// A choice of program.
    Program(u8),
}

impl Message {
    /// Reads a message on any channel, or returns `None` for one of another kind.
    fn read(bytes: &[u8]) -> Option<Self> {
        match *bytes {
            [status, control, value] if status >> 4 == 0xb => Some(Self::Control(control, value)),
            [status, note, speed] if status >> 4 == 0x9 && speed > 0 => Some(Self::Note(note)),
            [status, program] if status >> 4 == 0xc => Some(Self::Program(program)),
            _ => None,
        }
    }

    /// Returns whether a switch that sends this has been pressed, not released.
    fn is_press(self) -> bool {
        !matches!(self, Self::Control(_, value) if value < PRESSED)
    }
}

impl fmt::Display for Message {
    /// Writes the message without a control's value.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Control(control, _) => write!(f, "cc {control}"),
            Self::Note(note) => write!(f, "note {note}"),
            Self::Program(program) => write!(f, "program {program}"),
        }
    }
}

/// The content of the user's file: which message does what.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Pedals {
    /// Stops the music.
    stop: Option<String>,
    /// Takes back the last change.
    undo: Option<String>,
    /// Makes the mix louder.
    volume_up: Option<String>,
    /// Makes the mix quieter.
    volume_down: Option<String>,
    /// Sets the volume to the position of an expression pedal.
    volume: Option<String>,
}

impl Pedals {
    /// Reads the file. If there is none, no message does anything.
    fn read(file: &Path) -> Result<Self, String> {
        let error = |e: &dyn fmt::Display| format!("{}: {e}", file.display());
        match fs::read_to_string(file) {
            Ok(text) => toml::from_str(&text).map_err(|e| error(&e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(error(&e)),
        }
    }

    /// Returns what a message asks for, if anything.
    fn request(&self, message: Message) -> Option<Request> {
        let name = message.to_string();
        let is = |pedal: &Option<String>| pedal.as_ref() == Some(&name);
        match message {
            Message::Control(_, value) if is(&self.volume) => {
                let volume = f64::from(value) / f64::from(HIGHEST);
                Some(Request::Volume(Volume::To(volume)))
            }
            _ if !message.is_press() => None,
            _ if is(&self.stop) => Some(Request::Stop),
            _ if is(&self.undo) => Some(Request::Undo),
            _ if is(&self.volume_up) => Some(Request::Volume(Volume::Up)),
            _ if is(&self.volume_down) => Some(Request::Volume(Volume::Down)),
            _ => None,
        }
    }
}

/// Does what a message asks for, and notes what was heard.
///
/// The file is read each time, so a change to it counts from the next press on.
fn hear(bytes: &[u8], file: &Path, press: impl Fn(Request), heard: &Heard) {
    let Some(message) = Message::read(bytes) else {
        return;
    };
    let note = match Pedals::read(file).map(|pedals| pedals.request(message)) {
        Ok(Some(request)) => {
            press(request);
            format!("{message}")
        }
        Ok(None) if !message.is_press() => return,
        Ok(None) => format!("{message}, which does nothing in {}", file.display()),
        Err(e) => format!("{message}, but {e}"),
    };
    *heard.lock().expect("nothing panics with it") = Some(note);
}

/// Waits before looking for pedals again.
///
/// macOS only notices pedals that are plugged in or out while the thread that first used MIDI runs
/// its run loop, so sleeping isn't enough there.
fn wait() {
    #[cfg(target_os = "macos")]
    {
        use core_foundation::runloop::{CFRunLoop, CFRunLoopRunResult, kCFRunLoopDefaultMode};
        // SAFETY: the system defines this constant and never changes it.
        let mode = unsafe { kCFRunLoopDefaultMode };
        if CFRunLoop::run_in_mode(mode, LOOK, false) == CFRunLoopRunResult::TimedOut {
            return;
        }
    }
    std::thread::sleep(LOOK);
}

/// Listens to every MIDI input, including those plugged in later, for as long as the program runs.
///
/// Without MIDI, this ends and the session goes on.
///
/// Ports are compared as a whole, because a pedal that drops out for a moment comes back with the
/// same id, but its old connection is dead. On Linux a port is only its id, so there it has to be
/// away for longer than [`LOOK`].
///
/// # Errors
///
/// Fails if the system has no MIDI.
pub fn listen(
    file: &Path,
    press: impl Fn(Request) + Clone + Send + 'static,
    heard: &Heard,
) -> Result<(), Box<dyn Error>> {
    let inputs = MidiInput::new("tmbr")?;
    let mut open: Vec<(MidiInputPort, MidiInputConnection<()>)> = Vec::new();
    loop {
        let ports = inputs.ports();
        open.retain(|(port, _)| ports.contains(port));
        for port in ports {
            if open.iter().any(|(known, _)| *known == port) {
                continue;
            }
            let mut input = MidiInput::new("tmbr")?;
            input.ignore(Ignore::All);
            let (file, press, heard) = (file.to_path_buf(), press.clone(), heard.clone());
            let hear = move |_, bytes: &[u8], _: &mut ()| hear(bytes, &file, &press, &heard);
            if let Ok(connection) = input.connect(&port, "pedals", hear, ()) {
                open.push((port, connection));
            }
        }
        wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::directory;

    /// Each kind of message is read on any channel, and does what the file says when pressed, but
    /// not when released. An expression pedal always sets the volume.
    #[test]
    fn messages_do_what_the_file_says() {
        let pedals: Pedals = toml::from_str(
            "stop = \"cc 64\"\nundo = \"note 60\"\nvolume-up = \"program 3\"\n\
             volume-down = \"cc 65\"\nvolume = \"cc 11\"",
        )
        .unwrap();
        let volume = |change| Some(Request::Volume(change));
        for (bytes, request) in [
            (&[0xb0, 64, 127][..], Some(Request::Stop)),
            (&[0xbf, 64, 64], Some(Request::Stop)),
            (&[0xb0, 64, 63], None),
            (&[0x93, 60, 1], Some(Request::Undo)),
            (&[0x93, 60, 0], None),
            (&[0x83, 60, 64], None),
            (&[0xc0, 3], volume(Volume::Up)),
            (&[0xb0, 65, 100], volume(Volume::Down)),
            (&[0xb0, 11, 0], volume(Volume::To(0.0))),
            (&[0xb0, 11, 127], volume(Volume::To(1.0))),
            (&[0xb0, 60, 127], None),
            (&[0xf8], None),
            (&[], None),
        ] {
            let message = Message::read(bytes);
            let asked = message.and_then(|message| pedals.request(message));
            assert_eq!(asked, request, "{bytes:?}");
        }
    }

    /// The file counts from the next press on. Without one, or with a wrong one, the message is
    /// shown with the reason why it does nothing.
    #[test]
    fn unknown_messages_are_shown() {
        let directory = directory();
        let file = directory.join("midi.toml");
        let heard = Heard::default();
        let press = |file: &Path, value| {
            let asked = Mutex::new(None);
            let ask = |request| *asked.lock().unwrap() = Some(request);
            hear(&[0xb0, 64, value], file, ask, &heard);
            let heard = heard.lock().unwrap().take();
            (asked.into_inner().unwrap(), heard.unwrap_or_default())
        };
        assert_eq!(press(&file, 0), (None, String::new()));
        let (asked, shown) = press(&file, 127);
        assert!(asked.is_none() && shown.starts_with("cc 64, which does nothing"));
        fs::write(&file, "stop = 64").unwrap();
        assert!(press(&file, 127).1.contains("midi.toml: "));
        fs::write(&file, "stop = \"cc 64\"").unwrap();
        assert_eq!(press(&file, 127), (Some(Request::Stop), "cc 64".into()));
        fs::remove_dir_all(directory).unwrap();
    }

    /// The example in the guide is a valid file with every key.
    #[test]
    fn guide_shows_a_valid_file() {
        let page = include_str!("../../docs/playing.md");
        let example = page.split("```toml\n").nth(1).unwrap();
        let example = example.split("```").next().unwrap();
        let pedals: Pedals = toml::from_str(example).unwrap();
        let keys = [
            pedals.stop,
            pedals.undo,
            pedals.volume_up,
            pedals.volume_down,
            pedals.volume,
        ];
        assert!(keys.iter().all(Option::is_some));
    }
}
