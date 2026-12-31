//! The engine: keeps time, and turns an arrangement into one stream of samples.
//!
//! Time is the number of samples generated so far. They are generated a little ahead, in blocks,
//! so the audio thread never waits. It only sets the volume, limits the mix and fades it out, which
//! must take effect at once and so can't be done ahead.

use crate::{
    arrangement::{
        Arrangement, Layer, Note,
        notation::{EPSILON, Play},
    },
    sound::{Options, Tone},
};
use rodio::{ChannelCount, Sample, SampleRate, Source, mixer::Mixer};
use std::{
    num::NonZero,
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc::{Receiver, SyncSender, TrySendError, sync_channel},
    },
    thread::{sleep, spawn},
    time::Duration,
};

/// Samples in a block, left and right together: about 20 ms at 48000 Hz.
const BLOCK: usize = 2048;
/// Seconds generated ahead: enough to bridge delays on a busy computer.
const AHEAD_SECS: f64 = 0.2;
/// Most sine waves that may sound at once at 48000 Hz. They take about half of one fast core.
const MAX_SINES: f64 = 1000.0;
/// Most bars to look through for the heaviest moment of a layer.
const MAX_BARS: f64 = 1000.0;
/// Seconds the limiter takes to recover most of the way after a peak.
const RECOVERY_SECS: f64 = 0.5;
/// Seconds that a change from silence to full volume takes, so that it doesn't click.
const GLIDE_SECS: f64 = 0.1;
/// Seconds that stopped music takes to fade. It must be less than [`AHEAD_SECS`], because nothing
/// more is generated after a stop.
const STOP_SECS: f64 = 0.04;

/// Returns how many blocks to generate ahead at a sample rate.
fn blocks_ahead(rate: SampleRate) -> usize {
    (AHEAD_SECS * f64::from(rate.get()) * 2.0 / BLOCK as f64).ceil() as usize
}

/// Moves a gain one sample closer to its target, at a speed that takes `secs` from 0 to 1.
fn glide(gain: f64, target: f64, secs: f64, rate: SampleRate) -> f64 {
    let step = 1.0 / (secs * f64::from(rate.get()));
    gain + (target - gain).clamp(-step, step)
}

/// A note that plays or is about to.
struct Voice {
    /// The name of its layer.
    layer: String,
    /// Position at which it starts.
    start: u64,
    /// What its loudness is multiplied with, besides the gain of its layer.
    accent: f64,
    /// What its samples are multiplied with.
    gain: f64,
    /// What the gain glides to: that of its layer times the accent, or 0 once the note is cut.
    target: f64,
    /// Whether it ends as soon as it is silent.
    cut: bool,
    /// Its samples.
    tone: Tone,
}

/// Generates the samples of an arrangement from its first bar, without end.
struct Engine {
    /// The music as of the last bar prepared.
    arrangement: Arrangement,
    /// What the music becomes, with the bars in which it does, in order.
    changes: Vec<(u64, Arrangement)>,
    /// Pairs of left and right samples per second.
    rate: SampleRate,
    /// Number of pairs generated so far.
    position: u64,
    /// The next bar to prepare, counted from 0.
    bar: u64,
    /// A bar and the exact position it starts at, from which others are counted. It moves only when
    /// the length of a bar changes.
    origin: (u64, f64),
    /// The notes that are playing, and those of the current bar that are still to come.
    voices: Vec<Voice>,
}

/// Completes an arrangement for a device, after making sure that it can be played there.
///
/// # Errors
///
/// Returns a message for the user if a layer has a note or setting that can't be played, or if it
/// is all too heavy to play in real time.
fn playable(
    mut arrangement: Arrangement,
    rate: SampleRate,
    mono: bool,
) -> Result<Arrangement, String> {
    let mut sines = 0.0;
    for layer in arrangement.layers.values_mut().filter(|_| mono) {
        layer.settings.mono = Some(true);
    }
    for (name, layer) in &arrangement.layers {
        let error = |e| format!("layer {name}: {e}");
        let ring = layer.settings.release.unwrap_or(0.0) / arrangement.bar_secs();
        let mut heaviest = 0;
        for pitch in arrangement.pitches(layer) {
            let tone = tone(&layer.settings, vec![pitch], 1.0, rate).map_err(error)?;
            heaviest = heaviest.max(tone.sines());
        }
        sines += (heaviest * most_at_once(&arrangement, layer, ring).map_err(error)?) as f64;
    }
    let limit = (MAX_SINES * 48_000.0 / f64::from(rate.get())).floor();
    if sines > limit {
        return Err(format!(
            "too heavy to play: up to {sines} sine waves at once, and the limit is {limit} \
             at {rate} Hz; use fewer overtones or notes, or a shorter release"
        ));
    }
    Ok(arrangement)
}

