//! Notation: reads patterns written in a small part of TidalCycles' mini-notation.
//!
//! A pattern fills one bar. `1 3 5 8` splits it evenly, `~` rests, `_` holds, `[ ]` fits several
//! entries into one place, `[1,3,5]` plays together, and `<1 6>` takes the next entry each bar.

use super::music::Step;
use serde::Deserialize;

/// Deepest that brackets may be nested, so that no input can exhaust the stack.
const MAX_DEPTH: usize = 16;
/// Tolerance for comparing times in bars, far below one sample.
pub const EPSILON: f64 = 1e-9;

/// Entries that share a time evenly, except that each counts as many times as its number says.
type Sequence = Vec<(Term, u32)>;

/// One entry of a pattern.
#[derive(Clone, Debug, PartialEq)]
enum Term {
    /// `~`: silence.
    Rest,
    /// A single note.
    Note(Step),
    /// `[ ]`: sequences that play at the same time.
    Group(Vec<Sequence>),
    /// `< >`: one entry per bar, in turn.
    Alternate(Sequence),
}

/// A note of a pattern, timed in bars from the start of the bar that was asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    /// When it starts; negative if it is held from an earlier bar.
    pub start: f64,
    /// How long it lasts.
    pub length: f64,
    /// What it plays.
    pub step: Step,
}

impl Event {
    /// Returns whether the event starts in the bar that was asked for, not before or after it.
    pub fn starts_here(&self) -> bool {
        self.start > -EPSILON && self.start < 1.0 - EPSILON
    }

    /// Returns whether the event sounds at this time.
    pub fn sounds_at(&self, time: f64) -> bool {
        self.start <= time + EPSILON && time + EPSILON < self.start + self.length
    }
}

/// A pattern that repeats for as long as it plays.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(try_from = "String")]
pub struct Pattern(Sequence);

impl TryFrom<String> for Pattern {
    type Error = String;

    /// Reads a pattern.
    fn try_from(text: String) -> Result<Self, String> {
        let mut spaced = text;
        for symbol in ["[", "]", "<", ">", ",", "~", "_"] {
            spaced = spaced.replace(symbol, &format!(" {symbol} "));
        }
        let mut words = spaced.split_whitespace();
        let (sequence, end) = sequence(&mut words, 0)?;
        if let Some(end) = end {
            return Err(format!("`{end}` has no matching bracket before it"));
        }
        let held = match sequence.as_slice() {
            [(Term::Alternate(entries), 1)] => entries.iter().any(|(term, _)| term.holds_bars()),
            entries => entries.iter().any(|(term, _)| term.holds_bars()),
        };
        if held {
            return Err("`_` inside `< >` needs the `< >` to be the whole pattern".into());
        }
        Ok(Self(sequence))
    }
}

/// Reads entries up to a closing bracket, a comma or the end, and returns them with what ended
/// them.
fn sequence<'a>(
    words: &mut impl Iterator<Item = &'a str>,
    depth: usize,
) -> Result<(Sequence, Option<&'a str>), String> {
    if depth > MAX_DEPTH {
        return Err(format!("brackets are nested more than {MAX_DEPTH} deep"));
    }
    let mut entries = Sequence::new();
    let end = loop {
        let term = match words.next() {
            end @ (None | Some("]" | ">" | ",")) => break end,
            Some("_") => {
                let (_, count) = entries.last_mut().ok_or("`_` needs a note before it")?;
                *count += 1;
                continue;
            }
            Some("~") => Term::Rest,
            Some("[") => Term::Group(group(words, depth)?),
            Some("<") => match sequence(words, depth + 1)? {
                (entries, Some(">")) => Term::Alternate(entries),
                _ => return Err("`<` needs a matching `>`, without `,` between them".into()),
            },
            Some(word) => Term::Note(step(word)?),
        };
        entries.push((term, 1));
    };
    if entries.is_empty() {
        return Err("a pattern or bracket is empty; use `~` for silence".into());
    }
    Ok((entries, end))
}

/// Reads the sequences of a `[ ]` after its opening bracket.
fn group<'a>(
    words: &mut impl Iterator<Item = &'a str>,
    depth: usize,
) -> Result<Vec<Sequence>, String> {
    let mut sequences = Vec::new();
    loop {
        let (entries, end) = sequence(words, depth + 1)?;
        sequences.push(entries);
        match end {
            Some(",") => {}
            Some("]") => return Ok(sequences),
            _ => return Err("`[` needs a matching `]`".into()),
        }
    }
}

