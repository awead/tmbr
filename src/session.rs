//! The session: owns the music, and is the only one to change it.
//!
//! Requests from the socket and from the window's keys wait in one queue and are handled one at a
//! time, except that stop and volume take effect at once.

mod midi;
pub mod window;

use crate::{
    arrangement::{self, Arrangement},
    command::{Reply, Request, Status, Volume, in_one_line},
    engine::{Controls, Player},
    library::Library,
};
use midi::Heard;
use std::{
    fmt,
    fs::{self, Permissions},
    io::{BufRead, BufReader, ErrorKind, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread::spawn,
    time::Duration,
};
use toml::Table;

/// The music of a new session: nothing to hear, but a tempo and key to start from.
const EMPTY: &str = "tempo = 100\nkey = \"C major\"\n";
/// How much louder or quieter one step of the volume is.
const VOLUME_STEP: f64 = 0.1;

/// How many changes can be undone.
const MAX_UNDO: usize = 100;
/// How often to try an undo again if the next bar comes too soon.
const UNDO_TRIES: usize = 10;
/// How long to wait for a request before looking for changes that have landed.
const SETTLE: Duration = Duration::from_secs(1);

/// Returns a volume with two decimals.
fn rounded(volume: f64) -> f64 {
    (volume * 100.0).round() / 100.0
}

/// The music at one moment.
#[derive(Clone)]
struct Music {
    /// The content of a groove file, which is what edits change.
    groove: Table,
    /// The same, checked and ready to play.
    arrangement: Arrangement,
}

/// A change to the music.
#[derive(Clone)]
enum Change {
    /// Edits that land together, as they were given.
    Edit(Vec<String>),
    /// A saved groove in place of everything.
    Load {
        /// Its name.
        name: String,
        /// The content of its file.
        groove: Table,
    },
}

/// A change that is still to come.
#[derive(Clone)]
struct Group {
    /// The bar it lands on, counted from 0.
    bar: u64,
    /// The change, or `None` if this takes back changes that have landed. Such a group comes before
    /// all others, because it lands on the first bar that is possible.
    change: Option<Change>,
    /// The music once it has landed.
    after: Music,
    /// When it was planned, by [`Session::now`].
    when: u64,
}

/// A change that has landed.
struct Step {
    /// The change.
    change: Change,
    /// The music before it.
    before: Music,
    /// When it landed, by [`Session::now`].
    when: u64,
}

/// The music, what is planned, and the player that makes them heard.
pub struct Session {
    /// Plays the music.
    player: Player,
    /// The user's sounds and grooves.
    library: Library,
    /// The music as of the last group that landed.
    music: Music,
    /// The groups still to come, in the order in which they land.
    pending: Vec<Group>,
    /// The changes that can be undone, the last one at the end.
    past: Vec<Step>,
    /// Counts what is planned and what lands, to tell which was last.
    events: u64,
    /// What else to know about the last change.
    notices: Vec<String>,
    /// Whether it has saved its music, so that the last groove is its own.
    saved: bool,
}

impl Change {
    /// Returns the change as lines of text.
    fn lines(&self) -> Vec<String> {
        match self {
            Self::Edit(edits) => edits.clone(),
            Self::Load { name, .. } => vec![format!("load {name}")],
        }
    }
}

impl fmt::Display for Change {
    /// Writes the change in one line.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", in_one_line(&self.lines()))
    }
}

impl Session {
    /// Starts a session that is stopped and has no layers.
    pub fn new(player: Player, library: Library) -> Self {
        let groove: Table = EMPTY.parse().expect("EMPTY is valid TOML");
        let arrangement = Arrangement::from_table(&groove, &|_, name| library.sound(name))
            .expect("EMPTY is a valid groove");
        Self {
            player,
            library,
            music: Music {
                groove,
                arrangement,
            },
            pending: Vec::new(),
            past: Vec::new(),
            events: 0,
            notices: Vec::new(),
            saved: false,
        }
    }