impl Engine {
    /// Starts an arrangement that has been through [`playable`].
    fn new(mut arrangement: Arrangement, rate: SampleRate) -> Self {
        arrangement.begin(0);
        Self {
            arrangement,
            changes: Vec::new(),
            rate,
            position: 0,
            bar: 0,
            origin: (0, 0.0),
            voices: Vec::new(),
        }
    }

    /// Returns the exact position of a time in bars, in samples. Counting from the origin each
    /// time, rounding errors never add up.
    fn exact_position(&self, bars: f64) -> f64 {
        let (bar, position) = self.origin;
        let bar_length = self.arrangement.bar_secs() * f64::from(self.rate.get());
        position + (bars - bar as f64) * bar_length
    }

    /// Returns the position nearest to a time in bars.
    fn position_of(&self, bars: f64) -> u64 {
        self.exact_position(bars).round() as u64
    }

    /// Changes the music at the start of the bar that is about to be prepared, and returns the
    /// layers that no longer play the same.
    ///
    /// The notes of those layers and of removed ones fade. All others ring on.
    fn land(&mut self, next: Arrangement) -> Vec<String> {
        self.origin = (self.bar, self.exact_position(self.bar as f64));
        let names = next.layers.keys();
        let changed: Vec<_> = names
            .filter(|name| !next.plays_the_same(&self.arrangement, name))
            .cloned()
            .collect();
        for voice in &mut self.voices {
            match next.layers.get(&voice.layer) {
                Some(layer) if !voice.cut && !changed.contains(&voice.layer) => {
                    voice.target = layer.gain() * voice.accent;
                }
                _ => (voice.target, voice.cut) = (0.0, true),
            }
        }
        self.arrangement = next;
        changed
    }

    /// Prepares the notes of the next bar, after making the changes that are due.
    ///
    /// A note's release comes after its length in the pattern, so that chords overlap.
    fn prepare_bar(&mut self) {
        let due = self.changes.partition_point(|&(bar, _)| bar <= self.bar);
        let next = self.changes.drain(..due).next_back();
        let changed = match next {
            Some((_, next)) => self.land(next),
            None => Vec::new(),
        };
        let bar_secs = self.arrangement.bar_secs();
        for note in self.arrangement.notes(self.bar, &changed) {
            let Note { layer, pitches, .. } = note;
            let release = layer.settings.release.unwrap_or(0.0);
            let secs = note.length * bar_secs + release;
            let voice = Voice {
                layer: note.name.to_string(),
                start: self.position_of(self.bar as f64 + note.start),
                accent: note.accent,
                gain: layer.gain() * note.accent,
                target: layer.gain() * note.accent,
                cut: false,
                tone: tone(&layer.settings, pitches, secs, self.rate)
                    .expect("`playable` tried every pitch"),
            };
            self.voices.push(voice);
        }
        self.bar += 1;
    }

    /// Returns the next left and right sample of the mix, which may be louder than 1.
    fn frame(&mut self) -> [Sample; 2] {
        if self.position == self.position_of(self.bar as f64) {
            self.prepare_bar();
        }
        let mut mix = [0.0; 2];
        let (position, rate) = (self.position, self.rate);
        self.voices.retain_mut(|voice| {
            if voice.start > position {
                return true;
            }
            for side in &mut mix {
                match voice.tone.next() {
                    Some(sample) => *side += f64::from(sample) * voice.gain,
                    None => return false,
                }
            }
            voice.gain = glide(voice.gain, voice.target, GLIDE_SECS, rate);
            !(voice.cut && voice.gain == 0.0)
        });
        self.position += 1;
        mix.map(|sample| sample as Sample)
    }
}

/// What acts at once, without waiting for the engine or for other commands.
pub struct Controls {
    /// Loudness of the whole mix, as the bits of an `f64`.
    volume: AtomicU64,
    /// Which start of the music may be heard, counted from 1, or 0 for silence.
    run: AtomicU64,
    /// The bar that is being heard, counted from 0.
    bar: AtomicU64,
}

impl Controls {
    /// Returns the volume.
    pub fn volume(&self) -> f64 {
        f64::from_bits(self.volume.load(Relaxed))
    }