/// Reads a step such as `3`, `b3` or `#4`.
fn step(word: &str) -> Result<Step, String> {
    let (digits, shift) = match (word.strip_prefix('b'), word.strip_prefix('#')) {
        (Some(digits), _) => (digits, -1),
        (_, Some(digits)) => (digits, 1),
        _ => (word, 0),
    };
    let number = digits
        .parse()
        .ok()
        .filter(|&number: &u8| number > 0 && digits.bytes().all(|byte| byte.is_ascii_digit()));
    number
        .map(|number| Step { number, shift })
        .ok_or_else(|| format!("`{word}` is not a step like 1, b3 or #4, nor one of ~ _ [ ] , < >"))
}

/// Returns the least common multiple, or the greatest possible number if it is larger than that.
fn common_multiple(a: u64, b: u64) -> u64 {
    let (mut divisor, mut rest) = (a, b);
    while rest > 0 {
        (divisor, rest) = (rest, divisor % rest);
    }
    (a / divisor).saturating_mul(b)
}

/// Returns after how many bars all entries repeat.
fn period(entries: &Sequence) -> u64 {
    entries
        .iter()
        .map(|(term, _)| term.period())
        .fold(1, common_multiple)
}

/// Adds the events of entries that share the time from `start` for `length` bars.
fn events(entries: &Sequence, start: f64, length: f64, bar: u64, found: &mut Vec<Event>) {
    let total = f64::from(entries.iter().map(|(_, count)| count).sum::<u32>());
    let mut before = 0;
    for (term, count) in entries {
        let start = start + length * f64::from(before) / total;
        term.events(start, length * f64::from(*count) / total, bar, found);
        before += count;
    }
}

impl Term {
    /// Returns whether a `< >` in this entry holds one of its entries for another bar.
    fn holds_bars(&self) -> bool {
        let any = |entries: &Sequence| entries.iter().any(|(term, _)| term.holds_bars());
        match self {
            Self::Rest | Self::Note(_) => false,
            Self::Group(sequences) => sequences.iter().any(any),
            Self::Alternate(entries) => entries.iter().any(|&(_, count)| count > 1) || any(entries),
        }
    }

    /// Returns after how many bars this entry repeats.
    fn period(&self) -> u64 {
        match self {
            Self::Rest | Self::Note(_) => 1,
            Self::Group(sequences) => sequences.iter().map(period).fold(1, common_multiple),
            Self::Alternate(entries) => {
                let bars = entries.iter().map(|&(_, count)| u64::from(count)).sum();
                period(entries).saturating_mul(bars)
            }
        }
    }

    /// Adds the events of this entry, which has the time from `start` for `length` bars.
    ///
    /// An entry that `< >` holds is stretched over all of its bars. Something that alternates
    /// inside `< >` moves on each time its turn comes, not every bar.
    fn events(&self, start: f64, length: f64, bar: u64, found: &mut Vec<Event>) {
        match self {
            Self::Rest => {}
            Self::Note(step) => found.push(Event {
                start,
                length,
                step: *step,
            }),
            Self::Group(sequences) => {
                for entries in sequences {
                    events(entries, start, length, bar, found);
                }
            }
            Self::Alternate(entries) => {
                let total: u64 = entries.iter().map(|&(_, count)| u64::from(count)).sum();
                let mut into = bar % total;
                for (term, count) in entries {
                    if into < u64::from(*count) {
                        let start = start - length * into as f64;
                        let length = length * f64::from(*count);
                        return term.events(start, length, bar / total, found);
                    }
                    into -= u64::from(*count);
                }
            }
        }
    }

    /// Adds every step this entry can ever play.
    fn steps(&self, found: &mut Vec<Step>) {
        let entries = match self {
            Self::Rest => return,
            Self::Note(step) => return found.push(*step),
            Self::Group(sequences) => sequences.iter().flatten().collect::<Vec<_>>(),
            Self::Alternate(entries) => entries.iter().collect(),
        };
        entries.iter().for_each(|(term, _)| term.steps(found));
    }
}

impl Pattern {
    /// Returns the events that start or are still held in a bar, counted from 0.
    pub fn events(&self, bar: u64) -> Vec<Event> {
        let mut found = Vec::new();
        events(&self.0, 0.0, 1.0, bar, &mut found);
        found
    }

    /// Returns after how many bars the pattern repeats.
    pub fn period(&self) -> u64 {
        period(&self.0)
    }

    /// Returns every step in the pattern.
    pub fn steps(&self) -> Vec<Step> {
        let mut found = Vec::new();
        self.0.iter().for_each(|(term, _)| term.steps(&mut found));
        found
    }

