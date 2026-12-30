# Playing a session

A session is music that keeps playing while it is changed. One person starts it in a terminal window, and an LLM with a shell plays it with commands while the person directs and plays along.

    tmbr session        # in a terminal window of its own

The window shows the bar, the music and what is planned. While it has the focus, these keys work:

| Key | What it does |
|---|---|
| space | Stop |
| `+` and `-` | Volume up and down |
| Ctrl-C | End the session |

Ending the session forgets the music. To keep it, save the status first: `tmbr status > my-groove.toml` writes a [groove file](grooves.md) that `tmbr groove` can play.

To let an LLM play, tell it to run `tmbr guide`, which prints this page and [Grooves](grooves.md).

## For the LLM

You play the instrument, and the person directs you. They may be holding a guitar and can't read much, so act first and answer in a few words.

- **Change only what was asked.** Everything else loops on by itself. If they like the groove and want more bass, change the bass and nothing else.
- **Leave out what wasn't asked for**, above all percussion.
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
    tmbr edit 'layers.bass.level = 0.2'                      # turn it down
    tmbr edit 'layers.bass.settings.cutoff = 700'            # make it brighter
    tmbr edit 'key = "A minor"' 'tempo = 88' --in 4          # both, in 4 bars
    tmbr edit 'layers.pad.mute = true'                       # silence a layer but keep it
    tmbr edit 'remove layers.bass'                           # take it out
    tmbr edit 'remove layers.pad.mute' 'chords = "<1 4>"'    # back to the default, and new chords

Put each edit in single quotes, and text values in double quotes inside them. Edits in one command land together. If one of them is wrong, none is made, and the error says why.

Changes land on the next bar, or with `--in 4` four bars after the current one. The answer names the bar, such as `lands on bar 9`. A change that comes too late for the next bar takes the one after it.

- A layer's loop keeps its place unless you change its `pattern`. A new pattern starts with its first entry on the bar it lands on, and so do new `chords`.
- Setting `sound` drops the layer's old `settings`. To keep some, give them again in the same command.
- When a change alters the notes or sound of a layer, its ringing notes fade at the bar line. Other layers ring on. A new `tempo` or `beats` does this to every layer, and notes that are still held start again.
- A planned change that no longer fits because of a later one is dropped as a whole. The answer and `tmbr status` say so.

### At once

These don't wait for the bar:

    tmbr volume down    # one step of 0.1; also up
    tmbr volume 0.5     # 0 to 1, for the whole mix
    tmbr stop           # fades out, and makes the changes that were still planned

### Look

    tmbr status         # the music as a groove file, then the bar and what is planned

[Grooves](grooves.md) explains the key, chords, layers, patterns and sounds. `tmbr --help` lists what `settings` can contain, except `pitches`, `duration` and `volume`.

## The socket

The commands reach the session through a Unix socket, `~/.config/tmbr/run/session.sock`, that only you can open. Other programs can use it too. Each request is one line of JSON and gets one line back:

| Request | Answer |
|---|---|
| `{"edit":{"edits":["tempo = 90"],"in":4}}`, where `in` can be left out | `{"ok":"lands on bar 9"}` |
| `"play"`, `"stop"` | `{"ok":"stopped"}` |
| `{"volume":"up"}`, `{"volume":"down"}`, `{"volume":0.5}` | `{"ok":"volume 0.5"}` |
| `"status"` | `{"status":{…}}` with `bar` (null while stopped), `volume`, `pending`, `dropped` and `groove` |

If something is wrong, the answer is `{"error":"…"}` and nothing has changed.
