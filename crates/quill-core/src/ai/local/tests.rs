//! Tests for the local backend: the pure helpers, and the ignored integration
//! tests that load a real Qwen3 model.

use std::env;
use std::fs;
use std::time::Instant;

use serde_json::json;

use super::*;
use crate::ai::{continuity, plot};

#[test]
fn preflight_refuses_an_oversized_prompt_before_candle() {
    // At/under the window: allowed (candle can hold it).
    assert!(preflight_window(0, STANDARD_CONTEXT_TOKENS).is_ok());
    assert!(preflight_window(STANDARD_CONTEXT_TOKENS as usize, STANDARD_CONTEXT_TOKENS).is_ok());
    // Over the window: refused with an actionable NotConfigured, never handed to
    // `forward` to die with an opaque error (#849).
    let over = STANDARD_CONTEXT_TOKENS as usize + 1;
    let err = preflight_window(over, STANDARD_CONTEXT_TOKENS).unwrap_err();
    assert!(matches!(err, AiError::NotConfigured(_)));
    let msg = err.to_string();
    assert!(msg.contains(&over.to_string()), "states the size: {msg}");
    assert!(msg.contains("40960"), "states the window: {msg}");
    assert!(msg.contains("offline"), "names the remedy: {msg}");
}

#[test]
fn a_prompt_past_the_gpu_memory_is_refused_before_candle() {
    assert!(preflight_memory(8_000, 8_200).is_ok());
    let err = preflight_memory(9_000, 8_200).expect_err("refused");
    assert!(matches!(err, AiError::NotConfigured(_)));
    let msg = err.to_string();
    assert!(msg.contains("9000") && msg.contains("8200"), "{msg}");
    assert!(msg.contains("GPU memory"), "says why: {msg}");
    assert!(msg.contains("smaller local model"), "names a remedy: {msg}");
}

#[test]
fn trailing_whitespace_is_the_run_at_the_end() {
    assert_eq!(trailing_whitespace("{\"a\": 1,\n    "), "\n    ");
    assert_eq!(trailing_whitespace("{\"a\": 1"), "");
    assert_eq!(trailing_whitespace(""), "");
}

#[test]
fn formatted_json_has_plain_whitespace() {
    let pretty = "{\n  \"events\": [\n    {\n      \"chapter\": \"Chapter 1\",\n\t\"n\": 1\n    }\n  ]\n}";
    assert!(plain_whitespace(pretty));
    assert!(plain_whitespace("{\"a\": 1, \"b\": [1, 2]}"));
    // A run still being written: a line break and part of its indent.
    assert!(plain_whitespace("{\n   "));
}

#[test]
fn padding_is_not_plain_whitespace() {
    assert!(!plain_whitespace("\"story_order\":  3"), "two spaces");
    assert!(!plain_whitespace("1,\n\n  \"a\""), "a blank line");
    assert!(!plain_whitespace("1, \n\"a\""), "a space before the line break");
    let deep = format!("{{\n{}\"a\": 1}}", " ".repeat(MAX_INDENT + 1));
    assert!(!plain_whitespace(&deep), "an indent past the limit");
}

#[test]
fn rank_desc_orders_by_logit() {
    let logits = [0.1, 0.9, 0.3, 0.7, 0.2];
    assert_eq!(rank_desc(&logits), vec![1, 3, 2, 4, 0]);
    assert_eq!(argmax(&logits), 1);
}

#[test]
fn detect_hardware_reports_some_memory() {
    let hw = detect_hardware();
    assert!(hw.total_ram_gb >= 1, "should detect at least 1 GB of RAM");
    // A probed GPU pool, when present, is positive; CPU carries none.
    if let Some(mem) = hw.device_mem_gb {
        assert!(mem > 0.0, "probed device memory should be positive");
    }
}

#[test]
fn strip_think_removes_qwen3_reasoning_from_unconstrained_prose() {
    // A leading <think>…</think> block is dropped, the answer kept (#789).
    assert_eq!(
        strip_think("<think>\nlet me reason...\n</think>\n\nAldermoor is a port."),
        "Aldermoor is a port."
    );
    // The empty block Qwen3 emits under /no_think is stripped to just the answer.
    assert_eq!(
        strip_think("<think>\n\n</think>\n\nA quiet town."),
        "A quiet town."
    );
    // No reasoning block → returned as-is (only leading whitespace trimmed).
    assert_eq!(strip_think("  Just an answer."), "Just an answer.");
    // An unterminated block means the whole reply was reasoning → nothing to show.
    assert_eq!(strip_think("<think>\nstill thinking, cut off"), "");
}

