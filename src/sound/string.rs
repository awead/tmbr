//! Plucked string (Karplus-Strong): a burst that circles in a loop, once for each wave of the pitch.
//!
//! The loop loses a little each time around, more at high frequencies, so the sound starts bright
//! and gets mellower as it rings, as a real string does.

use super::{Options, additive::decay_rate, noise::Random};
use rodio::SampleRate;
use std::f64::consts::{PI, TAU};

/// Highest pitch. Far above it the loop would be too short to read between its samples.
const MAX_STRING_HZ: f64 = 5000.0;
/// Fewest samples in a wave, which limits the pitch at low sample rates.
const MIN_SAMPLES: f64 = 8.0;
/// Lowest and highest tone.
const TONES: (f64, f64) = (100.0, 20_000.0);
/// Seconds that an overtone at the frequency of the tone rings.
const TONE_SECS: f64 = 0.5;
/// How many samples of the loop are read for each one between them.
const TAPS: usize = 8;
/// About how often per second the noise in the burst changes, so that the device's rate doesn't
/// change how much of it can be heard.
const NOISE_RATE: f64 = 48_000.0;
/// How many sine waves a string is as much work as, rounded up from measurements on one Mac.
const SINES: usize = 3;
/// How many more it is while the pitch moves, measured in the same way.
const MOVING_SINES: usize = 2;

/// The string settings, the same for every pitch in the sound.
pub struct Strings {
    /// Share of the volume, above 0.
    pub share: f64,
    /// Exponential decay rate per second at all frequencies.
    decay_rate: f64,
    /// Overtones at this many Hz ring for [`TONE_SECS`], higher ones shorter.
    tone: f64,
}

/// One string that was plucked.
pub struct PluckedString {
    /// Loudest that a sample can be, on the left and the right.
    pub gains: [f64; 2],
    /// Samples in a wave of the pitch.
    wave: f64,
    /// Samples by which the low-pass filter delays the pitch, which the loop is shorter by.
    delay: f64,
    /// What is left of the sound after each time around.
    kept: f64,
    /// Share of its last output that the low-pass filter adds again.
    smooth: f64,
    /// Last output of the low-pass filter.
    smoothed: f64,
    /// The last samples, in a ring.
    ring: Vec<f64>,
    /// Where in the ring the next sample goes.
    next: usize,
    /// How much of each sample to read, for the place in `back`.
    taps: [f64; TAPS],
    /// How many samples ago the last one was read.
    back: f64,
    /// The multiple of the pitch at the last sample.
    pitch: f64,
    /// How far the burst has got, in waves. It ends at 1.
    plucked: f64,
    /// Samples until the noise in the burst changes.
    hold: u32,
    /// Samples between two changes.
    hold_for: u32,
    /// The last two random numbers, whose difference is the noise in the burst.
    noise: [f64; 2],
    /// Where the noise comes from. Tests set it to get the same pluck again.
    pub random: Random,
    /// Highest sample so far, but at least 1.
    excess: f64,
}

impl Strings {
    /// Reads the settings from the merged options. A share of 0 means no strings.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if one of them is out of range.
    pub fn new(options: &Options) -> Result<Option<Self>, String> {
        let share = options.string.unwrap_or(0.0);
        let tone = options.string_tone.unwrap_or(4000.0);
        if !(0.0..=1.0).contains(&share) {
            return Err("string must be between 0.0 and 1.0".into());
        }
        if !(TONES.0..=TONES.1).contains(&tone) {
            let (lowest, highest) = TONES;
            return Err(format!("string-tone must be from {lowest} to {highest} Hz"));
        }
        Ok((share > 0.0).then(|| Self {
            share,
            decay_rate: decay_rate(options.decay.unwrap_or(0.0)),
            tone,
        }))
    }

    /// Returns the frequency limit in Hz for the pitches of strings.
    pub fn max_hz(rate: SampleRate) -> f64 {
        MAX_STRING_HZ.min(f64::from(rate.get()) / MIN_SAMPLES)
    }

