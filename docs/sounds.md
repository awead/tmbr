# Sounds

Recipes to copy and adjust. Each setting is explained in [Settings](settings.md). These imitate the overtones of real instruments, not their every detail, so treat the names as a starting point.

## How to shape a sound

1. **Steady or ringing?** Leave `decay` off for organ and wind sounds. Set it for anything plucked or struck, and use `string` for a plucked string that sounds more real than partials do. Add `attack` for a soft start and `release` for a soft end, as in wind and bowed sounds. Add `sustain` for a strong start that settles into a quieter note, as in brass and synthesizers.
2. **Which partials?** Strings and pipes use the normal series. Hollow sounds use `--harmonics odd`. Bells, bars and drums need `ratios`.
3. **How bright?** Raise `overtones` or lower `rolloff` for brighter, the reverse for softer.
4. **Fine tune** with `levels` when the formula is not close enough.
5. **Or let FM make the overtones.** Use `-o 0` with `fm-ratio` and `fm-depth` for electric and metallic sounds, and `fm-decay` to mellow them as they ring.
6. **Too clean?** Add `drive`: about 1 for warmth, 3 for grit and 10 for fuzz. Lower `volume` with it, as it makes all but plain noise louder.
7. **Too bright or too plain?** Add `cutoff` to take the top off any sound, `low-cut` to take the bottom off, `resonance` to make it nasal, and `cutoff-end` or `cutoff-wobble` to make it move. With `cutoff-type band`, the filter keeps only what is around the cutoff, for small and distant sounds.
8. **Too stiff?** Add `vibrato` or `tremolo` to a steady sound, and `pitch-start` to let a note slide or a drum punch.
9. **Too thin?** Add `unison` for several copies of each note, slightly out of tune, and set how much with `detune`.
10. **Wide or narrow?** Sounds are stereo. Raise `overtone-spread` for a wider note, `pitch-spread` for a wider chord and `unison-spread` to pull the copies of `unison` apart, or use `mono` for none of it.

## Basic waves

The classic synthesizer waveforms, useful as reference points. They use `--mono` because stereo makes each overtone louder on one side, which changes the shape of the wave.

    tmbr -p 220 -o 0 --mono                       # sine: pure, no overtones
    tmbr -p 220 -o 60 --mono                      # sawtooth: full and buzzy
    tmbr -p 220 -o 50 --harmonics odd --mono      # square: hollow and buzzy
    tmbr -p 220 -o 20 --harmonics odd -r 2 --mono # triangle: hollow and soft

## Steady sounds

    tmbr -p 523.25 -l 1,0.3,0.1,0.03 -a 0.1 --release 0.15 -d 3   # flute
    tmbr -p 196 -o 10 --harmonics odd -a 0.05 --release 0.1 -d 3  # clarinet
    tmbr -p 233.08 -o 25 -r 0.7 -a 0.08 --release 0.1 -d 3        # brass
    tmbr -p 196 -o 30 -a 0.3 --release 0.4 -d 3                   # bowed string

An organ stacks pipes at fixed multiples of the note, including one an octave below:

    tmbr -p 261.63,329.63,392 --ratios 0.5,1,2,3,4,8 -l 0.6,1,0.7,0.4,0.4,0.2 -d 4

The organ has no `attack` or `release` because its pipes start and stop almost at once.

## Plucked and struck strings

    tmbr -p 196 -o 15 --decay 3 -d 3                          # guitar
    tmbr -p 440 -o 6 -r 1.5 --decay 2 -d 2                    # harp
    tmbr -p 130.81 -o 40 -r 0.4 --decay 4 -d 4                # harpsichord
    tmbr -p 65.41 -o 30 -i 0.0005 --decay 8 -d 8              # low piano string

