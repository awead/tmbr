# Settings

Every setting works as a command line option and as a key in a TOML config file, using the long name, except [`sample-rate`](#sample-rate) and [`config`](#config-file), which only work on the command line. All are optional. For complete recipes, see [Sounds](sounds.md).

| Setting | Short | Default | Controls |
|---|---|---|---|
| [`pitches`](#pitches) | `-p` | 440 | Which notes play |
| [`duration`](#duration) | `-d` | 2 | How long the sound lasts |
| [`volume`](#volume) | `-v` | 0.3 | Overall loudness |
| [`overtones`](#overtones) | `-o` | 8 | How many overtones each pitch has |
| [`rolloff`](#rolloff) | `-r` | 1 | How much quieter higher overtones are |
| [`harmonics`](#harmonics) | | all | All, odd or even harmonics |
| [`levels`](#levels) | `-l` | | Your own level for each overtone |
| [`inharmonicity`](#inharmonicity) | `-i` | 0 | Stretches overtones sharp |
| [`ratios`](#ratios) | | | Your own frequency for each overtone |
| [`unison`](#unison) | | 1 | How many copies of each pitch play |
| [`detune`](#detune) | | 10 | How far out of tune the copies are |
| [`decay`](#decay) | | 0 | How the sound rings out |
| [`attack`](#attack) | `-a` | 0 | How slowly the sound swells in |
| [`sustain`](#sustain) | | 1 | The level the sound falls to and holds |
| [`sustain-time`](#sustain-time) | | 0.2 | How long that fall takes |
| [`release`](#release) | | 0 | How slowly the sound fades out |
| [`fm-ratio`](#fm-ratio) | | 1 | Which overtones FM adds |
| [`fm-depth`](#fm-depth) | | 0 | How strong the FM is |
| [`fm-decay`](#fm-decay) | | 0 | How the FM fades away |
| [`vibrato`](#vibrato) | | 0 | How far the pitch swings |
| [`vibrato-rate`](#vibrato-rate) | | 5 | How fast the pitch swings |
| [`tremolo`](#tremolo) | | 0 | How far the loudness swings |
| [`tremolo-rate`](#tremolo-rate) | | 5 | How fast the loudness swings |
| [`pitch-start`](#pitch-start) | | 0 | Where the pitch glides from |
| [`pitch-time`](#pitch-time) | | 0.1 | How long that glide takes |
| [`noise`](#noise) | | 0 | How much of the sound is hiss |
| [`string`](#string) | | 0 | How much of the sound is a plucked string |
| [`string-tone`](#string-tone) | | 4000 | How bright the string rings |
| [`drive`](#drive) | | 0 | How far the sound is overdriven |
| [`low-cut`](#low-cut) | | 0 | Filters out low frequencies |
| [`cutoff`](#cutoff) | | 0 | Filters out high frequencies |
| [`cutoff-type`](#cutoff-type) | | low | Whether the cutoff also filters out low frequencies |
| [`resonance`](#resonance) | | 0.7 | How much the filter boosts its cutoff, or how narrow a band is |
| [`cutoff-end`](#cutoff-end) | | | Where the filter glides to |
| [`cutoff-time`](#cutoff-time) | | `duration` | How long the glide takes |
| [`cutoff-wobble`](#cutoff-wobble) | | 0 | How far the filter sweeps up and down |
| [`wobble-rate`](#wobble-rate) | | 1 | How fast the filter sweeps |
| [`mono`](#mono) | | false | Same sound left and right |
| [`pitch-spread`](#pitch-spread) | | 0.5 | How far apart the notes of a chord are |
| [`overtone-spread`](#overtone-spread) | | 0.5 | How far overtones are moved left and right |
| [`unison-spread`](#unison-spread) | | 0 | How far apart the copies of a pitch are |
| [`sample-rate`](#sample-rate) | | the device's | How many samples per second the audio device plays (command line only) |
| [`config`](#config-file) | `-c` | | Config file to read (command line only) |

A few terms:

- **Fundamental:** the pitch you ask for.
- **Harmonic:** a whole multiple of the fundamental. Harmonic 1 is the fundamental, harmonic 2 is an octave up.
- **Overtone:** anything above the fundamental. The first overtone is harmonic 2.
- **Partial:** any single frequency in the sound, whether or not it is a whole multiple.

## pitches

The fundamentals in Hz, comma separated. They all play at once, and every other setting applies to each of them.

    tmbr -p 440                      # one note, A4
    tmbr -p 261.63,329.63,392        # C major chord
    tmbr -p 220,222 --mono           # slightly out of tune, so it pulses twice a second

To make every note thicker with copies that are slightly out of tune, use [`unison`](#unison).

In stereo they are placed from left to right in the order you give them: see [`pitch-spread`](#pitch-spread).

Each must be at least 20 Hz and below 24000 Hz, or below half your audio device's sample rate if that is lower (22050 Hz on a 44100 Hz device). With [`string`](#string), each must be below 5000 Hz, or below an eighth of the sample rate if that is lower. [`vibrato`](#vibrato), [`pitch-start`](#pitch-start) and [`detune`](#detune) lower that limit. Notes from middle C up:

| C4 | D4 | E4 | F4 | G4 | A4 | B4 | C5 |
|---|---|---|---|---|---|---|---|
| 261.63 | 293.66 | 329.63 | 349.23 | 392.00 | 440.00 | 493.88 | 523.25 |

Double a value to go up an octave, halve it to go down. Multiply by 1.05946 to go up a semitone.

## duration

Length in seconds, above 0. Fractions are fine.

    tmbr -d 0.25

The sound always stops here, even if [`decay`](#decay) has not finished. A 10 ms fade at each end prevents clicks; sounds under 40 ms use a shorter one. For a slower start or end, use [`attack`](#attack) and [`release`](#release).

If the audio device is lost while playing and there is no other to switch to, `tmbr` stops with an error and exit status 1.

## volume

Peak level from 0 (silent) to 1 (the loudest possible without distortion).

    tmbr -v 0.1

This caps the whole mix, in the left and the right channel alike. Adding pitches, overtones or [`unison`](#unison) copies never distorts, but each one gets quieter to make room, so a rich sound can seem quieter than a plain one at the same volume. [`drive`](#drive) distorts on purpose, and makes the sound louder without going above this level.

## overtones

How many overtones play above each fundamental. More of them sound brighter and buzzier.

    tmbr -p 220 -o 0                 # pure sine wave
    tmbr -p 220 -o 3                 # soft and round
    tmbr -p 220 -o 40                # bright and buzzy

The fundamental is not counted, so 8 overtones means harmonics 1 to 9. Partials at or above the same upper limit as [`pitches`](#pitches) are inaudible and are dropped without a message.

Avoid more than about 1000 overtones in total, counting those of every pitch and of every [`unison`](#unison) copy: 3 pitches with 30 overtones and 7 copies have 630. The sound can stutter if the computer can't keep up, especially with FM or on an audio device with a high sample rate.

Cannot be combined with [`levels`](#levels) or [`ratios`](#ratios), which set the count themselves. It doesn't change a [`string`](#string), which has its own overtones.

## rolloff

How quickly overtones get quieter as they go up. Harmonic *n* has amplitude 1/*n*^rolloff.

| Rolloff | Harmonic 1 | 2 | 3 | 4 | Character |
|---|---|---|---|---|---|
| 0 | 1 | 1 | 1 | 1 | Harsh, thin buzz |
| 0.5 | 1 | 0.71 | 0.58 | 0.5 | Bright, cutting |
| 1 | 1 | 0.5 | 0.33 | 0.25 | Full, like a string or brass |
| 2 | 1 | 0.25 | 0.11 | 0.06 | Mellow, flute-like |

    tmbr -p 220 -o 20 -r 0.5
    tmbr -p 220 -o 20 -r 2

Any value of 0 or more works. With [`ratios`](#ratios), the ratio takes the place of *n*, so partials below the pitch are louder than it, up to 1000000 times. Cannot be combined with [`levels`](#levels).

## harmonics

Which harmonics the overtones use. The fundamental always plays.

| Value | 3 overtones on 100 Hz | Character |
|---|---|---|
| `all` | 100, 200, 300, 400 | Full |
| `odd` | 100, 300, 500, 700 | Hollow, woody |
| `even` | 100, 200, 400, 600 | Clear, octave-heavy |

    tmbr -p 220 --harmonics odd
    tmbr -p 220 --harmonics even

`overtones` still counts the overtones you hear, so odd and even series reach about twice as high. Cannot be combined with [`ratios`](#ratios).

## levels

Your own level for each partial, replacing `overtones` and `rolloff`. The first value is the fundamental and each one after it is the next overtone.

    tmbr -p 220 -l 1,0.5,0.8,0.2     # harmonics 1 to 4
    tmbr -p 220 -l 1,0,0.6,0,0.3     # 0 skips a harmonic
    tmbr -p 220 -l 1,0.6,0.3 --harmonics odd    # harmonics 1, 3 and 5

- Only the partials you list play.
- Levels are relative: `1,0.5` and `2,1` sound the same. [`volume`](#volume) sets the loudness.
- Values must be from 0 to 1000000, with at least one above 0.
- With [`ratios`](#ratios), give exactly one level per ratio.

## inharmonicity

Stretches overtones sharp, as stiffness does in a real string. The fundamental stays on pitch, and higher overtones move further.

How sharp each harmonic becomes, in cents (100 cents is a semitone):

| Value | Harmonic 2 | 5 | 10 | 20 |
|---|---|---|---|---|
| 0.0001 | 0.3 | 2 | 9 | 34 |
| 0.0005 | 1.3 | 10 | 42 | 157 |
| 0.002 | 5.2 | 41 | 156 | 507 |
| 0.01 | 25.3 | 185 | 591 | 1385 |

    tmbr -p 110 -o 20 -i 0.0005 --decay 4 -d 4    # subtle, piano-like
    tmbr -p 110 -o 20 -i 0.01 --decay 4 -d 4      # metallic

Small values need plenty of overtones to be heard. Harmonic *n* plays at *n* × pitch × √((1 + B*n*²) / (1 + B)), where B is this setting.

Any value of 0 or more works. Cannot be combined with [`ratios`](#ratios).

## ratios

The exact frequency of each partial as a multiple of the pitch, replacing `overtones`, `harmonics` and `inharmonicity`. Use it for bells, bars and drums, whose partials follow no simple series.

    tmbr -p 440 --ratios 1,2.76,5.4,8.93 --decay 3 -d 3
    tmbr -p 440 --ratios 0.5,1,2 -l 0.5,1,0.3

- Only the ratios you list play. Include 1 to hear the pitch itself.
- Values must be above 0, in any order. Ratios below 1 sound below the pitch.
- Loudness follows [`rolloff`](#rolloff), or [`levels`](#levels) if you give one per ratio.

## unison

How many copies of every pitch play at once, each slightly out of tune with the others, like several players on the same note. It makes a sound thick and lively. 1 is just the note.

| Unison | Character |
|---|---|
| 1 | One clean note |
| 2 | A regular pulse, like a piano or a 12-string guitar that is slightly out of tune |
| 3 | Thicker, with a less regular pulse |
| 5 to 7 | An even shimmer: the big synthesizer sound |

    tmbr -p 220 -o 30 --unison 2 -d 4                                         # pulses
    tmbr -p 220 -o 30 --unison 7 --detune 15 -v 0.6 -d 4                      # thick and shimmering
    tmbr -p 220,277.18,329.63 -o 20 --unison 5 --unison-spread 1 -v 0.6 -d 4  # wide chord

It takes a whole number from 1 to 7, and can be combined with every other setting. [`detune`](#detune) sets how far out of tune the copies are, and [`unison-spread`](#unison-spread) how far apart they are in stereo.

- Each copy has all the overtones and FM of the pitch, and its own [`string`](#string). [`noise`](#noise) is not copied. [`vibrato`](#vibrato), [`tremolo`](#tremolo), glides, [`drive`](#drive) and the filter act on all copies together.
- The copies share the [`volume`](#volume), so that they can never distort, even when they all peak together. They rarely do, so the sound is usually quieter: 2 copies have on average about 71% of the level of one, 3 have 58% and 7 have 38%. Raise `volume` to make up for it or, in a groove, the layer's `level`. With `drive` they lose less.
- `noise` keeps its level, so it stands out more. Lower it if there is too much hiss.
- The copies start at different points of their wave, so that a note doesn't start with a burst. Copies of a `string` are all plucked at once.
- Avoid many copies of a sound with many overtones: 7 copies are 7 times the work, and the sound can stutter. See the advice in [`overtones`](#overtones). In a [groove](grooves.md#limits), where the number of sine waves is limited, use 3 copies or lower `overtones`.

## detune

How far the outermost copies of [`unison`](#unison) are above and below the pitch, in cents, which are hundredths of a semitone. The others are spread evenly in between: at 10, 2 copies are at -10 and +10, and 3 are at -10, 0 and +10. It does nothing while `unison` is 1.

| Detune | Character |
|---|---|
| 2 to 5 | Slow, gentle movement |
| 10 to 20 | Thick, but still in tune |
| 30 to 50 | Clearly out of tune |
| 100 | A semitone each way: a cluster of notes |

    tmbr -p 220 -o 30 --unison 3 --detune 4 -d 4   # slow movement
    tmbr -p 220 -o 30 --unison 3 --detune 40 -d 4  # sour

Any value from 0 to 100 works, and it can be combined with every other setting.

- An even number of copies has none exactly on the pitch, but still sounds centered on it.
- The copies pulse against each other as often per second as they are Hz apart. With 2 copies and a detune of 10, that is about 2.5 times a second at 220 Hz and 5 times at 440 Hz. Cents are relative, so high notes pulse faster than low ones, and harmonic *n* pulses *n* times as fast as the pitch.
- Use less for high notes and for chords, which otherwise blur, and more for bass notes, which pulse slowly.
- Avoid 0 with several copies: they then don't move against each other, which only makes the sound quieter.
- Overtones for which the highest copy would go above the upper limit are left out, in every copy. The highest [`pitches`](#pitches) you can use are lower for the same reason.

## decay

Seconds for the fundamental to ring out to silence (-60 dB, a thousandth of its starting level). 0 means it doesn't ring out.

    tmbr -p 220 -o 12 --decay 0.5 -d 0.5    # short pluck
    tmbr -p 220 -o 12 --decay 5 -d 5        # long ring

Higher partials fade faster: one at *n* times the pitch takes 1/*n* as long. With a decay of 4, harmonic 2 takes 2 seconds and harmonic 4 takes 1, so the sound starts bright and mellows. A partial at ratio 0.5 takes 8.

A [`string`](#string) is different: `decay` fades all its frequencies equally, and [`string-tone`](#string-tone) makes the higher ones fade faster. Set a decay of about 2 to 5 with it, because without one a low note rings on for minutes.

Decay does not change the length of the sound. Set [`duration`](#duration) at least as long to hear the whole ring, or longer if you use ratios below 1.

To let a sound fall to a level and hold there, use [`sustain`](#sustain). With both, the two multiply, so the sound still dies away.

With [`drive`](#drive), the sound also gets cleaner as it rings, and seems to ring longer.

## attack

Seconds for the sound to swell from silence to full [`volume`](#volume). 0 starts at once, apart from the 10 ms fade that prevents a click.

    tmbr -p 220 -o 20 -a 0.05 -d 2          # soft edge, like a wind instrument
    tmbr -p 220 -o 20 -a 0.4 -d 3           # bowed
    tmbr -p 220 -o 20 -a 2 -d 5             # slow swell

Any value of 0 or more works, and it can be combined with every other setting. All partials swell together.

- The attack is part of [`duration`](#duration), not added to it. If it is longer, the sound stops before reaching full volume.
- [`decay`](#decay) starts at the same moment, not after the attack. With both, the sound swells and then dies away, and never quite reaches full volume.
- A long attack takes away the pluck of a [`string`](#string), which then sounds bowed or blown.
- After the attack the sound stays at full volume, unless `decay` or [`sustain`](#sustain) makes it fall.

## sustain

The level the sound falls to after the [`attack`](#attack) and then holds until the [`release`](#release), as a share of the full [`volume`](#volume). It gives a note a strong start and a quieter body. 1 means no fall, and 0 falls to silence.

    tmbr -p 220 -o 20 --sustain 0.3 -d 2                          # strong start, quiet body
    tmbr -p 220 -o 20 -a 0.1 --sustain 0.6 --release 0.3 -d 2     # swells, settles, fades away
    tmbr -p 220 -o 20 --sustain 0 -d 0.5                          # short and bright, then silence

Any value from 0 to 1 works, and it can be combined with every other setting. [`sustain-time`](#sustain-time) sets how long the fall takes.

- The fall starts when the attack ends, or after the 10 ms fade that prevents a click if there is no attack.
- It moves the finished sound, with its overtones, FM and [`noise`](#noise), equally left and right. With [`decay`](#decay), higher partials fade first and the sound never holds.
- Synthesizers usually call the time of this fall "decay" and its level "sustain". In `tmbr`, `decay` is the ringing out of a string or a bell.
- The sound never goes above `volume`, and nothing is turned up to make up for the fall. Avoid low values for notes that should be heard for their whole length, or raise `volume`.

## sustain-time

Seconds the fall from full volume to [`sustain`](#sustain) takes. It does nothing while `sustain` is 1.

    tmbr -p 220 -o 20 --sustain 0.3 --sustain-time 0.05 -d 2     # a sharp accent
    tmbr -p 220 -o 20 --sustain 0.3 --sustain-time 1 -d 2        # settles slowly

Any value above 0 works, and it can be combined with every other setting. The level falls in a straight line. In sounds of 40 ms or longer, values under 0.01 make no difference: the fall takes at least 10 ms, which prevents a click.

- The fall is part of [`duration`](#duration), not added to it. If the duration is shorter than [`attack`](#attack) and this time together, the sound ends before it reaches the held level.
- In a groove, short notes of a sound with a short [`release`](#release) therefore stay near full volume, and only longer ones settle. Use a shorter time if short notes should settle too. With a long release, the fall goes on while the note fades.
- If the [`release`](#release) starts during the fall, the sound does both at once and still ends smoothly.

## release

Seconds for the sound to fade out at the end. 0 stops at once, apart from the 10 ms fade that prevents a click.

    tmbr -p 220 -o 20 --release 0.3 -d 2     # gentle ending
    tmbr -p 220 -o 20 -a 1 --release 2 -d 5  # swells in, holds, fades away

Any value of 0 or more works, and it can be combined with every other setting. All partials fade together, unlike [`decay`](#decay), where higher ones fade first.

- The release is part of [`duration`](#duration), not added to it: `-d 5 --release 2` starts fading after 3 seconds.
- If [`attack`](#attack) and release together are longer than the duration, the sound turns around early and never reaches full volume.
- With [`decay`](#decay), use a release to smooth the ending when the duration cuts the ring short.
- It fades from the level the sound has reached, which is lower than full volume after a `decay` or a fall to [`sustain`](#sustain).

## fm-ratio

FM synthesis adds overtones by using a second, silent sine wave, the modulator, to shift the phase of each partial back and forth. This sets the modulator's frequency as a multiple of the pitch. It does nothing until [`fm-depth`](#fm-depth) is above 0.

    tmbr -p 220 -o 0 --fm-ratio 1 --fm-depth 2      # every harmonic
    tmbr -p 220 -o 0 --fm-ratio 2 --fm-depth 2      # odd harmonics only: hollow
    tmbr -p 220 -o 0 --fm-ratio 1.4 --fm-depth 2    # not harmonic: clangy

New frequencies appear at every multiple of the modulator above and below each partial. For a 100 Hz sine and a ratio of 2, that is 300, 500, 700 and so on. Those that would fall below 0 Hz are heard at the matching frequency above it.

Any value above 0 works, and it can be combined with every other setting. Avoid values just off 1, such as 1.005: they also create a strong wave too low to hear, which uses up volume and can end in a thump.

## fm-depth

How strongly the modulator acts. More depth adds more and higher overtones, and takes loudness from the original partial. 0 turns FM off.

| Depth | Character |
|---|---|
| 0.5 | Slightly richer |
| 1 to 2 | Warm to bright |
| 5 | Brassy, or harsh if the ratio is not whole |
| 10 or more | Dense and noisy |

    tmbr -p 220 -o 0 --fm-depth 1
    tmbr -p 220 -o 0 --fm-depth 5

- For classic FM, use `-o 0` so that each pitch is one plain sine. Otherwise every overtone is modulated too, which gets dense quickly, so use small depths.
- The depth is the greatest phase shift in radians, often called the modulation index. Any value of 0 or more works, and it can be combined with every other setting.
- For high partials the depth is lowered without a message where needed, to keep the new overtones under the same upper limit as [`pitches`](#pitches).
- The depth stays the same for the whole sound unless you set [`fm-decay`](#fm-decay).

## fm-decay

Seconds for the FM to fade away, to a thousandth of its starting depth. The sound starts bright and mellows, like a struck bell or an electric piano. 0 keeps the depth constant.

    tmbr -p 220 -o 0 --fm-depth 4 --fm-decay 0.3 --decay 3 -d 3    # bright only at the start
    tmbr -p 220 -o 0 --fm-depth 4 --fm-decay 4 --decay 3 -d 3      # mellows gradually

Any value of 0 or more works, and it can be combined with every other setting. It does nothing until [`fm-depth`](#fm-depth) is above 0.

- Most of the change comes early: the depth halves every tenth of this time.
- It changes only the brightness. [`decay`](#decay) fades the loudness, and with `-o 0` it does not make the sound mellower unless there is [`drive`](#drive), so ringing sounds usually need both.
- Without `decay`, the sound settles into the plain partials and holds there. With `-o 0` and no `drive` that is a pure sine.

## vibrato

Swings the pitch up and down, as singers, violinists and flutists do. The value is how far it goes each way, in cents, which are hundredths of a semitone. 0 keeps the pitch steady.

| Vibrato | Character |
|---|---|
| 5 to 10 | Alive, but hardly noticed |
| 20 to 40 | A singer or a violin |
| 100 | A semitone each way: wobbly |
| 1200 | An octave each way: a siren |

    tmbr -p 440 -o 12 -a 0.2 --vibrato 25 -d 3                      # violin-like
    tmbr -p 440 -o 0 --vibrato 1200 --vibrato-rate 0.5 -d 4         # siren

Any value from 0 to 1200 works, and it can be combined with every other setting.

- Everything with a pitch moves together: all pitches, their [`unison`](#unison) copies, overtones, FM and each [`string`](#string), equally left and right. [`noise`](#noise) and the filters stay where they are.
- It starts on the pitch, going up first, at the beginning of every note. There is no delay before it sets in.
- Overtones that would go above the upper limit at the top of the swing are left out for the whole sound. The highest [`pitches`](#pitches) you can use are lower for the same reason.

## vibrato-rate

How many times per second the [`vibrato`](#vibrato) swings up and down. It does nothing until `vibrato` is above 0.

    tmbr -p 440 -o 12 --vibrato 30 --vibrato-rate 3 -d 3     # slow and heavy
    tmbr -p 440 -o 12 --vibrato 30 --vibrato-rate 7 -d 3     # nervous

Any value above 0 and up to 20 works. Between about 4 and 7 sounds natural. It counts seconds and not beats, so it doesn't follow the tempo of a groove.

## tremolo

Swings the loudness down and back up. The value is the share it takes away at the quietest moment: 0 is steady, 0.5 goes down to half and 1 to silence.

    tmbr -p 220 -o 0 --fm-depth 2 --decay 4 --tremolo 0.4 -d 4                # electric piano
    tmbr -p 220,277.18,329.63 -o 12 --tremolo 1 --tremolo-rate 8 -d 3         # chopped

Any value from 0 to 1 works, and it can be combined with every other setting.

- It starts at full loudness and never goes above [`volume`](#volume), so the sound is quieter on average.
- It moves the finished sound, with its [`noise`](#noise), equally left and right.

## tremolo-rate

How many times per second the [`tremolo`](#tremolo) swings down and back. It does nothing until `tremolo` is above 0.

    tmbr -p 220 -o 12 --tremolo 0.6 --tremolo-rate 2 -d 4     # slow pulse

Any value above 0 and up to 20 works. It counts seconds and not beats. For 4 swings in a beat at 90 beats per minute, use 90 / 60 × 4 = 6.

## pitch-start

Starts the sound this many semitones above its pitch, or below it if the value is negative, and glides to the pitch in [`pitch-time`](#pitch-time). 12 is an octave. 0 means no glide.

    tmbr -p 50 -o 0 --pitch-start 30 --pitch-time 0.06 --decay 0.4 -d 0.4 --mono    # punchy kick
    tmbr -p 220 -o 12 --pitch-start -2 -d 2                                         # slides up into the note
    tmbr -p 100 -o 20 --pitch-start 48 --pitch-time 0.3 -d 0.3                      # laser

Any value from -48 to 48 works, and it can be combined with every other setting. In a config file, write `pitch-start = -2`.

- Everything with a pitch glides together, as with [`vibrato`](#vibrato), and [`noise`](#noise) doesn't.
- Avoid high values for sounds that need many overtones: those that start above the upper limit are left out for the whole sound. At 24, only what ends up below 6000 Hz is left. The highest [`pitches`](#pitches) you can use are lower for the same reason.
- In a groove, every note starts with its own glide. It doesn't slide from the note before.

## pitch-time

Seconds the glide from [`pitch-start`](#pitch-start) takes. Then the pitch stays where it is. It does nothing while `pitch-start` is 0.

    tmbr -p 110 -o 20 --pitch-start 12 --pitch-time 1.5 -d 3     # long fall

Any value above 0 works. The glide covers equal musical intervals in equal times. If it takes longer than [`duration`](#duration), the sound ends before it reaches the pitch.

## noise

Adds white noise: a steady hiss without a pitch, with every frequency in it. Drums, breath and wind need it, because sine waves alone can't make them. The value is the share of the [`volume`](#volume) that is noise, and the pitches and their overtones get the rest, after the share of a [`string`](#string) if there is one.

| Value | Character |
|---|---|
| 0 | No noise |
| 0.05 to 0.2 | A breath or a beater on top of the note |
| 0.5 | Half note, half hiss, like a snare drum |
| 1 | Only noise; the pitches aren't heard |

    tmbr -p 440 -o 3 --noise 0.1                                       # breathy
    tmbr -p 180 --noise 0.5 --decay 0.35 -d 0.4                        # drum with a rattle
    tmbr --noise 1 --cutoff 600 --resonance 4 -a 1 --release 1 -d 4    # wind

Any value from 0 to 1 works, and it can be combined with every other setting, but `noise` and `string` together must not be above 1.

- White noise is mostly high and harsh. Shape it with [`cutoff`](#cutoff) and [`low-cut`](#low-cut).
- [`decay`](#decay) fades the noise as fast as the pitch itself. FM doesn't change it, but [`drive`](#drive) does.
- It is the same left and right, so it is always in the center. With `drive`, a wide sound can move it a little.
- Every sound gets different noise, so two drum hits are never exactly the same.
- With a value of 1, `pitches` must still be valid, but it makes no difference.
- On devices that run at 96000 Hz or more, part of the noise is too high to hear, so it seems quieter.

## string

Adds a plucked string, as on a guitar or a harp. A short burst circles in a loop, once per wave of the pitch, and loses high frequencies on the way, so the sound starts bright and mellows as it rings. This is called Karplus-Strong synthesis. The value is the share of the [`volume`](#volume) that is the string, and the pitches and their overtones get what this and [`noise`](#noise) leave.

| Value | Character |
|---|---|
| 0 | No string |
| 0.2 to 0.5 | A plucked start on top of the note |
| 1 | Only the string |

    tmbr -p 196 --string 1 --decay 4 -d 4                         # guitar string
    tmbr -p 196 --string 1 --decay 0.4 -d 0.5                     # muted
    tmbr -p 220 -o 2 --string 0.4 --decay 4 -d 4                  # soft tone with a plucked start
    tmbr -p 196 --string 1 --decay 4 -a 0.3 --release 0.3 -d 3    # no pluck, more like a bow

Any value from 0 to 1 works, and it can be combined with every other setting, but `string` and `noise` together must not be above 1.

- Set a [`decay`](#decay) of about 2 to 5 for a natural string. Without one, the overtones still fade, but what is left is almost a pure sine that rings on: for about 150 seconds at 220 Hz.
- [`string-tone`](#string-tone) sets how bright it rings.
- There is one string for each pitch and each [`unison`](#unison) copy. Every [`pitches`](#pitches) value must be below 5000 Hz, or below an eighth of the [`sample-rate`](#sample-rate) if that is lower. [`vibrato`](#vibrato), [`pitch-start`](#pitch-start) and [`detune`](#detune) lower that limit further.
- The string has its own overtones. [`overtones`](#overtones), [`rolloff`](#rolloff), [`levels`](#levels), [`harmonics`](#harmonics), [`ratios`](#ratios), [`inharmonicity`](#inharmonicity), [`overtone-spread`](#overtone-spread) and FM change only the partials it is mixed with, so with a value of 1 they do nothing. To shape the string, use `string-tone`, [`drive`](#drive) and the filters.
- It stays in tune within a cent, and moves in step with the partials during vibrato and glides.
- Half of the burst is noise, so every pluck is slightly different.
- Avoid a long [`attack`](#attack) if you want to hear the pluck: it hides the bright start, and the string swells as if it were bowed or blown.
- In a [groove](grooves.md#limits), a string is far less work than a note with many overtones.

## string-tone

How bright the [`string`](#string) rings, in Hz. Overtones at this frequency ring out to silence (-60 dB) in half a second, lower ones take longer and higher ones are gone sooner. It does nothing while `string` is 0.

About how many seconds an overtone rings, without [`decay`](#decay):

| String-tone | At 1000 Hz | 2000 Hz | 4000 Hz | 8000 Hz | Character |
|---|---|---|---|---|---|
| 1500 | 1.1 | 0.28 | 0.07 | 0.02 | Soft, like nylon or a muted string |
| 4000 | 8 | 2 | 0.5 | 0.13 | Like a guitar |
| 10000 | 50 | 12.5 | 3.1 | 0.78 | Metallic |

    tmbr -p 196 --string 1 --string-tone 1500 --decay 4 -d 4      # soft
    tmbr -p 196 --string 1 --string-tone 10000 --decay 4 -d 4     # metallic

Any value from 100 to 20000 works, and it can be combined with every other setting.

- The time goes with the square: at half the frequency it is 4 times as long, and at twice the frequency a quarter.
- `decay` ends the overtones sooner. The two add up to about 1 / time = 1 / `decay` + 2 × (frequency / `string-tone`)², in seconds.
- It is a frequency and not a multiple of the pitch, so high notes have fewer overtones that ring than low ones. It sounds nearly the same at every [`sample-rate`](#sample-rate).
- Avoid low values for high notes. The pitch itself is damped too, so a note near or above the string-tone dies away in about half a second or less.

## drive

Overdrives the sound, like a tube amplifier turned up too far. The value is how far the sound is turned up before a soft curve rounds off its peaks, which adds overtones. Full level then stays at the [`volume`](#volume). 0 means no drive.

| Drive | Harmonic 3 | 5 | Character |
|---|---|---|---|
| 0 | 0% | 0% | Clean |
| 1 | 8% | 1% | Warm |
| 3 | 22% | 8% | Gritty |
| 10 | 31% | 17% | Fuzz, near a square wave |
| 20 | 32% | 19% | Hardly more than 10 for a sine, but more for richer sounds |

The percentages are what a sine at full level gets, compared with its fundamental.

    tmbr -p 220 -o 0 --drive 1                                               # a warmer sine
    tmbr -p 110,164.81,220 -o 12 --drive 6 --cutoff 3500 --mono -v 0.25      # power chord
    tmbr -p 55 -o 3 --drive 15 --cutoff 1200 -v 0.25                         # fuzz bass

Any value from 0 to 20 works, and it can be combined with every other setting. The curve is *x* / √(1 + *x*²), where *x* is the sound times this setting.

- It acts on the whole sound: all pitches, overtones, [`unison`](#unison) copies, FM, [`noise`](#noise) and [`string`](#string) together. [`low-cut`](#low-cut) and [`cutoff`](#cutoff) come after it, so use them to tame it.
- [`attack`](#attack), [`sustain`](#sustain), [`release`](#release) and [`tremolo`](#tremolo) also come after it, so they change the loudness but not the grit.
- [`decay`](#decay) comes before it: a ringing sound is grittiest at the start and cleans up as it fades. It also seems to ring longer, because drive lifts the quiet parts. If the end sounds cut off, add a `release`.
- `volume` doesn't change the character, only the loudness. The peak never goes above it, but the average level rises, so a driven sound is louder. The richer the sound, the more it rises: with 12 overtones, it is about twice as high at 3 and 3 times at 10. Lower `volume` to make up for it.
- A sound with many partials rarely comes near full level, so it needs more drive than a sine for the same grit.
- The curve treats both halves of the wave alike, so on its own it adds only odd harmonics to a sine.
- Several pitches are driven together, which adds the sums and differences of their frequencies. Fifths and octaves sound strong, as in the power chords of a guitar. Avoid much drive with thirds and closer notes, which get rough.
- Left and right are driven separately, so [`mono`](#mono) and the spreads change the grit a little. Use `mono` to drive all of a chord together, as one amplifier does.
- For pitches up to 5000 Hz, the false tones that come from adding overtones too high to play stay about 60 dB or more below the note. For this, drive leaves out the sound's own overtones from 0.43 times the [`sample-rate`](#sample-rate): 20640 Hz at 48000 and 18963 Hz at 44100. Pitches must be below that too. With much FM, high notes can still have false tones only about 35 to 45 dB below, so use less drive or [`fm-depth`](#fm-depth) there.
- Sounds that are mostly `noise` get denser but hardly louder, and at low values even quieter, so leave their `volume` as it is.

## low-cut

Puts the whole sound through a high-pass filter, the opposite of [`cutoff`](#cutoff): it keeps what is above this frequency and increasingly removes what is below it. It makes sounds thin and crisp, and clears the way for a bass. 0 means no filter.

    tmbr --noise 1 --low-cut 7000 --decay 0.15 -d 0.2    # hi-hat
    tmbr -p 110 -o 40 --low-cut 800                      # thin, like a small radio

| A quarter of the low-cut | Half | The low-cut | Twice |
|---|---|---|---|
| 6% | 24% | 70% | 97% |

The value is in Hz: 0, or from 20 to below the same upper limit as [`pitches`](#pitches). It can be combined with every other setting. Together with a higher `cutoff`, only the range between the two is left. For a narrower range, use [`cutoff-type`](#cutoff-type).

- It never moves. [`resonance`](#resonance), [`cutoff-type`](#cutoff-type), [`cutoff-end`](#cutoff-end) and [`cutoff-wobble`](#cutoff-wobble) only affect `cutoff`.
- Avoid a `low-cut` far above everything in the sound, or above the `cutoff`: next to nothing is left.
- Filtered sounds are quieter. Raise `volume` to make up for it.

## cutoff

Subtractive synthesis starts with a rich sound and takes frequencies away. This puts the whole sound, with all its pitches, overtones, FM, [`string`](#string) and [`drive`](#drive), through a low-pass filter, which keeps what is below the cutoff and increasingly removes what is above it. 0 means no filter. To remove what is below the cutoff as well, set [`cutoff-type`](#cutoff-type).

    tmbr -p 110 -o 60 --cutoff 2000                 # slightly softened
    tmbr -p 110 -o 60 --cutoff 400                  # dark and muffled
    tmbr -p 220 -o 0 --fm-depth 5 --cutoff 1000     # FM without its harsh top

How much is left at each frequency, with the default `cutoff-type` and [`resonance`](#resonance):

| Half the cutoff | The cutoff | Twice the cutoff | 4 times the cutoff |
|---|---|---|---|
| 97% | 70% | 24% | 6% |

The value is in Hz: 0, or from 20 to below the same upper limit as [`pitches`](#pitches). It can be combined with every other setting.

- The filter can only remove what is there, so give it plenty of overtones, FM, `drive`, [`noise`](#noise) or a bright `string`. With few overtones it does little.
- It stays at the same frequency whatever the pitch, so high notes lose more overtones than low ones.
- It also stays the same for the whole sound unless you set [`cutoff-end`](#cutoff-end) or [`cutoff-wobble`](#cutoff-wobble).
- Avoid cutoffs far below the pitch: the filter then removes nearly everything, and the sound is very quiet.
- Filtered sounds are quieter, since part of the sound is gone. Raise [`volume`](#volume) to make up for it.

## cutoff-type

Which frequencies the filter keeps. It does nothing until [`cutoff`](#cutoff) is above 0.

| Value | Keeps | Character |
|---|---|---|
| `low` | What is below the cutoff | Soft to muffled |
| `band` | What is around the cutoff | Thin and boxed in, like a voice on the telephone |

    tmbr -p 110 -o 60 --cutoff 1500 --cutoff-type band -v 0.6                                 # like a small radio
    tmbr -p 110 -o 60 --cutoff 880 --cutoff-type band --resonance 20 -v 1                     # mostly harmonic 8
    tmbr --noise 1 --cutoff 600 --cutoff-type band --resonance 5 -a 1 --release 1 -d 4 -v 1   # wind

It takes `low` or `band`, and can be combined with every other setting. In a config file, write `cutoff-type = "band"`. To keep what is above a frequency, use [`low-cut`](#low-cut).

How much a band leaves at each frequency depends on [`resonance`](#resonance):

| Resonance | A quarter of the cutoff | Half | The cutoff | Twice | 4 times |
|---|---|---|---|---|---|
| 0.7 | 36% | 69% | 100% | 69% | 36% |
| 2 | 13% | 32% | 100% | 32% | 13% |
| 5 | 5% | 13% | 100% | 13% | 5% |
| 20 | 1% | 3% | 100% | 3% | 1% |

- A band removes much of the sound, and more with a higher resonance, so it gets quieter. Raise [`volume`](#volume) to make up for it.
- [`cutoff-end`](#cutoff-end) and [`cutoff-wobble`](#cutoff-wobble) move the whole band.
- Avoid a band where the sound has little, such as far below the pitch, or far from it with `-o 0`: next to nothing is left.

## resonance

How strongly the filter boosts frequencies near the [`cutoff`](#cutoff). A partial right at the cutoff has its level multiplied by this value. With [`cutoff-type`](#cutoff-type) `band` there is no boost, and it sets how narrow the band is instead. It does nothing until `cutoff` is above 0.

With the default `cutoff-type`:

| Resonance | Character |
|---|---|
| 0.5 | Gentle and dull |
| 0.7 | Even, no boost |
| 2 to 5 | Nasal, the classic synthesizer sound |
| 10 to 20 | One overtone whistles above the rest |

    tmbr -p 110 -o 60 --cutoff 800 --resonance 0.7
    tmbr -p 110 -o 60 --cutoff 800 --resonance 5
    tmbr -p 110 -o 60 --cutoff 880 --resonance 20                          # harmonic 8 whistles
    tmbr -p 110 -o 60 --cutoff 880 --cutoff-type band --resonance 5 -v 1   # a narrow band

Any value above 0 works, and it can be combined with every other setting.

- The boost is strongest when the cutoff is a harmonic of the pitch, such as 880 Hz for a pitch of 110 Hz.
- The boost never takes the sound above [`volume`](#volume). If it would, the whole sound is turned down to fit and stays down. That happens in the first moments, or during a glide to [`cutoff-end`](#cutoff-end) or a [`cutoff-wobble`](#cutoff-wobble) as the filter reaches a loud overtone.
- Avoid values above about 20. The filter then rings like a bell at the cutoff, so the start of the sound is slightly distorted while it is turned down, and the rest of the sound is drowned out. A band that narrow is mostly one overtone.

## cutoff-end

Glides the filter from [`cutoff`](#cutoff) to this frequency in Hz, then holds it there. With the default [`cutoff-type`](#cutoff-type), going down, the sound closes and darkens: the classic synthesizer "wow". Going up, it opens and brightens. With `band`, the band moves. Without this setting there is no glide. It does nothing until `cutoff` is above 0.

    tmbr -p 110 -o 60 --cutoff 4000 --cutoff-end 200 --resonance 4     # closes
    tmbr -p 110 -o 60 --cutoff 200 --cutoff-end 4000 --resonance 4     # opens

Accepts the same values as `cutoff` apart from 0, and can be combined with every other setting.

- The glide covers equal musical intervals in equal times: from 4000 to 250 Hz is 4 octaves, so half way through it is at 1000 Hz.
- [`resonance`](#resonance) makes the movement much easier to hear, as it picks out one overtone after another.
- A [`cutoff-wobble`](#cutoff-wobble) comes on top of the glide, and goes on after it.
- Avoid ending far below the pitch unless you want the sound to fade away, because the filter then removes nearly everything.
- Avoid starting a glide with a high resonance on a loud overtone, or on the pitch itself, during a long [`attack`](#attack). The boost there turns the whole sound down before you can hear it, so the rest is much too quiet. Start the glide elsewhere, or lower the resonance.

## cutoff-time

Seconds the filter takes to glide to [`cutoff-end`](#cutoff-end). Without this setting the glide lasts the whole [`duration`](#duration). It does nothing without a `cutoff-end`.

    tmbr -p 55 -o 100 --cutoff 3000 --cutoff-end 150 --cutoff-time 0.3 --resonance 4 -d 1     # quick bite
    tmbr -p 55 -o 100 --cutoff 3000 --cutoff-end 150 --cutoff-time 4 --resonance 4 -d 5       # slow sweep

Any value above 0 works, and it can be combined with every other setting. If it is longer than the duration, the sound stops before the glide ends. Avoid values under about 0.02 seconds: the glide is then over before you can hear it.

## cutoff-wobble

Sweeps the filter up and down around the [`cutoff`](#cutoff), again and again. The value is how far it goes each way, in octaves: with a cutoff of 1000 Hz, 2 goes up to 4000 and down to 250 Hz. 0 keeps it still. It does nothing until `cutoff` is above 0.

| Wobble | Character |
|---|---|
| 0.3 to 1 | Gentle movement, for pads and wind |
| 1 to 2 | Clearly opens and closes, like a wah pedal |
| 2 to 3 | From muffled to bright: the wobbling synth bass |

    tmbr -p 110 -o 40 --cutoff 800 --cutoff-wobble 1.5 --wobble-rate 2 --resonance 4 -d 3           # wah-wah
    tmbr -p 220,261.63,329.63 -o 40 --cutoff 900 --cutoff-wobble 1 --wobble-rate 0.2 -a 1 -d 10     # pad that slowly shifts

Any value from 0 works, as long as the filter stays in the range that `cutoff` accepts, at both ends of the sweep. Otherwise it is an error: a cutoff of 8000 with a wobble of 2 would reach 32000 Hz. With a [`cutoff-end`](#cutoff-end), the same goes for the sweep around that. It can be combined with every other setting.

- It starts at the cutoff, going up first, at the beginning of every note. In a groove, notes that start at different times therefore sweep separately.
- It goes the same musical interval up as down, and is the same left and right.
- With a `cutoff-end`, it sweeps around the glide, and goes on around `cutoff-end` when the glide is over.
- [`resonance`](#resonance) makes it easier to hear, and so do plenty of overtones or [`noise`](#noise).
- Avoid a wobble that takes the filter far below the pitch, unless you want the sound to nearly disappear in each sweep.

## wobble-rate

How many times per second the [`cutoff-wobble`](#cutoff-wobble) sweeps up and down. It does nothing while `cutoff-wobble` is 0.

    tmbr -p 55 -o 100 --cutoff 500 --cutoff-wobble 2 --wobble-rate 4 --resonance 4 -d 3      # fast wobbling bass
    tmbr -p 55 -o 100 --cutoff 500 --cutoff-wobble 2 --wobble-rate 0.25 --resonance 4 -d 8   # one sweep in 4 seconds

Any value above 0 and up to 20 works. It counts seconds and not beats, so it doesn't follow the tempo of a groove. For 2 sweeps in a beat at 90 beats per minute, use 90 / 60 × 2 = 3.

- Avoid slow rates for short notes: they end before the sweep gets far. A full sweep takes 1 / `wobble-rate` seconds.

## mono

The sound is stereo unless you turn this on. Mono plays exactly the same sound left and right, so everything seems to come from the middle.

    tmbr -p 220 -o 20 --mono
    tmbr -p 220,277.18,329.63 --mono

It takes `true` or `false`. On the command line `--mono` means true, and `--mono=false` (with the equals sign) turns stereo back on when the config file has `mono = true`. It can be combined with every other setting, but [`pitch-spread`](#pitch-spread), [`overtone-spread`](#overtone-spread) and [`unison-spread`](#unison-spread) then do nothing.

- Use it to hear notes pulse against each other, as when tuning by ear. In stereo they are partly in different ears, so the pulsing is weaker.
- An audio device with only one channel always gets mono.

## pitch-spread

How far apart the notes of a chord are in stereo. The first pitch is on the left, the last on the right, and the others evenly between them, in the order you list them.

| Value | Character |
|---|---|
| 0 | All notes in the center |
| 0.5 | Clearly apart, but every note is in both speakers |
| 1 | The first note only on the left, the last only on the right, if [`overtone-spread`](#overtone-spread) is 0 |

    tmbr -p 220,277.18,329.63 --pitch-spread 1 --overtone-spread 0     # outer notes on one side each
    tmbr -p 277.18,220,329.63 --pitch-spread 1                         # lowest note in the center

Any value from 0 to 1 works, and it can be combined with every other setting. It does nothing with a single pitch, which is always in the center, with its [`unison`](#unison) copies around it, or with [`mono`](#mono).

- Only the loudness differs between left and right, so the notes stay exactly in tune. Only [`unison-spread`](#unison-spread) makes the pitch differ.
- With the default `overtone-spread` of 0.5, some overtones of the outer notes reach the other side even at 1.
- Avoid values near 1 with only two notes on headphones, unless you want one note in each ear.

## overtone-spread

How far overtones are moved left and right of their pitch, which makes even a single note sound wide. The pitch itself, and any partial below it, stays in place. Each overtone goes to the side that has been quieter so far, so the two sides stay about equally loud.

| Value | Character |
|---|---|
| 0 | Every overtone in the same place as its pitch |
| 0.5 | Wide, but every overtone of a single note is in both speakers |
| 1 | Each overtone of a single note is in one speaker only, if [`unison-spread`](#unison-spread) is 0 |

    tmbr -p 110 -o 30 --overtone-spread 0
    tmbr -p 110 -o 30 --overtone-spread 1

Any value from 0 to 1 works, and it can be combined with every other setting. It does nothing with [`mono`](#mono).

- It needs overtones to move, and a [`string`](#string) stays in the place of its pitch. With `-o 0` a single note sounds the same left and right, even with FM, because the frequencies FM adds stay with the partial they come from. To make such a note wide, use [`unison`](#unison) with `unison-spread`.
- Avoid high values with only one or two overtones: there is nothing to balance the first one, so the sound leans to one side.
- It adds to [`pitch-spread`](#pitch-spread), but nothing moves further than fully left or right.
- All [`unison`](#unison) copies of an overtone move to the same side.

## unison-spread

How far apart the copies of [`unison`](#unison) are in stereo. The lowest goes to the left, the highest to the right, and the others evenly between them. It does nothing while `unison` is 1, or with [`mono`](#mono).

| Value | Character |
|---|---|
| 0 | Every copy equally left and right, unless the other two spreads move it |
| 0.5 | Wide, with every copy of a single pitch in both speakers |
| 1 | Very wide: the lowest copy of a single pitch only on the left, the highest only on the right |

    tmbr -p 220 -o 20 --unison 5 --unison-spread 0 -v 0.6 -d 4  # thick, but less wide
    tmbr -p 220 -o 20 --unison 5 --unison-spread 1 -v 0.6 -d 4  # all around you

Any value from 0 to 1 works, and it can be combined with every other setting.

- Above 0, the two sides differ slightly in pitch, which is what makes it sound wide. At 0, both have the same pitches.
- It adds to [`pitch-spread`](#pitch-spread) and [`overtone-spread`](#overtone-spread), but nothing moves further than fully left or right. If those are high, there is less room to spread the copies.
- Copies in different speakers pulse less against each other, most of all on headphones.
- Mixed down to mono, the sound only loses its width. Nothing cancels out because of delays, as there are none.
- Avoid high values with only 2 copies on headphones, unless you want a different pitch in each ear.

## sample-rate

How many samples per second are generated and played, in Hz. By default `tmbr` uses the rate your audio device is set to.

    tmbr --sample-rate 96000
    tmbr -p 110 -o 30 --sample-rate 192000
    tmbr groove grooves/night-drive.toml --sample-rate 96000
    tmbr session --sample-rate 96000

Any rate the default audio device supports works, often 44100, 48000, 88200, 96000, 176400 or 192000. If the device doesn't support it, that is an error and nothing plays. It can be combined with every other setting. It describes your device and not a sound, so it can't be in a config file or a groove, and a session keeps the rate it was started with.

- On macOS this changes the setting of the device itself, for every program, and it stays after `tmbr` ends. To go back, give the old rate once, or use Audio MIDI Setup.
- Avoid a higher rate if the sound stutters. Twice the rate is twice the work, so [grooves](grooves.md#limits) can have half as many sine waves at once.
- Avoid rates below 48000 for bright sounds: only frequencies below half the rate can play.
- A higher rate adds no overtones. Those from 24000 Hz are left out at any rate, because nobody can hear them. Only [`drive`](#drive) can add some above that, which are just as inaudible.

There is no setting for the bit depth. `tmbr` hands over 32-bit floating point samples where the device accepts them, as on macOS, which hold as much detail as 24-bit audio. The system converts them to the format the device is set to.

## Config file

Save settings in a TOML file and pass it with `--config`:

```toml
# bell.toml
pitches = [523.25]
ratios = [0.5, 1, 1.2, 1.5, 2, 2.5, 3, 4]
levels = [0.6, 1, 0.8, 0.4, 0.9, 0.3, 0.3, 0.2]
decay = 4
duration = 8
```

    tmbr --config bell.toml
    tmbr --config bell.toml -p 392 -v 0.5    # same bell, lower and louder

Lists use square brackets, and `harmonics` and `cutoff-type` need quotes: `harmonics = "odd"`. Unknown keys are an error, so typos are caught.

### Combining settings

Some settings replace others. Using both on the command line, or both in the file, is an error:

| Setting | Replaces |
|---|---|
| `levels` | `overtones`, `rolloff` |
| `ratios` | `overtones`, `harmonics`, `inharmonicity` |

When one is in the file and the other on the command line, the command line wins. With `bell.toml`, for example:

- `-r 2` ignores the file's levels and keeps its ratios.
- `-o 5` ignores both, giving a normal harmonic series.
- `--ratios 1,2,3` keeps the file's 8 levels, which no longer match, so it is an error. Add `-l` or `-r` as well.
