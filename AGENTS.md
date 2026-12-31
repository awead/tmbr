# AGENTS.md

`tmbr` is a Rust command line tool that plays one or more pitches, each with its harmonic overtone series. It also plays grooves: files with layers that loop over a chord sequence. In a live session, these can be changed while they play. The command line and the audio device are in `src/main.rs`, the options and the sound they make in `src/sound.rs`, and each kind of synthesis has its own module. Usage is in `README.md`, with details and sound recipes in `docs/`.

`tmbr` is becoming an instrument that an LLM can play. Before working on that, read `docs/architecture/instrument/ARCHITECTURE-SPINE.md`: its rules bind, and its build order says what comes next.

## Checks

Run before calling a change done:

    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test

GitHub Actions runs the same three on Linux and macOS, on every push to `main` and every pull request (`.github/workflows/ci.yml`). Keep the two lists in step.

Tests make no sound and need no audio device. Running the binary plays through the speakers: keep it quiet and short, e.g. `cargo run -- -v 0.05 -d 0.5`.

## How it works

- `Options` in `src/sound.rs` is both the command line options and the TOML config schema. `Args` in `src/main.rs` adds `--config`. Precedence is command line, then file, then default.
- `Options::merge` combines the command line with the file. `Tone::new` validates the options and builds the sound from the synthesis modules, which apply defaults to their own options and validate them:
  - `src/sound/additive.rs`: `Series` computes the partials of each pitch.
  - `src/sound/fm.rs`: `Fm` gives each partial a modulator, which shifts its phase.
  - `src/sound/unison.rs`: `Unison` makes several copies of each pitch, slightly out of tune.
  - `src/sound/movement.rs`: `Movement` moves the pitch of all partials and modulators together, for vibrato and glides, and the loudness, for tremolo.
  - `src/sound/drive.rs`: `Drive` overdrives the sum of partials and noise, before the filters.
  - `src/sound/noise.rs`: `Noise` is added to the sum of all partials.
  - `src/sound/string.rs`: `Strings` plucks a string for each copy of each pitch, which is added like the noise.
  - `src/sound/subtractive.rs`: `Filter` is a low-pass, band-pass or high-pass filter on that sum, so it works on any input wave. The cutoff of the first two can glide and wobble.
  - `src/sound/stereo.rs`: `Stereo` places each partial between left and right.
- `Tone` then generates samples lazily as a `rodio::Source`, so long durations use no extra memory.
- `tmbr groove` and `tmbr session` go through these, where only the last knows about samples:
  - `src/arrangement/music.rs`: `Step::over` places a step over a `Chord`, in the key or not, and `Step::hz` turns it into a frequency. `Voices` leads the notes of `chord` from chord to chord.
  - `src/arrangement/notation.rs`: `Pattern` reads the notation and says which notes a bar has, or which accents.
  - `src/arrangement.rs`: `Arrangement` is the groove file: key, chords, swing and layers. `times` says when a note sounds, with swing, so use it wherever notes are timed. `edited` applies edits to the file's content.
  - `src/engine.rs`: `Engine` keeps time, plays each note as a `Tone`, mixes them and makes changes on the bar. `Playback` is the audio thread's side: it plays finished blocks, sets the volume, limits the mix and fades it out. `Player` holds both together.
- A live session adds these:
  - `src/command.rs`: what clients can ask, as JSON, and the client side of the socket.
  - `src/session.rs`: `Session` owns the music and plans the changes. `Remote` sends it requests, from the socket or the window.
  - `src/library.rs`: `Library` reads and writes the user's sounds and grooves in `~/.config/tmbr/`. `tmbr groove` uses it for sounds too.
  - `src/session/midi.rs`: listens to pedals and sends what `~/.config/tmbr/midi.toml` makes of their messages.
  - `src/session/window.rs`: shows the session in its terminal and reads the keys.
- Built-in sounds are in `sounds/`, listed in `BUILT_IN`, and example grooves in `grooves/`.

## Documentation

Docs must stay current with the code. A change to what a user can type, hear or see is not done until `docs/` is updated in the same commit:

- `docs/settings.md`: every option, with its default, accepted values, what it can't be combined with, values to avoid and why, and examples. A warning belongs here even if `docs/sounds.md` has it too. Update it when any of these change, including when an option is renamed or removed.
- `docs/sounds.md`: recipes. Fix any that the change breaks or makes sound different, and add one when a new option makes a new kind of sound possible.
- `docs/grooves.md`: every key of a groove file, the notation, and the built-in sounds, under the same rules as `docs/settings.md`.
- `docs/playing.md`: the live session, its keys and commands, and how an LLM should use them. `tmbr guide` prints it with `docs/grooves.md`, so together they must be all an LLM needs.
- `docs/references.md`: the web pages behind facts, formulas and notation. When you use one, open it, check that it supports the claim, and list it there with where it is used; take it out when nothing uses it. If a fact is calculated, measured, a guess or from general knowledge, say so there. Never list a page you haven't opened.
- `README.md`: the short overview and config example.