    /// Carries out a request.
    ///
    /// The volume isn't handled here, because [`Remote`] changes it without waiting for its turn.
    fn handle(&mut self, request: Request) -> Result<Reply, String> {
        self.settle();
        let done = match request {
            Request::Edit { edits, .. } if edits.is_empty() => {
                return Err("there is nothing to change".into());
            }
            Request::Edit { edits, bars } => self.change(&Change::Edit(edits), bars)?,
            Request::Load { name, bars } => {
                let groove = self.library.groove(&name)?;
                self.change(&Change::Load { name, groove }, bars)?
            }
            Request::Undo => self.undo()?,
            Request::Keep(name) => self.keep(&name)?,
            Request::Play => self.play(),
            Request::Stop => self.stop(),
            Request::Volume(_) | Request::Status => return Ok(Reply::Status(self.status())),
        };
        Ok(Reply::Ok(done))
    }

    /// Returns a number that is higher than all before.
    fn now(&mut self) -> u64 {
        self.events += 1;
        self.events
    }

    /// Returns the music after a change that lands on a bar.
    ///
    /// A layer keeps its sound as it was, even if its file has changed, until an edit sets it.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if the change is wrong or the result can't be played.
    fn changed(&self, before: &Music, change: &Change, bar: u64) -> Result<Music, String> {
        let old = &before.arrangement;
        let (groove, arrangement) = match change {
            Change::Edit(edits) => {
                let groove = arrangement::edited(&before.groove, edits)?;
                let sounds = |layer: &str, name: &str| match old.sound(layer, name) {
                    Some(sound) if !arrangement::sets_sound(edits, layer) => Ok(sound),
                    _ => self.library.sound(name),
                };
                let mut arrangement = Arrangement::from_table(&groove, &sounds)?;
                arrangement.follow_on(old, bar);
                (groove, arrangement)
            }
            Change::Load { name, groove } => {
                let sounds = |_: &str, name: &str| self.library.sound(name);
                let mut arrangement = Arrangement::from_table(groove, &sounds)
                    .map_err(|e| format!("groove {name}: {e}"))?;
                arrangement.begin(bar);
                (groove.clone(), arrangement)
            }
        };
        Ok(Music {
            groove,
            arrangement: self.player.check(arrangement)?,
        })
    }

    /// Takes over the groups that have landed. Returns the first bar that can still be changed, or
    /// `None` while stopped.
    fn settle(&mut self) -> Option<u64> {
        let next = self.player.next_bar()?;
        self.land(self.pending.partition_point(|group| group.bar < next));
        Some(next)
    }

    /// Takes over the first groups, and saves the music if there are any.
    fn land(&mut self, groups: usize) {
        if groups == 0 {
            return;
        }
        for group in self.pending.drain(..groups).collect::<Vec<_>>() {
            let before = std::mem::replace(&mut self.music, group.after);
            if let Some(change) = group.change {
                let when = self.now();
                self.past.push(Step {
                    change,
                    before,
                    when,
                });
            }
        }
        self.past.drain(..self.past.len().saturating_sub(MAX_UNDO));
        self.save();
    }

    /// Saves the music as the last groove, unless it is empty. The first time, that of the session
    /// before is set aside. Doing so any earlier would replace the one that is aside already, before
    /// anybody could load it.
    ///
    /// A failure is only noted, because the music must go on.
    fn save(&mut self) {
        let Music {
            groove,
            arrangement,
        } = &self.music;
        if arrangement.layers.is_empty() {
            return;
        }
        let aside = if self.saved {
            Ok(())
        } else {
            self.library.set_last_aside()
        };
        let saved = aside.and_then(|()| self.library.save_last(&arrangement.complete(groove)));
        match saved {
            Ok(()) => self.saved = true,
            Err(e) => {
                self.notices.retain(|notice| *notice != e);
                self.notices.push(e);
            }
        }
    }