fn request(reasoning: bool) -> Request {
    Request {
        system: Some("Check the timeline.".into()),
        cached_context: "# One\n\nThe ford was dry.".into(),
        user: "Report the findings.".into(),
        model: "auto".into(),
        max_tokens: 256,
        json_schema: None,
        reasoning,
    }
}

#[test]
fn a_plain_request_turns_reasoning_off_the_way_the_template_does() {
    let prompt = LocalBackend::prompt(&request(false));
    assert!(
        prompt.contains("Check the timeline.\n/no_think<|im_end|>"),
        "{prompt}"
    );
    assert!(
        prompt.ends_with("<|im_start|>assistant\n<think>\n\n</think>\n\n"),
        "{prompt}"
    );
}

#[test]
fn a_reasoning_request_opens_the_thinking_block() {
    let prompt = LocalBackend::reasoning_prompt(&request(true));
    assert!(!prompt.contains("/no_think"), "{prompt}");
    assert!(
        prompt.contains("The ford was dry.\n\nReport the findings."),
        "{prompt}"
    );
    assert!(
        prompt.ends_with("<|im_start|>assistant\n<think>\n"),
        "{prompt}"
    );
}

#[test]
fn thinking_gets_the_full_budget_when_the_window_has_room() {
    assert_eq!(think_budget(1_024, 2_000, 8_192, 4, 40_960), Some(1_024));
}

#[test]
fn thinking_shrinks_to_the_room_the_manuscript_leaves() {
    // 40_960 - 32_000 - 8_192 - 4 = 764 tokens of room.
    assert_eq!(think_budget(1_024, 32_000, 8_192, 4, 40_960), Some(764));
}

#[test]
fn unlimited_thinking_runs_to_the_edge_of_the_window() {
    let unlimited = ReasoningBudget::Unlimited.max_tokens();
    assert_eq!(
        think_budget(unlimited, 2_000, 8_192, 4, 40_960),
        Some(30_764)
    );
}

#[test]
fn a_nearly_full_window_or_a_zero_budget_answers_without_thinking() {
    assert_eq!(think_budget(1_024, 32_700, 8_192, 4, 40_960), None);
    assert_eq!(think_budget(1_024, 40_000, 8_192, 4, 40_960), None);
    assert_eq!(think_budget(0, 2_000, 8_192, 4, 40_960), None);
}

#[test]
fn the_thinking_flag_clears_when_the_phase_ends() {
    let flag = AtomicBool::new(false);
    {
        let _thinking = Thinking::start(&flag);
        assert!(flag.load(Ordering::Relaxed));
    }
    assert!(!flag.load(Ordering::Relaxed));
}

/// End-to-end of the #85 acquisition path: download a Qwen3 dense model via
/// `hf-hub` and generate schema-valid JSON, then confirm the unconstrained path
/// answers *without* leaking `<think>` reasoning (#789). Forces the smallest
/// model (Qwen3-0.6B Q8_0, ~640 MB) so it's a modest download. Ignored (needs
/// network + disk + Metal); run with:
/// `cargo test --features local auto_download -- --ignored --nocapture`
#[test]
#[ignore = "integration: needs network / a downloaded model; not hermetic"]
fn auto_download_then_generate() {
    let m = &model_select::MODELS[0]; // 0.6B Q8_0 — keep the download small
    let hub = build_hub().expect("hf-hub");
    let gguf = hub
        .model(m.gguf_repo.into())
        .get(m.gguf_file)
        .expect("download gguf");
    let tok = hub
        .model(m.tokenizer_repo.into())
        .get("tokenizer.json")
        .expect("download tokenizer");
    let backend = LocalBackend::load(gguf.to_str().unwrap(), tok.to_str().unwrap()).expect("load");

    // 1) The CONSTRAINED-JSON path must yield schema-valid JSON, starting at
    //    once after the prefilled empty think block.
    let schema = json!({
        "type": "object",
        "properties": {"name": {"type": "string"}, "kind": {"enum": ["person", "place"]}},
        "required": ["name", "kind"]
    });
    let req = Request {
        system: Some("Return JSON describing the subject.".into()),
        cached_context: String::new(),
        user: "The city of Aldermoor.".into(),
        model: "auto".into(),
        max_tokens: 256,
        json_schema: Some(schema),
        reasoning: false,
    };
    let resp = backend.complete(&req).expect("completion");
    println!("AUTO CONSTRAINED OUTPUT: {}", resp.text);
    let parsed: serde_json::Value = serde_json::from_str(&resp.text).expect("valid JSON");
    assert!(parsed["name"].is_string());
    assert!(["person", "place"].contains(&parsed["kind"].as_str().unwrap()));
    assert!(
        !resp.text.contains("<think>"),
        "the constrained path never emits a reasoning tag: {}",
        resp.text
    );

    // 2) The UNCONSTRAINED path must answer without any <think> leaking through
    //    (/no_think, the prefilled block, and strip_think). We don't judge the prose, only that no raw
    //    chain-of-thought tag survives.
    let qa = Request {
        system: Some("Answer in one short sentence.".into()),
        cached_context: String::new(),
        user: "What is the capital of France?".into(),
        model: "auto".into(),
        max_tokens: 256,
        json_schema: None,
        reasoning: false,
    };
    let ans = backend.complete(&qa).expect("completion");
    println!("AUTO UNCONSTRAINED OUTPUT: {}", ans.text);
    assert!(
        !ans.text.contains("<think>") && !ans.text.contains("</think>"),
        "no reasoning block should reach the author: {}",
        ans.text
    );
}

