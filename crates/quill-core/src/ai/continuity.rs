//! Timeline & continuity: a structured pass that extracts story events into an
//! ordered timeline (story vs narrative order) and flags continuity
//! contradictions (a character in two places, an age/season that doesn't add up,
//! an object used after it's destroyed). The timeline is written to
//! `bible/timeline.md`; the contradictions are surfaced as a triageable findings
//! list. See `docs/ai-features.md` §2.

use std::fmt::{self, Display, Write};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{bible, incremental, AiError, Backend, Request, Response, Usage, MAX_OUTPUT_TOKENS};

/// The closed set of continuity-contradiction categories the prompt asks for
/// (#1082). Deserialized straight from the model reply; an out-of-contract value
/// (a typo, a category the prompt never named) degrades to
/// [`Unknown`](Self::Unknown) rather than a silent raw string, and [`Display`]
/// reproduces the exact lowercase label the model emits for the valid variants so
/// the rendered finding reads byte-identically.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FindingKind {
    Location,
    Age,
    Object,
    Timeline,
    /// Any value outside the prompt's closed set (a model typo, a category the
    /// contract never named). Renders as `"unknown"`.
    #[default]
    #[serde(other)]
    Unknown,
}

impl Display for FindingKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Location => "location",
            Self::Age => "age",
            Self::Object => "object",
            Self::Timeline => "timeline",
            Self::Unknown => "unknown",
        })
    }
}

/// The result of a continuity pass: the ordered events and the contradictions.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Continuity {
    #[serde(default)]
    pub events: Vec<Event>,
    #[serde(default)]
    pub findings: Vec<Finding>,
}

/// One story event. The model returns events in **narrative** order (order of
/// appearance) and assigns each a `story_order` rank for chronological sorting.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Event {
    pub description: String,
    /// The chapter (title) the event appears in.
    pub chapter: String,
    /// Chronological rank in the story's timeline (1 = earliest).
    #[serde(default)]
    pub story_order: u32,
}

/// One continuity contradiction.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Finding {
    /// A short category: location / age / object / timeline (#1082). A value
    /// outside that set deserializes to [`FindingKind::Unknown`].
    pub kind: FindingKind,
    pub detail: String,
    /// Chapters involved (titles).
    #[serde(default)]
    pub chapters: Vec<String>,
}

const SYSTEM: &str = "You are a continuity editor. Read the novel manuscript and \
(1) extract the concrete story events, listed in narrative order (order of \
appearance) with a `story_order` rank giving their true chronological order, each \
tagged with the chapter title it appears in; and (2) cross-reference the \
manuscript for genuine continuity contradictions — a character in two places at \
once, an age/season/eye-color that doesn't add up, an object used after it was \
lost or destroyed — reporting each with the chapters involved. Be faithful to the \
text; report only real contradictions, not stylistic choices. Reference chapters \
by title.";

/// The JSON Schema for a continuity reply.
pub fn schema() -> Value {
    super::object_schema(
        vec![("events", events()), ("findings", findings())],
        &["events", "findings"],
    )
}

/// The `events` list of a continuity reply.
fn events() -> Value {
    super::array_of(super::object_schema(
        vec![
            ("description", super::string_field()),
            ("chapter", super::string_field()),
            ("story_order", json!({ "type": "integer" })),
        ],
        &["description", "chapter", "story_order"],
    ))
}

/// The `findings` list of a continuity reply.
fn findings() -> Value {
    super::array_of(super::chapters_finding("kind", "detail"))
}

/// Build the continuity request: the manuscript as cached context, schema attached.
pub fn build_request(manuscript: String, model: &str) -> Request {
    super::manuscript_request(
        SYSTEM,
        "Extract the timeline and continuity findings as specified.",
        manuscript,
        model,
        schema(),
    )
    .with_reasoning()
}

/// Parse a structured continuity reply.
const REVISE_SYSTEM: &str = "You are a continuity editor maintaining an existing \
timeline. You are given the current timeline and only the chapters that have \
changed since it was built; you may also be given a few RELEVANT PRIOR PASSAGES \
retrieved from earlier chapters that bear on the changes (where a character or \
place last appeared) — treat these as read-only reference, not as changed \
material to re-rank. The timeline also records events from the rest of the work — \
earlier chapters, and in a multi-book series the earlier books — that are NOT \
shown to you. Revise the timeline: update or re-rank the events the given changed \
chapters affect, add events they introduce, and remove events they delete — \
keeping the `story_order` consistent across the whole timeline, including the \
events you can't see. Then check the given chapters against the entire timeline \
AND the prior passages shown for genuine continuity contradictions, INCLUDING \
contradictions with events the timeline records from material not shown (for \
example, a character who died in an earlier book reappearing). Be faithful to the \
text; report only real contradictions, each with the chapters involved. Reference \
chapters by title. Return the complete revised timeline and findings.";

