//! Drafting a commit message from the diff on the local model.
//!
//! When `[ai] commit_messages` is on, a manual commit opens its message prompt
//! prefilled with a one-line summary of what changed, which the author edits or
//! accepts. Nothing is committed without the author seeing the message.
//!
//! The message is a log entry about the author's own edits, never manuscript
//! prose (see CLAUDE.md): it names *what* changed and *where* ("Revise the
//! opening of chapter 3"), it doesn't quote the new text, and it doesn't judge
//! or suggest anything.
//!
//! The reply is plain text, not schema-constrained JSON. A one-line answer
//! needs no structure, and the plain path turns Qwen3's reasoning off with
//! `/no_think`: under a schema the larger models pad with whitespace where
//! their `<think>` block would go and can run out of tokens before the value.

use super::{AiError, Request};

/// The longest diff sent to the model, in bytes. A commit's diff can be a whole
/// rewritten chapter; the start of each file's changes is enough to summarize,
/// and it keeps the request well inside the local model's context.
pub const MAX_DIFF_BYTES: usize = 12_000;

/// The longest message kept, in characters: a commit subject line.
pub const MAX_MESSAGE_CHARS: usize = 72;

/// Room for the short reply.
const MAX_TOKENS: u32 = 120;

const SYSTEM: &str = "You write the commit message for a change an author made to \
their own book, from the list of changed files and the diff. Reply with ONE line \
of at most 72 characters, in the imperative mood, that says what changed and \
where: which chapter, scene, notes, or settings file, and what kind of change \
(drafted, revised, cut, reordered, renamed, fixed typos). Name chapters by their \
file or heading. Do NOT quote the new text, do NOT suggest or judge anything, and \
do NOT write any prose for the book. No trailing period.";

/// Build the request from the changed files and the patch. `model` is the
/// cloud model id, which the local backend ignores.
pub fn build_request(changed: &[String], patch: &str, model: &str) -> Request {
    let (diff, cut) = clip(patch, MAX_DIFF_BYTES);
    let note = if cut {
        "\n(The diff is cut short here.)"
    } else {
        ""
    };
    let user = format!(
        "Changed files:\n{}\n\nDiff:\n{diff}{note}",
        changed.join("\n")
    );
    Request {
        system: Some(SYSTEM.to_string()),
        cached_context: String::new(),
        user,
        model: model.to_string(),
        max_tokens: MAX_TOKENS,
        json_schema: None,
    }
}

/// The message from a reply: its first non-empty line, without a "Commit
/// message:" lead-in, quotes, or a trailing period, and cut to
/// [`MAX_MESSAGE_CHARS`] at a word boundary. An empty message is an error, so
/// the author gets an empty prompt and a reason rather than a blank draft.
pub fn parse(text: &str) -> Result<String, AiError> {
    let first = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    let lead_in = first
        .split_once(':')
        .filter(|(head, _)| head.trim().eq_ignore_ascii_case("commit message"));
    let line = lead_in
        .map_or(first, |(_, rest)| rest)
        .trim()
        .trim_matches(|c: char| c == '"' || c == '\'' || c == '`')
        .trim()
        .trim_end_matches('.')
        .trim_end();
    if line.is_empty() {
        return Err(AiError::ModelNonCompliance(
            "the local model returned an empty commit message".into(),
        ));
    }
    Ok(shorten(line, MAX_MESSAGE_CHARS))
}