/// End-to-end: load a real Qwen GGUF and generate schema-valid JSON. Ignored
/// because it needs a model on disk — set the paths and run:
/// `QUILL_LOCAL_GGUF=…/qwen.gguf QUILL_LOCAL_TOKENIZER=…/tokenizer.json \
///  cargo test --features local local_backend -- --ignored --nocapture`
#[test]
#[ignore = "integration: needs network / a downloaded model; not hermetic"]
fn local_backend_produces_schema_valid_json() {
    let gguf = env::var("QUILL_LOCAL_GGUF").expect("QUILL_LOCAL_GGUF");
    let tok = env::var("QUILL_LOCAL_TOKENIZER").expect("QUILL_LOCAL_TOKENIZER");
    let backend = LocalBackend::load(&gguf, &tok).expect("load model");

    let schema = json!({
        "type": "object",
        "properties": {
            "name": {"type": "string"},
            "role": {"enum": ["protagonist", "antagonist", "minor"]},
            "traits": {"type": "array", "items": {"type": "string"}}
        },
        "required": ["name", "role", "traits"]
    });
    let req = Request {
        system: Some("Extract the protagonist from the passage as JSON.".into()),
        cached_context: String::new(),
        user: "Mara Vance had spent thirty winters in the lightsteel mines, her hands scarred, \
               her temper short, but her loyalty to the miners absolute."
            .into(),
        model: "local-qwen".into(),
        max_tokens: 200,
        json_schema: Some(schema),
        reasoning: false,
    };

    let resp = backend.complete(&req).expect("completion");
    println!("LOCAL OUTPUT: {}", resp.text);
    // The whole point: the reply parses and matches the schema shape.
    let parsed: serde_json::Value = serde_json::from_str(&resp.text).expect("valid JSON");
    assert!(parsed["name"].is_string());
    assert!(["protagonist", "antagonist", "minor"].contains(&parsed["role"].as_str().unwrap()));
    assert!(parsed["traits"].is_array());
}