    /// Changes the volume, kept between 0 and 1, and returns the new one.
    pub fn change_volume(&self, change: impl Fn(f64) -> f64) -> f64 {
        let mut old = self.volume.load(Relaxed);
        loop {
            let new = change(f64::from_bits(old)).clamp(0.0, 1.0);
            let swapped = self
                .volume
                .compare_exchange(old, new.to_bits(), Relaxed, Relaxed);
            match swapped {
                Ok(_) => return new,
                Err(changed) => old = changed,
            }
        }
    }

    /// Fades out what is playing.
    pub fn silence(&self) {
        self.run.store(0, Relaxed);
    }

    /// Returns whether nothing may be heard.
    #[cfg(test)]
    pub fn is_silent(&self) -> bool {
        self.run.load(Relaxed) == 0
    }

    /// Returns the bar that is being heard, counted from 0.
    pub fn bar(&self) -> u64 {
        self.bar.load(Relaxed)
    }
}

/// The engine while music is playing, and a signal for when it starts.
#[derive(Default)]
struct Shared {
    /// The number of this start of the music and its engine, or `None` while stopped.
    playing: Mutex<Option<(u64, Engine)>>,
    /// Wakes the thread that generates samples.
    started: Condvar,
}

impl Shared {
    /// Returns the engine once it is free, which takes a few milliseconds at most.
    fn lock(&self) -> MutexGuard<'_, Option<(u64, Engine)>> {
        self.playing.lock().expect("the engine doesn't panic")
    }

    /// Generates blocks whenever there is music to play, until the device is gone.
    fn generate(&self, blocks: &SyncSender<Block>, spent: &Receiver<Block>) {
        loop {
            let mut block = spent.try_recv().unwrap_or_default();
            block.samples.clear();
            let stopped = |playing: &mut Option<_>| playing.is_none();
            let mut playing = self.started.wait_while(self.lock(), stopped);
            if let Ok(Some((run, engine))) = playing.as_deref_mut() {
                while block.samples.len() < BLOCK {
                    block.samples.extend(engine.frame());
                }
                (block.run, block.bar) = (*run, engine.bar - 1);
            }
            drop(playing);
            while let Err(error) = blocks.try_send(block) {
                match error {
                    TrySendError::Full(unsent) => block = unsent,
                    TrySendError::Disconnected(_) => return,
                }
                sleep(Duration::from_millis(5));
            }
        }
    }
}

/// Plays music on a device, and lets it be changed meanwhile.
pub struct Player {
    /// The engine, shared with the thread that generates samples.
    shared: Arc<Shared>,
    /// What acts at once.
    controls: Arc<Controls>,
    /// How often the music has been started.
    runs: u64,
    /// Pairs of samples per second.
    rate: SampleRate,
    /// Whether the device has only one channel.
    mono: bool,
}

impl Player {
    /// Connects to a device at full volume, stopped. A device with one channel needs `mono`.
    pub fn new(mixer: &Mixer, rate: SampleRate, mono: bool) -> Self {
        let controls = Arc::new(Controls {
            volume: AtomicU64::new(1f64.to_bits()),
            run: AtomicU64::new(0),
            bar: AtomicU64::new(0),
        });
        let shared = Arc::new(Shared::default());
        let ahead = blocks_ahead(rate);
        let (blocks, ready) = sync_channel(ahead);
        let (used, spent) = sync_channel(ahead + 2);
        mixer.add(Playback::new(ready, used, controls.clone(), rate));
        let generator = shared.clone();
        spawn(move || generator.generate(&blocks, &spent));
        Self {
            shared,
            controls,
            runs: 0,
            rate,
            mono,
        }
    }

    /// Returns the controls that act at once.
    pub fn controls(&self) -> Arc<Controls> {
        self.controls.clone()
    }

    /// Completes an arrangement for this device, which every arrangement needs before it plays.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if it can't be played, or is too heavy to.
    pub fn check(&self, arrangement: Arrangement) -> Result<Arrangement, String> {
        playable(arrangement, self.rate, self.mono)
    }

    /// Plays an arrangement from its first bar.
    pub fn play(&mut self, arrangement: Arrangement) {
        self.runs += 1;
        let mut playing = self.shared.lock();
        *playing = Some((self.runs, Engine::new(arrangement, self.rate)));
        self.controls.bar.store(0, Relaxed);
        self.controls.run.store(self.runs, Relaxed);
        self.shared.started.notify_one();
    }

    /// Fades out and forgets the music.
    pub fn stop(&self) {
        self.controls.silence();
        *self.shared.lock() = None;
    }

    /// Returns the first bar that can still be changed, counted from 0, or `None` while stopped.
    pub fn next_bar(&self) -> Option<u64> {
        self.shared.lock().as_ref().map(|(_, engine)| engine.bar)
    }