/// Build an incremental revision request (#90): revise the existing timeline from
/// only the changed chapters.
pub fn build_incremental_request(
    prior_bible: &str,
    changed_chapters: &str,
    model: &str,
) -> Request {
    incremental::revise_request(
        REVISE_SYSTEM,
        schema(),
        MAX_OUTPUT_TOKENS,
        prior_bible,
        changed_chapters,
        model,
    )
    .with_reasoning()
}

pub fn parse(text: &str) -> Result<Continuity, AiError> {
    super::parse_json(text, "continuity")
}

// --- One request per question on a local model (#1372) ----------------------

/// The contradiction check on a local model, asked on its own: what it's
/// looking for, and that a quote of each side is the evidence.
const CHECK_SYSTEM: &str = "You are a careful continuity editor. Find the places \
where the manuscript states two facts that cannot both be true.

Work in two steps. First, go through the manuscript chapter by chapter and note \
each fact it states about each character, place, and object: where a character \
is or comes from, their family and relations, their age, what they own, and when \
things happen, with the chapter of each. Then compare the facts noted about the \
same character, place, or object, and keep each pair that cannot both be true: a \
character in two places at once, a family or origin stated two different ways, \
an age or season that doesn't add up, an object used after it was lost or \
destroyed.

These are not contradictions: a rumour, report, or guess that the story itself \
later corrects; a character who is wrong or changes their mind; a stylistic \
choice.

For each contradiction, quote what each passage says, name the chapters by \
title, and classify it as location, age, object, or timeline. If there are none, \
return an empty list.";

/// What the timeline step asks for when the contradictions are checked apart.
const TIMELINE_ONLY: &str = "\n\nFor now, return only the story events; the \
contradictions are checked separately.";

/// What the contradiction step asks for in a revise, where the system prompt
/// has to stay to explain the existing timeline.
const CHECK_ONLY: &str = "\n\nFor now, return only the continuity contradictions, \
quoting what each passage says; the timeline is revised separately. If there \
are none, return an empty list.";

/// Run a continuity request. On Claude it's one request, as built. On a local
/// model, which asked for the timeline and the contradictions at once spends
/// its effort on the timeline and reports nothing (13 runs, 0 findings),
/// it's two: the timeline, answered straight away, then the contradictions,
/// asked on their own and reasoned through. Their answers merge into the one
/// [`Continuity`] reply the pass always returned.
pub fn complete(backend: &dyn Backend, req: &Request) -> Result<Response, AiError> {
    if !(req.reasoning && backend.on_device()) {
        return backend.complete(req);
    }
    let (timeline, check) = split(req);
    let timeline = backend.complete(&timeline)?;
    let check = backend.complete(&check)?;
    let mut merged = parse(&timeline.text)?;
    merged.findings = parse(&check.text)?.findings;
    let text = serde_json::to_string(&merged)
        .map_err(|e| AiError::Internal(format!("continuity: {e}")))?;
    Ok(Response {
        text,
        usage: Usage {
            input_tokens: timeline.usage.input_tokens + check.usage.input_tokens,
            output_tokens: timeline.usage.output_tokens + check.usage.output_tokens,
            cache_read_tokens: timeline.usage.cache_read_tokens + check.usage.cache_read_tokens,
            reasoning_tokens: timeline.usage.reasoning_tokens + check.usage.reasoning_tokens,
        },
    })
}

/// A continuity request as its two steps: the timeline (events only, no
/// reasoning) and the contradiction check (findings only, reasoning). A full
/// pass's check gets its own system prompt; a revise keeps its own, since that
/// explains the existing timeline the check measures the changes against.
fn split(req: &Request) -> (Request, Request) {
    let step = |user: String, schema: Value, reasoning: bool, system: Option<String>| Request {
        system,
        cached_context: req.cached_context.clone(),
        user,
        model: req.model.clone(),
        max_tokens: req.max_tokens,
        json_schema: Some(schema),
        reasoning,
    };
    let timeline = step(
        format!("{}{TIMELINE_ONLY}", req.user),
        super::object_schema(vec![("events", events())], &["events"]),
        false,
        req.system.clone(),
    );
    let full = req.system.as_deref() == Some(SYSTEM);
    let check = step(
        if full {
            "List the continuity contradictions in this manuscript.".to_string()
        } else {
            format!("{}{CHECK_ONLY}", req.user)
        },
        super::object_schema(vec![("findings", check_findings())], &["findings"]),
        true,
        if full {
            Some(CHECK_SYSTEM.to_string())
        } else {
            req.system.clone()
        },
    );
    (timeline, check)
}