    /// Makes a change on a bar, or at once while stopped.
    ///
    /// If the bar is generated meanwhile, everything is tried again further ahead each time, so a
    /// change that takes longer than a bar to check still lands.
    fn change(&mut self, change: &Change, bars: Option<u32>) -> Result<String, String> {
        if bars == Some(0) {
            return Err("the earliest is in 1 bar".into());
        }
        let mut target = self.player.controls().bar() + u64::from(bars.unwrap_or(1));
        let mut further = 1;
        while let Some(next) = self.settle() {
            let bar = target.max(next);
            let earlier = self.pending.partition_point(|group| group.bar <= bar);
            let mut groups = self.pending[..earlier].to_vec();
            let before = groups.last().map_or(&self.music, |group| &group.after);
            let after = self.changed(before, change, bar)?;
            groups.push(Group {
                bar,
                change: Some(change.clone()),
                after,
                when: self.now(),
            });
            if let Some(dropped) = self.plan(bar, groups, earlier) {
                let done = format!("lands on bar {}", bar + 1);
                return Ok(self.answer(done, dropped));
            }
            target = bar + further;
            further *= 2;
        }
        if bars.is_some() {
            return Err("the music is stopped, so there are no bars to wait for".into());
        }
        let after = self.changed(&self.music, change, 0)?;
        self.pending.push(Group {
            bar: 0,
            change: Some(change.clone()),
            after,
            when: 0,
        });
        self.notices.clear();
        self.land(1);
        Ok("changed; the music is stopped".into())
    }

    /// Replaces the first pending groups, as many as `replaced`, with others that change the music
    /// from `bar` on.
    ///
    /// The later groups are worked out again on top of them, and dropped if they no longer fit.
    /// Returns why for each that is, or `None` if the bar has been generated meanwhile and nothing
    /// has changed.
    fn plan(&mut self, bar: u64, mut groups: Vec<Group>, replaced: usize) -> Option<Vec<String>> {
        let mut dropped = Vec::new();
        for later in &self.pending[replaced..] {
            let before = groups.last().map_or(&self.music, |group| &group.after);
            let change = later.change.as_ref();
            let change = change.expect("only the first group takes back changes");
            match self.changed(before, change, later.bar) {
                Ok(after) => groups.push(Group {
                    after,
                    ..later.clone()
                }),
                Err(e) => dropped.push(format!(
                    "dropped what was planned for bar {} ({change}), because it no longer fits: {e}",
                    later.bar + 1,
                )),
            }
        }
        let changes = groups.iter().map(|g| (g.bar, g.after.arrangement.clone()));
        if !self.player.change(bar, changes.collect()) {
            return None;
        }
        self.pending = groups;
        Some(dropped)
    }

    /// Notes which groups were dropped, and returns the answer with them added.
    fn answer(&mut self, done: String, dropped: Vec<String>) -> String {
        let all = dropped.iter().fold(done, |all, text| all + "; " + text);
        self.notices = dropped;
        all
    }

    /// Takes back the change that landed or was planned last: a planned one is cancelled, and one
    /// that has landed is reversed on the next bar, or at once while stopped.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if there is no such change, or if the later ones can't be
    /// worked out again before the next bar.
    fn undo(&mut self) -> Result<String, String> {
        for _ in 0..UNDO_TRIES {
            let next = self.settle();
            let planned = self.pending.iter().enumerate();
            let planned =
                planned.filter_map(|(i, group)| Some((group.when, i, group.change.as_ref()?)));
            let planned = planned.max_by_key(|&(when, ..)| when);
            let landed = self.past.last();
            if let Some((when, i, change)) = planned
                && landed.is_none_or(|step| step.when < when)
            {
                let bar = self.pending[i].bar;
                let done = format!("cancelled for bar {}: {change}", bar + 1);
                let groups = self.pending[..i].to_vec();
                if let Some(dropped) = self.plan(bar, groups, i + 1) {
                    return Ok(self.undone(done, dropped));
                }
                continue;
            }
            let Some(step) = landed else {
                return Err("there is nothing to undo".into());
            };
            let Some(bar) = next else {
                let done = format!("undone: {}", step.change);
                self.music = self.past.pop().expect("there is a last step").before;
                let done = self.undone(done, Vec::new());
                self.save();
                return Ok(done);
            };
            let done = format!("undone on bar {}: {}", bar + 1, step.change);
            let reversal = Group {
                bar,
                change: None,
                after: step.before.clone(),
                when: 0,
            };
            let replaced = usize::from(self.pending.first().is_some_and(|g| g.change.is_none()));
            if let Some(dropped) = self.plan(bar, vec![reversal], replaced) {
                self.past.pop();
                return Ok(self.undone(done, dropped));
            }
        }
        Err("the next bar always came too soon to undo anything; stop the music first".into())
    }

