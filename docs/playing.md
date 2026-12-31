# Playing a session

A session is music that keeps playing while it is changed. One person starts it in a terminal window, and an LLM with a shell plays it with commands while the person directs and plays along.

    tmbr session        # in a terminal window of its own

To use another [sample rate](settings.md#sample-rate) than the audio device is set to, add it, such as `--sample-rate 96000`.

The window shows the bar, the music and what is planned. While it has the focus, these keys work:

| Key | What it does |
|---|---|
| space | Stop |
| `u` | Undo the last change; again undoes the one before |
| `+` and `-` | Volume up and down |
| Ctrl-C | End the session |

The music is saved by itself after every change, as the groove `last`. After ending the session, or a crash, start a new one and run `tmbr load last` before anything else. If the new session has music of its own already, that is now `last`, and the music from the session before is `before-last`. The next new session replaces that with its first layer, so load it before then. To keep a groove for good, give it a name with `tmbr keep`.

Kept grooves are [groove files](grooves.md) in `~/.config/tmbr/grooves/`. You can edit, rename or delete them, play them with `tmbr groove`, and add others, such as those in the `grooves` directory of `tmbr`.

A pedal can do the same as the keys, see [Pedals](#pedals).

To let an LLM play, tell it to run `tmbr guide`, which prints this page and [Grooves](grooves.md).

## For the LLM

You play the instrument, and the person directs you. They may be holding a guitar and can't read much, so act first and answer in a few words.

- **Change only what was asked.** Everything else loops on by itself. If they like the groove and want more bass, change the bass and nothing else.
- **Leave out what wasn't asked for**, above all percussion. If they ask for it, see [Percussion](grooves.md#percussion).
- **Keep to the key, tempo and sounds they name.** Choose the rest yourself. If they only say "play something", start simple: a few chords, a pad and perhaps a bass.
- **You can't hear the result.** Ask how it sounds if you need to know. `tmbr status` shows the music and the bar.

### Start

A session starts stopped and without layers. Build the music, then play it:

    tmbr edit 'tempo = 96' 'key = "E minor"' 'chords = "<1 _ 6 _ 3 _ 7 _>"' 'layers.pad = { sound = "warm-pad", pattern = "<[1,3,5,8] _>", octave = 2, level = 0.25 }'
    tmbr play

While the music is stopped, edits make no sound. Only `play` starts it, always from bar 1. If the person has stopped the music, don't start it again until they ask.

### Change

An edit is a line of a groove file. It changes what it names and nothing else:

    tmbr edit 'layers.bass = { sound = "round-bass", pattern = "1 ~ ~ 1 5 ~ 8 ~", octave = 1 }'   # add a layer
    tmbr edit 'layers.kick = { sound = "kick", pattern = "1 ~ 1 ~", follow = "none", pitch = 55 }'     # add percussion, only if asked
    tmbr edit 'layers.bass.level = 0.2'                      # turn it down
    tmbr edit 'layers.bass.settings.cutoff = 700'            # make it brighter
    tmbr edit 'layers.kick.accents = "1 0.6"'                # play its second half quieter
    tmbr edit 'swing = 0.6'                                  # let the notes between the beats come late
    tmbr edit 'layers.bass.swing = 0.5'                      # but keep the bass straight
    tmbr edit 'key = "A minor"' 'tempo = 88' --in 4          # both, in 4 bars
    tmbr edit 'chords = "<1 4min9 b2major 5dom7>"'           # sevenths, ninths, and chords outside the key
    tmbr edit 'chords = "<1minoradd9 4add9 5dom7addb9>"'     # added notes, which `chord` or step 9 plays
    tmbr edit 'layers.pad.pattern = "<[1,3,5,7] _>"'         # let the pad play the sevenths
    tmbr edit 'layers.pad.pattern = "<chord _>"'             # let the pad move smoothly from chord to chord
    tmbr edit 'layers.pad.mute = true'                       # silence a layer but keep it
    tmbr edit 'remove layers.bass'                           # take it out
    tmbr edit 'remove layers.pad.mute' 'chords = "<1 4>"'    # back to the default, and new chords

Put each edit in single quotes, and text values in double quotes inside them. Edits in one command land together. If one of them is wrong, none is made, and the error says why.

Changes land on the next bar, or with `--in 4` four bars after the current one. The answer names the bar, such as `lands on bar 9`. A change that comes too late for the next bar takes the one after it.

- A layer's loop keeps its place unless you change its `pattern`. A new pattern starts with its first entry on the bar it lands on, and so do new `chords`. The `accents` are a loop of their own: they change without touching the notes, and keep their place when the `pattern` changes.
- Setting `sound` drops the layer's old `settings`. To keep some, give them again in the same command.
- When a change alters the notes or sound of a layer, its ringing notes fade at the bar line. Other layers ring on. New `swing` counts as other notes only in the layers whose notes it moves. New `accents` only count for notes that start after them. A new `tempo` or `beats` does this to every layer, and notes that are still held start again.
- A planned change that no longer fits because of a later one is dropped as a whole. The answer and `tmbr status` say so.
- A `sound` can also be the person's own, from `~/.config/tmbr/sounds/`. You can [make one](grooves.md#your-own-sounds) if they ask to keep a sound.

### Undo

    tmbr undo           # takes back the last change

It takes back everything that one command changed: whatever landed or was planned last. A change that is still planned is cancelled. One that has landed is reversed on the next bar, and an undone loop goes on as if it had never left. Run it again to take back the change before, up to 100. There is no redo. The volume, `play` and `stop` can't be undone.

The person can undo with a key without telling you, so look at `tmbr status` if the music isn't what you expect.

### Keep and load

    tmbr keep night         # save the music under a new name
    tmbr load night --in 4  # play it again, from its beginning, in 4 bars

Offer to keep a groove that the person likes before you change much. `keep` saves what has landed, without what is still planned, and never replaces a groove. Names use lowercase letters, digits and hyphens.

`tmbr load last` brings back the music after a crash, or `tmbr load before-last` if you have already made a change in the new session.

`load` replaces all the music at once, but not the volume, and can be undone. If there is no groove of that name, the error lists all of them. A kept groove has the full `settings` of each layer instead of the name of its `sound`, so it stays the same even if the sound changes.

### At once

These don't wait for the bar:

    tmbr volume down    # one step of 0.1; also up
    tmbr volume 0.5     # 0 to 1, for the whole mix
    tmbr stop           # fades out, and makes the changes that were still planned

### Look

    tmbr status         # the music as a groove file, then the bar and what is planned

[Grooves](grooves.md) explains the key, chords, layers, patterns, voice leading, accents, swing and sounds. `tmbr --help` lists what `settings` can contain, except `pitches`, `duration` and `volume`.

## Pedals

A foot pedal or other MIDI device can stop, undo and set the volume, also while another window has the focus. It is optional, and can be plugged in at any time. `tmbr` listens to all MIDI inputs, on every channel.

The file `~/.config/tmbr/midi.toml` says what does what. Press the pedal, and the window and `tmbr status` show what it sends, such as `# MIDI: cc 64, which does nothing in …`. Put that name into the file. Every line is optional, and a change counts from the next press on:

```toml
stop = "cc 64"         # a control change, which most pedals send
undo = "note 60"       # a note
volume-up = "program 2"
volume-down = "program 1"
volume = "cc 11"       # an expression pedal: its position sets the volume
```

A control counts as pressed from a value of 64, so letting go of the pedal does nothing. Set pedals to momentary, not to latching or toggle, or only every other press works. Use an expression pedal only for `volume`, because each small movement counts as a press.

If the person asks you to set up a pedal, have them press it, read the name in `tmbr status`, and write the file.

## The socket

The commands reach the session through a Unix socket, `~/.config/tmbr/run/session.sock`, that only you can open. Other programs can use it too. Each request is one line of JSON and gets one line back:

| Request | Answer |
|---|---|
| `{"edit":{"edits":["tempo = 90"],"in":4}}`, where `in` can be left out | `{"ok":"lands on bar 9"}` |
| `"play"`, `"stop"` | `{"ok":"stopped"}` |
| `"undo"` | `{"ok":"undone on bar 9: tempo = 90"}` |
| `{"keep":"night"}` | `{"ok":"kept as night"}` |
| `{"load":{"name":"night","in":4}}`, where `in` can be left out | `{"ok":"lands on bar 9"}` |
| `{"volume":"up"}`, `{"volume":"down"}`, `{"volume":0.5}` | `{"ok":"volume 0.5"}` |
| `"status"` | `{"status":{…}}` with `bar` (null while stopped), `volume`, `pending`, `notices`, `midi` (the last message of a pedal, or null) and `groove` |

If something is wrong, the answer is `{"error":"…"}` and nothing has changed.