/// The `findings` list for the contradiction step, with `kind` held to the
/// four categories the reply understands rather than whatever word the model
/// reaches for.
fn check_findings() -> Value {
    super::array_of(super::object_schema(
        vec![
            (
                "kind",
                json!({ "enum": ["location", "age", "object", "timeline"] }),
            ),
            ("detail", super::string_field()),
            ("chapters", super::string_array()),
        ],
        &["kind", "detail", "chapters"],
    ))
}

/// Render the timeline bible file: events in narrative order, then sorted into
/// story (chronological) order, via [`bible::render`]. `today` is the date.
pub fn render_timeline(c: &Continuity, notes: &str, today: &str) -> String {
    let mut body = String::new();

    body.push_str("## Timeline (narrative order)\n");
    for e in &c.events {
        let _ = writeln!(body, "- **{}:** {}", e.chapter, e.description);
    }
    body.push('\n');

    let mut chrono: Vec<&Event> = c.events.iter().collect();
    chrono.sort_by_key(|e| e.story_order);
    body.push_str("## Timeline (story order)\n");
    for e in &chrono {
        let _ = writeln!(body, "- {} _({})_", e.description, e.chapter);
    }
    body.push('\n');

    if !c.findings.is_empty() {
        body.push_str("## Continuity findings\n");
        for f in &c.findings {
            let where_ = if f.chapters.is_empty() {
                String::new()
            } else {
                format!(" ({})", f.chapters.join(", "))
            };
            let _ = writeln!(body, "- **{}:** {}{}", f.kind, f.detail, where_);
        }
        body.push('\n');
    }

    bible::render("title: Timeline\n", &body, notes, today)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// What one request asked.
    #[derive(Clone)]
    struct Asked {
        system: Option<String>,
        user: String,
        schema: Value,
        reasoning: bool,
    }

    /// A backend that answers each request with the next canned reply and
    /// keeps what it was asked.
    struct Scripted {
        on_device: bool,
        replies: Mutex<Vec<&'static str>>,
        asked: Mutex<Vec<Asked>>,
    }

    impl Scripted {
        fn new(on_device: bool, replies: &[&'static str]) -> Self {
            Self {
                on_device,
                replies: Mutex::new(replies.iter().rev().copied().collect()),
                asked: Mutex::new(Vec::new()),
            }
        }

        fn asked(&self) -> Vec<Asked> {
            self.asked.lock().expect("asked").clone()
        }
    }

    impl Backend for Scripted {
        fn complete(&self, req: &Request) -> Result<Response, AiError> {
            self.asked.lock().expect("asked").push(Asked {
                system: req.system.clone(),
                user: req.user.clone(),
                schema: req.json_schema.clone().unwrap_or_default(),
                reasoning: req.reasoning,
            });
            let text = self
                .replies
                .lock()
                .expect("replies")
                .pop()
                .expect("a reply for every request");
            Ok(Response {
                text: text.to_string(),
                usage: Usage {
                    output_tokens: 10,
                    reasoning_tokens: 4,
                    ..Usage::default()
                },
            })
        }

        fn on_device(&self) -> bool {
            self.on_device
        }
    }

    const EVENTS: &str = r#"{"events":[{"description":"Bingley takes Netherfield","chapter":"Chapter 1","story_order":1}]}"#;
    const FINDINGS: &str = r#"{"findings":[{"kind":"location","detail":"Chapter 1 says the north of England; Chapter 3 says Cornwall","chapters":["Chapter 1","Chapter 3"]}]}"#;

    #[test]
    fn claude_gets_the_pass_as_one_request() {
        let backend = Scripted::new(false, &[r#"{"events":[],"findings":[]}"#]);
        let req = build_request("text".into(), "auto");
        complete(&backend, &req).expect("the pass");
        let asked = backend.asked();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].schema, schema(), "the whole schema, as built");
    }

    #[test]
    fn a_local_model_builds_the_timeline_then_checks_for_contradictions() {
        let backend = Scripted::new(true, &[EVENTS, FINDINGS]);
        let req = build_request("text".into(), "auto");
        let resp = complete(&backend, &req).expect("the pass");

        let asked = backend.asked();
        assert_eq!(asked.len(), 2);
        let (timeline, check) = (&asked[0], &asked[1]);
        assert!(!timeline.reasoning, "the timeline answers straight away");
        assert!(timeline.schema["properties"].get("findings").is_none());
        assert!(check.reasoning, "the contradiction check reasons");
        assert!(check.schema["properties"].get("events").is_none());
        assert_eq!(check.system.as_deref(), Some(CHECK_SYSTEM));

        let merged = parse(&resp.text).expect("one continuity reply");
        assert_eq!(merged.events.len(), 1);
        assert_eq!(merged.findings.len(), 1);
        assert_eq!(merged.findings[0].kind, FindingKind::Location);
        assert_eq!(resp.usage.output_tokens, 20, "both steps count");
        assert_eq!(resp.usage.reasoning_tokens, 8);
    }

    #[test]
    fn a_local_revise_checks_against_the_existing_timeline() {
        let backend = Scripted::new(true, &[EVENTS, FINDINGS]);
        let req = build_incremental_request("prior", "changed", "auto");
        complete(&backend, &req).expect("the pass");
        let asked = backend.asked();
        assert_eq!(
            asked[1].system.as_deref(),
            Some(REVISE_SYSTEM),
            "the revise prompt explains the timeline the changes are checked against"
        );
        assert!(asked[1].user.ends_with(CHECK_ONLY));
        assert!(asked[0].user.ends_with(TIMELINE_ONLY));
    }

    #[test]
    fn a_failed_step_fails_the_pass() {
        let backend = Scripted::new(true, &[EVENTS, "not json"]);
        let req = build_request("text".into(), "auto");
        assert!(complete(&backend, &req).is_err());
    }

    fn sample() -> Continuity {
        Continuity {
            events: vec![
                Event {
                    description: "Mara finds the locket".into(),
                    chapter: "The Find".into(),
                    story_order: 2,
                },
                Event {
                    description: "Tomas hides the locket".into(),
                    chapter: "The Reckoning".into(),
                    story_order: 1,
                },
            ],
            findings: vec![Finding {
                kind: FindingKind::Object,
                detail: "the locket is described as silver in ch.1 and gold in ch.2".into(),
                chapters: vec!["The Find".into(), "The Reckoning".into()],
            }],
        }
    }

    #[test]
    fn parse_reads_events_and_findings() {
        let json =
            r#"{"events":[{"description":"x","chapter":"One","story_order":1}],"findings":[]}"#;
        let c = parse(json).unwrap();
        assert_eq!(c.events.len(), 1);
        assert_eq!(c.events[0].chapter, "One");
        assert!(c.findings.is_empty());
    }

    #[test]
    fn parse_rejects_bad_json() {
        assert!(matches!(parse("nope"), Err(AiError::ModelNonCompliance(_))));
    }

    #[test]
    fn finding_kind_round_trips_valid_values_to_the_same_label() {
        // Each valid category deserializes to its variant and renders back to the
        // exact lowercase string the model emitted — valid output stays byte-identical.
        for (raw, kind) in [
            ("location", FindingKind::Location),
            ("age", FindingKind::Age),
            ("object", FindingKind::Object),
            ("timeline", FindingKind::Timeline),
        ] {
            let json = format!(
                r#"{{"events":[],"findings":[{{"kind":"{raw}","detail":"d","chapters":[]}}]}}"#
            );
            let c = parse(&json).unwrap();
            assert_eq!(c.findings[0].kind, kind);
            assert_eq!(c.findings[0].kind.to_string(), raw);
        }
    }

    #[test]
    fn malformed_kind_degrades_to_unknown_not_a_raw_string() {
        // A model typo doesn't error and doesn't leak the raw string into output — it
        // becomes the explicit catch-all, which renders as "unknown".
        let json = r#"{"events":[],"findings":[{"kind":"objcet","detail":"d","chapters":[]}]}"#;
        let c = parse(json).unwrap();
        assert_eq!(c.findings[0].kind, FindingKind::Unknown);
        assert_eq!(c.findings[0].kind.to_string(), "unknown");
    }

    #[test]
    fn render_timeline_orders_both_ways_and_lists_findings() {
        let file = render_timeline(&sample(), "## Notes\n", "2026-06-19");
        assert!(file.contains("title: Timeline"));
        assert!(file.contains("Timeline (narrative order)"));
        assert!(file.contains("Timeline (story order)"));
        assert!(file.contains("Continuity findings"));
        // Story order sorts "Tomas hides" (1) before "Mara finds" (2); narrative
        // order keeps "Mara finds" first.
        let story = file.split("story order)").nth(1).unwrap();
        let hides = story.find("Tomas hides").unwrap();
        let finds = story.find("Mara finds").unwrap();
        assert!(hides < finds, "story order must sort by story_order");
    }
}
