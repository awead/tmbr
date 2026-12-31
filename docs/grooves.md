# Grooves

A groove is a TOML file with a tempo, a key, a chord sequence and any number of layers that loop over it. `tmbr` keeps the time and plays it until you press Ctrl-C:

    tmbr groove grooves/warm-pad.toml               # a slow pad over four chords
    tmbr groove grooves/night-drive.toml            # the same chords with a bass and an arpeggio
    tmbr groove grooves/slow-bells.toml             # slower, with an upright-style bass, bells and drum fills
    tmbr groove grooves/bright-bells.toml           # bright bells, a plucked arpeggio, bass and hi-hats
    tmbr groove grooves/acid-line.toml              # an overdriven bass line, a wide pad and a kick
    tmbr groove grooves/blues-shuffle.toml          # a twelve-bar blues with swing and accents
    tmbr groove grooves/smooth-chords.toml          # chords outside the key, with smooth voice leading
    tmbr groove grooves/slow-beat.toml              # only the drums
    tmbr groove grooves/simple-beat.toml            # the built-in kick, snare and hi-hat
    tmbr groove grooves/night-drive.toml -v 0.3     # quieter

To change the music while it plays, use a [live session](playing.md) instead, where the same keys are edited one at a time.

`--volume` (`-v`) sets the loudness of the whole mix, from 0 to 1. The default is 1. `--sample-rate` sets the [sample rate](settings.md#sample-rate) of the audio device, such as 96000.

## A complete example

```toml
tempo = 96                      # beats per minute, 20 to 400
beats = 4                       # beats in a bar, 1 to 32
key = "E minor"                 # a note and a mode
chords = "<1 _ 6 _ 3 _ 7 _>"    # Em, C, G and D, two bars each
strict = false                  # true refuses notes outside the key
tuning = "equal"                # or pure
reference = 440                 # Hz of the A above middle C, 400 to 480

[layers.pad]
sound = "warm-pad"
pattern = "<[1,3,5,8] _>"       # four notes together, held for two bars
octave = 2
level = 0.25

[layers.bass]
sound = "round-bass"
pattern = "1 ~ ~ 1 5 ~ 8 ~"     # eighth notes and rests
octave = 1
settings = { cutoff = 700 }     # brighter than the built-in sound

[layers.drone]
pattern = "1"
octave = 3
follow = "key"                  # stays on E whatever the chord
level = 0.05

[layers.tick]
pattern = "1 1 1 1"
accents = "1 0.5 0.7 0.5"       # the first beat is the loudest
follow = "none"                 # not part of the harmony
pitch = 1000
settings = { overtones = 0, decay = 0.05 }
level = 0.05
```

Only `tempo`, `key` and one layer with a `pattern` are required.

## The whole groove

| Key | Default | Meaning |
|---|---|---|
| `tempo` | | Beats per minute. In 6/8, count the eighths |
| `beats` | 4 | Beats in a bar: 3 for a waltz, 6 for 6/8 |
| `key` | | A note from `A` to `G`, with `#` or `b` if needed, and a mode: major, minor, dorian, phrygian, lydian, mixolydian or locrian |
| `chords` | `"1"` | The chord sequence: a [pattern](#patterns) of steps, without `~` or `,`. A step can have a type, such as `5dom7`. See [Chords](#chords) |
| `swing` | 0.5 | How much of each pair of notes the first one gets, 0.5 to 0.75; 0.5 is none. See [Swing](#swing) |
| `swing-grid` | 8 | Which notes swing: 8 for eighths, 16 for sixteenths |
| `strict` | false | Refuses `b` and `#` in the layers, and [chords](#chords) with notes outside the key, so every note is in the key. A layer with `follow = "none"` can have any `pitch` |
| `tuning` | `"equal"` | `"equal"` matches guitars and pianos. `"pure"` tunes each note as a simple ratio to the first note of the key: chords on step 1 are smooth, but some others, such as the one on step 2 of a major key, are rough |
| `reference` | 440 | The A to tune to. Use it if your instrument isn't at 440 Hz |

## Layers

Each layer is a table named `[layers.name]`. Names use lowercase letters, digits and hyphens.

| Key | Default | Meaning |
|---|---|---|
| `pattern` | | What it plays. See [Patterns](#patterns) |
| `sound` | | A [sound](#sounds) to start from, built-in or your own. Without one, it is the plain sound of `tmbr` |
| `settings` | | Changes to the sound, with the names from [Settings](settings.md). `pitches`, `duration` and `volume` aren't allowed, because the pattern and `level` set them |
| `octave` | 3 | Octave of step 1, 0 to 9, as on a piano: middle C starts octave 4, and a guitar's lowest string is E in octave 2 |
| `level` | 0.3 | Loudness, 0 to 1. A chord is as loud as a single note |
| `accents` | `"1"` | How loud each note is, as a share of `level`. See [Accents](#accents) |
| `mute` | false | Silences the layer |
| `swing`, `swing-grid` | those of the groove | [Swing](#swing) for this layer only |
| `follow` | `"chords"` | What steps count from: `"chords"`, `"key"` to stay put when the chord changes, or `"none"` to play `pitch` for every step |
| `pitch` | | Hz, only with `follow = "none"` |

If the layers together would go above full volume, a limiter turns the whole mix down for a moment. If you hear it dip, lower the levels or `--volume`.

## Patterns

A pattern fills one bar and repeats. Numbers are steps of the key: in E minor, 1 is E, 3 is G and 8 is the next E.

| Write | Meaning | Example |
|---|---|---|
| spaces | Split the bar evenly | `1 3 5 8` plays four quarter notes in 4/4 |
| `~` | Rest | `1 ~ ~ 5` |
| `_` | Hold the note before it longer | `1 _ _ 5` |
| `[ ]` | Fit several notes into one place | `1 [3 5] 8` |
| `,` inside `[ ]` | Play together | `[1,3,5]` |
| `< >` | A different entry each bar | `<1 6 3 7>` |
| `_` inside `< >` | Hold the entry before it for another bar | `<1 _ 5 _>`, only if the `< >` is the whole pattern |
| `chord` | All notes of the current chord, led smoothly from the one before. See [Voice leading](#voice-leading) | `<chord _>` |
| `b` or `#` before a step | A semitone lower or higher. In `chords`, it also needs a [type](#chords) | `b5`, `#7` |

Layers count their steps from the current chord. Over the chord on step 6 of E minor, which is C, the pattern `[1,3,5]` plays C, E and G. A note keeps the chord it starts on. The type of each chord comes from the key, so step 5 of a minor key is a minor chord, unless you give it another [type](#chords).

The notation is a small part of [TidalCycles' mini-notation](https://tidalcycles.org/docs/reference/mini_notation/), and other Tidal symbols are errors. Unlike in Tidal, steps count from 1.

Patterns of different lengths drift against each other, which suits ambient music: try `<1 ~ ~ 5 ~>` over `<8 ~ 7>`.

## Chords

A number in `chords` is a chord of the key. To get another chord, write its type right after the number, and `b` or `#` before the number if the chord starts on a note outside the key:

    key = "A minor"
    chords = "<1 b2major 5dom7 1min7>"    # Am, Bb, E7, Am7

    [layers.pad]
    sound = "warm-pad"
    pattern = "[1,3,5,7]"                 # 7 adds the seventh
    octave = 2

| Type | Chord | Semitones of steps 1, 3, 5, 7, 9, 11 and 13 |
|---|---|---|
| `major` | Major | 0 4 7 |
| `minor` | Minor | 0 3 7 |
| `dim` | Diminished | 0 3 6 |
| `aug` | Augmented | 0 4 8 |
| `sus2` | Suspended second | 0 2 7 |
| `sus4` | Suspended fourth | 0 5 7 |
| `maj7` | Major seventh | 0 4 7 11 |
| `dom7` | Dominant seventh, as in G7 | 0 4 7 10 |
| `min7` | Minor seventh | 0 3 7 10 |
| `minmaj7` | Minor with a major seventh | 0 3 7 11 |
| `m7b5` | Half-diminished | 0 3 6 10 |
| `dim7` | Diminished seventh | 0 3 6 9 |
| `maj9` | Major ninth | 0 4 7 11 14 |
| `dom9` | Dominant ninth, as in G9 | 0 4 7 10 14 |
| `min9` | Minor ninth | 0 3 7 10 14 |
| `maj11` | Major eleventh | 0 4 7 11 14 17 |
| `dom11` | Dominant eleventh | 0 4 7 10 14 17 |
| `min11` | Minor eleventh | 0 3 7 10 14 17 |
| `maj13` | Major thirteenth, with a raised eleventh | 0 4 7 11 14 18 21 |
| `dom13` | Dominant thirteenth | 0 4 7 10 14 17 21 |
| `min13` | Minor thirteenth | 0 3 7 10 14 17 21 |

Any type can be followed by more notes, one or several. They add no seventh: `1majoradd9` is a major chord with a ninth, and `5dom7addb9` a dominant seventh with a flat ninth.

| Added | Step | Semitones | Where it is common |
|---|---|---|---|
| `add9` | 9 | 14 | `majoradd9`, `minoradd9` |
| `addb9` | 9 | 13 | `dom7addb9` |
| `add#9` | 9 | 15 | `dom7add#9` |
| `add11` | 11 | 17 | `minoradd11`; in a major chord it clashes with the 3 |
| `add#11` | 11 | 18 | `maj7add#11`, `dom7add#11` |
| `add13` | 13 | 21 | `majoradd13`, the same notes as a sixth chord |
| `addb13` | 13 | 20 | `dom7addb13`; it clashes with the 5 |

- Without a type, as in `4add9`, the rest of the chord comes from the key. The added note doesn't: `add9` is always 14 semitones above the root, in the key or not.
- Each step can only be set once, so write `5dom7addb9`, not `5dom9addb9`. There is no `addb11`, which would be the major third again, nor `add#13`, which would be a minor seventh.
- The type says what the steps of the layers mean, not which of them play. A layer with `[1,3,5]` plays three notes over `5dom7`; the seventh sounds only where a pattern has step 7, and the ninth of `5dom9` or `5add9` only where it has step 9.
- Steps 8, 10, 12 and 14 are 1, 3, 5 and 7 an octave higher, and 2, 4 and 6 are 9, 11 and 13 an octave lower. Steps that the type doesn't set stay in the key.
- Don't write out all of a large chord: it gets muddy. In `maj11` and `dom11`, the 3 clashes with the 11, so leave one of them out, as in `[1,5,7,9,11]`. For a thirteenth, `[1,3,7,13]` is enough. `chord` [does this for you](#voice-leading).
- With `b` or `#` the type is required: `b7major`, not `b7`. Don't write `57` for a seventh chord on step 5: that is step 57. Write `5dom7`. In the same way, `59` is not a ninth chord, but `5dom9` is.
- With `strict`, all steps of a type count, also those that `chord` leaves out. So a major key allows `4maj13` but not `1maj13`, whose raised eleventh is outside the key.
- `follow = "key"` ignores the chords, so such a layer can clash with one outside the key.

A single note outside the key needs only `b` or `#` in a layer's pattern: `1 b2 2 3`. Every note can be reached this way. So can any other chord, of two notes or more: `[1,b5]`, or `[1,b2,5,#7]`. Over a chord with a type, `b` and `#` count from the note of that chord, so over `5dom7`, `b3` is its minor third.

## Voice leading

There are two ways to play a chord in a layer. Written out, as in `[1,3,5]`, it plays exactly those notes, so the whole shape jumps along with the chords. With the word `chord`, `tmbr` chooses the notes, so that each voice moves as little as possible:

    key = "A minor"
    chords = "<1 6 3 7>"

    [layers.pad]
    sound = "warm-pad"
    pattern = "chord"     # A C E, A C F, G C E, G B D

- `chord` plays the notes of the chord that is sounding, also one with a [type](#chords). It has three voices, four if any type in `chords` is a seventh, or five with a ninth, eleventh or thirteenth, and one more for each added note, up to seven. Over a smaller chord, the voices left over double some of its notes.
- Of the larger chords, it plays five notes: 1, 3, 5, 7 and 9 of a ninth, 1, 5, 7, 9 and 11 of `maj11` and `dom11`, 1, 3, 7, 9 and 11 of `min11`, and 1, 3, 7, 9 and 13 of a thirteenth. To hear others, write the chord out. Added notes are always played, so also write it out to leave out a note that clashes with one, as in `[1,3,7,13]` over `5dom7addb13`.
- Five voices or more are close together, so try a higher `octave` if they sound muddy.
- The voices begin at the notes of the key's own chord, 1, 3 and 5, in the layer's `octave`, and go to the nearest notes of the first chord from there.
- A chord that is written out sets the voices for each `chord` after it: every note is a voice, in the order written. After `[1,5,10]` in `<[1,5,10] chord chord chord>`, the first voice goes on from 1, the second from 5 and the third from 10. So this is how to choose the voicing, and the number of voices. If there are fewer voices than notes in a chord, the last voice splits.
- Written chords that follow each other work the same way, but you lead them: the first note of one goes to the first note of the next, and so on. With [`pitch-spread`](settings.md#pitch-spread), that order is also the place of each voice, from left to right.
- A single note, such as those of a melody, doesn't change the voices.
- No voice goes further than seven semitones up or down from where it began, so the chords stay in their register. In octave 0, that can be too low to play.
- The voices begin again whenever the pattern and `chords` begin together again, after 64 bars at most, and when a change to either lands. So a loop sounds the same each time.
- `chord` needs `follow = "chords"`, the default. Chords with custom notes have to be written out.

The bass usually sounds better on the root than led: give it a layer of its own, with `1`.

## Accents

`accents` makes some notes of a layer louder than others, so that it sounds less like a machine. It is a loop of numbers from 0 to 1, separate from the notes, and each note's loudness is `level` times the number it starts on:

    [layers.hats]
    sound = "hi-hat"
    pattern = "1 1 1 1 1 1 1 1"
    accents = "1 0.1 0.4 0.1 1 0.1 0.4 0.2"
    follow = "none"
    pitch = 1000
    level = 0.25

For a gentler feel, bring the numbers closer together, such as `1 0.4 0.7 0.4`.

- It is written like a [pattern](#patterns), with `_`, `[ ]` and `< >`, but without `~` and `,`. Use 0 for a silent note.
- The bar is split by the numbers, not by the notes: with `1 0.5`, every note in the second half of the bar is at half the level.
- `<1 0.6>` plays every other bar quieter. `accents = "<0.2 0.4 0.6 0.8 1>"` gets louder over five bars, then starts again.
- Accents only make notes quieter than `level`, so raise it if the layer gets too quiet. To give a number to one note of a chord only, put that note in a layer of its own.
- They change the loudness, not the tone. A real drum also sounds brighter when it is hit harder.
- Use clear differences, such as 1 and 0.5: 0.9 is less than 1 dB quieter than 1. Avoid 0 for many notes: silent notes still count towards the [limits](#limits), so use `~` in the pattern instead.

## Swing

Swing makes the notes between the beats come late, so that pairs of notes go long, short, long, short. Set it for the whole groove, above the layers, and in any layer that should differ:

    swing = 0.66

    [layers.bass]
    swing = 0.5       # this layer stays straight

| `swing` | Feel |
|---|---|
| 0.5 | Straight |
| 0.55 to 0.6 | Relaxed |
| 0.67 | Shuffle: the first note is twice as long as the second, as in triplets |
| 0.75 | The first note is three times as long: stiff, like a march |

- `swing-grid = 8` swings eighth notes, two in each beat, and suits blues and jazz. With 16, sixteenths swing, four in each beat, and the eighths stay in place, which suits funk and hip-hop. Both count a beat as a quarter note.
- A layer that only plays on the beat, such as a snare on 2 and 4, sounds the same with any swing. Write notes between the beats to hear it, such as `1 1 1 1 1 1 1 1`.
- Everything between the beats moves, not only the note in the middle, and notes that follow each other still do. So avoid swing in a layer with triplets, such as `[1 1 1] 1 1 1`: they come out uneven. Give that layer `swing = 0.5`.
- In 6/8 with `beats = 6`, `swing-grid = 8` would split each eighth note, so it does nothing to a pattern of eighths. The meter swings by itself.
- A note keeps the chord and the accent it was written on, even if it now starts later.

## Sounds

| Name | Sound |
|---|---|
| `warm-pad` | Hollow, slow swell and fade, spread wide |
| `round-bass` | Soft bass |
| `glass` | Small, clear bell |
| `pluck` | Plucked string, between a guitar and a harp |
| `kick` | Bass drum, for `pitch = 55` |
| `snare` | Snare drum, for `pitch = 180` |
| `hi-hat` | Closed hi-hat, for any `pitch`, as it has none |

A note's `release` comes after its length in the pattern, so chords can overlap. That is why the pad flows from one chord into the next. In a single sound, `release` is part of the duration instead.

`attack` is part of the note's length. `warm-pad` takes 2 seconds to swell, so give it notes of at least that long. With `sustain`, the fall to that level goes on through the release too. A note gets there if its length and `release` together are longer than the `attack` and `sustain-time`, so with a short release, short notes stay louder than long ones. A sound with `decay` still stops at the end of its note, so add `release` to let short notes ring. Without `cutoff-time`, a filter glide to `cutoff-end` lasts through the release too, so set it if the filter moves too slowly.

With [`drive`](settings.md#drive), notes of a layer that start together and last equally long are driven together, as one sound. Fifths and octaves such as `[1,5,8]` sound strong, but thirds get rough. For a cleaner chord, use less drive or put its notes in separate layers. Other notes, and other layers, are each driven separately. Drive also makes a layer louder, so lower its `level`. Don't double a driven layer with a clean one on the same notes: drive delays the sound by half a millisecond, so around 1000 Hz the two cancel out. Use less drive instead.

`pluck` suits arpeggios. Each note stops soon after its place in the pattern, so raise `release` to let the strings ring into each other:

    [layers.harp]
    sound = "pluck"
    pattern = "1 5 8 10 12 10 8 5"
    settings = { release = 1.5 }

### Percussion

Drums don't follow the harmony, so their layers need `follow = "none"` and a `pitch` in Hz. Without them, the drum changes its pitch with every chord:

    [layers.kick]
    sound = "kick"
    pattern = "1 ~ ~ 1 1 ~ ~ ~"
    follow = "none"
    pitch = 55

- A lower `pitch` makes a kick or snare sound bigger.
- For a punchier kick, add `settings.pitch-start = 24` and `settings.pitch-time = 0.05`.
- For an open hi-hat, set `settings.decay = 0.8` and give it longer notes.
- To make a snare softer, lower `settings.noise` or `settings.cutoff`.

### Your own sounds

A TOML file in `~/.config/tmbr/sounds/` is a sound too. The file `soft-organ.toml` there makes the sound `soft-organ`:

    levels = [1, 0.5, 0.2, 0.3]
    attack = 0.05
    release = 0.2
    cutoff = 1500

It can have every option in [Settings](settings.md) except `pitches`, `duration` and `volume`. Its name uses lowercase letters, digits and hyphens. If it has the name of a built-in sound, yours is used.

In a session, a layer keeps its sound as it was when you set it. After changing the file, set the layer's `sound` again to hear the difference.

## Limits

About 1000 sine waves can sound at once on a device at 48000 Hz, 500 at 96000 Hz and 250 at 192000 Hz. Every pitch and every overtone is one, a `chord` has as many pitches as voices, FM triples that, each `unison` copy counts in full, so 7 copies are 7 times as many, each note's noise counts as one more, a [`string`](settings.md#string) as three for each pitch and copy, or five with `vibrato` or `pitch-start`, each note's `cutoff` and `low-cut` as three each, a `cutoff-wobble` as two more, `drive` as 32 for each note at 48000 Hz, 16 at 96000 and 8 at 192000, `vibrato`, `tremolo` and `pitch-start` together as three, and notes that are still fading count too. A groove that could go above the limit is refused before it plays, and so is a change in a session. For a thick sound that fits, use 3 copies or lower `settings.overtones`. With `string = 1` there are no overtones to count, so plucked notes are light.