Shorten `decay` to about 0.4 for a muted string. For a livelier pluck, see [Plucked strings](#plucked-strings).

## Plucked strings

`string` makes a real pluck: a bright start that mellows as it rings. `string-tone` sets how bright it rings, and `decay` how long.

    tmbr -p 196 --string 1 --string-tone 1800 --decay 3 --release 0.2 -d 3                                             # nylon guitar
    tmbr -p 196 --string 1 --string-tone 6000 --decay 5 --release 0.3 -d 4                                             # steel guitar
    tmbr -p 261.63,329.63,392,523.25 --string 1 --string-tone 3000 --decay 4 --pitch-spread 0.8 --release 0.5 -d 4     # harp chord
    tmbr -p 246.94,329.63 --string 1 --string-tone 6000 --unison 2 --detune 4 --decay 3 -v 0.5 -d 3                    # 12-string guitar, top two pairs
    tmbr -p 55 --string 1 --string-tone 1500 --decay 4 --release 0.1 -d 2                                              # bass guitar
    tmbr -p 110,164.81,220 --string 1 --decay 6 --drive 8 --cutoff 3500 --release 0.3 --mono -v 0.25 -d 4              # electric guitar, overdriven

- The 12-string guitar has the same notes as the one made of partials in [Thick sounds](#thick-sounds), so you can compare them.
- `overtones`, `rolloff` and FM don't change a string. For a mix of both, lower `string`, as in `--string 0.4 -o 2`.
- For a muted string, shorten `decay` to about 0.4.

## Bells, bars and drums

These are defined by their `ratios`.

    tmbr -p 523.25 --ratios 0.5,1,1.2,1.5,2,2.5,3,4 -l 0.6,1,0.8,0.4,0.9,0.3,0.3,0.2 --decay 4 -d 8    # church bell
    tmbr -p 1046.5 --ratios 1,2.76,5.4,8.93 --decay 3 -d 3                  # glockenspiel
    tmbr -p 261.63 --ratios 1,4,10 -l 1,0.3,0.1 --decay 0.8 -d 0.8          # marimba
    tmbr -p 110 --ratios 1,1.59,2.14,2.3,2.65,2.92 --decay 0.6 -d 0.6       # drum
    tmbr -p 180 -o 25 -i 0.02 -r 0.5 --decay 4 -d 4                         # metallic clang

- The church bell's 1.2 ratio is a minor third, which gives bells their dark color. Its 0.5 ratio is the low hum that outlasts everything else, hence the longer duration.
- The glockenspiel ratios are those of a plain metal bar. Marimba bars are carved to bring the partials to about 1, 4 and 10, which sounds more in tune.

## FM sounds

With `-o 0` each pitch is one sine wave, and all the overtones come from FM.

    tmbr -p 220 -o 0 --fm-ratio 1 --fm-depth 2 --fm-decay 3 --decay 4 -d 4            # electric piano
    tmbr -p 220 -o 0 --fm-ratio 1.4 --fm-depth 4 --fm-decay 6 --decay 6 -d 6          # bell
    tmbr -p 233.08 -o 0 --fm-ratio 1 --fm-depth 4 -a 0.08 --release 0.1 -d 3          # brass
    tmbr -p 196 -o 0 --fm-ratio 2 --fm-depth 1.5 -a 0.05 --release 0.1 -d 3           # hollow reed
    tmbr -p 55 -o 0 --fm-ratio 1 --fm-depth 3 --fm-decay 1 --decay 1.5 -d 1.5         # synth bass
    tmbr -p 220 -o 5 --fm-ratio 3.5 --fm-depth 0.5 --decay 4 -d 4                     # string with a metallic edge

- A whole `fm-ratio` stays in tune with the pitch. A ratio just off a whole number, such as 2.005, makes the sound shimmer slowly. Avoid ratios just off 1, such as 1.005: they also create a strong wave too low to hear, which uses up volume and can end in a thump.
- The electric piano, bell and bass use `fm-decay` to start bright and mellow as they ring, as real ones do. Leave it out to hear the difference.

## Filtered sounds

Subtractive synthesis: start with a buzzy wave, then remove the top with `cutoff` and add bite with `resonance`.

    tmbr -p 110 -o 60 --cutoff 800 --resonance 5 -d 3                                     # nasal synth
    tmbr -p 55 -o 100 --cutoff 400 --resonance 8 --decay 1.5 -d 1.5                       # squelchy bass
    tmbr -p 110 -o 50 --harmonics odd --cutoff 600 -a 0.05 --release 0.1 -d 3             # muted reed
    tmbr -p 220,261.63,329.63 -o 40 --cutoff 700 -a 1 --release 2 -d 6                    # warm pad: A minor
    tmbr -p 110 -o 0 --fm-ratio 2 --fm-depth 5 --cutoff 700 --resonance 3 --decay 3 -d 3  # FM with a softened top

Move the filter with `cutoff-end` and the sound changes as it plays:

    tmbr -p 55 -o 100 --cutoff 3000 --cutoff-end 150 --cutoff-time 0.4 --resonance 4 --decay 3 -d 1.5     # synth bass "wow"
    tmbr -p 110 -o 60 --cutoff 200 --cutoff-end 5000 --resonance 3 --release 0.3 -d 4                     # slow opening sweep
    tmbr -p 220,261.63,329.63 -o 40 --cutoff 3000 --cutoff-end 300 -a 0.5 --release 2 -d 6                # pad that darkens
    tmbr -p 110 -o 0 --fm-depth 5 --cutoff 200 --cutoff-end 3000 --cutoff-time 0.3 --resonance 2 -d 2     # FM "wah"

Or let it sweep up and down for as long as the sound lasts, with `cutoff-wobble`:

    tmbr -p 55 -o 100 --cutoff 500 --cutoff-wobble 2 --wobble-rate 3 --resonance 4 --release 0.1 -d 3                     # wobbling bass
    tmbr -p 110 -o 40 --cutoff 800 --cutoff-wobble 1.5 --wobble-rate 2 --resonance 4 --decay 6 -d 4                       # plucked string with auto-wah
    tmbr -p 220,261.63,329.63 -o 40 --cutoff 900 --cutoff-wobble 1 --wobble-rate 0.15 -a 1 --release 2 -d 10              # slowly shifting pad

Keep only a band with `cutoff-type band`. That removes most of the sound, so these have a higher `volume`:

    tmbr -p 220,277.18,329.63 -o 40 --cutoff 1500 --cutoff-type band --resonance 1.5 -v 0.8 -d 3                          # chord from a small radio
    tmbr -p 130.81 -o 40 --cutoff 700 --cutoff-type band --resonance 4 --vibrato 20 -a 0.1 --release 0.2 -v 0.9 -d 3      # vowel-like tone

The last is only vowel-like: a real vowel has several resonances at once, and this filter has one. Try a `cutoff` from 300 to 1000 for other colors.

Filtering makes these quieter than unfiltered sounds, so raise `volume` if needed.

## Sounds that settle

`sustain` lets a note start at full volume and then hold at a lower level, which it reaches in `sustain-time`.

    tmbr -p 233.08,293.66,349.23 -o 25 -r 0.7 -a 0.03 --sustain 0.4 --sustain-time 0.15 --release 0.1 -d 0.8                # brass stab
    tmbr -p 261.63 --ratios 0.5,1,2,3,4,8 -l 0.6,1,0.7,0.4,0.4,0.2 --sustain 0.5 --sustain-time 0.08 -d 2                   # percussive organ
    tmbr -p 55 -o 100 --cutoff 2000 --cutoff-end 300 --cutoff-time 0.25 --resonance 3 --sustain 0.5 --sustain-time 0.25 --release 0.1 -d 1     # synth bass that holds
    tmbr -p 440 -o 40 --cutoff 5000 --resonance 2 -a 0.02 --sustain 0.6 --sustain-time 0.3 --release 0.2 --vibrato 15 -d 2  # synth lead
    tmbr -p 220 -o 20 --sustain 0 --sustain-time 0.4 -d 0.5                                                                 # synth pluck that stays bright

- The synth bass closes its filter while it falls, so it gets darker and quieter together, and then holds.
- The pluck keeps all its overtones until the end, because they fade together. With `decay` the high ones would go first, as on a real string.

## Thick sounds

`unison` plays several copies of every note, and `detune` sets how far out of tune they are. The copies share the volume, so these have a higher `volume`:

    tmbr -p 220,261.63,329.63 -o 30 --unison 5 --detune 12 --cutoff 2500 -a 0.8 --release 2 -v 0.7 -d 6                     # thick saw pad: A minor
    tmbr -p 220,277.18,329.63 -o 20 -r 1.3 --unison 7 --unison-spread 1 --overtone-spread 0.2 -a 1 --release 2 -v 0.6 -d 8  # wide pad: A major
    tmbr -p 440 -o 30 --unison 7 --detune 18 --cutoff 6000 -a 0.02 --release 0.2 -v 0.6 -d 2                                # detuned synth lead
    tmbr -p 261.63,329.63,392 -o 20 -i 0.0005 --unison 2 --detune 8 --decay 3 -v 0.5 -d 3                                   # honky-tonk piano
    tmbr -p 246.94,329.63 -o 15 --unison 2 --detune 4 --decay 3 -v 0.5 -d 3                                                 # 12-string guitar, top two pairs

- With 2 copies you hear a regular pulse, which suits the piano and the guitar. The pads and the lead have more, for an even shimmer.
- A 12-string guitar has pairs of strings. The top two pairs are the same note twice, as here. In the lower four, one string is an octave higher: add that note, as in `-p 196,392`.
- Copies multiply the work: the saw pad has 3 notes × 5 copies × 31 partials = 465 sine waves. In a groove, use 3 copies or fewer overtones, to leave room for other layers.

## Driven sounds

`drive` overdrives the whole sound, like an amplifier turned up too far, and the filters then tame it. It also makes the sound louder, so these have a lower `volume`:

    tmbr -p 110,164.81,220 -o 15 --drive 8 --cutoff 3500 --decay 6 --release 0.3 --mono -v 0.25 -d 3                              # overdriven power chord
    tmbr -p 55 -o 3 --drive 15 --cutoff 1200 --release 0.1 --mono -v 0.25 -d 1.5                                                  # fuzz bass
    tmbr -p 261.63,392 --ratios 0.5,1,2,3,4,8 -l 0.6,1,0.7,0.4,0.4,0.2 --drive 3 --cutoff 4000 -v 0.25 -d 3                       # dirty organ
    tmbr -p 55 -o 60 --drive 4 --cutoff 2500 --cutoff-end 200 --cutoff-time 0.3 --resonance 8 --release 0.05 -v 0.3 -d 0.5        # acid-style bass
    tmbr -p 55 -o 0 --pitch-start 24 --pitch-time 0.05 --noise 0.1 --drive 5 --cutoff 3000 --decay 0.5 -d 0.5 --mono -v 0.3       # gritty kick
    tmbr -p 220 -o 0 --fm-depth 1 --drive 2 --decay 4 --release 0.2 -d 4                                                          # electric piano through a warm amplifier

- The power chord has no third, only a fifth and an octave. Add one, as in `-p 110,138.59,164.81`, to hear how rough it gets. For a full chord, use less drive.
- The power chord, kick and electric piano clean up as they ring, because `decay` comes before the drive.
- The acid-style bass has its filter after the drive, so the `resonance` whistles clearly on top of the grit.

## Moving sounds

`vibrato` moves the pitch, `tremolo` the loudness, and `pitch-start` lets a note glide into place.

    tmbr -p 523.25 -l 1,0.3,0.1,0.03 --noise 0.05 -a 0.1 --release 0.15 --vibrato 15 --tremolo 0.15 -d 3    # flute with vibrato
    tmbr -p 392 -o 30 -a 0.2 --release 0.3 --cutoff 4000 --vibrato 25 --vibrato-rate 5.5 -d 3               # violin
    tmbr -p 440 -o 2 -r 2 -a 0.1 --release 0.2 --vibrato 60 --pitch-start -5 --pitch-time 0.4 -d 3          # theremin
    tmbr -p 220 -o 0 --fm-depth 2 --fm-decay 3 --decay 4 --tremolo 0.4 -d 4                                 # electric piano with tremolo
    tmbr -p 50 -o 0 --pitch-start 30 --pitch-time 0.06 --decay 0.4 -d 0.4 --mono                            # punchy kick
    tmbr -p 110 --ratios 1,1.59,2.14 --pitch-start 7 --pitch-time 0.15 --decay 0.5 -d 0.5                   # tom
    tmbr -p 100 -o 20 --pitch-start 48 --pitch-time 0.3 -d 0.3                                              # laser

## Noise and percussion

`noise` adds a hiss, which the filters then shape.

    tmbr -p 55 --ratios 1,1.59,2.14 -l 1,0.4,0.25 --fm-depth 3 --fm-decay 0.15 --noise 0.08 --cutoff 3000 --decay 0.4 -d 0.4 --mono     # kick
    tmbr -p 180 --ratios 1,1.59,2.14,2.3,2.65,2.92 --noise 0.5 --low-cut 120 --cutoff 8000 --decay 0.35 -d 0.35 --mono                # snare
    tmbr --noise 1 --low-cut 7000 --decay 0.15 -d 0.15                                              # closed hi-hat
    tmbr --noise 1 --low-cut 6000 --decay 0.8 -d 0.8                                                # open hi-hat
    tmbr --noise 1 --low-cut 4000 --cutoff 9000 -a 0.05 --release 0.08 -d 0.13                      # shaker
    tmbr --noise 1 --cutoff 300 --cutoff-end 1200 --resonance 4 -a 2 --release 2 -d 5               # gust of wind
    tmbr --noise 1 --cutoff 600 --cutoff-type band --resonance 5 --cutoff-wobble 0.7 --wobble-rate 0.2 -a 1.5 --release 2 -v 1 -d 10    # wind that rises and falls
    tmbr -p 523.25 -l 1,0.3,0.1,0.03 --noise 0.08 -a 0.1 --release 0.15 -d 3                        # breathy flute

The first three are the built-in sounds `kick`, `snare` and `hi-hat` of [grooves](grooves.md#percussion). Drums use `mono` to stay in the middle.

## Wide sounds

    tmbr -p 110 -o 40 --overtone-spread 1 -a 0.5 --release 1 -d 5                                    # string section across the room
    tmbr -p 130.81,164.81,196,261.63 -o 15 --decay 4 --pitch-spread 1 --overtone-spread 0.2 -d 4     # harp, low strings on the left
    tmbr -p 220,220.7 -o 15 --pitch-spread 1 --overtone-spread 0 -d 6                                # detuned pair, one on each side

The detuned pair hardly pulses on headphones, because the two notes only meet in your head. Add `--mono` to hear the difference. To detune every note of a chord like this, use `--unison 2 --detune 3 --unison-spread 1` with `--pitch-spread 0 --overtone-spread 0` instead of extra pitches: see [Thick sounds](#thick-sounds).

## Chords and textures

    tmbr -p 220,277.18,329.63 -o 12 --decay 4 -d 4                      # plucked A major
    tmbr -p 55,82.41,110 -o 20 -r 1.2 -a 1 --release 2 -d 10            # drone
    tmbr -p 220,220.7,219.4 -o 15 -d 6                                  # chorus: one note, slightly detuned
    tmbr -p 220,220.6,261.63,329.63 -o 12 -r 1.3 -a 2 --release 3 -d 8  # slow pad: A minor
    tmbr -p 880 -o 6 -a 0.5 --decay 4 -d 4                              # soft chime that swells, then fades
    tmbr -p 440,466.16 -o 10 -d 3                                       # harsh semitone clash

The chorus lists its copies as pitches. `--unison 3 --detune 5 --unison-spread 0.5` does nearly the same, for every note of a chord: see [Thick sounds](#thick-sounds).

## Experiments

**Missing fundamental.** Silence the pitch itself and you still hear it, because your ear infers it from the overtones:

    tmbr -p 220 -l 1,1,1,1,1
    tmbr -p 220 -l 0,1,1,1,1

**Tuning by ear.** A pure fifth has a frequency ratio of exactly 3 to 2. The piano's fifth is slightly narrow, so its overtones pulse slowly:

    tmbr -p 220,330 -o 10 --mono -d 6                         # pure
    tmbr -p 220,329.63 -o 10 --mono -d 6                      # piano tuning

**Pure and tempered chords.** The notes of a pure major chord are all harmonics of one low note. For this A major chord they are harmonics 4, 6 and 10 of 55 Hz. Equal temperament, the usual piano tuning, moves them slightly so that every key is equally in tune:

| Note | Pure | Equal temperament | Difference |
|---|---|---|---|
| A3 | 220 Hz | 220 Hz | none |
| E4 | 330 Hz | 329.63 Hz | 2 cents flat |
| C♯5 | 550 Hz | 554.37 Hz | 14 cents sharp |

    tmbr -p 220,330,550 -o 12 --mono -a 0.3 --release 0.5 -d 5         # pure
    tmbr -p 220,329.63,554.37 -o 12 --mono -a 0.3 --release 0.5 -d 5   # equal temperament

The pure chord holds still because the notes' overtones line up exactly. In the tempered one they nearly meet and pulse against each other: about 9 times a second between A and C♯ (1100 and 1108.7 Hz), and a little under once a second between A and E (660 and 659.3 Hz). With `-o 0` there are no overtones to clash, and the two sound almost the same. These examples use `--mono` because stereo puts the notes partly in different ears, which weakens the pulsing.

The C♯ is an octave higher than in a close chord for a reason. In `-p 220,275,330` the notes are only 55 Hz apart, too close for the ear to separate this low, so even the pure chord flutters 55 times a second.

**One change at a time.** The same note, moving from string to metal:

    tmbr -p 110 -o 20 --decay 4 -d 4
    tmbr -p 110 -o 20 -i 0.002 --decay 4 -d 4
    tmbr -p 110 -o 20 -i 0.02 --decay 4 -d 4
