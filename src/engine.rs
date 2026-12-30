//! The engine: keeps time, and turns an arrangement into one stream of samples.
//!
//! Time is the number of samples generated so far. They are generated a little ahead, in blocks,
//! so the audio thread only copies them and never waits.

use crate::{
    arrangement::{Arrangement, Note},
    notation::Pattern,
    sound::{Options, Tone},
};
use rodio::{ChannelCount, Sample, SampleRate, Source, mixer::Mixer};
use std::{
    num::NonZero,
    sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel},
    thread::sleep,
    time::Duration,
};

/// Samples in a block, left and right together: about 20 ms.
const BLOCK: usize = 2048;
/// Blocks generated ahead, about 0.2 seconds: enough to bridge delays on a busy computer.
const AHEAD: usize = 10;
/// Most sine waves that may sound at once at 48000 Hz. They take about half of one fast core.
const MAX_SINES: f64 = 1000.0;
/// Most bars to look through for the heaviest moment of a layer.
const MAX_BARS: f64 = 1000.0;
/// Seconds the limiter takes to recover most of the way after a peak.
const RECOVERY_SECS: f64 = 0.5;

/// A note that plays or is about to.
struct Voice {
    /// Position at which it starts.
    start: u64,
    /// The level of its layer.
    level: f64,
    /// Its samples.
    tone: Tone,
}

/// Plays an arrangement from its first bar, without end.
pub struct Engine {
    /// The music.
    arrangement: Arrangement,
    /// Loudness of the whole mix.
    volume: f64,
    /// Pairs of left and right samples per second.
    rate: SampleRate,
    /// Number of pairs generated so far.
    position: u64,
    /// The next bar to prepare, counted from 0.
    bar: u64,
    /// The notes that are playing, and those of the current bar that are still to come.
    voices: Vec<Voice>,
    /// What the limiter multiplies the mix with, at most 1.
    gain: f64,
}