    /// Replaces all changes that are still to come, given with their bars in order. Returns whether
    /// that was in time for `bar`; if not, nothing has changed.
    pub fn change(&self, bar: u64, changes: Vec<(u64, Arrangement)>) -> bool {
        match self.shared.lock().as_mut() {
            Some((_, engine)) if engine.bar <= bar => {
                let next = engine.bar;
                engine.changes = changes;
                engine.changes.retain(|&(bar, _)| bar >= next);
                true
            }
            _ => false,
        }
    }
}

/// Builds a note of a layer at full volume.
fn tone(
    settings: &Options,
    pitches: Vec<f64>,
    secs: f64,
    rate: SampleRate,
) -> Result<Tone, String> {
    let options = Options {
        pitches: Some(pitches),
        duration: Some(secs),
        volume: Some(1.0),
        ..settings.clone()
    };
    Tone::new(options, rate)
}

/// Returns the most notes of a layer that ever sound at once, if each rings on for `ring` bars.
///
/// Each ends a little early here, or rounding errors would make it overlap the next one.
///
/// # Errors
///
/// Fails if that would take too many bars to find out.
fn most_at_once(arrangement: &Arrangement, layer: &Layer, ring: f64) -> Result<usize, String> {
    let pattern = &layer.pattern;
    let bars = 2.0 * pattern.period() as f64 + ring.ceil();
    if bars > MAX_BARS {
        return Err("its release is too long, or its pattern takes too many bars to repeat".into());
    }
    let voices = arrangement.most_voices(layer) as i32;
    let mut changes = Vec::new();
    for bar in 0..bars as u64 {
        for event in pattern.events(bar).iter().filter(|e| e.starts_here()) {
            let (start, length) = arrangement.times(layer, event);
            let start = bar as f64 + start;
            let notes = if event.step == Play::Chord { voices } else { 1 };
            changes.push((start, notes));
            changes.push((start + length + ring - EPSILON, -notes));
        }
    }
    changes.sort_by(|a, b| a.partial_cmp(b).expect("times are numbers"));
    let (mut now, mut most) = (0, 0);
    for (_, change) in changes {
        now += change;
        most = most.max(now);
    }
    Ok(most as usize)
}

/// Finished samples, and where they belong.
#[derive(Default)]
struct Block {
    /// Left and right samples in turn.
    samples: Vec<Sample>,
    /// Which start of the music they are from.
    run: u64,
    /// The bar they end in, counted from 0.
    bar: u64,
}

/// What the audio thread plays: blocks of finished samples.
///
/// Used blocks go back to be filled again, so the audio thread never allocates or frees memory.
/// The other side only ever tries to send and never waits, so there is nothing to wake or lock.
struct Playback {
    /// Finished blocks.
    ready: Receiver<Block>,
    /// Takes back used blocks.
    used: SyncSender<Block>,
    /// What to play and how loud.
    controls: Arc<Controls>,
    /// The block that is playing.
    block: Block,
    /// Position in the block.
    next: usize,
    /// The right sample, while it waits for the left one to be played.
    right: Option<Sample>,
    /// The volume, on its way to that of the controls.
    volume: f64,
    /// What stopped music is multiplied with as it fades, from 1 to 0.
    fade: f64,
    /// What the limiter multiplies the mix with, at most 1.
    limit: f64,
    /// Pairs of samples per second.
    rate: SampleRate,
}

impl Playback {
    /// Returns a source that plays the blocks it receives, and silence until the first.
    fn new(
        ready: Receiver<Block>,
        used: SyncSender<Block>,
        controls: Arc<Controls>,
        rate: SampleRate,
    ) -> Self {
        Self {
            ready,
            used,
            volume: controls.volume(),
            controls,
            block: Block::default(),
            next: 0,
            right: None,
            fade: 0.0,
            limit: 1.0,
            rate,
        }
    }

    /// Returns the next left and right sample, or silence if none is ready in time.
    ///
    /// Blocks from before a stop fade out, and what is left of them is skipped. Music that starts
    /// from silence has the right volume at once, because nothing glides while nothing plays.
    fn frame(&mut self) -> [Sample; 2] {
        let run = self.controls.run.load(Relaxed);
        while self.next == self.block.samples.len() || self.block.run != run && self.fade == 0.0 {
            let Ok(block) = self.ready.try_recv() else {
                return [0.0; 2];
            };
            if block.run == run {
                if self.fade == 0.0 {
                    self.volume = self.controls.volume();
                }
                self.fade = 1.0;
                self.controls.bar.store(block.bar, Relaxed);
            }
            let _ = self
                .used
                .try_send(std::mem::replace(&mut self.block, block));
            self.next = 0;
        }
        if self.block.run != run {
            self.fade = glide(self.fade, 0.0, STOP_SECS, self.rate);
        }
        self.volume = glide(self.volume, self.controls.volume(), GLIDE_SECS, self.rate);
        let mix = [0, 1].map(|side| f64::from(self.block.samples[self.next + side]));
        self.next += 2;
        self.limited(mix.map(|sample| sample * self.volume * self.fade))
    }