    /// Notes what was undone and dropped, and returns the answer with both.
    fn undone(&mut self, done: String, dropped: Vec<String>) -> String {
        let all = self.answer(done.clone(), dropped);
        self.notices.insert(0, done);
        all
    }

    /// Saves the music under a new name. A change that is being undone is left out, although it may
    /// still be heard until the next bar.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if there are no layers, or the library refuses.
    fn keep(&self, name: &str) -> Result<String, String> {
        let undone = self.pending.first().filter(|group| group.change.is_none());
        let music = undone.map_or(&self.music, |group| &group.after);
        if music.arrangement.layers.is_empty() {
            return Err("there is nothing to keep, because no layer has landed yet".into());
        }
        let groove = music.arrangement.complete(&music.groove);
        self.library.keep(name, &groove)?;
        let planned = self.pending.iter().any(|group| group.change.is_some());
        let without = if planned {
            ", without what is still planned"
        } else {
            ""
        };
        Ok(format!("kept as {name}{without}"))
    }

    /// Starts the music, unless it is playing already.
    fn play(&mut self) -> String {
        if self.player.next_bar().is_some() {
            return format!("already playing, bar {}", self.player.controls().bar() + 1);
        }
        self.music.arrangement.begin(0);
        for step in &mut self.past {
            step.before.arrangement.begin(0);
        }
        self.player.play(self.music.arrangement.clone());
        "playing from bar 1".into()
    }

    /// Stops the music, and makes the changes that were still to come.
    fn stop(&mut self) -> String {
        self.player.stop();
        self.land(self.pending.len());
        "stopped".into()
    }

    /// Returns the music and what is planned.
    fn status(&self) -> Status {
        let controls = self.player.controls();
        let playing = self.player.next_bar().is_some();
        let pending = self.pending.iter();
        let pending = pending.filter_map(|g| Some((g.bar + 1, g.change.as_ref()?.lines())));
        Status {
            bar: playing.then(|| controls.bar() + 1),
            volume: rounded(controls.volume()),
            pending: pending.collect(),
            notices: self.notices.clone(),
            midi: None,
            groove: self.music.groove.to_string(),
        }
    }

