---
name: 'tmbr as an instrument'
type: architecture-spine
purpose: build-substrate
altitude: initiative
paradigm: 'single-writer session with thin clients around a pure music core'
scope: 'Live sessions in which an LLM plays tmbr and a person directs it, alone or as a track in Ableton Live'
status: final
created: '2026-12-29'
updated: '2026-12-31'
binds: [all]
sources: ['AGENTS.md', 'src/']
companions: []
---

# Architecture Spine — tmbr as an instrument

## Design Paradigm

One running session owns the music. Clients (the LLM through `tmbr` commands, the pedal, later MCP or a listener) only send it commands. The music core is pure: no audio, clock, files or sockets.

| Layer | Modules |
| --- | --- |
| Clients | `cli`, `window`, `midi` |
| Protocol | `command` |
| Owner | `session`, `library` |
| Pure core | `arrangement`, `notation`, `music` |
| Audio | `engine`, `link`, `sound`, `additive`, `fm`, `subtractive`, `stereo`, `noise`, `movement`, `unison`, `drive`, `string` |

## Invariants & Rules

Rules marked [PLANNED], and what other rules say about Link, wait for the test in step 7 of the build order and may change with its result. All others are in force.

```mermaid
flowchart TD
  cli --> command
  window --> command
  midi --> command
  session --> command
  session --> window
  session --> midi
  command --> arrangement
  cli --> session
  cli --> window
  cli --> engine
  cli --> arrangement
  cli --> sound
  session --> arrangement
  session --> engine
  session --> library
  session --> link
  cli --> library
  command --> library
  library --> arrangement
  library --> sound
  arrangement --> notation
  arrangement --> music
  arrangement --> sound
  engine --> arrangement
  engine --> sound
  engine --> link
  sound --> synth[additive, fm, subtractive, stereo, noise, movement, unison, drive, string]
```

An arrow means "calls or uses"; there are no other dependencies between modules. `session` starts `window` and `midi` and gives them a channel to send commands on; they never call it. `link` is built in step 8 and calls no other module. `cli` uses `window` only to give the terminal back when the program ends early, and `engine` and `arrangement` to open the player and for `tmbr groove`. `command` holds only message types and the socket client; `session` serves them. `arrangement` uses `sound` only for the options, not for audio. `library` reads and writes the user's files; `arrangement` gets its sounds through a function it is given, and `command` uses `library` only for the directory of the socket.

### AD-1 — Only the session changes the music

- **Binds:** all
- **Prevents:** the pedal, the LLM and later clients overwriting each other
- **Rule:** Every change is a `command` handled by `session`, one at a time in order of arrival, except that `stop` and the master volume never wait. The pedal and the window's keys run inside the session process but use the same commands. One session per user; a second one refuses to start.

### AD-2 — Only the engine keeps time

- **Binds:** `engine`, `session`, all clients
- **Prevents:** clocks that drift apart
- **Rule:** Time is the count of audio samples generated. Everyone else speaks in bars, numbered from 1 at `play`. Tempo and beats per bar belong to the arrangement and change only on a bar line. Tempo is beats per minute; in 6/8 a beat is an eighth. With Link, AD-18 replaces the count of samples and lets a tempo from Live change within a bar.

### AD-3 — When a change lands

- **Binds:** `command`, `session`, `engine`
- **Prevents:** each client timing changes differently
- **Rule:** Musical changes land on the next bar line by default, or `in N` bars: the current bar plus N, counted when the session receives the command, so `in 1` is the default. If the change can't be ready in time it moves to a later bar. The reply is sent once the bar is certain and names it; the bar then never moves. Changes for the same bar apply in order of arrival. `stop` and the master volume act at once, so they apply to blocks already generated.

### AD-4 — Stopped means stopped

- **Binds:** `session`, all clients
- **Prevents:** a late LLM edit restarting music the user has stopped
- **Rule:** A session starts stopped and empty. While stopped, edits and `undo` apply immediately and make no sound, and `in N` is refused. Only `play` starts sound, at bar 1, and with Link also the start of Live (AD-20); while playing it changes nothing. No edit ever starts it. `stop` fades out and applies pending changes to the stopped music.