    /// Turns both sides down together as soon as one would be above 1, then recovers slowly.
    fn limited(&mut self, mix: [f64; 2]) -> [Sample; 2] {
        let peak = mix[0].abs().max(mix[1].abs());
        let recovery = 1.0 / (RECOVERY_SECS * f64::from(self.rate.get()));
        self.limit = (self.limit + (1.0 - self.limit) * recovery).min(1.0 / peak);
        mix.map(|sample| (sample * self.limit) as Sample)
    }
}

impl Iterator for Playback {
    type Item = Sample;

    /// Returns the next sample, left and right in turn. It never ends.
    fn next(&mut self) -> Option<Sample> {
        if let Some(right) = self.right.take() {
            return Some(right);
        }
        let [left, right] = self.frame();
        self.right = Some(right);
        Some(left)
    }
}

impl Source for Playback {
    /// Returns `None`, because the channel count and sample rate never change.
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    /// Returns 2, left and right.
    fn channels(&self) -> ChannelCount {
        const { NonZero::new(2).unwrap() }
    }

    /// Returns the rate the samples were generated for.
    fn sample_rate(&self) -> SampleRate {
        self.rate
    }

    /// Returns `None`, because it never ends.
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrangement::tests::built_in;

    /// Samples per second in the tests.
    const RATE: u32 = 48_000;

    /// Returns an engine for a groove in A minor at 120 beats per minute, so a bar is 2 seconds.
    fn engine(rest: &str) -> Result<Engine, String> {
        Ok(Engine::new(arrangement(rest)?, rate()))
    }

    /// Returns the sample rate in the type rodio uses.
    fn rate() -> SampleRate {
        NonZero::new(RATE).unwrap()
    }

    /// Reads and checks a groove in A minor at 120 beats per minute.
    fn arrangement(rest: &str) -> Result<Arrangement, String> {
        let text = format!("tempo = 120\nkey = \"A minor\"\n{rest}");
        playable(Arrangement::parse(&text, &built_in)?, rate(), false)
    }

    /// Changes the music in a bar, as the session does.
    fn change(engine: &mut Engine, bar: u64, rest: &str) {
        let mut next = arrangement(rest).unwrap();
        next.follow_on(&engine.arrangement, bar);
        engine.changes.push((bar, next));
    }

    /// Returns what a device plays, with the player that decides it.
    fn device() -> (Player, impl Iterator<Item = Sample>) {
        let (mixer, output) = rodio::mixer::mixer(NonZero::new(2).unwrap(), rate());
        (Player::new(&mixer, rate(), false), output)
    }

    /// Returns the next samples of a device, waiting for the engine like a real one.
    fn listen(output: &mut impl Iterator<Item = Sample>, secs: f64) -> Vec<f64> {
        let blocks = (secs * f64::from(RATE) * 2.0) as usize / BLOCK;
        let mut heard = Vec::new();
        for _ in 0..blocks {
            sleep(Duration::from_millis(8));
            heard.extend(output.by_ref().take(BLOCK).map(f64::from));
        }
        heard
    }

    /// Returns the loudest of some samples.
    fn loudest(samples: &[f64]) -> f64 {
        samples.iter().fold(0.0, |max, s| max.max(s.abs()))
    }

    /// Returns the loudest sample on either side in each tenth of a second.
    fn peaks(engine: &mut Engine, secs: f64) -> Vec<f64> {
        let tenth = RATE as usize / 10;
        let mut peak = |_| {
            let frames = (0..tenth).flat_map(|_| engine.frame());
            frames.fold(0.0, |max: f64, s| max.max(f64::from(s).abs()))
        };
        (0..(secs * 10.0).round() as usize).map(&mut peak).collect()
    }

    /// Bars last 2 seconds, and the note comes back in its place in each.
    #[test]
    fn loops_in_time() {
        let mut engine = engine("layers.a.pattern = \"~ 1 ~ ~\"").unwrap();
        let heard: Vec<_> = peaks(&mut engine, 6.0).iter().map(|&p| p > 0.01).collect();
        let expected: Vec<_> = (0..60).map(|i| (5..10).contains(&(i % 20))).collect();
        assert_eq!(heard, expected);
    }

