//! Subtractive synthesis: a low-pass filter takes the high frequencies out of the finished wave.
//!
//! The filter works on samples, not on partials, so it treats every kind of input wave alike,
//! including the sidebands from FM.

use crate::{Args, MIN_HZ, max_hz};
use rodio::SampleRate;
use std::f64::consts::PI;

/// A resonant low-pass filter of 12 dB per octave, and the state it keeps between samples.
///
/// This is a state variable filter: two integrators in a loop, solved with the trapezoidal rule.
/// It is stable at every cutoff below half the sample rate, whatever the resonance.
pub struct Filter {
    /// How far each integrator moves per sample; sets the cutoff.
    step: f64,
    /// How strongly the loop is damped: 1 / resonance.
    damping: f64,
    /// Memory of the two integrators.
    state: [f64; 2],
    /// Loudest that the output may be.
    volume: f64,
    /// Highest output so far as a multiple of the volume, but at least 1.
    excess: f64,
}

impl Filter {
    /// Reads the settings from the merged options. Without a cutoff there is no filter.
    ///
    /// # Errors
    ///
    /// Returns a message for the user if one of them is out of range.
    pub fn new(args: &Args, volume: f64, rate: SampleRate) -> Result<Option<Self>, String> {
        let resonance = args.resonance.unwrap_or(0.7);
        let max_hz = max_hz(rate);
        if !(resonance.is_finite() && resonance > 0.0) {
            return Err("resonance must be greater than 0".into());
        }
        let Some(cutoff) = args.cutoff else {
            return Ok(None);
        };
        if !(cutoff >= MIN_HZ && cutoff < max_hz) {
            return Err(format!("cutoff must be from {MIN_HZ} to below {max_hz} Hz"));
        }
        Ok(Some(Self {
            step: (PI * cutoff / f64::from(rate.get())).tan(),
            damping: 1.0 / resonance,
            state: [0.0; 2],
            volume,
            excess: 1.0,
        }))
    }

    /// Filters the next sample.
    ///
    /// Resonance can raise the wave above the volume. If it does, the output is turned down to fit
    /// and stays down, so it can't clip and doesn't pump. A volume of 0 makes the division NaN,
    /// which `max` ignores.
    pub fn apply(&mut self, input: f64) -> f64 {
        let [band_state, low_state] = self.state;
        let band = (band_state + self.step * (input - low_state))
            / (1.0 + self.step * (self.step + self.damping));
        let low = low_state + self.step * band;
        self.state = [2.0 * band - band_state, 2.0 * low - low_state];

        self.excess = self.excess.max(low.abs() / self.volume);
        low / self.excess
    }
}