### AD-5 — Edits are grouped, complete or refused

- **Binds:** `command`, `session`, `arrangement`
- **Prevents:** half-applied changes, and rewriting parts nobody asked to change
- **Rule:** A command carries one or more edits that land on one bar. The group is checked against the music expected at that bar, including pending groups, and all of it applies or none. If a later command makes a pending group invalid, the whole group is dropped, and `status` and the window say so. An edit names what it changes and leaves the rest alone. An error says which edit failed and what would be accepted. `arrangement` defines the edits; `command` only carries them. An edit is lines of a groove file, or `remove` and a path.

### AD-6 — The session remembers, not the LLM

- **Binds:** `session`, `arrangement`
- **Prevents:** a good groove being lost
- **Rule:** `undo` takes back the group that landed or was accepted last: cancelled if still pending, reversed on the next bar if it has landed. An undo is not itself a group, so pressing twice takes back two, also within one bar; there is no redo. The reply and the window name what was undone. The last 100 landed groups can be undone. `keep <name>` saves the music without pending changes, but with a pending undo already made, and refuses a name in use. Loading a groove is an ordinary, undoable edit. Master volume, `play` and `stop` are not undone. The session saves the groove `last` after every landed group unless the music is empty, so a crash or lost audio device loses nothing. The first time, it renames the `last` of the session before to `before-last`.

### AD-7 — One kind of layer

- **Binds:** `arrangement`, `engine`
- **Prevents:** separate models for background and loops
- **Rule:** A layer is a name, a sound, a pattern, an octave, a level, accents, a mute switch, a swing if it differs from that of the arrangement, and what it follows: `chords` (default), `key`, or `none`. It holds its own copy of the sound's settings; the sound's name only picks the starting point, and an edit may change single settings. A sound's file is read when an edit sets the sound, not again later. Ambient background is a layer with a long pattern and slow sound. Percussion is a layer that follows `none`: it has a pitch in Hz that every step plays, whatever the key. It exists only once asked for.

### AD-8 — Notes are scale steps

- **Binds:** `notation`, `music`, `arrangement`
- **Prevents:** wrong notes by accident, and layers that ignore a key change
- **Rule:** Steps count from 1; 8 is the octave of 1, and lower notes use the layer's octave. In a layer that follows `chords`, step `s` over chord `c` is scale step `c + s - 1`, unless the chord has a type: that sets steps 1, 3 and 5, and in larger chords 7, 9, 11 and 13, in every octave, so 2 is the 9 an octave lower. Notes added to a type, such as `add9`, set one of the last three. The other steps stay in the key. `b` or `#` before a step shifts it by a semitone, in layers and before the root of a chord with a type. With `strict` on, both are refused in layers, and so is a chord whose type has a note outside the key. The entry `chord` plays the chord, at most five notes of its type and all added ones: `music` leads each voice the shortest way from the chord before, within seven semitones of where it began. Notes written together play as they are and become the voices, in order. Voices are found from the arrangement and the bar alone, never remembered, so undo and restarts give the same notes. Only `music` turns steps into Hz, from the key, mode, tuning and reference pitch: equal temperament at A = 440 by default.

### AD-9 — Patterns use a subset of Tidal's mini-notation

- **Binds:** `notation`, chord sequences, layers, saved grooves
- **Prevents:** competing notations, and symbols that mislead an LLM that knows Tidal
- **Rule:** One pattern spans one bar, split evenly by spaces. `~` rests; `_` holds the step or group before it, and inside `< >` holds it for another bar; `[ ]` groups; `,` inside `[ ]` plays together; `< >` takes the next entry each bar. Each means what it means in Tidal, except that `< >` starts at its first entry (AD-10). Steps from 1, `b`, `#` chord types such as `5dom7` and the word `chord` are tmbr's own (AD-8). Anything else is an error. Accents use the same parser with numbers from 0 to 1 in place of steps, without `~` and `,`: each note's loudness is the level times the accent it starts on. They stay apart from the pattern, so that a client can change either alone. Swing is a setting too, not a symbol: `arrangement` applies it to the finished events, after each has its chord and accent, and the beat never moves. Chord sequences use the same parser without `~` and `,`, with an optional type after each step, and may start with several chords.

