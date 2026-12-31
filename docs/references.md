# References

The web pages behind the facts and formulas in `tmbr`, and where each is used. Every page was opened and checked against the code on 2026-12-29, unless it says otherwise. Many of these facts were first written from general knowledge, and checked against these pages later.

## Notation and music theory

| Source | What it supports | Used in |
|---|---|---|
| [TidalCycles: mini-notation](https://tidalcycles.org/docs/reference/mini_notation/) | What `~`, `_`, `[ ]`, `,` and `< >` mean | `src/arrangement/notation.rs`, [Grooves](grooves.md#patterns) |
| [Tidal's source code](https://github.com/tidalcycles/Tidal) | Details the page leaves out, such as `_` inside `< >` | `src/arrangement/notation.rs` |
| [Nashville Number System](https://en.wikipedia.org/wiki/Nashville_Number_System) | Writing chords as numbers. `tmbr` differs: it counts within the key you choose, also in minor, and the key sets the type of each chord that has none | [Grooves](grooves.md#patterns) |
| [Triads](https://en.wikipedia.org/wiki/Triad_(music)) | The semitones of major, minor, diminished and augmented chords. Opened on 2026-12-31 | `CHORDS` in `src/arrangement/music.rs`, [Grooves](grooves.md#chords) |
| [Seventh chords](https://en.wikipedia.org/wiki/Seventh_chord) | The intervals of the six seventh chords. Only those of the dominant seventh are given in semitones; the others are converted. Opened on 2026-12-31 | `CHORDS` in `src/arrangement/music.rs`, [Grooves](grooves.md#chords) |
| [Ninth chords](https://en.wikipedia.org/wiki/Ninth_chord) | The notes of the three ninth chords, converted to semitones. Opened on 2026-12-31 | `CHORDS` in `src/arrangement/music.rs`, [Grooves](grooves.md#chords) |
| [Eleventh chords](https://en.wikipedia.org/wiki/Eleventh_chord) | The notes of the three eleventh chords, converted to semitones, and leaving out a major third because it clashes with the 11th. Opened on 2026-12-31 | `CHORDS` in `src/arrangement/music.rs`, [Grooves](grooves.md#chords) |
| [Thirteenth chords](https://en.wikipedia.org/wiki/Thirteenth_(interval)) | The notes of the major chord, with its raised 11th, and of the dominant one, converted to semitones, and leaving out the fifth and the 11th. Opened on 2026-12-31 | `CHORDS` in `src/arrangement/music.rs`, [Grooves](grooves.md#chords) |
| [Added tone chords](https://en.wikipedia.org/wiki/Added_tone_chord) | An added ninth is a major ninth on a major or minor chord, without a seventh, and an added thirteenth comes without the notes between. Opened on 2026-12-31 | `ADDED` in `src/arrangement/music.rs`, [Grooves](grooves.md#chords) |
| [Altered chords](https://en.wikipedia.org/wiki/Altered_chord) | Flat and sharp ninths on dominant chords, and the sharp eleventh and flat thirteenth of the altered scale. Opened on 2026-12-31 | `ADDED` in `src/arrangement/music.rs`, [Grooves](grooves.md#chords) |
| [Suspended chords](https://en.wikipedia.org/wiki/Suspended_chord) | A major second or a perfect fourth in place of the third. Opened on 2026-12-31 | `CHORDS` in `src/arrangement/music.rs`, [Grooves](grooves.md#chords) |
| [Voice leading](https://en.wikipedia.org/wiki/Voice_leading) | Each voice moves the shortest distance possible, and keeps notes that two chords share. Opened on 2026-12-31 | `Voices::lead` in `src/arrangement/music.rs`, [Grooves](grooves.md#voice-leading) |
| [Modes](https://en.wikipedia.org/wiki/Mode_(music)) | The steps of the seven modes | `MODES` in `src/arrangement/music.rs` |
| [Five-limit tuning](https://en.wikipedia.org/wiki/Five-limit_tuning) | The twelve pure ratios: the page's asymmetric scale | `PURE` in `src/arrangement/music.rs` |
| [Note names and frequencies](https://newt.phys.unsw.edu.au/jw/notes.html) | A = 440 Hz and twelve equal semitones | `Step::hz` in `src/arrangement/music.rs` |

## Strings, bells, bars and drums

| Source | What it supports | Used in |
|---|---|---|
| [Inharmonicity](https://en.wikipedia.org/wiki/Inharmonicity) | The stiff string formula. `tmbr` scales it so the fundamental stays on pitch | `stretch` in `src/sound/additive.rs` |
| [Entropy-based tuning of musical instruments](https://arxiv.org/pdf/1203.5101) | Piano strings start at an inharmonicity of about 0.0002 in the bass and rise from there | `inharmonicity` in [Settings](settings.md#inharmonicity) |
| [Strike tone](https://en.wikipedia.org/wiki/Strike_tone) | The church bell's ratios from 0.5 to 4 | [Sounds](sounds.md#bells-bars-and-drums) |
| [Marimbas and xylophones](https://euphonics.org/3-3-marimbas-and-xylophones/) | A plain bar's second partial at 2.76. The others, 5.4 and 8.93, are calculated from the equation for a free bar | [Sounds](sounds.md#bells-bars-and-drums) |
| [The structure of the marimba](https://www.yamaha.com/en/musical_instrument_guide/marimba/mechanism/mechanism003.html) | Marimba bars tuned to 1, 4 and 10 | [Sounds](sounds.md#bells-bars-and-drums) |
| [Vibrational modes of a circular membrane](https://www.acs.psu.edu/drussell/Demos/MembraneCircle/Circle.html) | The drum's ratios, except 2.65, which is calculated from the same equation | [Sounds](sounds.md#bells-bars-and-drums) |
| [Residue](https://www.sfu.ca/sonic-studio-webdav/cmns/Handbook5/handbook/Residue.html) | Hearing a fundamental that isn't there | [Sounds](sounds.md#experiments) |

## Synthesis

| Source | What it supports | Used in |
|---|---|---|
| [Bessel functions and sideband strength](https://cmtext.com/synthesis/chapter4_fm5.php) | How loud FM's sidebands are | `src/sound/fm.rs` |
| [FM tutorial](https://www.sfu.ca/sonic-studio-webdav/cmns/Handbook5/handbook/fmtut.html) | A modulator at a whole multiple of the pitch sounds harmonic | `fm-ratio` in [Settings](settings.md#fm-ratio) |
| [DLMF 10.14](https://dlmf.nist.gov/10.14) and [5.6](https://dlmf.nist.gov/5.6) | The limits on Bessel functions and factorials that keep FM from aliasing | `max_depth` in `src/sound/fm.rs` |
| [Andrew Simper's paper on the state variable filter (PDF)](https://cytomic.com/files/dsp/SvfLinearTrapOptimised2.pdf) | The structure of the low-pass, band-pass and high-pass filter, and damping as 1 / resonance | `src/sound/subtractive.rs` |
| [Simper's post to the music-dsp list](https://mail-archive.com/music-dsp@music.columbia.edu/msg02431.html) | The filter's cutoff formula, tan(π × cutoff / sample rate) | `Filter::step` in `src/sound/subtractive.rs` |
| [SplitMix64](https://prng.di.unimi.it/splitmix64.c) | The random numbers for noise and plucked strings. The code is in the public domain | `Random::number` in `src/sound/noise.rs` |
| [Karplus-Strong string synthesis](https://en.wikipedia.org/wiki/Karplus%E2%80%93Strong_string_synthesis) | A plucked string as a burst that circles in a loop one wave long, through a low-pass filter whose gain stays below 1. The burst can be noise or one wave of a sawtooth. Opened on 2026-12-30 | `src/sound/string.rs`, `string` in [Settings](settings.md#string) |
| [Lagrange frequency response magnitude](https://ccrma.stanford.edu/~jos/pasp/Lagrange_Frequency_Response_Magnitude.html) | Lagrange interpolation makes no frequency louder when it reads within half a sample of the middle of its samples. The page has no proof for the length used here, only numerical examples, so a test tries it out. Opened on 2026-12-30 | `lagrange` in `src/sound/string.rs` |
| [Loudness concepts and panning laws](https://www.cs.cmu.edu/~music/icm-online/readings/panlaws/) | Equal loudness wherever a sound is placed | `gains` in `src/sound/stereo.rs` |

## MIDI

| Page | What it supports | Used in |
|---|---|---|
| [Summary of MIDI 1.0 messages](https://midi.org/summary-of-midi-1-0-messages) | The first byte of a note, control change and program change | `Message::read` in `src/session/midi.rs` |
| [MIDI 1.0 control change messages](https://midi.org/midi-1-0-control-change-messages) | A pedal is on from a value of 64. Controls 64 and 11 are the sustain and expression pedals | `src/session/midi.rs`, [Playing](playing.md#pedals) |

## Libraries

[clap](https://docs.rs/clap/), [rodio](https://docs.rs/rodio/), [cpal](https://docs.rs/cpal/), [serde](https://serde.rs/), [serde_json](https://docs.rs/serde_json/), [toml](https://docs.rs/toml/), [midir](https://docs.rs/midir/) and, on macOS, [core-foundation](https://docs.rs/core-foundation/). Their versions are in `Cargo.toml` and `Cargo.lock`, and were checked on [crates.io](https://crates.io/).

## Without a source

- **Recipes and built-in sounds:** apart from the ratios above, their settings are guesses at what sounds right, not measurements of instruments.
- **Defaults and limits:** choices made for `tmbr`, such as the stereo spread of 0.5. The limit of 1000 sine waves, counting an FM partial as three, a filter as three and its wobble as two more, drive as 32, and vibrato, tremolo and a pitch glide together as three, come from measuring one Mac.
- **The session's window:** the `stty` options and the codes that clear the terminal are from general knowledge, and were tried on macOS.
- **Chords:** the notes of `min13`, and which types suit `add11`, `add#11` on a major seventh and `add13`, are general knowledge. That a flat 11th is a major third, a sharp 13th a minor seventh and a 13th a sixth, apart from the octave, is calculated. That `chord` plays at most five notes, which of them in `min11` and `min13`, and that it keeps the ninth of a thirteenth are choices made for `tmbr`. That the steps between the notes of a chord stay in the key is a choice made for `tmbr`.
- **Voice leading:** the reach of seven semitones, the cost of two voices on the same pitch, and beginning again after 64 bars are choices made for `tmbr`. That a bass sounds better on the root is general knowledge.
- **Accents:** that 0.9 is less than 1 dB quieter than 1 is calculated. That a drum sounds brighter when it is hit harder is general knowledge.
- **Swing:** how long the notes of a pair are, such as twice as long at 0.67, is calculated. Which values and grids suit which music is general knowledge.
- **MIDI:** a note with a velocity of 0 counts as released is general knowledge. That macOS needs a run loop to find pedals plugged in later was measured.
- **Vibrato and tremolo:** which depths and rates sound natural is from general knowledge.
- **Unison:** how often copies pulse, how loud they are on average, and that no overtone starts silent with the points in `STARTS` in `src/sound/unison.rs` are calculated. What the numbers of copies and the amounts of detuning sound like, and that a 12-string guitar has its top two pairs in unison and the others an octave apart, are from general knowledge.
- **Filter:** how much a band leaves at each frequency is calculated from the filter's formula. That a voice on the telephone or a small radio has only a band of frequencies, that a vowel has several resonances, and which wobbles suit which sounds are from general knowledge.
- **Drive:** the harmonics it adds to a sine and how much the average level rises are calculated from its curve, *x* / √(1 + *x*²), which was chosen for `tmbr`. How far the false tones stay below the note is measured, for a sine and for overtones also in a test. That it resembles a tube amplifier, which amounts sound warm, gritty or like fuzz, and that fifths and octaves suit it better than thirds, are from general knowledge.
- **Plucked string:** how long the overtones ring is calculated from the loop's losses. That time goes with the square of the frequency, and that the tone rings for half a second, were chosen for `tmbr`. How well it stays in tune is measured, and so is its cost of three sine waves, or five while the pitch moves, on one Mac. That an ideal string has overtone *n* at 1/*n*, and which values sound like nylon, a guitar or metal, are from general knowledge.
- **Sustain:** that synthesizers usually call the fall "decay" and the held level "sustain" is from general knowledge.
- **Common conventions**, not looked up: hearing starts at about 20 Hz, and a sound has died away at -60 dB.
