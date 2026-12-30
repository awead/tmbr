//! The session: owns the music, and is the only one to change it.
//!
//! Requests from the socket and from the window's keys wait in one queue and are handled one at a
//! time, except that stop and volume take effect at once.

use crate::{
    arrangement::{self, Arrangement},
    command::{Reply, Request, Status, Volume, in_one_line},
    engine::{Controls, Player},
    window,
};
use std::{
    fs::{self, Permissions},
    io::{BufRead, BufReader, ErrorKind, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    sync::{
        Arc,
        mpsc::{Sender, channel},
    },
    thread::spawn,
};
use toml::Table;

/// The music of a new session: nothing to hear, but a tempo and key to start from.
const EMPTY: &str = "tempo = 100\nkey = \"C major\"\n";
/// How much louder or quieter one step of the volume is.
const VOLUME_STEP: f64 = 0.1;

/// The music at one moment.
#[derive(Clone)]
struct Music {
    /// The content of a groove file, which is what edits change.
    groove: Table,
    /// The same, checked and ready to play.
    arrangement: Arrangement,
}

/// Edits that land together.
#[derive(Clone)]
struct Group {
    /// The bar they land on, counted from 0.
    bar: u64,
    /// The edits as they were given.
    edits: Vec<String>,
    /// The music once they have landed.
    after: Music,
}

/// The music, what is planned, and the player that makes them heard.
pub struct Session {
    /// Plays the music.
    player: Player,
    /// The music as of the last group that landed.
    music: Music,
    /// The groups still to come, in the order in which they land.
    pending: Vec<Group>,
    /// The groups that the last edit made impossible, and why.
    dropped: Vec<String>,
}

impl Music {
    /// Returns the music after some edits that land on a bar.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if an edit is wrong or the result can't be played.
    fn edited(&self, edits: &[String], bar: u64, player: &Player) -> Result<Self, String> {
        let groove = arrangement::edited(&self.groove, edits)?;
        let mut arrangement = player.check(Arrangement::from_table(&groove)?)?;
        arrangement.follow_on(&self.arrangement, bar);
        Ok(Self {
            groove,
            arrangement,
        })
    }
}

impl Session {
    /// Starts a session that is stopped and has no layers.
    pub fn new(player: Player) -> Self {
        let groove: Table = EMPTY.parse().expect("EMPTY is valid TOML");
        let arrangement = Arrangement::from_table(&groove).expect("EMPTY is a valid groove");
        Self {
            player,
            music: Music {
                groove,
                arrangement,
            },
            pending: Vec::new(),
            dropped: Vec::new(),
        }
    }

    /// Carries out a request.
    ///
    /// The volume isn't handled here, because [`Remote`] changes it without waiting for its turn.
    fn handle(&mut self, request: Request) -> Result<Reply, String> {
        self.settle();
        let done = match request {
            Request::Edit { edits, bars } => self.edit(edits, bars)?,
            Request::Play => self.play(),
            Request::Stop => self.stop(),
            Request::Volume(_) | Request::Status => return Ok(Reply::Status(self.status())),
        };
        Ok(Reply::Ok(done))
    }

    /// Takes over the groups that have landed. Returns the first bar that can still be changed, or
    /// `None` while stopped.
    fn settle(&mut self) -> Option<u64> {
        let next = self.player.next_bar()?;
        let landed = self.pending.partition_point(|group| group.bar < next);
        if let Some(group) = self.pending.drain(..landed).next_back() {
            self.music = group.after;
        }
        Some(next)
    }

    /// Plans a group of edits, or makes them at once while stopped.
    ///
    /// Groups that land later are worked out again on top of it, and dropped if they no longer fit.
    /// If the bar is generated meanwhile, everything is tried again further ahead each time, so an
    /// edit that takes longer than a bar to check still lands.
    fn edit(&mut self, edits: Vec<String>, bars: Option<u32>) -> Result<String, String> {
        if edits.is_empty() {
            return Err("there is nothing to change".into());
        }
        if bars == Some(0) {
            return Err("the earliest is in 1 bar".into());
        }
        let mut target = self.player.controls().bar() + u64::from(bars.unwrap_or(1));
        let mut further = 1;
        while let Some(next) = self.settle() {
            let bar = target.max(next);
            let earlier = self.pending.partition_point(|group| group.bar <= bar);
            let mut groups = self.pending[..earlier].to_vec();
            let mut dropped = Vec::new();
            let before = groups.last().map_or(&self.music, |group| &group.after);
            let after = before.edited(&edits, bar, &self.player)?;
            groups.push(Group {
                bar,
                edits: edits.clone(),
                after,
            });
            for later in &self.pending[earlier..] {
                let before = &groups[groups.len() - 1].after;
                match before.edited(&later.edits, later.bar, &self.player) {
                    Ok(after) => groups.push(Group {
                        after,
                        ..later.clone()
                    }),
                    Err(e) => {
                        dropped.push(format!(
                            "dropped what was planned for bar {} ({}), because it no longer \
                             fits: {e}",
                            later.bar + 1,
                            in_one_line(&later.edits)
                        ));
                    }
                }
            }
            let changes = groups.iter().map(|g| (g.bar, g.after.arrangement.clone()));
            if self.player.change(bar, changes.collect()) {
                let notice = dropped.iter().map(|text| format!("; {text}"));
                let done = format!("lands on bar {}", bar + 1);
                let done = notice.fold(done, |done, text| done + &text);
                (self.pending, self.dropped) = (groups, dropped);
                return Ok(done);
            }
            target = bar + further;
            further *= 2;
        }
        if bars.is_some() {
            return Err("the music is stopped, so there are no bars to wait for".into());
        }
        self.music = self.music.edited(&edits, 0, &self.player)?;
        self.dropped.clear();
        Ok("changed; the music is stopped".into())
    }

    /// Starts the music, unless it is playing already.
    fn play(&mut self) -> String {
        if self.player.next_bar().is_some() {
            return format!("already playing, bar {}", self.player.controls().bar() + 1);
        }
        self.music.arrangement.rewind();
        self.player.play(self.music.arrangement.clone());
        "playing from bar 1".into()
    }

    /// Stops the music, and makes the changes that were still to come.
    fn stop(&mut self) -> String {
        self.player.stop();
        if let Some(group) = self.pending.drain(..).next_back() {
            self.music = group.after;
        }
        "stopped".into()
    }

    /// Returns the music and what is planned.
    fn status(&self) -> Status {
        let controls = self.player.controls();
        let playing = self.player.next_bar().is_some();
        let pending = self.pending.iter();
        Status {
            bar: playing.then(|| controls.bar() + 1),
            volume: controls.volume(),
            pending: pending.map(|g| (g.bar + 1, g.edits.clone())).collect(),
            dropped: self.dropped.clone(),
            groove: self.music.groove.to_string(),
        }
    }

    /// Handles requests on a thread of its own from now on, and returns the way to send them.
    pub fn start(mut self) -> Remote {
        let controls = self.player.controls();
        let (requests, queue) = channel::<(Request, Sender<Reply>)>();
        spawn(move || {
            for (request, answer) in queue {
                let _ = answer.send(self.handle(request).unwrap_or_else(Reply::Error));
            }
        });
        Remote { requests, controls }
    }
}

/// Sends requests to the session.
#[derive(Clone)]
pub struct Remote {
    /// The session's queue. Each request comes with the way to answer it.
    requests: Sender<(Request, Sender<Reply>)>,
    /// What acts at once.
    controls: Arc<Controls>,
}

impl Remote {
    /// Makes a request and returns the answer.
    ///
    /// Stop is heard before its turn comes, and the volume needs none.
    pub fn ask(&self, request: Request) -> Reply {
        match request {
            Request::Stop => self.controls.silence(),
            Request::Volume(volume) => return self.change_volume(volume),
            _ => {}
        }
        let (answer, reply) = channel();
        let _ = self.requests.send((request, answer));
        let lost = |_| Reply::Error("the session has failed; restart it".into());
        reply.recv().unwrap_or_else(lost)
    }

    /// Changes the volume.
    fn change_volume(&self, volume: Volume) -> Reply {
        let round = |volume: f64| (volume * 100.0).round() / 100.0;
        let new = match volume {
            Volume::To(volume) if !(0.0..=1.0).contains(&volume) => {
                return Reply::Error("volume must be between 0.0 and 1.0".into());
            }
            Volume::To(volume) => self.controls.change_volume(|_| volume),
            Volume::Up => self.controls.change_volume(|old| round(old + VOLUME_STEP)),
            Volume::Down => self.controls.change_volume(|old| round(old - VOLUME_STEP)),
        };
        Reply::Ok(format!("volume {new}"))
    }

    /// Answers every client that connects to the socket.
    fn listen(&self, listener: &UnixListener) {
        for stream in listener.incoming().flatten() {
            let remote = self.clone();
            spawn(move || remote.serve(&stream));
        }
    }

    /// Answers one client, line by line, until it leaves.
    fn serve(&self, mut stream: &UnixStream) {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            let reply = match serde_json::from_str(&line) {
                Ok(request) => self.ask(request),
                Err(e) => Reply::Error(format!("this isn't a request: {e}")),
            };
            let reply = serde_json::to_string(&reply).expect("a reply is valid JSON");
            if writeln!(stream, "{reply}").is_err() {
                return;
            }
        }
    }
}