    /// At a tempo where bars aren't whole samples, bar 1000 still starts where it should.
    #[test]
    fn does_not_drift() {
        let mut engine = engine("layers.a.pattern = \"1\"").unwrap();
        engine.arrangement = Arrangement::parse(
            "tempo = 97.3\nkey = \"A minor\"\nlayers.a.pattern = \"1\"",
            &built_in,
        )
        .unwrap();
        let exact = 1000.0 * 4.0 * 60.0 / 97.3 * f64::from(RATE);
        assert!((engine.position_of(1000.0) as f64 - exact).abs() <= 0.5);
    }

    /// The release follows the note, so a pad that swells for a bar is never silent again.
    #[test]
    fn release_overlaps_the_next_note() {
        let pad = "chords = \"<1 6>\"\n[layers.a]\npattern = \"1\"\n\
                   settings = { attack = 1, release = 1 }";
        let peaks = peaks(&mut engine(pad).unwrap(), 8.0);
        assert!(peaks[15..].iter().all(|&p| p > 0.05), "{peaks:?}");
    }

    /// Bars before a change of tempo last 2 seconds and those after it 1, without a gap.
    #[test]
    fn tempo_changes_on_the_bar() {
        let mut engine = engine("layers.a.pattern = \"1 ~\"").unwrap();
        let fast = "tempo = 240\nkey = \"A minor\"\nlayers.a.pattern = \"1 ~\"";
        engine
            .changes
            .push((1, Arrangement::parse(fast, &built_in).unwrap()));
        let heard: Vec<_> = peaks(&mut engine, 4.0).iter().map(|&p| p > 0.01).collect();
        let expected: Vec<_> = (0..40)
            .map(|i| if i < 20 { i < 10 } else { i % 10 < 5 })
            .collect();
        assert_eq!(heard, expected);
    }

    /// A note held over a change of tempo starts again, so that it lasts as long as its slower bar.
    #[test]
    fn held_notes_follow_the_tempo() {
        let pad = |tempo| {
            let text = format!("tempo = {tempo}\nkey = \"A minor\"\nlayers.a.pattern = \"<1 _>\"");
            Arrangement::parse(&text, &built_in).unwrap()
        };
        let mut engine = Engine::new(pad(120), rate());
        let mut slow = pad(60);
        slow.follow_on(&engine.arrangement, 1);
        engine.changes.push((1, slow));
        assert!(peaks(&mut engine, 8.0).iter().all(|&p| p > 0.05));
    }

    /// The fade of stop is shorter than what is generated ahead, at any common sample rate.
    #[test]
    fn stop_fades_within_what_is_ready() {
        const { assert!(STOP_SECS < AHEAD_SECS) };
        for hz in [8_000, 44_100, 48_000, 96_000, 192_000, 384_000] {
            let blocks = blocks_ahead(NonZero::new(hz).unwrap());
            let ready = (blocks * BLOCK / 2) as f64 / f64::from(hz);
            assert!(ready >= AHEAD_SECS, "{hz}");
        }
    }

    /// A change cuts the notes of the layer it is about, and those of others ring on. Its level
    /// also reaches notes that already ring.
    #[test]
    fn changes_leave_other_layers_alone() {
        let layer = |name, step, level| {
            format!("[layers.{name}]\npattern = \"<{step} _ _ _>\"\nlevel = {level}\n")
        };
        let mut engine = engine(&(layer("a", 1, 0.3) + &layer("b", 1, 0.3))).unwrap();
        change(&mut engine, 1, &(layer("a", 5, 0.3) + &layer("b", 1, 0.1)));
        change(&mut engine, 2, &layer("b", 1, 0.1));
        let voices = |engine: &mut Engine, secs| {
            peaks(engine, secs);
            let voices = engine.voices.iter();
            voices
                .map(|v| (v.layer.clone(), v.gain))
                .collect::<Vec<_>>()
        };
        let [a, b] = ["a", "b"].map(str::to_string);
        assert_eq!(voices(&mut engine, 2.0).len(), 2);
        assert_eq!(engine.voices[1].start, 0);
        let second = voices(&mut engine, 1.0);
        assert_eq!(second, [(b.clone(), 0.1), (a, 0.3)]);
        assert_eq!(voices(&mut engine, 2.0), [(b, 0.1)]);
        assert_eq!(engine.voices[0].start, 0);
    }