### AD-10 — Where a loop starts

- **Binds:** `arrangement`, `engine`
- **Prevents:** loops entering halfway or slipping against each other
- **Rule:** The arrangement stores the bar at which each pattern, accents and chord sequence was set, and it begins there with its first entry. Setting it to what it already is, or changing anything else, keeps its place. Undo restores the earlier start bar. `play` sets every start to bar 1, also in the undo history. Loading a groove sets every start to its landing bar; grooves don't store start bars.

### AD-11 — What rings on

- **Binds:** `engine`
- **Prevents:** clashing leftovers, and cuts in layers nobody changed
- **Rule:** When an edit or undo changes key, chords, tuning, sound, pattern, pitch or octave, or the length of a bar, or moves notes by a new swing, or removes a layer, notes of the affected layers fade at the bar line, and a note the pattern still holds there starts again with the new values. All other notes ring on, also when the sequence moves to its next chord: a note keeps the chord it started on, and its accent. A tempo from a Link peer is not an edit and cuts nothing (AD-18).

### AD-12 — The audio thread never waits

- **Binds:** `engine`, `session`
- **Prevents:** dropouts
- **Rule:** The audio thread does no locking, allocation, file access, parsing or waiting. It plays blocks of finished samples, and applies to them only what must be heard at once: the master volume, the limiter after it and the fade of `stop`. The blocks are what the engine generates about 0.2 seconds ahead on another thread; used blocks go back to it. It gets one endless `Source`, given to rodio once. `engine` decides what is too heavy for real time; any group that would exceed it is refused.

### AD-13 — One event, one `Tone`

- **Binds:** `engine`, `sound`
- **Prevents:** a second synthesis path, or chords that lose their stereo spread
- **Rule:** Notes in a layer that start together and last equally long are one `Tone` with several pitches; others are separate `Tone`s. The layer supplies pitches and the pattern the length; a sound never contains them. The sound's release follows that length, so notes overlap. `Tone` follows the synthesis rules in `AGENTS.md`, unchanged.

### AD-14 — The engine keeps the mix from clipping

- **Binds:** `engine`
- **Prevents:** clipping, and layers changing volume when another is added
- **Rule:** Levels and mutes are plain gains that only `engine` applies, to a layer's mix, so they also act on ringing notes; they are never rescaled to fit. One limiter on the full mix, after the master volume, turns both channels down together, also when the mix goes to Live. No sample exceeds 1.0, not even the first of a peak; rodio's `Limit` doesn't guarantee that.

### AD-15 — One local protocol

- **Binds:** `command`, all clients
- **Prevents:** an interface with its own rules or private access
- **Rule:** One JSON object per line over a Unix socket that only the user can open; one reply per command. Unknown fields are errors. `command` alone defines the socket's path. A socket nobody answers on is replaced. `status` returns the bar, the full arrangement and pending changes. No network port, except those Link opens with `--link`.

### AD-16 — Single sounds stay as they are

- **Binds:** `cli`, `sound`
- **Prevents:** breaking today's command line and config files
- **Rule:** `tmbr` without a subcommand plays one sound and exits, needing no session. [ADOPTED]

### AD-17 — The keyboard does everything the pedal does

- **Binds:** `window`, `midi`, `session`
- **Prevents:** a control that needs hardware the user hasn't plugged in
- **Rule:** `stop`, `undo` and volume up and down each have a key in the session's window and a `tmbr` command, and the window shows the keys. MIDI is optional: a session starts and runs the same without a device, and finds one that is plugged in later. No message does anything until the user's `midi.toml` names it; `status` shows the last one. Keys and pedals don't wait for answers. No control exists only on MIDI.

