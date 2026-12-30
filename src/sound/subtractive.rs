//! Subtractive synthesis: filters take the high or low frequencies out of the finished wave.
//!
//! The filter works on samples, not on partials, so it treats every kind of input wave alike,
//! including the sidebands from FM.

use super::{MIN_HZ, Options, max_hz};
use clap::ValueEnum;
use rodio::SampleRate;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// What a filter keeps: what is below the cutoff, around it or above it. `High` is not for the user,
/// who has `low-cut` for it.
///
/// The variants have no documentation of their own because clap would print it in `--help`.
#[derive(Clone, Copy, ValueEnum, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CutoffType {
    Low,
    Band,
    #[value(skip)]
    #[serde(skip)]
    High,
}

/// A resonant filter, low-pass, band-pass or high-pass, and the state it keeps between samples. It
/// removes 12 dB per octave, or 6 on each side of a band.
///
/// This is a state variable filter: two integrators in a loop, solved with the trapezoidal rule.
/// It is stable at every cutoff below half the sample rate, whatever the resonance.
pub struct Filter {
    /// Which frequencies it keeps.
    keeps: CutoffType,
    /// Cutoff in Hz at the start.
    cutoff: f64,
    /// Cutoff at the end of the glide as a multiple of the one at the start; 1 holds it still.
    glide: f64,
    /// Length of the glide in seconds.
    glide_secs: f64,
    /// How far the cutoff sweeps up and down, in octaves; 0 turns it off.
    wobble: f64,
    /// Sweeps per second.
    wobble_rate: f64,
    /// Samples per second.
    rate: f64,
    /// How strongly the loop is damped: 1 / resonance.
    damping: f64,
    /// Memory of the two integrators, for the left and the right channel.
    state: [[f64; 2]; 2],
    /// Loudest that the output may be.
    volume: f64,
    /// Highest output so far as a multiple of the volume, but at least 1.
    excess: f64,
}

impl Filter {
    /// Reads the low-pass or band-pass filter from the merged options. A cutoff of 0 means no filter.
    ///
    /// The cutoff glides for the whole `duration` unless the options give a time.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if one of them is out of range.
    pub fn new(
        options: &Options,
        volume: f64,
        duration: f64,
        rate: SampleRate,
    ) -> Result<Option<Self>, String> {
        let resonance = options.resonance.unwrap_or(0.7);
        let glide_secs = options.cutoff_time.unwrap_or(duration);
        let max_hz = max_hz(rate);
        if !(resonance.is_finite() && resonance > 0.0) {
            return Err("resonance must be greater than 0".into());
        }
        if options.cutoff_time.is_some() && !(glide_secs.is_finite() && glide_secs > 0.0) {
            return Err("cutoff-time must be greater than 0".into());
        }
        let cutoff = options.cutoff.unwrap_or(0.0);
        let end = options.cutoff_end.unwrap_or(cutoff);
        let in_range = |hz: f64| hz >= MIN_HZ && hz < max_hz;
        if cutoff != 0.0 && !in_range(cutoff) {
            return Err(format!(
                "cutoff must be 0 for no filter, or from {MIN_HZ} to below {max_hz} Hz"
            ));
        }
        if options.cutoff_end.is_some() && !in_range(end) {
            return Err(format!(
                "cutoff-end must be from {MIN_HZ} to below {max_hz} Hz"
            ));
        }
        let wobble = options.cutoff_wobble.unwrap_or(0.0);
        let wobble_rate = options.wobble_rate.unwrap_or(1.0);
        if !(wobble.is_finite() && wobble >= 0.0) {
            return Err("cutoff-wobble must be 0 or greater".into());
        }
        if !(wobble_rate > 0.0 && wobble_rate <= MIN_HZ) {
            return Err(format!("wobble-rate must be above 0, up to {MIN_HZ} Hz"));
        }
        if cutoff == 0.0 {
            return Ok(None);
        }
        let (lowest, highest) = (
            cutoff.min(end) * (-wobble).exp2(),
            cutoff.max(end) * wobble.exp2(),
        );
        if !(in_range(lowest) && in_range(highest)) {
            return Err(format!(
                "cutoff-wobble moves the cutoff from {lowest:.1} to {highest:.1} Hz, but it must \
                 stay from {MIN_HZ} to below {max_hz} Hz"
            ));
        }
        Ok(Some(Self {
            keeps: options.cutoff_type.unwrap_or(CutoffType::Low),
            cutoff,
            glide: end / cutoff,
            glide_secs,
            wobble,
            wobble_rate,
            rate: f64::from(rate.get()),
            damping: 1.0 / resonance,
            state: [[0.0; 2]; 2],
            volume,
            excess: 1.0,
        }))
    }

    /// Reads the high-pass filter from the merged options. It has no resonance and never glides, and
    /// a low-cut of 0 means no filter.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if the frequency is out of range.
    pub fn low_cut(
        options: &Options,
        volume: f64,
        rate: SampleRate,
    ) -> Result<Option<Self>, String> {
        let options = Options {
            cutoff: options.low_cut,
            ..Options::default()
        };
        let filter = Self::new(&options, volume, 1.0, rate);
        let filter = filter.map_err(|e| e.replace("cutoff", "low-cut"))?;
        Ok(filter.map(|filter| Self {
            keeps: CutoffType::High,
            ..filter
        }))
    }

    /// Returns whether the cutoff sweeps up and down.
    pub fn wobbles(&self) -> bool {
        self.wobble != 0.0
    }

    /// Returns how far each integrator moves in the sample at `secs`, which sets the cutoff.
    ///
    /// The cutoff glides by equal musical intervals in equal times, then holds. The wobble comes on
    /// top, going up first. Without it this skips the sine, so other filters cost no more.
    fn step(&self, secs: f64) -> f64 {
        let mut hz = self.cutoff * self.glide.powf((secs / self.glide_secs).min(1.0));
        if self.wobbles() {
            hz *= (self.wobble * (TAU * self.wobble_rate * secs).sin()).exp2();
        }
        (PI * hz / self.rate).tan()
    }

    /// Filters the next left and right sample, the ones at `secs`.
    ///
    /// Resonance can raise the wave above the volume. If it does, the output is turned down to fit
    /// and stays down, so it can't clip and doesn't pump. Both channels are turned down
    /// together, so the sound doesn't move sideways. A volume of 0 makes the division NaN, which
    /// `max` ignores.
    pub fn apply(&mut self, mut wave: [f64; 2], secs: f64) -> [f64; 2] {
        let step = self.step(secs);
        for (sample, state) in wave.iter_mut().zip(&mut self.state) {
            let [band_state, low_state] = *state;
            let band =
                (band_state + step * (*sample - low_state)) / (1.0 + step * (step + self.damping));
            let low = low_state + step * band;
            *state = [2.0 * band - band_state, 2.0 * low - low_state];

            *sample = match self.keeps {
                CutoffType::Low => low,
                CutoffType::Band => self.damping * band,
                CutoffType::High => *sample - self.damping * band - low,
            };
            self.excess = self.excess.max(sample.abs() / self.volume);
        }
        wave.map(|sample| sample / self.excess)
    }
}