`cargo test` fails if an option has no `## <name>` section in `docs/settings.md`, or if a documented `tmbr` command or TOML block is invalid. It cannot tell whether the descriptions, defaults or sounds are still right, so check those yourself. In each page, `--config` examples are tested against the first TOML block. Every groove in `docs/grooves.md` and `grooves/` must play, and the page must name every built-in sound; its other tables are for you to check. Every command in `docs/playing.md` is run in order in a session without sound, and the page must name every subcommand. Every web link in the other pages must also be in `docs/references.md`. If a change needs no docs update, say so when you report it.

## Rules

- Document every function, type, constant and field with `///`, including private ones, test helpers and the tests themselves, however clear their names are. `cargo test` fails if a function has none; check the rest yourself. Don't use inline `//` comments: put the explanation in the documentation, or move the step into a small documented function.
- The doc comments on `Args`, and on the fields of `Args` and `Options`, are the `--help` text, so write them for users. Leave the `Harmonics` and `CutoffType` variants undocumented, as clap would print that too.

- Never change the files in `sounds/`, or how they sound: people go back to them. A new option is off by default, and is shown in a recipe or a new sound. `built_in_sounds_never_change` checks both.
- The pitch only moves through `Tone::ahead`, which shifts the time of every partial and modulator, and through the length of each string's loop. Divide the frequency limit by `Movement::highest`, and for the overtones also by `Unison::highest`, or partials alias at the top of the movement.
- A new option needs: an `Option<T>` field in `Options`, its merge in `Options::merge`, its default and validation in `Tone::new` or the synthesis module that uses it, the default in its doc comment (that is the `--help` text), and the docs above.
- Keep fields in `Options` as `Option`. A clap `default_value` would always override the config file.
- Overtone count excludes the fundamental: `overtones = 8` means harmonics 1 to 9, or 1, 3, ... 17 with `harmonics = "odd"`.
- `levels` replaces `overtones` and `rolloff`; `ratios` replaces `overtones`, `harmonics` and `inharmonicity`. Setting both in one place is an error; across the two, the command line wins.
- Partial amplitudes, times their gains, plus the levels of the noise and the strings must sum to `volume` in the louder channel, so the mix can never clip. Resonance can exceed that, so `Filter` turns both channels down together to fit.
- Stereo differs only in loudness, never in timing, because delays cancel out when mixed to mono. It differs in pitch only if an option asks for it that is off by default, as `unison-spread` does: detuning makes pure chords flutter.
- `Tone` always generates two channels; mono makes them equal. A device with one channel must get mono, because rodio drops the right channel.
- Apply the envelope after the filter, or its ringing ends in a click.
- FM depth is limited per partial so that sidebands above the frequency limit stay below -60 dB; otherwise they alias.
- Generate at the rate the device is opened with; rodio's conversion distorts high partials. `--sample-rate` changes the device's rate, and is in `Args` and the subcommands that play, not in `Options`, because it isn't part of a sound.
- What bends the wave, as `Drive` does, adds frequencies without limit: work at a higher rate and measure what aliases, as `drive_does_not_alias` does.
- Nothing in a string's loop may make any frequency louder, or the string builds up by itself. What delays the pitch in the loop must be taken off its length, or it's out of tune.
- Drop partials at or above `MAX_HZ` or half the sample rate, whichever is lower; above half the rate they would alias to wrong pitches.
- Start playback through `start`, not rodio's `Player`, which garbles the first 12 ms on devices that don't run at 48000 Hz.
- Give the device `stream_error` when opening it; without it, losing the device leaves `run` waiting forever.
- Keep the `DRAIN` wait after playback; without it the last ~90 ms are cut off.
- Keep the fade at both ends; without it the tone clicks.
- `Playback` runs on the audio thread: it must never wait, lock, allocate or free memory. Do the work in `Engine`, except for what must be heard at once, because `Engine` is 0.2 seconds ahead.
- Gains only change through `glide`, or notes and the mix click.
- Only `Session` changes the music. Clients send a `Request`; everything they can do must be one.
- Every change to the session's music goes through `Session::plan` while it plays, and `Session::land` once it has landed, or undo and the saved `last` groove miss it.
- Keys and pedals use `Remote::press`, which doesn't wait for the answer, or a slow edit holds up the next press.
- `midi::wait` must run the macOS run loop on the thread that used MIDI first; without it, pedals plugged in later are never found.
- Tests must not touch the user's own files: give `Library` a directory from `library::tests::directory`.
- Call `window::restore` before the program exits during a session, or the terminal stays without echo.
- A note in a groove lasts its length in the pattern plus the sound's release, so chords overlap. In a single sound the release is part of the duration.
- `Arrangement::led` finds voices from the bar alone, and `Arrangement::pitches` must cover all they can reach, or the engine panics on a note `playable` never tried.
- `playable` in `src/engine.rs` must refuse everything that can't be played, because the engine panics on it later. Every arrangement goes through it, as `Player::check`.