    /// Handles requests on a thread of its own from now on, and returns the way to send them.
    ///
    /// Without a window nobody asks for the status, so the thread also looks by itself for changes
    /// that have landed, or they wouldn't be saved.
    pub fn start(mut self) -> Remote {
        let controls = self.player.controls();
        let (requests, queue) = channel::<(Request, Sender<Reply>)>();
        spawn(move || {
            loop {
                match queue.recv_timeout(SETTLE) {
                    Ok((request, answer)) => {
                        let _ = answer.send(self.handle(request).unwrap_or_else(Reply::Error));
                    }
                    Err(RecvTimeoutError::Timeout) => drop(self.settle()),
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        Remote {
            requests,
            controls,
            heard: Heard::default(),
        }
    }
}

/// Sends requests to the session.
#[derive(Clone)]
pub struct Remote {
    /// The session's queue. Each request comes with the way to answer it.
    requests: Sender<(Request, Sender<Reply>)>,
    /// What acts at once.
    controls: Arc<Controls>,
    /// What the pedals have sent.
    heard: Heard,
}

impl Remote {
    /// Makes a request and returns the answer.
    pub fn ask(&self, request: Request) -> Reply {
        let lost = |_| Reply::Error("the session has failed; restart it".into());
        let mut reply = self.press(request).recv().unwrap_or_else(lost);
        if let Reply::Status(status) = &mut reply {
            status.midi = self.heard.lock().expect("nothing panics with it").clone();
        }
        reply
    }

    /// Makes a request and returns the way to get the answer. Keys and pedals don't wait for it, or
    /// a slow edit could hold up the next press.
    ///
    /// Stop is heard before its turn comes, and the volume needs none.
    fn press(&self, request: Request) -> Receiver<Reply> {
        let (answer, reply) = channel();
        match request {
            Request::Volume(volume) => drop(answer.send(self.change_volume(volume))),
            request => {
                if request == Request::Stop {
                    self.controls.silence();
                }
                let _ = self.requests.send((request, answer));
            }
        }
        reply
    }

    /// Changes the volume.
    fn change_volume(&self, volume: Volume) -> Reply {
        let new = match volume {
            Volume::To(volume) if !(0.0..=1.0).contains(&volume) => {
                return Reply::Error("volume must be between 0.0 and 1.0".into());
            }
            Volume::To(volume) => self.controls.change_volume(|_| volume),
            Volume::Up => self
                .controls
                .change_volume(|old| rounded(old + VOLUME_STEP)),
            Volume::Down => self
                .controls
                .change_volume(|old| rounded(old - VOLUME_STEP)),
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
///
/// `directory` has the user's files. MIDI is optional: if the system has none, only the status says
/// so.
pub fn run(player: Player, directory: &Path, listener: UnixListener) {
    let remote = Session::new(player, Library::new(directory.into())).start();
    let clients = remote.clone();
    spawn(move || clients.listen(&listener));
    let (pedals, file) = (remote.clone(), directory.join("midi.toml"));
    spawn(move || {
        let heard = pedals.heard.clone();
        let press = move |request| drop(pedals.press(request));
        if let Err(e) = midi::listen(&file, press, &heard) {
            *heard.lock().expect("nothing panics with it") = Some(format!("not available: {e}"));
        }
    });
    let (shown, keys) = (remote.clone(), remote.clone());
    window::run(
        move || shown.ask(Request::Status),
        |request| drop(keys.press(request)),
    );
    remote.ask(Request::Stop);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{arrangement::tests::built_in, command::send, library};
    use std::{num::NonZero, thread::sleep};

    /// Returns a session without a device, so the music never gets beyond what is generated ahead.
    fn session() -> Session {
        let (session, output) = with_output();
        std::mem::forget(output);
        session
    }

    /// Returns a session and what a device would play. It can't save anything, which it only notes.
    fn with_output() -> (Session, impl Iterator<Item = rodio::Sample> + Send) {
        let rate = NonZero::new(48_000).unwrap();
        let (mixer, output) = rodio::mixer::mixer(NonZero::new(2).unwrap(), rate);
        (
            Session::new(
                Player::new(&mixer, rate, false),
                Library::new("/dev/null".into()),
            ),
            output,
        )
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
        start(&mut session);
        session
    }

    /// Starts the music and waits until the first bar is generated.
    fn start(session: &mut Session) {
        session.handle(Request::Play).unwrap();
        while session.player.next_bar() == Some(0) {
            sleep(Duration::from_millis(1));
        }
    }

    /// Takes back a change, and returns the answer or error.
    fn undo(session: &mut Session) -> Result<String, String> {
        match session.handle(Request::Undo)? {
            Reply::Ok(done) => Ok(done),
            reply => panic!("{reply:?}"),
        }
    }

    /// Returns the tempo once everything planned has landed.
    fn final_tempo(session: &Session) -> f64 {
        let last = session.pending.last().map_or(&session.music, |g| &g.after);
        last.groove["tempo"].as_float().unwrap_or_else(|| {
            let tempo = last.groove["tempo"].as_integer();
            tempo.unwrap() as f64
        })
    }

    /// While stopped, each undo takes back one group as a whole, until nothing is left.
    #[test]
    fn undo_takes_back_groups_one_by_one() {
        let mut session = session();
        edit(&mut session, None, &["layers.a.pattern = \"1\""]).unwrap();
        edit(&mut session, None, &["tempo = 90", "layers.a.level = 0.5"]).unwrap();
        assert!(undo(&mut session).unwrap().contains("tempo = 90; layers.a"));
        let groove = session.status().groove;
        assert!(groove.contains("tempo = 100") && groove.contains("[layers.a]"));
        assert!(!groove.contains("level"));
        undo(&mut session).unwrap();
        assert_eq!(session.music.groove, EMPTY.parse().unwrap());
        assert!(undo(&mut session).is_err());
    }

    /// An undo takes what landed or was planned last. Here a change planned first lands last, so it
    /// goes first once it has landed, but before that the other one does.
    #[test]
    fn undo_goes_by_what_happened_last() {
        for landed in [false, true] {
            let mut session = playing();
            edit(&mut session, Some(2), &["tempo = 90"]).unwrap();
            edit(&mut session, None, &["layers.a.level = 0.5"]).unwrap();
            if landed {
                session.land(2);
            }
            let first = undo(&mut session).unwrap();
            assert_eq!(first.contains("tempo = 90"), landed, "{first}");
            assert_eq!(session.status().notices[0], first);
            let second = undo(&mut session).unwrap();
            assert_eq!(second.contains("tempo = 90"), !landed, "{second}");
            assert_eq!(final_tempo(&session), 100.0);
        }
    }

    /// Two undos within one bar take back two changes that have landed, keep what is planned, and
    /// are made at once by a stop.
    #[test]
    fn undos_add_up_within_a_bar() {
        let mut session = session();
        edit(&mut session, None, &["layers.a.pattern = \"1\""]).unwrap();
        for tempo in ["tempo = 90", "tempo = 80"] {
            edit(&mut session, None, &[tempo]).unwrap();
        }
        start(&mut session);
        let done = undo(&mut session).unwrap();
        assert_eq!(done, "undone on bar 2: tempo = 80");
        assert_eq!(final_tempo(&session), 90.0);
        edit(&mut session, Some(4), &["beats = 3"]).unwrap();
        session.pending[1].when = 0;
        assert_eq!(undo(&mut session).unwrap(), "undone on bar 2: tempo = 90");
        assert_eq!(session.pending.len(), 2);
        assert_eq!(session.status().pending.len(), 1);
        session.handle(Request::Stop).unwrap();
        let groove = session.status().groove;
        assert!(groove.contains("tempo = 100") && groove.contains("beats = 3"));
        assert!(undo(&mut session).unwrap().contains("beats = 3"));
    }

    /// A plan that needs an undone change is dropped with it.
    #[test]
    fn undo_drops_what_no_longer_fits() {
        let mut session = playing();
        edit(&mut session, None, &["layers.b.pattern = \"5\""]).unwrap();
        edit(&mut session, Some(4), &["layers.b.level = 0.5"]).unwrap();
        session.pending[1].when = 0;
        let done = undo(&mut session).unwrap();
        assert!(done.starts_with("cancelled for bar 2: layers.b.pattern"));
        assert!(done.contains("dropped what was planned for bar 5"));
        assert!(session.pending.is_empty());
    }

    /// An undone loop goes on as if it had never left, and `play` starts all of them anew.
    #[test]
    fn undo_restores_the_place_of_loops() {
        let mut session = playing();
        let old = session.music.arrangement.clone();
        edit(&mut session, None, &["layers.a.pattern = \"5\""]).unwrap();
        session.land(1);
        undo(&mut session).unwrap();
        session.land(1);
        assert!(session.music.arrangement.plays_the_same(&old, "a"));

        edit(&mut session, Some(3), &["layers.a.pattern = \"5\""]).unwrap();
        session.land(1);
        edit(&mut session, None, &["tempo = 90"]).unwrap();
        session.handle(Request::Stop).unwrap();
        session.handle(Request::Play).unwrap();
        session.handle(Request::Stop).unwrap();
        undo(&mut session).unwrap();
        let mut rewound = session.music.arrangement.clone();
        rewound.begin(0);
        assert!(rewound.plays_the_same(&session.music.arrangement, "a"));
    }

    /// A kept groove has the full settings of the user's sounds, without what is planned or being
    /// undone. Loading it replaces everything, and can be undone. The music is always saved as the
    /// last groove.
    #[test]
    fn keeps_and_loads_grooves() {
        let directory = library::tests::directory();
        let mut session = session();
        session.library = Library::new(directory.clone());
        assert!(session.keep("night").is_err());
        let sound = directory.join("sounds/mine.toml");
        fs::create_dir(directory.join("sounds")).unwrap();
        fs::write(&sound, "cutoff = 123").unwrap();
        let mine = "layers.a = { pattern = \"1\", sound = \"mine\" }";
        edit(&mut session, None, &[mine]).unwrap();
        edit(&mut session, None, &["tempo = 90"]).unwrap();
        start(&mut session);
        undo(&mut session).unwrap();
        edit(&mut session, Some(4), &["beats = 3"]).unwrap();
        assert!(session.keep("night").unwrap().contains("without"));
        assert!(session.keep("night").is_err());
        let kept = session.library.groove("night").unwrap().to_string();
        assert!(kept.contains("cutoff = 123") && kept.contains("tempo = 100"));
        assert!(!kept.contains("beats") && !kept.contains("mine"));

        session.handle(Request::Stop).unwrap();
        fs::remove_file(sound).unwrap();
        edit(&mut session, None, &["layers.b.pattern = \"5\""]).unwrap();
        let last = session.library.groove("last").unwrap().to_string();
        assert!(last.contains("[layers.b]") && last.contains("cutoff = 123"));
        let load = |name: &str| Request::Load {
            name: name.into(),
            bars: None,
        };
        assert!(session.handle(load("other")).is_err());
        session.handle(load("night")).unwrap();
        assert_eq!(session.status().groove, kept);
        assert_eq!(undo(&mut session).unwrap(), "undone: load night");
        assert!(session.status().groove.contains("[layers.b]"));
        fs::remove_dir_all(directory).unwrap();
    }

    /// A layer keeps its sound when the file changes, until an edit sets the sound again.
    #[test]
    fn sounds_change_only_when_asked() {
        let directory = library::tests::directory();
        let mut session = session();
        session.library = Library::new(directory.clone());
        fs::create_dir(directory.join("sounds")).unwrap();
        let write = |cutoff: u32| {
            let text = format!("cutoff = {cutoff}");
            fs::write(directory.join("sounds/mine.toml"), text).unwrap();
        };
        let cutoff = |session: &Session| session.music.arrangement.layers["a"].settings.cutoff;
        write(100);
        let mine = "layers.a = { pattern = \"1\", sound = \"mine\" }";
        edit(&mut session, None, &[mine]).unwrap();
        write(200);
        edit(&mut session, None, &["layers.a.level = 0.5"]).unwrap();
        assert_eq!(cutoff(&session), Some(100.0));
        edit(&mut session, None, &["layers.a.sound = \"mine\""]).unwrap();
        assert_eq!(cutoff(&session), Some(200.0));
        fs::remove_dir_all(directory).unwrap();
    }

    /// Music that can't be saved goes on, and the status says so.
    #[test]
    fn a_failed_save_is_noted() {
        let mut session = session();
        edit(&mut session, None, &["layers.a.pattern = \"1\""]).unwrap();
        assert!(session.status().to_string().contains("# cannot write"));
        edit(&mut session, None, &["tempo = 90"]).unwrap();
        undo(&mut session).unwrap();
        assert!(session.status().to_string().contains("# cannot write"));
    }

    /// The first change in a new session sets the last groove aside, and later ones leave it there.
    /// A session that changes nothing doesn't touch it.
    #[test]
    fn a_new_session_keeps_the_last_groove() {
        let directory = library::tests::directory();
        let begin = || {
            let mut session = session();
            session.library = Library::new(directory.clone());
            session
        };
        let tempo = |name: &str| {
            let groove = Library::new(directory.clone()).groove(name);
            groove.ok()?["tempo"].as_integer()
        };
        let mut first = begin();
        edit(
            &mut first,
            None,
            &["tempo = 80", "layers.a.pattern = \"1\""],
        )
        .unwrap();
        assert_eq!((tempo("last"), tempo("before-last")), (Some(80), None));
        let mut second = begin();
        edit(&mut second, None, &["tempo = 90"]).unwrap();
        assert_eq!((tempo("last"), tempo("before-last")), (Some(80), None));
        edit(&mut second, None, &["layers.b.pattern = \"1\""]).unwrap();
        edit(&mut second, None, &["tempo = 95"]).unwrap();
        assert_eq!((tempo("last"), tempo("before-last")), (Some(95), Some(80)));
        let mut third = begin();
        let load = Request::Load {
            name: "before-last".into(),
            bars: None,
        };
        third.handle(load).unwrap();
        assert_eq!((tempo("last"), tempo("before-last")), (Some(80), Some(95)));
        fs::remove_dir_all(directory).unwrap();
    }

    /// A change that has landed is saved although no request follows it, as in a session without a
    /// window.
    #[test]
    fn saves_without_being_asked() {
        let directory = library::tests::directory();
        let (mut session, output) = with_output();
        session.library = Library::new(directory.clone());
        edit(&mut session, None, &["layers.a.pattern = \"1\""]).unwrap();
        start(&mut session);
        edit(&mut session, None, &["tempo = 90"]).unwrap();
        assert_eq!(session.pending.len(), 1);
        let _remote = session.start();
        spawn(move || output.for_each(drop));
        let library = Library::new(directory.clone());
        let saved = || library.groove("last").unwrap()["tempo"].as_integer() == Some(90);
        let landed = (0..100).any(|_| {
            sleep(SETTLE / 10);
            saved()
        });
        assert!(landed);
        fs::remove_dir_all(directory).unwrap();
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

    /// A press doesn't wait for the answer, so stop is heard although the session is still busy with
    /// an undo.
    #[test]
    fn presses_do_not_wait() {
        let mut session = session();
        session.handle(Request::Play).unwrap();
        let controls = session.player.controls();
        let (requests, queue) = channel();
        let remote = Remote {
            requests,
            controls: controls.clone(),
            heard: Heard::default(),
        };
        let (done, pressed) = channel();
        spawn(move || {
            drop(remote.press(Request::Undo));
            drop(remote.press(Request::Stop));
            done.send(()).unwrap();
        });
        assert!(pressed.recv_timeout(Duration::from_secs(5)).is_ok());
        assert!(controls.is_silent());
        assert_eq!(queue.iter().count(), 2);
    }

    /// The status shows a volume between the steps with two decimals.
    #[test]
    fn status_rounds_the_volume() {
        let session = session();
        let controls = session.player.controls();
        controls.change_volume(|_| 64.0 / 127.0);
        assert_eq!(session.status().volume, 0.5);
    }

    /// The groove in the status can be played as a file, also with something planned.
    #[test]
    fn status_is_a_groove() {
        let mut session = playing();
        edit(&mut session, Some(4), &["tempo = 90\nlayers.a.level = 0.5"]).unwrap();
        assert!(Arrangement::parse(&session.status().to_string(), &built_in).is_ok());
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