impl Engine {
    /// Prepares an arrangement for a device. A device with one channel needs `mono`.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if the volume is out of range, if a layer has a note or
    /// setting that can't be played, or if it is all too heavy to play in real time.
    pub fn new(
        mut arrangement: Arrangement,
        volume: f64,
        rate: SampleRate,
        mono: bool,
    ) -> Result<Self, String> {
        if !(0.0..=1.0).contains(&volume) {
            return Err("volume must be between 0.0 and 1.0".into());
        }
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
            sines += (heaviest * most_at_once(&layer.pattern, ring).map_err(error)?) as f64;
        }
        let limit = (MAX_SINES * 48_000.0 / f64::from(rate.get())).floor();
        if sines > limit {
            return Err(format!(
                "too heavy to play: up to {sines} sine waves at once, and the limit is {limit}; \
                 use fewer overtones or notes, or a shorter release"
            ));
        }
        Ok(Self {
            arrangement,
            volume,
            rate,
            position: 0,
            bar: 0,
            voices: Vec::new(),
            gain: 1.0,
        })
    }

    /// Returns the position nearest to a time in bars. Counting from 0 each time, rounding errors
    /// never add up.
    fn position_of(&self, bars: f64) -> u64 {
        (bars * self.arrangement.bar_secs() * f64::from(self.rate.get())).round() as u64
    }

    /// Prepares the notes of the next bar.
    ///
    /// A note's release comes after its length in the pattern, so that chords overlap.
    fn prepare_bar(&mut self) {
        let bar_secs = self.arrangement.bar_secs();
        for note in self.arrangement.notes(self.bar) {
            let Note { layer, pitches, .. } = note;
            let release = layer.settings.release.unwrap_or(0.0);
            let secs = note.length * bar_secs + release;
            let voice = Voice {
                start: self.position_of(self.bar as f64 + note.start),
                level: layer.level,
                tone: tone(&layer.settings, pitches, secs, self.rate)
                    .expect("Engine::new tried every pitch"),
            };
            self.voices.push(voice);
        }
        self.bar += 1;
    }

    /// Returns the next left and right sample.
    ///
    /// The limiter turns both down together as soon as one would be above 1, then recovers slowly.
    fn frame(&mut self) -> [Sample; 2] {
        if self.position == self.position_of(self.bar as f64) {
            self.prepare_bar();
        }
        let mut mix = [0.0; 2];
        let position = self.position;
        self.voices.retain_mut(|voice| {
            if voice.start > position {
                return true;
            }
            for side in &mut mix {
                match voice.tone.next() {
                    Some(sample) => *side += f64::from(sample) * voice.level,
                    None => return false,
                }
            }
            true
        });
        self.position += 1;

        let mix = mix.map(|sample| sample * self.volume);
        let peak = mix[0].abs().max(mix[1].abs());
        let recovery = 1.0 / (RECOVERY_SECS * f64::from(self.rate.get()));
        self.gain = (self.gain + (1.0 - self.gain) * recovery).min(1.0 / peak);
        mix.map(|sample| (sample * self.gain) as Sample)
    }

    /// Plays on the device until it stops asking for sound.
    pub fn play(mut self, mixer: &Mixer) {
        let (blocks, ready) = sync_channel(AHEAD);
        let (used, spent) = sync_channel(AHEAD + 2);
        mixer.add(Playback::new(ready, used, self.rate));
        loop {
            let mut block: Vec<Sample> = spent.try_recv().unwrap_or_default();
            block.clear();
            while block.len() < BLOCK {
                block.extend(self.frame());
            }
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

/// Returns the most notes of a pattern that ever sound at once, if each rings on for `ring` bars.
///
/// # Errors
///
/// Fails if that would take too many bars to find out.
fn most_at_once(pattern: &Pattern, ring: f64) -> Result<usize, String> {
    let bars = 2.0 * pattern.period() as f64 + ring.ceil();
    if bars > MAX_BARS {
        return Err("its release is too long, or its pattern takes too many bars to repeat".into());
    }
    let mut changes = Vec::new();
    for bar in 0..bars as u64 {
        for event in pattern.events(bar).iter().filter(|e| e.starts_here()) {
            let start = bar as f64 + event.start;
            changes.push((start, 1));
            changes.push((start + event.length + ring, -1));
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

/// What the audio thread plays: blocks of finished samples.
///
/// Used blocks go back to be filled again, so the audio thread never allocates or frees memory.
/// The other side only ever tries to send and never waits, so there is nothing to wake or lock.
struct Playback {
    /// Finished blocks.
    ready: Receiver<Vec<Sample>>,
    /// Takes back used blocks.
    used: SyncSender<Vec<Sample>>,
    /// The block that is playing.
    block: Vec<Sample>,
    /// Position in the block.
    next: usize,
    /// Whether the left sample was silence for want of a block, so the right one must be too.
    gap: bool,
    /// Pairs of samples per second.
    rate: SampleRate,
}

impl Playback {
    /// Returns a source that plays the blocks it receives, and silence until the first.
    fn new(ready: Receiver<Vec<Sample>>, used: SyncSender<Vec<Sample>>, rate: SampleRate) -> Self {
        Self {
            ready,
            used,
            block: Vec::new(),
            next: 0,
            gap: false,
            rate,
        }
    }
}

impl Iterator for Playback {
    type Item = Sample;

    /// Returns the next sample, or silence if none is ready in time. It never ends.
    ///
    /// Silence comes in pairs, or left and right would be swapped from then on.
    fn next(&mut self) -> Option<Sample> {
        if self.gap {
            self.gap = false;
            return Some(0.0);
        }
        if self.next == self.block.len() {
            let Ok(block) = self.ready.try_recv() else {
                self.gap = true;
                return Some(0.0);
            };
            let _ = self
                .used
                .try_send(std::mem::replace(&mut self.block, block));
            self.next = 0;
        }
        self.next += 1;
        Some(self.block[self.next - 1])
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

    /// Samples per second in the tests.
    const RATE: u32 = 48_000;

    /// Returns an engine for a groove in A minor at 120 beats per minute, so a bar is 2 seconds.
    fn engine(rest: &str) -> Result<Engine, String> {
        let text = format!("tempo = 120\nkey = \"A minor\"\n{rest}");
        let rate = NonZero::new(RATE).unwrap();
        Engine::new(Arrangement::parse(&text)?, 1.0, rate, false)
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
        engine.arrangement =
            Arrangement::parse("tempo = 97.3\nkey = \"A minor\"\nlayers.a.pattern = \"1\"")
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

    /// Ten layers at full level would reach 10. The mix stays at 1, also on the first peak.
    #[test]
    fn mix_never_clips() {
        let layer = |i| format!("[layers.l{i}]\npattern = \"1 1\"\nlevel = 1\n");
        let mut engine = engine(&(0..10).map(layer).collect::<String>()).unwrap();
        let peaks = peaks(&mut engine, 2.0);
        assert!(peaks.iter().all(|&p| p <= 1.0));
        assert!(peaks[0] > 0.99);
    }

    /// The chord is spread from left to right, unless the device has one channel.
    #[test]
    fn mono_makes_both_sides_equal() {
        for mono in [false, true] {
            let mut engine = engine("layers.a.pattern = \"[1,3,5]\"").unwrap();
            engine = Engine::new(engine.arrangement, 1.0, engine.rate, mono).unwrap();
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

    /// A quarter note that rings on for 1.1 bars lasts 1.35, so six overlap when each starts.
    #[test]
    fn counts_overlapping_notes() {
        let most = |text: &str, ring| {
            most_at_once(&Pattern::try_from(text.to_string()).unwrap(), ring).unwrap()
        };
        assert_eq!(most("1 1 1 1", 0.0), 1);
        assert_eq!(most("1 1 1 1", 1.1), 6);
        assert_eq!(most("<[1,3,5] _>", 1.0), 6);
    }

    /// Left stays left when the sound begins with a gap or a block comes late, and used blocks
    /// come back.
    #[test]
    fn playback_keeps_the_sides() {
        let (blocks, ready) = sync_channel(2);
        let (used, spent) = sync_channel(2);
        let mut playback = Playback::new(ready, used, NonZero::new(RATE).unwrap());
        assert_eq!(playback.next(), Some(0.0));
        blocks.try_send(vec![1.0, 2.0]).unwrap();
        let heard: Vec<_> = playback.by_ref().take(5).collect();
        assert_eq!(heard, [0.0, 1.0, 2.0, 0.0, 0.0]);
        blocks.try_send(vec![3.0, 4.0]).unwrap();
        assert_eq!(playback.next(), Some(3.0));
        assert_eq!(spent.try_iter().count(), 2);
    }
}
