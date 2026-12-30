//! Commands: what clients ask of a running session, and how they reach it.
//!
//! Each is one line of JSON over a Unix socket that only the user can open, and gets one line back.

use crate::library;
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    str::FromStr,
    time::Duration,
};

/// How long to wait for the session to answer, which normally takes a few milliseconds.
const PATIENCE: Duration = Duration::from_secs(10);

/// Something to do for the session.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub enum Request {
    /// Changes the music.
    Edit {
        /// The changes, which land together or not at all.
        edits: Vec<String>,
        /// In how many bars they land; the default is the next bar.
        #[serde(default, rename = "in", skip_serializing_if = "Option::is_none")]
        bars: Option<u32>,
    },
    /// Takes back the change that landed or was planned last.
    Undo,
    /// Saves the music as a groove of this name.
    Keep(String),
    /// Changes the music to a saved groove.
    Load {
        /// The groove's name.
        name: String,
        /// In how many bars it starts; the default is the next bar.
        #[serde(default, rename = "in", skip_serializing_if = "Option::is_none")]
        bars: Option<u32>,
    },
    /// Starts the music from the first bar.
    Play,
    /// Fades out.
    Stop,
    /// Changes the loudness of the whole mix.
    Volume(Volume),
    /// Asks for the music and what is planned.
    Status,
}

/// A change of the volume.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Volume {
    /// One step louder.
    Up,
    /// One step quieter.
    Down,
    /// A volume from 0 to 1.
    #[serde(untagged)]
    To(f64),
}

impl FromStr for Volume {
    type Err = String;

    /// Reads `up`, `down` or a number.
    fn from_str(text: &str) -> Result<Self, String> {
        match text {
            "up" => Ok(Self::Up),
            "down" => Ok(Self::Down),
            _ => match text.parse() {
                Ok(volume) => Ok(Self::To(volume)),
                Err(_) => Err("it must be up, down or a number from 0.0 to 1.0".into()),
            },
        }
    }
}

/// The session's answer.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reply {
    /// It is done, or certain to happen in the bar it names.
    Ok(String),
    /// Nothing has changed, for this reason.
    Error(String),
    /// The answer to [`Request::Status`].
    Status(Status),
}

/// The music and what is planned. It is displayed as a groove file, with the rest as comments
/// at the end, where a small window still shows them.
#[derive(Debug, Deserialize, Serialize)]
pub struct Status {
    /// The bar that is being heard, counted from 1, or `None` while stopped.
    pub bar: Option<u64>,
    /// Loudness of the whole mix.
    pub volume: f64,
    /// The groups of edits that are still to come, each with its bar.
    pub pending: Vec<(u64, Vec<String>)>,
    /// What else to know about the last change: what was undone, which plans it made impossible, or
    /// that the music couldn't be saved.
    pub notices: Vec<String>,
    /// The last message from a pedal, and why it did nothing if so.
    pub midi: Option<String>,
    /// The content of a groove file.
    pub groove: String,
}

/// Returns edits in one line.
pub fn in_one_line(edits: &[String]) -> String {
    edits.join("; ").replace('\n', "; ")
}

impl fmt::Display for Status {
    /// Writes the groove, then the comments.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f, "{}", self.groove)?;
        match self.bar {
            Some(bar) => write!(f, "# playing, bar {bar}")?,
            None => write!(f, "# stopped")?,
        }
        writeln!(f, ", volume {}", self.volume)?;
        for (bar, edits) in &self.pending {
            writeln!(f, "# on bar {bar}: {}", in_one_line(edits))?;
        }
        for notice in &self.notices {
            writeln!(f, "# {}", notice.replace('\n', " "))?;
        }
        if let Some(midi) = &self.midi {
            writeln!(f, "# MIDI: {}", midi.replace('\n', " "))?;
        }
        Ok(())
    }
}

/// Returns where the session listens. The directory it is in holds nothing else.
///
/// # Errors
///
/// Returns a message for the user if there is no home directory.
pub fn socket() -> Result<PathBuf, String> {
    Ok(library::directory()?.join("run/session.sock"))
}

/// Sends a request to the session that listens at `socket`, and returns its answer.
///
/// # Errors
///
/// Returns a message for the user if there is no session, or it doesn't answer.
pub fn send(socket: &Path, request: &Request) -> Result<Reply, String> {
    let mut stream = UnixStream::connect(socket).map_err(
        |_| "no session is running; start one with `tmbr session` in its own terminal window",
    )?;
    let error = |e: std::io::Error| format!("the session doesn't answer: {e}");
    stream.set_read_timeout(Some(PATIENCE)).map_err(error)?;
    let line = serde_json::to_string(request).map_err(|e| e.to_string())?;
    writeln!(stream, "{line}").map_err(error)?;
    let mut answer = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut answer).map_err(error)?;
    serde_json::from_str(&answer).map_err(|e| format!("the session's answer makes no sense: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The JSON is a public interface, so it must not change by accident.
    #[test]
    fn requests_keep_their_form() {
        let edits = vec!["tempo = 90".to_string()];
        let edit = |bars| Request::Edit {
            edits: edits.clone(),
            bars,
        };
        let load = |bars| Request::Load {
            name: "night".into(),
            bars,
        };
        for (json, request) in [
            (r#""undo""#, Request::Undo),
            (r#"{"keep":"night"}"#, Request::Keep("night".into())),
            (r#"{"load":{"name":"night"}}"#, load(None)),
            (r#"{"load":{"name":"night","in":4}}"#, load(Some(4))),
            (r#"{"edit":{"edits":["tempo = 90"]}}"#, edit(None)),
            (r#"{"edit":{"edits":["tempo = 90"],"in":4}}"#, edit(Some(4))),
            (r#""play""#, Request::Play),
            (r#""stop""#, Request::Stop),
            (r#""status""#, Request::Status),
            (r#"{"volume":"up"}"#, Request::Volume(Volume::Up)),
            (r#"{"volume":0.5}"#, Request::Volume(Volume::To(0.5))),
        ] {
            assert_eq!(serde_json::to_string(&request).unwrap(), json);
            assert_eq!(serde_json::from_str::<Request>(json).unwrap(), request);
        }
        let unknown = r#"{"edit":{"edits":[],"on":4}}"#;
        assert!(serde_json::from_str::<Request>(unknown).is_err());
    }
}