    /// Accents set how loud notes start, and a new level keeps them. New accents leave ringing notes
    /// alone.
    #[test]
    fn accents_scale_the_level() {
        let layer = |level, accents| {
            format!(
                "layers.a = {{ pattern = \"<1 _ _ _> \", level = {level}, accents = \"{accents}\" }}"
            )
        };
        let mut engine = engine(&layer(0.4, "0.5")).unwrap();
        change(&mut engine, 1, &layer(0.2, "0.5"));
        change(&mut engine, 2, &layer(0.2, "1"));
        for gain in [0.2, 0.1, 0.1] {
            peaks(&mut engine, 2.0);
            assert_eq!(engine.voices.len(), 1);
            assert_eq!(engine.voices[0].gain, gain);
        }
    }

    /// Nothing jumps when a held note is cut and starts again: the steps between samples stay as
    /// small as within the note.
    #[test]
    fn changes_do_not_click() {
        let pad = |octave| {
            format!(
                "layers.a = {{ pattern = \"<1 _ _>\", octave = {octave}, settings.overtones = 0 }}"
            )
        };
        let mut engine = engine(&pad(3)).unwrap();
        change(&mut engine, 1, &pad(2));
        let left: Vec<_> = (0..RATE * 3)
            .map(|_| f64::from(engine.frame()[0]))
            .collect();
        let jump = left.windows(2).map(|w| (w[1] - w[0]).abs());
        assert!(jump.fold(0.0, f64::max) < 0.02);
        assert!(loudest(&left[RATE as usize * 5 / 2..]) > 0.1);
    }

    /// Stop and volume are heard within the glide, although 0.2 seconds are already generated, and
    /// the music starts again from the first bar.
    #[test]
    fn stop_and_volume_act_at_once() {
        let (mut player, mut output) = device();
        let drone = arrangement("layers.a.pattern = \"<1 _ _ _>\"").unwrap();
        player.play(drone.clone());
        let before = loudest(&listen(&mut output, 2.5));
        assert_eq!(player.controls().bar(), 1);
        player.controls().change_volume(|_| 0.5);
        let quieter = listen(&mut output, 0.3);
        assert!((loudest(&quieter[quieter.len() / 2..]) / before - 0.5).abs() < 0.05);
        player.stop();
        let stopped = listen(&mut output, 0.3);
        assert!(loudest(&stopped[..1000]) > 0.05);
        assert_eq!(loudest(&stopped[stopped.len() / 2..]), 0.0);
        player.play(drone);
        assert!(loudest(&listen(&mut output, 0.3)) > 0.05);
        assert_eq!(player.controls().bar(), 0);
    }

    /// Music starts at the volume that was set while nothing played, before the first start and
    /// after a stop.
    #[test]
    fn starts_at_the_volume_that_was_set() {
        let (mut player, mut output) = device();
        let loud = "layers.a = { pattern = \"1\", level = 1, settings.overtones = 0 }";
        let loud = arrangement(loud).unwrap();
        for volume in [0.1, 0.05] {
            player.controls().change_volume(|_| volume);
            player.play(loud.clone());
            let peak = loudest(&listen(&mut output, 0.3));
            assert!(peak > 0.0 && peak <= volume + 1e-6, "{peak}");
            player.stop();
            listen(&mut output, 0.3);
            player.controls().change_volume(|_| 1.0);
        }
    }

    /// A change is refused once its bar has been generated.
    #[test]
    fn changes_can_come_too_late() {
        let (mut player, _output) = device();
        let drone = arrangement("layers.a.pattern = \"1\"").unwrap();
        assert!(player.next_bar().is_none());
        player.play(drone.clone());
        while player.next_bar() == Some(0) {
            sleep(Duration::from_millis(1));
        }
        assert!(!player.change(0, vec![(0, drone.clone())]));
        assert!(player.change(1, vec![(1, drone)]));
    }

    /// Ten layers at full level would reach 10. The mix stays at 1, also on the first peak.
    #[test]
    fn mix_never_clips() {
        let layer = |i| {
            format!("layers.l{i} = {{ pattern = \"1 1\", level = 1, settings.overtones = 0 }}\n")
        };
        let (mut player, mut output) = device();
        let layers = (0..10).map(layer).collect::<String>();
        player.play(arrangement(&layers).unwrap());
        let heard = listen(&mut output, 1.0);
        assert!(loudest(&heard) <= 1.0);
        assert!(loudest(&heard[..RATE as usize / 5]) > 0.99);
    }

    /// The chord is spread from left to right, unless the device has one channel.
    #[test]
    fn mono_makes_both_sides_equal() {
        for mono in [false, true] {
            let mut engine = engine("layers.a.pattern = \"[1,3,5]\"").unwrap();
            engine = Engine::new(playable(engine.arrangement, rate(), mono).unwrap(), rate());
            let same = (0..RATE / 10).all(|_| {
                let [left, right] = engine.frame();
                left == right
            });
            assert_eq!(same, mono);
        }
    }

