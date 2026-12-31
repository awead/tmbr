# tmbr

Plays one or more pitches, each with its harmonic overtone series, in stereo or mono.

Install it with Rust 1.88 or later. Linux also needs the ALSA headers, `libasound2-dev` on Debian and Ubuntu.

    cargo install --locked --git https://github.com/awead/tmbr

In a copy of this repository, `cargo install --locked --path .` installs that copy instead. Then play something:

    tmbr                                               # A440 with 8 overtones
    tmbr -p 220,277.18,329.63 -o 12 -d 4               # A major chord
    tmbr -p 440 --rolloff 2                            # overtones fade faster
    tmbr -p 220 --harmonics odd                        # hollow, clarinet-like
    tmbr -p 220 --levels 1,0.5,0.8,0.2                 # your own overtone mix
    tmbr -p 110 -o 20 --inharmonicity 0.0005           # stretched like a piano string
    tmbr -p 440 --ratios 0.5,1,1.2,1.5,2,3,4           # bell-like
    tmbr -p 220 -o 12 --decay 3 -d 3                   # rings out like a plucked string
    tmbr -p 196 --string 1 --decay 4 -d 4              # a plucked string, like a guitar
    tmbr -p 220 -o 20 --attack 0.5 --release 0.5 -d 3  # like a bowed string
    tmbr -p 220 -o 20 --sustain 0.3 -d 2               # strong start, then holds quieter
    tmbr -p 220 -o 0 --fm-ratio 1.4 --fm-depth 4 --fm-decay 6 --decay 6 -d 6  # FM bell
    tmbr -p 440 -o 12 --attack 0.2 --vibrato 25 -d 3   # like a violin with vibrato
    tmbr -p 50 -o 0 --pitch-start 30 --decay 0.4       # drum whose pitch drops
    tmbr -p 110 -o 60 --cutoff 800 --resonance 5       # filtered, like a classic synthesizer
    tmbr -p 55 -o 100 --cutoff 3000 --cutoff-end 150 --resonance 4 -d 1  # synth "wow"
    tmbr -p 55 -o 100 --cutoff 500 --cutoff-wobble 2 --resonance 4  # wobbling bass
    tmbr --noise 1 --low-cut 7000 --decay 0.15 -d 0.2  # hi-hat from noise
    tmbr -p 110,164.81,220 --drive 6 --cutoff 3500     # power chord through an overdriven amplifier
    tmbr -p 220,277.18,329.63 --pitch-spread 1         # notes spread from left to right
    tmbr -p 220 -o 20 --unison 5 --detune 12           # five copies, slightly out of tune, for a thick sound
    tmbr -p 220 -o 20 --mono                           # same sound left and right
    tmbr --config chord.toml --volume 0.5              # options override the file
    tmbr --sample-rate 96000                           # if your audio device supports it

See [Settings](docs/settings.md) for every option in detail and [Sounds](docs/sounds.md) for recipes: strings, bells, organs, drums, wind and more. [References](docs/references.md) lists the web sources behind them.

To play over a looping chord progression, use a [groove](docs/grooves.md): a file with a tempo, a key, chords and layers.

    tmbr groove grooves/night-drive.toml               # pad, bass and arpeggio, until Ctrl-C

To let an LLM play while you direct it, start a [live session](docs/playing.md) in a terminal window of its own, and tell the LLM to run `tmbr guide`. Every change lands on the bar, and the keyboard always has stop, undo and volume. A MIDI pedal can do the same. Grooves you like can be kept and loaded again.

    tmbr session                                       # space stops, u undoes, + and - set the volume
    tmbr edit 'key = "E minor"' --in 4                 # from anywhere else

Config file (every key is optional):

```toml
pitches = [220, 277.18, 329.63]  # Hz, all played at once
overtones = 12                   # per pitch
volume = 0.3                     # 0.0 to 1.0
duration = 4                     # seconds
rolloff = 1                      # harmonic n has amplitude 1/n^rolloff
harmonics = "all"                # all, odd or even; the fundamental always plays
inharmonicity = 0                # stretches overtones sharp; 0.0005 is roughly a piano
decay = 0                        # seconds for the fundamental to ring out; 0 is steady
attack = 0                       # seconds to swell up to full volume
release = 0                      # seconds to fade out at the end
fm-ratio = 1                     # FM modulator frequency, as a multiple of the pitch
fm-depth = 0                     # FM strength; 0 is off
fm-decay = 0                     # seconds for the FM to fade away; 0 is constant
cutoff = 0                       # Hz; filters out what is above it; 0 is no filter
resonance = 0.7                  # boost at the cutoff; 0.7 is none
cutoff-end = 300                 # Hz; with a cutoff above 0, the filter glides here from cutoff; leave out to hold it still
cutoff-time = 1                  # seconds the glide takes; leave out for the whole duration
mono = false                     # true plays the same sound left and right
pitch-spread = 0.5               # stereo distance between the notes of a chord, 0 to 1
overtone-spread = 0.5            # how far overtones move left and right, 0 to 1
```

To set each overtone's level yourself, use `levels` instead of `overtones` and `rolloff`:

```toml
levels = [1, 0.5, 0.8, 0.2]      # fundamental, then each overtone
```

Only the harmonics you list are played; use 0 to skip one. Levels are relative to each other; `volume` sets the overall loudness.

To place each partial yourself, as for a bell, use `ratios` instead of `overtones`, `harmonics` and `inharmonicity`:

```toml
ratios = [0.5, 1, 1.2, 1.5, 2, 2.5, 3, 4]       # multiples of the pitch; 1 is the pitch itself
levels = [0.6, 1, 0.8, 0.4, 0.9, 0.3, 0.3, 0.2]  # optional, one per ratio
```

Without `levels`, `rolloff` applies to the ratio: a partial at ratio r has amplitude 1/r^rolloff.

With `decay`, higher partials fade faster: one at n times the pitch rings for 1/n as long. `duration` still sets when the sound stops, so make it at least as long as `decay` to hear the whole ring.

## License

[MIT](LICENSE)