    /// Returns whether exactly one step without `b` or `#` sounds at any time, as chords need.
    pub fn is_chord_sequence(&self) -> bool {
        /// Checks the entries, and everything inside them.
        fn single(entries: &Sequence) -> bool {
            entries.iter().all(|(term, _)| match term {
                Term::Rest => false,
                Term::Note(step) => step.shift == 0,
                Term::Group(sequences) => sequences.len() == 1 && single(&sequences[0]),
                Term::Alternate(entries) => single(entries),
            })
        }
        single(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns a pattern.
    fn pattern(text: &str) -> Pattern {
        Pattern::try_from(text.to_string()).unwrap()
    }

    /// Returns the start, length and step number of the notes that start in a bar.
    fn notes(text: &str, bar: u64) -> Vec<(f64, f64, u8)> {
        let events = pattern(text).events(bar);
        let here = events.iter().filter(|event| event.starts_here());
        here.map(|e| (e.start, e.length, e.step.number)).collect()
    }

    /// Spaces split the bar, `_` lengthens, `~` is silent, and brackets split their own place.
    #[test]
    fn splits_a_bar() {
        assert_eq!(notes("1", 7), [(0.0, 1.0, 1)]);
        assert_eq!(notes("1 ~ ~ 5", 0), [(0.0, 0.25, 1), (0.75, 0.25, 5)]);
        assert_eq!(notes("1 _ _ 5", 0), [(0.0, 0.75, 1), (0.75, 0.25, 5)]);
        assert_eq!(
            notes("1 [3 5]", 0),
            [(0.0, 0.5, 1), (0.5, 0.25, 3), (0.75, 0.25, 5)]
        );
        assert_eq!(
            notes("[1,3 5]", 0),
            [(0.0, 1.0, 1), (0.0, 0.5, 3), (0.5, 0.5, 5)]
        );
    }

    /// `< >` takes one entry per bar; one inside another moves on when its turn comes.
    #[test]
    fn alternates_by_bar() {
        let firsts =
            |text, bars| -> Vec<_> { (0..bars).map(|bar| notes(text, bar)[0].2).collect() };
        assert_eq!(firsts("<1 6 3 7>", 5), [1, 6, 3, 7, 1]);
        assert_eq!(firsts("<1 <2 3>>", 5), [1, 2, 1, 3, 1]);
        assert_eq!(notes("5 <1 2>", 1)[1], (0.5, 0.5, 2));
        assert_eq!(pattern("<1 <2 3>> <4 5 6>").period(), 12);
    }

    /// In Tidal `<1 _ 5>` holds 1 for two bars, and `<[1 3] _>` stretches over both.
    #[test]
    fn holds_across_bars() {
        assert_eq!(notes("<1 _ 5>", 0), [(0.0, 2.0, 1)]);
        assert_eq!(notes("<1 _ 5>", 1), []);
        assert_eq!(notes("<1 _ 5>", 2), [(0.0, 1.0, 5)]);
        assert_eq!(notes("<[1 3] _>", 0), [(0.0, 1.0, 1)]);
        assert_eq!(notes("<[1 3] _>", 1), [(0.0, 1.0, 3)]);
        let held = pattern("<1 _ 5>").events(1);
        assert!(held[0].sounds_at(0.0) && held[0].sounds_at(0.99));
    }

    /// However a stretched pattern is rounded, each of its notes starts exactly once.
    #[test]
    fn loses_no_note_to_rounding() {
        let text = "<[1 2 3 4 5 6 7] _ _ _ _ _>";
        let count: usize = (0..6).map(|bar| notes(text, bar).len()).sum();
        assert_eq!(count, 7);
    }

    /// Covers unmatched and empty brackets, symbols from the rest of Tidal, and deep nesting.
    #[test]
    fn rejects_what_it_does_not_know() {
        let deep = "[".repeat(100_000);
        for text in [
            "",
            "[",
            "]",
            "1 ]",
            "[1",
            "<1",
            "<1]",
            "[1>",
            "[]",
            "1, 3",
            "<1, 3>",
            "_",
            "[_ 1]",
            "0",
            "b",
            "3b",
            "bb3",
            "+3",
            "300",
            "1*2",
            "1?",
            "bd",
            "1 <3 _>",
            "<1 <3 _>>",
            &deep,
        ] {
            assert!(Pattern::try_from(text.to_string()).is_err(), "{text:.20}");
        }
    }

    /// Chords need one plain step at every moment.
    #[test]
    fn recognizes_chord_sequences() {
        for text in ["1", "<1 6 3 7>", "<1 _ [4 5]>", "1 5"] {
            assert!(pattern(text).is_chord_sequence(), "{text}");
        }
        for text in ["1 ~", "[1,3]", "<1 b7>", "<1 [4 ~]>"] {
            assert!(!pattern(text).is_chord_sequence(), "{text}");
        }
    }
}