### AD-18 — With Link, the beat comes from Link [PLANNED]

- **Binds:** `engine`, `link`, `session`, `arrangement`
- **Prevents:** `tmbr` and Live drifting apart, and two owners of the tempo
- **Rule:** `tmbr session --link` joins the Link session; without it `tmbr` uses no network. While linked, Link's timeline owns tempo and beat, and `engine` places each block by the beat at which it will be heard. The arrangement's `tempo` mirrors Link's.
  - A tempo from a peer, such as Live, is followed as soon as the blocks already generated have played. The session records it in the music and in `last`, but not as a group: `undo` doesn't take it back, and restores an older tempo only if the group it undoes set one.
  - A peer's tempo never cuts or restarts a note, however often it changes. Notes that sound keep the length they started with, and only later ones get the new tempo, so a long note may once leave a gap or overlap.
  - A tempo edit from `tmbr` lands on its bar line (AD-3), and is given to Link for that moment.
  - Loading a groove while `tmbr` or a peer is playing keeps the tempo in use. Otherwise the groove sets it.
  - Bar 1 falls on a bar line of Link, with `beats` as its quantum. Later bars are counted from there. Link doesn't share the time signature, so the user sets it in Live.
  - A peer's tempo can't be refused. If it makes the music too heavy (AD-12), the music plays on with a notice; below 20 or above 400, `tmbr` stops with a notice.

### AD-19 — The sound goes to one place [PLANNED]

- **Binds:** `cli`, `engine`, `link`
- **Prevents:** hearing everything twice, and a second path for the mix with other rules
- **Rule:** Without `--link` the mix goes to the audio device, with it only to Link Audio, as one stereo channel named `tmbr`; no device is opened. The sample rate is then 48000, unless `--sample-rate` gives another. Both take the same finished blocks through the same volume, limiter and fade. What sends to Link is an audio thread under AD-12, paced by Link's clock, and marks each buffer with its beat. It runs on without peers, and `status` and the window show how many there are. [ASSUMPTION] Live receives this from a program on the same computer; step 7 tests it.

### AD-20 — Live starts and stops `tmbr`, not the other way round [PLANNED]

- **Binds:** `link`, `session`
- **Prevents:** stopping `tmbr` also stopping the guitar's loops
- **Rule:** `link` sends a peer's start and stop to `session` as the commands `play` and `stop`. Start plays every layer that isn't muted, from bar 1 on the next bar line of Link, or nothing if there are none. `stop` in `tmbr` stops only `tmbr`, and it stays stopped until the next `play` or start. `tmbr` never sends start or stop to Link. Live needs Start Stop Sync on for this; without it both play in time but start and stop separately.

### AD-21 — Ableton's code stays behind `link` [PLANNED]

- **Binds:** `link`, the build
- **Prevents:** unsafe calls spreading, and tests that depend on a network
- **Rule:** Only `link` calls Link's C API. It is compiled into `tmbr` from Ableton's repository, a git submodule fixed to a release, by a build script that needs only a C++ compiler. Everything else sees a safe Rust interface that tests can replace, so no test joins a network.

### AD-22 — Playing needs only the program [PLANNED]

- **Binds:** releases, `docs/`
- **Prevents:** the account used for playing needing Rust, or a copy of the repository
- **Rule:** `tmbr`, the LLM and Live run in one macOS account, because the socket and files belong to one user. Each release offers a ready-built program for Macs with Apple silicon, built by GitHub Actions from the tag; it needs nothing beside it. From the step that adds Link, `tmbr` is licensed GPL-3.0-or-later: Link is GPL-2.0-or-later, and `cpal` is Apache-2.0, which GPL 2 doesn't allow. `v0.1.0` stays MIT.

## Consistency Conventions