    /// Notes out of range, and sounds that are too heavy or ring for too long, are refused at once.
    #[test]
    fn refuses_what_it_cannot_play() {
        for layer in [
            "octave = 0\nfollow = \"none\"\npitch = 5",
            "octave = 9\nsettings.cutoff = 5",
            "settings = { overtones = 600 }\noctave = 1\npattern = \"[1,1,1,1,1]\"",
            "settings = { release = 100, overtones = 30 }",
            "settings = { release = 1e9 }",
            "settings = { levels = [1e308] }\npattern = \"[1,3,5]\"",
        ] {
            let pattern = if layer.contains("pattern") {
                ""
            } else {
                "pattern = \"1\"\n"
            };
            let groove = format!("[layers.a]\n{pattern}{layer}");
            assert!(engine(&groove).is_err(), "{layer}");
        }
        let chords = "chords = \"<1 40>\"\n[layers.a]\npattern = \"<1 40>\"\noctave = 6";
        assert!(engine(chords).is_err());
    }

    /// The lowest E is just high enough to play, but voices led from there can go too low.
    #[test]
    fn refuses_voices_that_can_go_too_low() {
        let low = |pattern: &str| {
            let groove = format!(
                "tempo = 120\nkey = \"E major\"\nchords = \"<1 5>\"\n\
                 [layers.a]\npattern = \"{pattern}\"\noctave = 0"
            );
            let arrangement = Arrangement::parse(&groove, &built_in).unwrap();
            playable(arrangement, rate(), false)
        };
        assert!(low("1").is_ok());
        assert!(low("chord").is_err());
    }

    /// A quarter note that rings on for 1.1 bars lasts 1.35, so six overlap when each starts. Notes
    /// that only follow each other don't overlap, however the bar is divided or swung. Swing can bring
    /// ringing notes together.
    #[test]
    fn counts_overlapping_notes() {
        let swung = |swing: f64, text: &str, ring| {
            let groove = format!("swing = {swing}\nlayers.a.pattern = \"{text}\"");
            let arrangement = arrangement(&groove).unwrap();
            most_at_once(&arrangement, &arrangement.layers["a"], ring).unwrap()
        };
        let most = |text: &str, ring| swung(0.5, text, ring);
        for notes in 1..=32 {
            for swing in [0.5, 0.62, 0.75] {
                assert_eq!(swung(swing, &"1 ".repeat(notes), 0.0), 1, "{notes} notes");
            }
        }
        assert_eq!(most("1 1 1 1 1 1 1 1", 0.1), 2);
        assert_eq!(swung(0.75, "1 1 1 1 1 1 1 1", 0.1), 3);
        assert_eq!(most("1 1 1 1", 1.1), 6);
        assert_eq!(most("<[1,3,5] _>", 1.0), 6);
        assert_eq!(most("<chord _>", 1.0), 6);
        assert_eq!(most("<[1,3,5,8,10] chord>", 0.0), 5);
    }

    /// A chord plays if each of its notes does, even where a steep rolloff makes them enormous.
    #[test]
    fn plays_chords_of_enormous_partials() {
        let settings = "settings = { ratios = [0.5], rolloff = 1023 }";
        let groove = format!("[layers.a]\npattern = \"[1,3,5,8]\"\n{settings}");
        assert!(loudest(&peaks(&mut engine(&groove).unwrap(), 0.1)) > 0.0);
    }

    /// Left stays left when the sound begins with a gap or a block comes late, and used blocks
    /// come back.
    #[test]
    fn playback_keeps_the_sides() {
        let (blocks, ready) = sync_channel(2);
        let (used, spent) = sync_channel(2);
        let controls = device().0.controls();
        controls.run.store(1, Relaxed);
        let mut playback = Playback::new(ready, used, controls, rate());
        let block = |samples: [Sample; 2]| Block {
            samples: samples.to_vec(),
            run: 1,
            bar: 0,
        };
        assert_eq!(playback.next(), Some(0.0));
        blocks.try_send(block([0.1, 0.2])).unwrap();
        let heard: Vec<_> = playback.by_ref().take(5).collect();
        assert_eq!(heard, [0.0, 0.1, 0.2, 0.0, 0.0]);
        blocks.try_send(block([0.3, 0.4])).unwrap();
        assert_eq!(playback.next(), Some(0.3));
        assert_eq!(spent.try_iter().count(), 2);
    }
}