    /// Plucks a string at a pitch in Hz. `lowest` is the lowest multiple of the pitch that it ever
    /// moves to, and `gains` are how loud it is on the left and the right.
    ///
    /// The low-pass filter has one pole, placed so that the tone fades as it should. It also delays
    /// the pitch, which would come out flat if the loop weren't shorter by as much.
    pub fn pluck(&self, hz: f64, lowest: f64, gains: [f64; 2], rate: SampleRate) -> PluckedString {
        let rate = f64::from(rate.get());
        let left_at_tone = (-2.0 * decay_rate(TONE_SECS) / hz).exp();
        let tone_angle = (TAU * self.tone / rate).min(PI);
        let b = (1.0 - left_at_tone * tone_angle.cos()) / (1.0 - left_at_tone);
        let smooth = b - (b * b - 1.0).sqrt();
        let angle = TAU * hz / rate;
        let lag = (smooth * angle.sin()).atan2(1.0 - smooth * angle.cos());
        PluckedString {
            gains,
            wave: rate / hz,
            delay: lag / angle,
            kept: (-self.decay_rate / hz).exp(),
            smooth,
            smoothed: 0.0,
            ring: vec![0.0; (rate / hz / lowest) as usize + TAPS],
            next: 0,
            taps: [0.0; TAPS],
            back: 0.0,
            pitch: 1.0,
            plucked: 0.0,
            hold: 0,
            hold_for: (rate / NOISE_RATE).round().max(1.0) as u32,
            noise: [0.0; 2],
            random: Random::new(),
            excess: 1.0,
        }
    }
}

/// Returns how much of each of [`TAPS`] samples to add up for the value at `place` after the first.
///
/// This is Lagrange interpolation. In the middle of the samples it never makes any frequency louder,
/// as `strings_cannot_build_up` checks, so the loop can't build up.
pub fn lagrange(place: f64) -> [f64; TAPS] {
    std::array::from_fn(|tap| {
        let others = (0..TAPS).filter(|&other| other != tap);
        others
            .map(|other| (place - other as f64) / (tap as f64 - other as f64))
            .product()
    })
}

impl PluckedString {
    /// Returns how many sine waves it is as much work as. `moving` is whether the pitch moves.
    pub fn sines(moving: bool) -> usize {
        SINES + MOVING_SINES * usize::from(moving)
    }

    /// Returns the next left and right sample, with the pitch at this multiple of what it was set to.
    ///
    /// While the pitch rises, the wave that is ending took longer than one at the new pitch, and the
    /// loop must be as long as that one. Otherwise each glide would leave the string out of step with
    /// the partials. A dark string far above its pitch would need a loop too short to read, so there it
    /// is a little flat.
    ///
    /// Reading between samples can raise a peak a little above the burst. As in the filters, the
    /// string is then turned down and stays down.
    pub fn sample(&mut self, pitch: f64) -> [f64; 2] {
        let wave = self.wave / pitch;
        let rise = (pitch - self.pitch) / pitch;
        self.pitch = pitch;
        let middle = (TAPS / 2) as f64;
        let back = (wave * (1.0 + wave * rise / 2.0) - self.delay)
            .clamp(middle, self.ring.len() as f64 - middle);
        if back != self.back {
            self.back = back;
            self.taps = lagrange((TAPS / 2 - 1) as f64 + back.fract());
        }
        let first = self.next + self.ring.len() + TAPS / 2 - 1 - back as usize;
        let read = self.taps.iter().enumerate().map(|(tap, share)| {
            let place = first - tap;
            let wrapped = if place >= self.ring.len() {
                place - self.ring.len()
            } else {
                place
            };
            share * self.ring[wrapped]
        });
        let looped = self.kept * read.sum::<f64>();
        self.smoothed = looped + self.smooth * (self.smoothed - looped);
        let sample = self.smoothed + self.burst(pitch);
        self.ring[self.next] = sample;
        self.next = (self.next + 1) % self.ring.len();
        self.excess = self.excess.max(sample.abs());
        self.gains.map(|gain| gain * sample / self.excess)
    }

    /// Returns the next sample of the burst, which is silent after one wave.
    ///
    /// Half of it is the wave of an ideal string, a falling line, where overtone n has 1/n of the
    /// level. The other half is noise, which makes each pluck a little different. It is mostly high,
    /// because low noise would change how loud the note is and leave an offset in the loop.
    fn burst(&mut self, pitch: f64) -> f64 {
        if self.plucked >= 1.0 {
            return 0.0;
        }
        if self.hold == 0 {
            self.hold = self.hold_for;
            self.noise = [self.noise[1], self.random.number()];
        }
        self.hold -= 1;
        let step = pitch / self.wave;
        let line = 1.0 - 2.0 * self.plucked - step;
        self.plucked += step;
        (line + (self.noise[1] - self.noise[0]) / 2.0) / 2.0
    }
}