/// `text` cut to at most `max` bytes on a line boundary where one is near (a
/// char boundary otherwise), and whether anything was cut.
fn clip(text: &str, max: usize) -> (&str, bool) {
    if text.len() <= max {
        return (text, false);
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let head = &text[..end];
    let head = head.rfind('\n').map_or(head, |nl| &head[..nl]);
    (head, true)
}

/// `line` cut to at most `max` characters, at the last space when there is one.
fn shorten(line: &str, max: usize) -> String {
    if line.chars().count() <= max {
        return line.to_string();
    }
    let cut: String = line.chars().take(max).collect();
    let cut = cut.rfind(' ').map_or(cut.as_str(), |sp| &cut[..sp]);
    cut.trim_end().trim_end_matches([',', ';', ':']).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_carries_the_files_and_the_diff_as_plain_text() {
        let req = build_request(
            &["one.md".into(), "book.toml".into()],
            "+The night was dark.\n",
            "m",
        );
        assert!(req.user.contains("one.md\nbook.toml"), "{}", req.user);
        assert!(req.user.contains("+The night was dark."), "{}", req.user);
        assert!(req.json_schema.is_none());
        assert!(req
            .system
            .as_deref()
            .is_some_and(|s| s.contains("Do NOT quote")));
    }

    #[test]
    fn a_long_diff_is_cut_on_a_line_and_says_so() {
        let patch = "+a line of the diff\n".repeat(2_000);
        let req = build_request(&["one.md".into()], &patch, "m");
        assert!(req.user.len() < MAX_DIFF_BYTES + 200, "{}", req.user.len());
        assert!(req.user.ends_with("(The diff is cut short here.)"));
        assert!(req.user.contains("+a line of the diff\n(The diff"));
    }

    #[test]
    fn a_reply_becomes_one_clean_line() {
        let text = "\n\"Revise the opening of chapter 3.\"\nMore detail";
        assert_eq!(
            parse(text).expect("a message"),
            "Revise the opening of chapter 3"
        );
    }

    #[test]
    fn a_long_reply_is_cut_at_a_word() {
        let long = "Revise the opening of chapter three and tighten the argument between the brothers at dinner";
        let message = parse(long).expect("a message");
        assert!(message.chars().count() <= MAX_MESSAGE_CHARS, "{message}");
        assert!(long.starts_with(&message), "{message}");
        assert!(!message.ends_with(' '));
    }

    #[test]
    fn an_empty_reply_is_an_error() {
        assert!(parse("  \n ").is_err());
        assert!(parse("Commit message: ").is_err());
    }

    #[test]
    fn a_lead_in_is_dropped() {
        assert_eq!(
            parse("Commit message: Cut the prologue").expect("a message"),
            "Cut the prologue"
        );
    }
}

/// A real draft from a downloaded local model, to judge the prompt by eye:
/// `QUILL_LOCAL_GGUF=… QUILL_LOCAL_TOKENIZER=… cargo test --release -p quill-core
/// --features local draft_from_a_real_model -- --ignored --nocapture`
#[cfg(all(test, feature = "local"))]
mod model_tests {
    use std::env;

    use super::*;
    use crate::ai::local::LocalBackend;
    use crate::ai::Backend;

    const PATCH: &str = "diff --git a/chapters/03-the-ford.md b/chapters/03-the-ford.md
--- a/chapters/03-the-ford.md
+++ b/chapters/03-the-ford.md
@@ -1,6 +1,9 @@
 # The Ford
 
-The river was high when they reached it.
+The river had risen in the night, and by the time they reached the ford the
+stones were gone under brown water.
+
+Aldric stood at the edge a long while before he spoke.
 
 \"We cross at dawn,\" Maren said.
";

    #[test]
    #[ignore = "integration: needs a downloaded model; not hermetic"]
    fn draft_from_a_real_model() {
        let gguf = env::var("QUILL_LOCAL_GGUF").expect("QUILL_LOCAL_GGUF");
        let tok = env::var("QUILL_LOCAL_TOKENIZER").expect("QUILL_LOCAL_TOKENIZER");
        let backend = LocalBackend::load(&gguf, &tok).expect("load model");
        let req = build_request(&["chapters/03-the-ford.md".into()], PATCH, "local");
        let reply = backend.complete(&req).expect("a reply");
        let message = parse(&reply.text).expect("a message");
        println!("drafted: {message}");
        assert!(!message.is_empty() && message.chars().count() <= MAX_MESSAGE_CHARS);
    }
}