/// Opens the socket, in a directory only the user can open. One that nobody answers on is replaced.
///
/// # Errors
///
/// Returns a message for the user if another session is running, or the socket can't be made.
pub fn open_socket(path: &Path) -> Result<UnixListener, String> {
    if UnixStream::connect(path).is_ok() {
        return Err("a session is already running".into());
    }
    let open = || {
        let directory = path.parent().ok_or(ErrorKind::InvalidInput)?;
        fs::create_dir_all(directory)?;
        fs::set_permissions(directory, Permissions::from_mode(0o700))?;
        match fs::remove_file(path) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => UnixListener::bind(path),
        }
    };
    open().map_err(|e| format!("cannot open {}: {e}", path.display()))
}

/// Runs a session until the user ends it in the window, then stops the music.
pub fn run(player: Player, listener: UnixListener) {
    let remote = Session::new(player).start();
    let clients = remote.clone();
    spawn(move || clients.listen(&listener));
    let keys = remote.clone();
    window::run(move |request| keys.ask(request));
    remote.ask(Request::Stop);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::send;
    use std::{num::NonZero, thread::sleep, time::Duration};

    /// Returns a session without a device, so the music never gets beyond what is generated ahead.
    fn session() -> Session {
        let (session, output) = with_output();
        std::mem::forget(output);
        session
    }

    /// Returns a session and what a device would play.
    fn with_output() -> (Session, impl Iterator<Item = rodio::Sample> + Send) {
        let rate = NonZero::new(48_000).unwrap();
        let (mixer, output) = rodio::mixer::mixer(NonZero::new(2).unwrap(), rate);
        (Session::new(Player::new(&mixer, rate, false)), output)
    }

    /// Makes edits, and returns the answer or error.
    fn edit(session: &mut Session, bars: Option<u32>, edits: &[&str]) -> Result<String, String> {
        let edits = edits.iter().map(|edit| edit.to_string()).collect();
        match session.handle(Request::Edit { edits, bars })? {
            Reply::Ok(done) => Ok(done),
            reply => panic!("{reply:?}"),
        }
    }

    /// Returns a session that plays one layer and has generated the first bar.
    fn playing() -> Session {
        let mut session = session();
        edit(&mut session, None, &["layers.a.pattern = \"1\""]).unwrap();
        session.handle(Request::Play).unwrap();
        while session.player.next_bar() == Some(0) {
            sleep(Duration::from_millis(1));
        }
        session
    }

    /// Edits before `play` make no sound and need no bar, and only `play` starts the music.
    #[test]
    fn starts_stopped() {
        let mut session = session();
        assert!(edit(&mut session, Some(2), &["tempo = 90"]).is_err());
        assert!(edit(&mut session, None, &[]).is_err());
        edit(&mut session, None, &["tempo = 90"]).unwrap();
        assert_eq!(session.status().bar, None);
        session.handle(Request::Play).unwrap();
        assert_eq!(session.status().bar, Some(1));
        assert_eq!(session.play(), "already playing, bar 1");
    }

    /// Edits land on the next bar, or later if asked. A bad one changes nothing.
    #[test]
    fn edits_land_on_their_bar() {
        let mut session = playing();
        let a_louder = ["layers.a.level = 0.5"];
        assert_eq!(
            edit(&mut session, None, &a_louder).unwrap(),
            "lands on bar 2"
        );
        let minor = ["key = \"E minor\"", "tempo = 90"];
        assert_eq!(
            edit(&mut session, Some(4), &minor).unwrap(),
            "lands on bar 5"
        );
        assert!(edit(&mut session, None, &["tempo = 80", "remove layers.b"]).is_err());
        assert!(edit(&mut session, Some(0), &a_louder).is_err());
        let status = session.status();
        assert_eq!(status.pending.len(), 2);
        assert_eq!(status.pending[1], (5, minor.map(str::to_string).to_vec()));
        assert!(status.groove.contains("tempo = 100"));
    }

    /// A later edit for an earlier bar is worked into what is planned, which is dropped as a whole
    /// if it no longer fits.
    #[test]
    fn plans_follow_earlier_changes() {
        let mut session = playing();
        let planned = ["tempo = 90", "layers.a.level = 0.5"];
        edit(&mut session, Some(4), &planned).unwrap();
        edit(&mut session, None, &["layers.b.pattern = \"5\""]).unwrap();
        assert!(
            session.pending[1]
                .after
                .groove
                .to_string()
                .contains("[layers.b]")
        );
        let done = edit(&mut session, None, &["remove layers.a"]).unwrap();
        assert!(done.starts_with("lands on bar 2; dropped what was planned for bar 5"));
        assert_eq!(session.pending.len(), 2);
        assert!(session.status().to_string().contains("# dropped"));
        assert!(!session.pending[1].after.groove.to_string().contains("90"));
    }

    /// Every plan that an edit makes impossible is reported.
    #[test]
    fn reports_all_dropped_plans() {
        let mut session = playing();
        edit(&mut session, Some(4), &["layers.a.level = 0.5"]).unwrap();
        edit(&mut session, Some(6), &["layers.a.octave = 5"]).unwrap();
        let done = edit(&mut session, None, &["remove layers.a"]).unwrap();
        for bar in ["planned for bar 5", "planned for bar 7"] {
            assert!(done.contains(bar), "{done}");
            assert!(session.status().to_string().contains(bar));
        }
    }

    /// An edit lands although bars go by much faster than it can be checked: the device takes
    /// samples as fast as they come.
    #[test]
    fn slow_edits_still_land() {
        let (mut session, output) = with_output();
        edit(&mut session, None, &["tempo = 400", "beats = 1"]).unwrap();
        session.handle(Request::Play).unwrap();
        spawn(move || output.for_each(drop));
        let bars = vec![format!("[{}]", ["1"; 100].join(" ")); 400].join(" ");
        let heavy = format!("layers.a.pattern = \"<{bars}>\"");
        assert!(
            edit(&mut session, None, &[&heavy])
                .unwrap()
                .starts_with("lands")
        );
    }

    /// Stopping makes the planned changes, and the music stays stopped after further edits.
    #[test]
    fn stop_keeps_what_was_planned() {
        let mut session = playing();
        edit(&mut session, Some(8), &["tempo = 90"]).unwrap();
        session.handle(Request::Stop).unwrap();
        edit(&mut session, None, &["layers.a.level = 0.5"]).unwrap();
        let status = session.status();
        assert!(status.pending.is_empty() && status.bar.is_none());
        assert!(status.groove.contains("tempo = 90") && status.groove.contains("0.5"));
    }

    /// The groove in the status can be played as a file, also with something planned.
    #[test]
    fn status_is_a_groove() {
        let mut session = playing();
        edit(&mut session, Some(4), &["tempo = 90\nlayers.a.level = 0.5"]).unwrap();
        assert!(Arrangement::parse(&session.status().to_string()).is_ok());
    }

    /// Clients reach the session through its socket, which refuses a second session, replaces a
    /// dead one, and survives nonsense.
    #[test]
    fn answers_on_the_socket() {
        let directory = std::env::temp_dir().join(format!("tmbr-{}", std::process::id()));
        let path = directory.join("run/session.sock");
        drop(open_socket(&path).unwrap());
        assert!(send(&path, &Request::Play).is_err());
        let listener = open_socket(&path).unwrap();
        let mode = fs::metadata(path.parent().unwrap()).unwrap().permissions();
        assert_eq!(mode.mode() & 0o777, 0o700);
        let remote = session().start();
        spawn(move || remote.listen(&listener));
        assert!(open_socket(&path).is_err());

        let mut stream = UnixStream::connect(&path).unwrap();
        let mut answers = BufReader::new(stream.try_clone().unwrap()).lines();
        for (line, answer) in [
            ("nonsense", "error"),
            (r#"{"volume":2}"#, "error"),
            (r#"{"volume":0.55}"#, "volume 0.55"),
            (r#"{"volume":"up"}"#, "volume 0.65"),
            (r#""stop""#, "stopped"),
        ] {
            writeln!(stream, "{line}").unwrap();
            let reply = answers.next().unwrap().unwrap();
            assert!(reply.contains(answer), "{line}: {reply}");
        }
        let status = send(&path, &Request::Status);
        assert!(matches!(status, Ok(Reply::Status(s)) if s.volume == 0.65));
        fs::remove_dir_all(directory).unwrap();
    }
}
