//! Drive: turns the wave up into a soft curve that rounds off its peaks, which adds overtones.
//!
//! Many of those are above half the sample rate and would alias. The curve therefore works at a
//! higher rate, and on the average between neighboring samples instead of on each one.

use super::Options;
use rodio::SampleRate;
use std::f64::consts::PI;

/// Most drive. Beyond it little changes but the false tones, which stay about 60 dB below a
/// pitch of 5000 Hz up to here, except with much FM.
const MAX_DRIVE: f64 = 20.0;
/// Samples per second that the curve works at, or a little less if that is no multiple of the rate.
const CURVE_RATE: f64 = 192_000.0;
/// Samples at the device's rate that the filter between the two rates reaches over.
const REACH: usize = 24;
/// Highest partial that may go into the drive, as a share of the device's rate. The filter doesn't
/// fully remove the mirror image of anything higher, and the curve would mix the two.
pub const MAX_SHARE: f64 = 0.43;
/// How many sine waves the drive is as much work as, for each time the device's rate goes into the
/// curve's: rounded up from measurements at 48000 Hz on one Mac.
const SINES: usize = 8;
/// Shape of that filter's window: a compromise between a steep edge and how much gets past it.
const WINDOW: f64 = 5.0;

/// The memory of one channel.
struct Channel {
    /// The last samples at the device's rate, the newest first.
    input: Vec<f64>,
    /// The last samples from the curve, the newest first.
    output: Vec<f64>,
    /// The last sample that went into the curve, and the root that the curve took of it.
    last: (f64, f64),
}

/// The overdrive, and the state it keeps between samples.
pub struct Drive {
    /// How far the wave is turned up.
    gain: f64,
    /// Loudest that a sample can be.
    volume: f64,
    /// How many times the device's rate the curve works at.
    factor: usize,
    /// The low-pass filter between the two rates, empty if they are the same.
    kernel: Vec<f64>,
    /// The parts of the filter that give each sample for the curve, from the device's samples.
    phases: Vec<Vec<f64>>,
    /// The left and the right channel.
    channels: [Channel; 2],
    /// Highest output so far as a multiple of the volume, but at least 1.
    excess: f64,
}

/// Returns the modified Bessel function I0, which the Kaiser window is made of.
fn bessel(x: f64) -> f64 {
    let terms = (1..30).scan(1.0, |term, k| {
        *term *= (x / 2.0 / f64::from(k)).powi(2);
        Some(*term)
    });
    1.0 + terms.sum::<f64>()
}

/// Returns a low-pass filter for `factor` times the rate, which ends at half the rate itself: a sinc
/// function in a Kaiser window, whose values add up to 1.
fn kernel(factor: usize) -> Vec<f64> {
    let middle = (REACH * factor) as f64 / 2.0;
    let values = (0..=REACH * factor).map(|i| {
        let from_middle = i as f64 - middle;
        let angle = PI * from_middle / factor as f64;
        let sinc = if angle == 0.0 {
            1.0
        } else {
            angle.sin() / angle
        };
        let edge = 1.0 - (from_middle / middle).powi(2);
        sinc * bessel(WINDOW * edge.sqrt())
    });
    let sum: f64 = values.clone().sum();
    values.map(|value| value / sum).collect()
}

/// Returns the sum of the products of two series. It adds up four sums side by side, which lets the
/// processor do them at once.
fn dot(a: &[f64], b: &[f64]) -> f64 {
    let ((a, a_rest), (b, b_rest)) = (a.as_chunks::<4>(), b.as_chunks::<4>());
    let mut sums = [0.0; 4];
    for (a, b) in a.iter().zip(b) {
        for i in 0..4 {
            sums[i] += a[i] * b[i];
        }
    }
    let rest = a_rest.iter().zip(b_rest).map(|(a, b)| a * b);
    sums.iter().sum::<f64>() + rest.sum::<f64>()
}

impl Drive {
    /// Reads the settings from the merged options. A drive of 0 means none.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if it is out of range.
    pub fn new(options: &Options, volume: f64, rate: SampleRate) -> Result<Option<Self>, String> {
        let gain = options.drive.unwrap_or(0.0);
        if !(0.0..=MAX_DRIVE).contains(&gain) {
            return Err(format!("drive must be between 0 and {MAX_DRIVE}"));
        }
        if gain == 0.0 || volume == 0.0 {
            return Ok(None);
        }
        let factor = (CURVE_RATE / f64::from(rate.get())).round().max(1.0) as usize;
        let kernel = if factor > 1 {
            kernel(factor)
        } else {
            Vec::new()
        };
        let channel = || Channel {
            input: vec![0.0; REACH + 1],
            output: vec![0.0; kernel.len()],
            last: (0.0, 1.0),
        };
        Ok(Some(Self {
            gain,
            volume,
            factor,
            channels: [channel(), channel()],
            phases: (0..factor)
                .map(|phase| {
                    let values = kernel.iter().skip(phase).step_by(factor);
                    values.map(|value| value * factor as f64).collect()
                })
                .collect(),
            kernel,
            excess: 1.0,
        }))
    }

    /// Returns how many sine waves it is as much work as.
    pub fn sines(&self) -> usize {
        SINES * self.factor
    }

    /// Returns the next left and right sample, half a millisecond late at 48000 Hz and
    /// less at higher rates.
    ///
    /// The filter can raise the peaks a little above the volume. As in the other filters, both
    /// channels are then turned down together and stay down.
    pub fn apply(&mut self, wave: [f64; 2]) -> [f64; 2] {
        let mut driven = [0.0; 2];
        for ((sample, channel), driven) in wave.iter().zip(&mut self.channels).zip(&mut driven) {
            let sample = sample / self.volume;
            if self.factor == 1 {
                *driven = channel.curve(sample, self.gain);
            } else {
                channel.input.rotate_right(1);
                channel.input[0] = sample;
                channel.output.rotate_right(self.factor);
                for (phase, kernel) in self.phases.iter().enumerate() {
                    let between = dot(kernel, &channel.input);
                    channel.output[self.factor - 1 - phase] = channel.curve(between, self.gain);
                }
                *driven = dot(&self.kernel, &channel.output);
            }
            self.excess = self.excess.max(driven.abs());
        }
        driven.map(|sample| sample * self.volume / self.excess)
    }
}

impl Channel {
    /// Puts a sample through the curve x / sqrt(1 + x^2), scaled so that 1 stays 1.
    ///
    /// It returns the average of the curve on the way from the last sample to this one, which has far
    /// less above half the rate than the curve at each sample. The average is the difference of the
    /// integral, sqrt(1 + x^2), over the distance, and this is that without a division by 0.
    fn curve(&mut self, sample: f64, gain: f64) -> f64 {
        let x = gain * sample;
        let root = (1.0 + x * x).sqrt();
        let (last, last_root) = std::mem::replace(&mut self.last, (x, root));
        (x + last) / (root + last_root) * (1.0 + gain * gain).sqrt() / gain
    }
}
