//! Telling when a local answer has stopped saying anything new (#1360).
//!
//! A local model that loses its place can fall into a loop: it writes the same
//! entry again and again, or a run of junk, until it has used its whole answer
//! budget, minutes of output that don't parse. The worst of these traced to a
//! bug in candle's Qwen3 (RoPE positions built in f16, so past 2048 tokens
//! neighbouring positions ran together), fixed in the candle Quill pins. This
//! is the backstop for any model that still loops: it ends the pass early with
//! a clear error. [`Repetition`] watches the answer as it's decoded. It counts
//! how many of the last [`WINDOW`] tokens finish an [`NGRAM`]-token sequence the
//! answer already holds. A healthy answer repeats its JSON scaffolding between
//! entries and little else; a loop or a run of junk repeats almost everything.

use std::collections::{HashSet, VecDeque};

/// How many of the latest tokens the check looks back over.
pub(super) const WINDOW: usize = 256;

/// How long a run of tokens must be to count as said before.
const NGRAM: usize = 4;

/// The share of the window that may repeat earlier text before the answer
/// counts as stuck.
const STUCK_SHARE: f64 = 0.9;

/// Tracks how much of an answer's recent output repeats what it already wrote.
#[derive(Default)]
pub(super) struct Repetition {
    tokens: Vec<u32>,
    seen: HashSet<[u32; NGRAM]>,
    recent: VecDeque<bool>,
    repeats: usize,
}

impl Repetition {
    /// Take the next answer token.
    pub(super) fn push(&mut self, token: u32) {
        self.tokens.push(token);
        let repeated = self.tokens.len() >= NGRAM && {
            let start = self.tokens.len() - NGRAM;
            let mut gram = [0; NGRAM];
            gram.copy_from_slice(&self.tokens[start..]);
            !self.seen.insert(gram)
        };
        self.recent.push_back(repeated);
        self.repeats += usize::from(repeated);
        if self.recent.len() > WINDOW && self.recent.pop_front() == Some(true) {
            self.repeats -= 1;
        }
    }

    /// The share of the last [`WINDOW`] tokens that repeat earlier text, once
    /// a full window has been written.
    fn share(&self) -> Option<f64> {
        (self.recent.len() == WINDOW).then(|| self.repeats as f64 / WINDOW as f64)
    }

    /// Whether the answer has stopped saying anything new.
    pub(super) fn is_stuck(&self) -> bool {
        self.share().is_some_and(|share| share >= STUCK_SHARE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(tokens: impl IntoIterator<Item = u32>) -> Repetition {
        let mut rep = Repetition::default();
        for t in tokens {
            rep.push(t);
        }
        rep
    }

    #[test]
    fn new_text_is_never_stuck() {
        let rep = feed(0..2_000);
        assert_eq!(rep.share(), Some(0.0));
        assert!(!rep.is_stuck());
    }

    #[test]
    fn a_short_answer_is_never_judged() {
        let rep = feed([7; WINDOW - 1]);
        assert_eq!(rep.share(), None);
        assert!(!rep.is_stuck());
    }

    #[test]
    fn one_token_over_and_over_is_stuck() {
        assert!(feed([7; WINDOW + 10]).is_stuck());
    }

    #[test]
    fn a_passage_written_again_and_again_is_stuck() {
        let passage: Vec<u32> = (100..160).collect();
        let rep = feed(passage.iter().copied().cycle().take(passage.len() * 8));
        assert!(rep.is_stuck());
    }

    #[test]
    fn entries_with_shared_scaffolding_and_new_content_are_not_stuck() {
        // Each entry: 25 tokens of the same keys and punctuation, then 50 new.
        let scaffold: Vec<u32> = (1..=25).collect();
        let mut fresh = 10_000;
        let mut tokens = Vec::new();
        for _ in 0..20 {
            tokens.extend(&scaffold);
            tokens.extend(fresh..fresh + 50);
            fresh += 50;
        }
        let rep = feed(tokens);
        let share = rep.share().expect("a full window");
        assert!(share < 0.5, "{share}");
        assert!(!rep.is_stuck());
    }
}