| Concern | Convention |
| --- | --- |
| Names | Layers, sounds and grooves: lowercase letters, digits and hyphens |
| Files | TOML in `~/.config/tmbr/sounds/` and `grooves/`; built-in sounds ship in the binary, and a user's file of the same name wins. Saved grooves store full sound settings instead of the sound's name |
| Sounds | The existing option names, without `pitches`, `duration` and `volume` |
| Errors | One plain sentence for the user, as today; never end a session over a bad command |
| Guide for the LLM | `docs/playing.md`, also printed by `tmbr guide`; its examples are tested. It tells the LLM to change only what was asked |
| Code rules | `AGENTS.md`, updated in the same commit when a step changes what it describes |

## Stack

| Name | Version |
| --- | --- |
| Rust | 1.88 or later, edition 2024 |
| rodio | 0.23.0 |
| clap | 4.6.10 |
| serde | 1.0.230 |
| toml | 1.2.3 |
| serde_json (step 3) | 1.0.157 |
| midir | 0.11.2 |
| core-foundation (macOS only) | 0.10.1 |
| Ableton Link (step 8) | 4.1.1 |

## Structural Seed

`tmbr session` runs in the foreground in its own terminal window, on macOS or Linux, and shows the bar, key and layers. Its keys work only while that window has focus; a pedal that sends MIDI works from anywhere. Everything stays on one computer, except that Link reaches other Link programs on the local network, which can then change the tempo too.

```mermaid
flowchart LR
  person -- voice --> speech[speech to text] --> llm[LLM]
  llm -- tmbr commands --> socket
  socket --> session[tmbr session]
  person -- pedal or keys --> session
  session --> speakers
```

With `--link`, Live takes the place of the speakers:

```mermaid
flowchart LR
  llm[LLM] -- tmbr commands --> session[tmbr session]
  session -- sound, marked with beats --> live[Ableton Live]
  session <-- tempo and beat --> live
  live -- start and stop --> session
  guitar --> live
  live --> speakers
```

Build order; each step works by itself:

1. Move `Tone` and its options from `main.rs` to `sound`. Nothing sounds different.
2. `music`, `notation`, `arrangement`, `engine`: `tmbr groove` plays an arrangement from a file, in the format saved grooves will use.
3. `command`, `session`, `window`, `cli`: an LLM can play it, with keys for stop and volume.
4. Undo, with its key, and saved grooves.
5. `midi`: the same controls on a pedal.
6. `noise` and percussion sounds.
7. A throwaway test of Link Audio with Live on the same Mac. Steps 8 and 9 wait for it. It passes if:
   - Live offers the test program's channels as inputs, and plays them for ten minutes without a click, also in a set at another sample rate
   - a tempo change on either side reaches the other
   - a guitar loop recorded in Live while playing along to the test program lands on Live's grid, if need be with Live's latency settings, which `docs/` then explains
8. `link`: `--link` sends the mix to Live and follows its tempo. The license changes here.
9. Start and stop from Live, and tempo edits that move Live.
10. The ready-built program in each release, tried in the account used for playing.

## Deferred

| What | Why it can wait |
| --- | --- |
| MCP server | Another client of `command`; the socket already serves an LLM with a shell |
| Listening to the guitar | Would be a client that sends commands or reports; blind for now |
| Speech to text and hold-to-talk | Outside `tmbr`; the tool that types speech to the LLM must provide the hold key. Choose it before the first voice demo |
| Music that evolves by itself | The user wants only requested changes |
| More Tidal symbols | Additions to `notation` that change no rule above |
| Windows | Not needed; only the socket would change |
| A terminal library | `stty` and two escape codes are enough for the window so far |
| BlackHole and a `--device` option | The way back if step 7 fails: sound through a virtual device, Link for tempo only. That would replace AD-19 |
| A Live track for each layer | A new layer would be silent until picked in Live. Needs a rule for clipping, since the limiter works on the full mix (AD-14) |
| MIDI clock | Link does more, and either side can set the tempo |
| 6/8 with Link | `tmbr` counts eighths, so Live shows twice the usual tempo. Decide when somebody plays in 6/8 |
| A Mac with an Intel processor | `cargo install` still works there |