/// Assistant tool-use on the local backend (#310): given a loop body with
/// tools, `respond` returns a parsed [`Turn`] whose tool call (if any) is one
/// of the offered tools — constrained decoding can't emit an off-list action.
/// Ignored (needs a model on disk); run with:
/// `QUILL_LOCAL_GGUF=… QUILL_LOCAL_TOKENIZER=… \
///  cargo test --features local local_assistant -- --ignored --nocapture`
#[test]
#[ignore = "integration: needs network / a downloaded model; not hermetic"]
fn local_assistant_tool_use_picks_a_valid_action() {
    let gguf = env::var("QUILL_LOCAL_GGUF").expect("QUILL_LOCAL_GGUF");
    let tok = env::var("QUILL_LOCAL_TOKENIZER").expect("QUILL_LOCAL_TOKENIZER");
    let backend = LocalBackend::load(&gguf, &tok).expect("load model");

    let tools = vec![
        json!({ "name": "save", "description": "Save the chapter", "input_schema": { "type": "object", "properties": {} } }),
        json!({ "name": "report:progress", "description": "Open the progress report", "input_schema": { "type": "object", "properties": {} } }),
    ];
    let body = tool_loop::build_body(
        "auto",
        Some("You are the authorial assistant. You cannot write or edit prose."),
        &[json!({ "role": "user", "content": [{ "type": "text", "text": "Save my work." }] })],
        &tools,
        256,
    );

    let turn = backend.respond(&body).expect("a parsed turn");
    match turn {
        Turn::ToolCalls(calls) => {
            println!(
                "LOCAL ASSISTANT CALLED: {:?}",
                calls.iter().map(|c| &c.name).collect::<Vec<_>>()
            );
            for c in &calls {
                assert!(
                    ["save", "report:progress"].contains(&c.name.as_str()),
                    "off-list: {}",
                    c.name
                );
            }
        }
        Turn::Final(text) => println!("LOCAL ASSISTANT REPLIED: {text}"),
    }
}

/// A reasoning pass on a real model (#1355): it thinks, then returns
/// schema-valid JSON with none of the thinking in it. Ignored (needs a model on
/// disk); run with:
/// `QUILL_LOCAL_GGUF=… QUILL_LOCAL_TOKENIZER=… \
///  cargo test --release -p quill-core --features local reasoning_pass -- --ignored --nocapture`
#[test]
#[ignore = "integration: needs network / a downloaded model; not hermetic"]
fn a_reasoning_pass_returns_schema_valid_json_without_its_thinking() {
    let gguf = env::var("QUILL_LOCAL_GGUF").expect("QUILL_LOCAL_GGUF");
    let tok = env::var("QUILL_LOCAL_TOKENIZER").expect("QUILL_LOCAL_TOKENIZER");
    let backend = LocalBackend::load(&gguf, &tok).expect("load model");

    let schema = json!({
        "type": "object",
        "properties": {
            "findings": {"type": "array", "items": {
                "type": "object",
                "properties": {"chapters": {"type": "array", "items": {"type": "string"}}, "detail": {"type": "string"}},
                "required": ["chapters", "detail"]
            }}
        },
        "required": ["findings"]
    });
    let req = Request {
        system: Some(
            "You are a continuity editor. Report genuine contradictions between chapters, \
             each with the chapters involved. Reference chapters by title."
                .into(),
        ),
        cached_context: "# The Ford\n\nAldric lost his left hand to the river that spring.\n\n\
             # The Feast\n\nA year on, Aldric raised his cup in his left hand and drank to Maren."
            .into(),
        user: "Report the continuity findings as specified.".into(),
        model: "auto".into(),
        max_tokens: 512,
        json_schema: Some(schema),
        reasoning: true,
    };

    let started = Instant::now();
    let resp = backend.complete(&req).expect("completion");
    println!(
        "REASONED in {:.1}s, {} tokens: {}",
        started.elapsed().as_secs_f64(),
        resp.usage.output_tokens,
        resp.text
    );
    let parsed: serde_json::Value = serde_json::from_str(&resp.text).expect("valid JSON");
    assert!(parsed["findings"].is_array());
    assert!(
        !resp.text.contains("think>"),
        "no thinking in the answer: {}",
        resp.text
    );
    assert!(!backend.is_thinking(), "the flag clears when the pass ends");
}

