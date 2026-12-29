# AGENTS.md

`tmbr` is a Rust command line tool that plays one or more pitches, each with its harmonic overtone series. All code and tests are in `src/main.rs`; usage is in `README.md`.

## Checks

Run before calling a change done:

    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test

Tests make no sound and need no audio device. Running the binary plays through the speakers: keep it quiet and short, e.g. `cargo run -- -v 0.05 -d 0.5`.

## How it works

- `Args` is both the clap parser and the TOML config schema. Precedence is command line, then file, then default.
- `Tone::new` applies defaults, validates, and computes the partials. `Tone` then generates samples lazily as a `rodio::Source`, so long durations use no extra memory.

## Rules

- A new option needs: an `Option<T>` field in `Args`, its merge, default and validation in `Tone::new`, the default in its doc comment (that is the `--help` text), and the README's config example.
- Keep fields in `Args` as `Option`. A clap `default_value` would always override the config file.
- Overtone count excludes the fundamental: `overtones = 8` means harmonics 1 to 9, or 1, 3, ... 17 with `harmonics = "odd"`.
- `levels` replaces `overtones` and `rolloff`; `ratios` replaces `overtones`, `harmonics` and `inharmonicity`. Setting both in one place is an error; across the two, the command line wins.
- Partial amplitudes must sum to `volume`, so the mix can never clip.
- Drop partials at or above half of `RATE`; they would alias to wrong pitches.
- Keep the fade at both ends; without it the tone clicks.
