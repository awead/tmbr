//! The session's window: shows the music, and turns keys into commands.

use crate::command::{Reply, Request, Volume};
use std::{
    io::{IsTerminal, Read, Write, stdin, stdout},
    process::{Command, Stdio},
    sync::OnceLock,
    thread::{park, sleep, spawn},
    time::Duration,
};

/// The keys, shown below the music.
const HELP: &str = "space: stop    u: undo    +/-: volume    Ctrl-C: end the session";
/// How often to look for something new to show.
const REFRESH: Duration = Duration::from_millis(50);
/// Clears the terminal and moves to its top left corner.
const CLEAR: &str = "\x1b[2J\x1b[H";
/// The terminal's settings from before the session.
static TERMINAL: OnceLock<String> = OnceLock::new();

/// What a key does.
#[derive(Debug, PartialEq)]
enum Key {
    /// Sends a request to the session.
    Ask(Request),
    /// Ends the session.
    End,
}

impl Key {
    /// Returns what the key that sends this byte does, if anything.
    fn of(byte: u8) -> Option<Self> {
        match byte {
            b' ' => Some(Self::Ask(Request::Stop)),
            b'u' => Some(Self::Ask(Request::Undo)),
            b'+' | b'=' => Some(Self::Ask(Request::Volume(Volume::Up))),
            b'-' => Some(Self::Ask(Request::Volume(Volume::Down))),
            3 => Some(Self::End),
            _ => None,
        }
    }
}

/// Runs `stty` on the terminal and returns what it prints, or `None` if it fails.
fn stty(arguments: &[&str]) -> Option<String> {
    let mut command = Command::new("stty");
    let output = command.args(arguments).stdin(Stdio::inherit()).output();
    let output = output.ok().filter(|output| output.status.success())?;
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Makes the terminal pass on each key at once, without showing it. Returns whether that worked.
///
/// Ctrl-C then arrives as a key too, so that the session can end properly.
fn take_keys() -> bool {
    let Some(settings) = stty(&["-g"]) else {
        return false;
    };
    TERMINAL.get_or_init(|| settings);
    stty(&["-icanon", "-echo", "-isig", "min", "1", "time", "0"]).is_some()
}

/// Gives the terminal its settings back. This must happen before the program ends.
pub fn restore() {
    if let Some(settings) = TERMINAL.get() {
        stty(&[settings]);
    }
}

/// Shows the music whenever it, the bar or the plans have changed.
fn draw(ask: impl Fn(Request) -> Reply) {
    let mut shown = String::new();
    loop {
        let text = match ask(Request::Status) {
            Reply::Status(status) => format!("{status}\n{HELP}\n"),
            Reply::Ok(text) | Reply::Error(text) => format!("{text}\n\n{HELP}\n"),
        };
        if text != shown {
            print!("{CLEAR}{text}");
            let _ = stdout().flush();
            shown = text;
        }
        sleep(REFRESH);
    }
}

/// Shows the session and sends it what the keys ask for, until the user ends it.
///
/// Without a terminal there is nothing to show and there are no keys, so it goes on until the
/// program is stopped.
pub fn run(ask: impl Fn(Request) -> Reply + Clone + Send + 'static) {
    if stdout().is_terminal() {
        let ask = ask.clone();
        spawn(move || draw(ask));
    }
    if stdin().is_terminal() && take_keys() {
        for byte in stdin().lock().bytes().map_while(Result::ok) {
            match Key::of(byte) {
                Some(Key::Ask(request)) => drop(ask(request)),
                Some(Key::End) => return restore(),
                None => {}
            }
        }
    }
    loop {
        park();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key in the help does what it says.
    #[test]
    fn keys_do_what_the_help_says() {
        assert_eq!(Key::of(b' '), Some(Key::Ask(Request::Stop)));
        assert_eq!(Key::of(b'u'), Some(Key::Ask(Request::Undo)));
        let volume = |change| Some(Key::Ask(Request::Volume(change)));
        assert_eq!(Key::of(b'+'), volume(Volume::Up));
        assert_eq!(Key::of(b'-'), volume(Volume::Down));
        assert_eq!(Key::of(3), Some(Key::End));
        assert_eq!(Key::of(b'x'), None);
    }
}