/// Measure a real reasoning pass (#1355): run continuity or plot over a
/// manuscript file at a given reasoning limit, and print how long the model
/// thought, how long it took, and what it found. A measuring tool, not a check;
/// run with:
/// `QUILL_LOCAL_GGUF=… QUILL_LOCAL_TOKENIZER=… QUILL_BENCH_MANUSCRIPT=ms.md \
///  QUILL_BENCH_PASS=continuity QUILL_REASONING=unlimited \
///  cargo test --release -p quill-core --features local --lib measure_reasoning -- --ignored --nocapture`
#[test]
#[ignore = "measurement: needs a downloaded model and a manuscript file"]
fn measure_reasoning_on_a_real_pass() {
    let gguf = env::var("QUILL_LOCAL_GGUF").expect("QUILL_LOCAL_GGUF");
    let tok = env::var("QUILL_LOCAL_TOKENIZER").expect("QUILL_LOCAL_TOKENIZER");
    let path = env::var("QUILL_BENCH_MANUSCRIPT").expect("QUILL_BENCH_MANUSCRIPT");
    let pass = env::var("QUILL_BENCH_PASS").unwrap_or_else(|_| "continuity".into());
    let limit = env::var("QUILL_REASONING").unwrap_or_else(|_| "1024".into());
    let budget = ReasoningBudget::parse(&limit).expect("a token count or unlimited");

    let manuscript = fs::read_to_string(&path).expect("read the manuscript");
    let mut req = match pass.as_str() {
        "plot" => plot::build_request(manuscript, "auto"),
        _ => continuity::build_request(manuscript, "auto"),
    };
    if let Some(cap) = env::var("QUILL_BENCH_MAX_TOKENS")
        .ok()
        .and_then(|n| n.parse().ok())
    {
        req.max_tokens = cap;
    }
    let backend = LocalBackend::load(&gguf, &tok).expect("load model");
    backend.set_reasoning_budget(budget);

    let started = Instant::now();
    let resp = backend.complete(&req).expect("completion");
    let secs = started.elapsed().as_secs_f64();
    println!(
        "BENCH pass={pass} limit={limit} prompt={} thought={} answer={} secs={secs:.1}",
        resp.usage.input_tokens,
        resp.usage.reasoning_tokens,
        resp.usage.output_tokens - resp.usage.reasoning_tokens,
    );
    if let Ok(out) = env::var("QUILL_BENCH_OUT") {
        fs::write(out, &resp.text).expect("write the answer");
    }
    let parsed: serde_json::Value = serde_json::from_str(&resp.text).expect("valid JSON");
    println!("FINDINGS {}", parsed["findings"]);
}

// TEMP(#1360 calibration): repeat share over a saved answer.
#[test]
#[ignore = "temp calibration"]
fn tmp_repeat_share_of_answers() {
    let tok = Tokenizer::from_file(env::var("QUILL_LOCAL_TOKENIZER").expect("tok")).expect("load");
    for path in env::var("TMP_ANSWERS").expect("TMP_ANSWERS").split(':') {
        let text = fs::read_to_string(path).expect("read");
        let ids = tok.encode(text.as_str(), false).expect("encode").get_ids().to_vec();
        let mut rep = super::repeat::Repetition::default();
        let (mut max, mut first) = (0.0_f64, None);
        for (i, id) in ids.iter().enumerate() {
            rep.push(*id);
            if let Some(s) = rep.share() {
                max = max.max(s);
                if rep.is_stuck() && first.is_none() { first = Some(i); }
            }
        }
        println!("SHARE {path}: tokens={} max={max:.2} stuck_at={first:?}", ids.len());
    }
}

// TEMP(#1360): does chunked prefill change what the model reads?
#[test]
#[ignore = "temp chunk parity"]
fn tmp_chunked_prefill_parity() {
    let gguf = env::var("QUILL_LOCAL_GGUF").expect("gguf");
    let tok = env::var("QUILL_LOCAL_TOKENIZER").expect("tok");
    let path = env::var("QUILL_BENCH_MANUSCRIPT").expect("ms");
    let backend = LocalBackend::load(&gguf, &tok).expect("load");
    let req = continuity::build_request(fs::read_to_string(&path).expect("read"), "auto");
    let ids = backend.encode(&LocalBackend::prompt(&req), true).expect("encode");
    let mut runs = Vec::new();
    for chunk in [ids.len(), 512, 128] {
        let mut model = backend.model.lock().expect("lock");
        model.clear_kv_cache();
        let mut logits = Vec::new();
        for (i, c) in ids.chunks(chunk).enumerate() {
            logits = backend.step(&mut model, c, i * chunk).expect("step");
        }
        // Greedy-continue 40 tokens, unconstrained.
        let mut pos = ids.len();
        let mut out = Vec::new();
        let first = logits.clone();
        for _ in 0..40 {
            let next = argmax(&logits);
            out.push(next);
            logits = backend.step(&mut model, &[next], pos).expect("step");
            pos += 1;
        }
        let text = backend.tokenizer.decode(&out, true).expect("decode");
        println!("CHUNK {chunk}: top5={:?} text={text:?}", &rank_desc(&first)[..5]);
        runs.push(first);
    }
    let diff = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0_f32, f32::max);
    println!("MAXDIFF whole-vs-512={} whole-vs-128={}", diff(&runs[0], &runs[1]), diff(&runs[0], &runs[2]));
}
