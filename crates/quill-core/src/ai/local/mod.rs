//! Local-model backend (#124): runs a quantized Qwen3 dense GGUF in-process with
//! candle (Metal on Apple Silicon, CPU elsewhere), no daemon. Behind the `local`
//! cargo feature so its heavy deps stay out of default builds.
//!
//! The on-device family is **Qwen3 dense** (#789), loaded through candle 0.11's
//! `quantized_qwen3` path (drop-in `from_gguf`/`forward`, verified on Metal in
//! #735). Qwen3 is a hybrid *reasoning* model: by default it prefixes its answer
//! with a `<think>…</think>` block. A request turns that off the way Qwen3's
//! own chat template does with thinking disabled: the `/no_think` soft switch in
//! the system prompt, and the assistant turn prefilled with an empty
//! `<think>\n\n</think>\n\n` block, so the model starts on the answer. Without the
//! prefill, the constrained path broke on the larger models: the schema rejects
//! `<think>`, so Qwen3 8B and 14B padded with whitespace where the block would go
//! and ran out of tokens before the JSON began. Any residual
//! `<think>…</think>` span in an unconstrained answer is still stripped
//! ([`strip_think`]), and a constrained answer may not open with whitespace.
//!
//! A request marked [`Request::reasoning`] (the heavy cross-chapter passes,
//! #1355) thinks first instead. The prompt drops `/no_think` and opens the
//! assistant turn inside `<think>`; the model reasons, unconstrained and sampled,
//! until it writes `</think>` or spends its budget (at most
//! `[ai] local_reasoning_tokens`, less when the manuscript fills the window). The
//! backend then closes the block itself and decodes the answer exactly as above,
//! constrained when there's a schema. Only the answer's tokens are returned, so
//! the thinking never reaches the author.
//!
//! Structured output is enforced by [`crate::ai::constrain`]: when a request
//! carries a `json_schema`, the decode loop only ever accepts a token that keeps
//! the output a viable prefix of a schema-valid value, so the reply is guaranteed
//! parseable — the same guarantee the Claude backend gets from the API. Without a
//! schema (e.g. Q&A) it decodes greedily.
//!
//! The prompt goes through the model in [`PREFILL_CHUNK`]-token pieces, and a
//! prompt bigger than the GPU memory can hold is refused up front
//! ([`memory::context_ceiling`]). On Metal, Quill builds against candle patched
//! to use a growable f16 KV cache and its fused attention kernel (#1358); the
//! published 0.11.1 widens and rebuilds the whole cache on every token.
//!
//! The whole module is `local`-gated and every item is reachable in that build
//! (the backend's own paths plus the `#[ignore]`d integration tests), so it needs
//! no `dead_code` allowance (#406).

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use candle_core::quantized::gguf_file;
use candle_core::{Device, Tensor};
use candle_transformers::generation::{LogitsProcessor, Sampling};
use candle_transformers::models::quantized_qwen3::ModelWeights as Qwen3;
use tokenizers::Tokenizer;

use self::memory::Shape;
use self::repeat::Repetition;

mod memory;
mod repeat;
mod shape;

use crate::ai::constrain::Constraint;
use crate::ai::model_select::{self, Accel, Hardware, STANDARD_CONTEXT_TOKENS};
use crate::ai::tool_loop::{self, Converse, Turn};
use crate::ai::{AiError, Backend, ReasoningBudget, Request, Response, Usage};

/// The empty reasoning block Qwen3's chat template writes for a turn with
/// thinking off, prefilled into every prompt so the model answers directly.
const EMPTY_THINK: &str = "<think>\n\n</think>\n\n";

/// The assistant turn's opening for a reasoning request (#1355): the model
/// starts inside its reasoning block.
const OPEN_THINK: &str = "<think>\n";

/// What closes the reasoning block before the answer, fed whether the model
/// ended its reasoning or ran out of budget.
const CLOSE_THINK: &str = "\n</think>\n\n";

/// The deepest indent a line of a constrained answer may start with.
const MAX_INDENT: usize = 20;

/// Whether every run of whitespace in `text` is what formatted JSON writes:
/// one space, or a line break and an indent of at most [`MAX_INDENT`]. A run
/// still being written counts too, so `text` can end partway through one.
fn plain_whitespace(text: &str) -> bool {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if !c.is_whitespace() {
            continue;
        }
        let mut indent = 0;
        while let Some(&next) = chars.peek().filter(|n| n.is_whitespace()) {
            chars.next();
            if c != '\n' || !matches!(next, ' ' | '\t') {
                return false;
            }
            indent += 1;
        }
        if indent > MAX_INDENT {
            return false;
        }
    }
    true
}

/// The whitespace `text` ends with.
fn trailing_whitespace(text: &str) -> &str {
    let content = text.trim_end_matches(char::is_whitespace).len();
    &text[content..]
}

/// How many prompt tokens go through the model in one forward pass; see
/// [`LocalBackend::prefill`].
const PREFILL_CHUNK: usize = 128;

/// Below this much room left in the window, a reasoning request answers straight
/// away: a sliver of thinking cut off mid-thought helps nothing.
const MIN_THINK_TOKENS: u32 = 128;

/// How much of the window a reasoning request keeps for its answer when it
/// works out how long it may think. Requests allow up to 8,192 answer tokens,
/// but a pass's JSON answer runs 250 to 1,100 (#1360). Holding back the whole
/// 8,192 left 14B on a 24 GB Mac no room to think over six chapters, so it
/// silently answered straight away; the answer is still capped by what's left
/// once the thinking ends.
const ANSWER_RESERVE: u32 = 2048;

/// The answer room [`think_budget`] holds back for a request allowing
/// `max_tokens`.
fn answer_reserve(max_tokens: u32) -> u32 {
    max_tokens.min(ANSWER_RESERVE)
}

/// How many answer tokens fit once the prompt and any thinking fill the window
/// to `pos`: the request's `max_tokens`, or less when the model's `ceiling`
/// (window or GPU memory) is nearer.
fn answer_limit(max_tokens: u32, ceiling: u32, pos: usize) -> u32 {
    let room = u64::from(ceiling).saturating_sub(pos as u64);
    u64::from(max_tokens).min(room) as u32
}

/// Qwen3's recommended sampling for thinking mode (temperature 0.6, top-k 20,
/// top-p 0.95), from its model card.
const THINK_SAMPLING: Sampling = Sampling::TopKThenTopP {
    k: 20,
    p: 0.95,
    temperature: 0.6,
};

/// Thinking also drops every token less than this fraction as likely as the
/// most likely one before it samples, as llama.cpp does by default. Qwen3's card
/// leaves it at 0, but without it 8B's reasoning wanders off the comparison it
/// was making: on a planted contradiction llama.cpp caught it on 3 of 5 seeds
/// with 0.05 and on 0 of 5 with 0, and Quill without it on 0 of 3 (#1375).
const THINK_MIN_P: f32 = 0.05;

/// A fixed seed for the thinking sampler, so the same request reasons the same
/// way each time.
const THINK_SEED: u64 = 1355;

/// `logits` with every token less than `p` times as likely as the most likely
/// one ruled out. It works on the raw logits, before the sampler's temperature,
/// as llama.cpp's min-p does: a token's probability over the top one's is
/// `exp(logit - max)`, so the cut is a fixed distance below the top logit.
fn min_p(logits: &[f32], p: f32) -> Vec<f32> {
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let floor = max + p.ln();
    logits
        .iter()
        .map(|&x| if x < floor { f32::NEG_INFINITY } else { x })
        .collect()
}

/// Qwen end-of-turn / end-of-text tokens (stop signals for unconstrained decode).
const EOS_TOKENS: [u32; 2] = [151645, 151643]; // <|im_end|>, <|endoftext|>

/// A loaded local model. `forward` mutates the model's KV cache, so it sits behind
/// a `Mutex` to satisfy the `&self` [`Backend`] trait.
pub struct LocalBackend {
    model: Mutex<Qwen3>,
    tokenizer: Tokenizer,
    device: Device,
    /// Set while a reasoning request is thinking (#1355), for the status bar.
    thinking: AtomicBool,
    /// The most a reasoning request may think, from `[ai]
    /// local_reasoning_tokens` ([`ReasoningBudget::max_tokens`]: 0 is off,
    /// `u32::MAX` unlimited).
    reasoning_budget: AtomicU32,
    /// How many tokens of context this model can hold in GPU memory
    /// ([`memory::context_ceiling`]): the window on the CPU, less on Metal.
    context_ceiling: u32,
}

impl LocalBackend {
    /// Detect, select, fetch, and load the right Qwen for this machine (#85):
    /// probe RAM + accelerator, recommend a variant, download it (and its
    /// tokenizer) via `hf-hub` — cached outside the project, resumable — and load
    /// it. The recommendation is returned so a caller can surface or override it.
    pub fn recommended() -> Result<(Self, model_select::Recommendation), AiError> {
        let rec = model_select::recommend(detect_hardware());
        let model = rec
            .model
            .ok_or_else(|| AiError::NotConfigured(rec.reasoning.clone()))?;
        let backend = Self::for_model(model)?;
        Ok((backend, rec))
    }

    /// The Qwen this machine would load when no model set is configured — the
    /// hardware recommendation, resolved *without downloading anything* (#725). The
    /// router uses it to ask "is a usable local model actually on disk?" before it
    /// routes a pass on-device, so an AI pass never triggers an implicit fetch.
    /// `None` when the machine is too small for even the smallest model.
    pub fn recommended_model() -> Option<&'static model_select::Model> {
        model_select::recommend(detect_hardware()).model
    }

    /// Download (cached, resumable via `hf-hub`) and load a specific Qwen — the
    /// model the router picked from the author's configured set (#377). Shared
    /// with [`recommended`], which chooses the model from the hardware first.
    pub fn for_model(model: &model_select::Model) -> Result<Self, AiError> {
        let hub = build_hub().map_err(|e| download_error(model, e))?;
        let gguf = hub
            .model(model.gguf_repo.to_string())
            .get(model.gguf_file)
            .map_err(|e| download_error(model, e))?;
        let tokenizer = hub
            .model(model.tokenizer_repo.to_string())
            .get("tokenizer.json")
            .map_err(|e| download_error(model, e))?;
        Self::load(
            gguf.to_str().unwrap_or_default(),
            tokenizer.to_str().unwrap_or_default(),
        )
    }

    /// How many tokens of context this model can hold in GPU memory (#1355):
    /// the model's window on the CPU, often far less on Metal (see
    /// [`memory`]).
    pub const fn context_ceiling(&self) -> u32 {
        self.context_ceiling
    }

    /// Load a quantized Qwen from a `GGUF` file plus its `tokenizer.json`. Uses
    /// Metal when candle was built with it (macOS), else CPU.
    pub fn load(gguf_path: &str, tokenizer_path: &str) -> Result<Self, AiError> {
        let device = model_select::best_device();
        let tokenizer = Tokenizer::from_file(tokenizer_path)
            .map_err(|e| internal(format!("tokenizer: {e}")))?;
        let mut file =
            std::fs::File::open(gguf_path).map_err(|e| internal(format!("open gguf: {e}")))?;
        let content =
            gguf_file::Content::read(&mut file).map_err(|e| internal(format!("read gguf: {e}")))?;
        let shape = Shape::from_gguf(&content);
        let weights = file.metadata().map_or(0, |m| m.len());
        let gpu_bytes = metal_working_set_gb(&device).map(|gb| (gb * BYTES_PER_GB as f64) as u64);
        let context_ceiling =
            memory::context_ceiling(shape, weights, gpu_bytes, STANDARD_CONTEXT_TOKENS);
        let model = Qwen3::from_gguf(content, &mut file, &device)
            .map_err(|e| internal(format!("load gguf: {e}")))?;
        Ok(Self {
            model: Mutex::new(model),
            tokenizer,
            device,
            thinking: AtomicBool::new(false),
            reasoning_budget: AtomicU32::new(ReasoningBudget::DEFAULT.max_tokens()),
            context_ceiling,
        })
    }

    /// Build the Qwen3 chat-template prompt for a request (manuscript folded into
    /// the user turn, since the local backend has no separate cached block).
    ///
    /// Qwen3 is a hybrid reasoning model that emits a `<think>…</think>` block by
    /// default. Thinking is off for every request, as Qwen3's template has it
    /// with `enable_thinking=False`: `/no_think` closes the system prompt, and
    /// the assistant turn opens with the empty [`EMPTY_THINK`] block already
    /// written, so the first generated token is the answer's.
    fn prompt(req: &Request) -> String {
        Self::chat(req, "\n/no_think", EMPTY_THINK, true)
    }

    /// The prompt for a reasoning request (#1355): no `/no_think`, and the
    /// assistant turn opened with `<think>` so the model starts on its reasoning.
    ///
    /// It leaves out the JSON shape the answer must take. Told the shape before
    /// it thinks, 8B reasons about the reply instead of the manuscript, for about
    /// half as long, and found a planted contradiction on 1 of 5 seeds against 3
    /// of 5 without it (#1375). The constraint still holds the answer to the
    /// schema once the thinking ends.
    fn reasoning_prompt(req: &Request) -> String {
        Self::chat(req, "", OPEN_THINK, false)
    }

    /// The chat template around `req`, with `switch` closing the system prompt,
    /// `prefill` opening the assistant turn, and, when `shape` is set, the JSON
    /// shape of a constrained answer closing the user turn.
    fn chat(req: &Request, switch: &str, prefill: &str, shape: bool) -> String {
        let base = req
            .system
            .as_deref()
            .unwrap_or("You are a helpful assistant.");
        let mut user = if req.cached_context.is_empty() {
            req.user.clone()
        } else {
            format!("{}\n\n{}", req.cached_context, req.user)
        };
        if let Some(schema) = req.json_schema.as_ref().filter(|_| shape) {
            user.push_str(&schema_instruction(schema));
        }
        format!(
            "<|im_start|>system\n{base}{switch}<|im_end|>\n<|im_start|>user\n{user}<|im_end|>\n<|im_start|>assistant\n{prefill}"
        )
    }

    fn encode(&self, text: &str, special: bool) -> Result<Vec<u32>, AiError> {
        Ok(self
            .tokenizer
            .encode(text, special)
            .map_err(|e| internal(format!("encode: {e}")))?
            .get_ids()
            .to_vec())
    }

    /// The prompt tokens for `req`, and the thinking plan when it reasons: the
    /// reasoning prompt with a budget that fits the window, or the plain prompt
    /// when the request doesn't reason or the window leaves too little room.
    fn plan(&self, req: &Request) -> Result<(Vec<u32>, Option<Think>), AiError> {
        if req.reasoning {
            if let Some(close_id) = self.tokenizer.token_to_id("</think>") {
                let ids = self.encode(&Self::reasoning_prompt(req), true)?;
                let close = self.encode(CLOSE_THINK, false)?;
                let budget = think_budget(
                    self.reasoning_budget.load(Ordering::Relaxed),
                    ids.len(),
                    answer_reserve(req.max_tokens),
                    close.len(),
                    self.context_ceiling,
                );
                if let Some(budget) = budget {
                    return Ok((
                        ids,
                        Some(Think {
                            close_id,
                            close,
                            budget,
                        }),
                    ));
                }
            }
        }
        Ok((self.encode(&Self::prompt(req), true)?, None))
    }
}

/// The shape a constrained answer must take, written into the prompt (#1360);
/// see [`shape`].
fn schema_instruction(schema: &serde_json::Value) -> String {
    format!(
        "\n\nReply with only JSON in this shape, filling in each placeholder:\n{}",
        shape::outline(schema)
    )
}

/// How a reasoning request thinks (#1355): the `</think>` token that ends the
/// reasoning, the tokens that close the block before the answer, and how many
/// tokens it may think for.
struct Think {
    close_id: u32,
    close: Vec<u32>,
    budget: u32,
}

/// The thinking budget for a reasoning request (#1355): the configured `limit`
/// (0 for off, `u32::MAX` for unlimited) cut to the room the window leaves after
/// the prompt, the answer, and the closing tokens. `None` when that's under
/// [`MIN_THINK_TOKENS`], or reasoning is off. The manuscript and the answer
/// come first: a pass that nearly fills the window reasons less, or answers
/// straight away, rather than failing or rerouting.
fn think_budget(limit: u32, prompt: usize, answer: u32, close: usize, window: u32) -> Option<u32> {
    let used = prompt as u64 + u64::from(answer) + close as u64;
    let room = u64::from(window).saturating_sub(used);
    let budget = room.min(u64::from(limit)) as u32;
    (budget >= MIN_THINK_TOKENS).then_some(budget)
}

/// Marks the backend as thinking for as long as it lives, so an early return
/// can't leave the status bar saying the model is still thinking.
struct Thinking<'a>(&'a AtomicBool);

impl<'a> Thinking<'a> {
    fn start(flag: &'a AtomicBool) -> Self {
        flag.store(true, Ordering::Relaxed);
        Self(flag)
    }
}

impl Drop for Thinking<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

/// Strip a leading Qwen3 `<think>…</think>` reasoning block (and any surrounding
/// whitespace) from an unconstrained answer (#789). `/no_think` normally keeps the
/// model from emitting one at all — Qwen3 then produces an empty `<think></think>`
/// or none — but this is the belt-and-suspenders that guarantees no chain-of-thought
/// ever reaches the author as prose, whatever the model does. Only ever applied to
/// the unconstrained text path; the constrained path can't produce a `<think>` tag
/// (the schema rejects it) and its accumulated text is returned verbatim.
fn strip_think(text: &str) -> String {
    let trimmed = text.trim_start();
    if let Some(rest) = trimmed.strip_prefix("<think>") {
        if let Some(end) = rest.find("</think>") {
            return rest[end + "</think>".len()..].trim_start().to_string();
        }
        // An unterminated <think> means the whole reply was reasoning — drop it.
        return String::new();
    }
    text.trim_start().to_string()
}

impl Backend for LocalBackend {
    fn complete(&self, req: &Request) -> Result<Response, AiError> {
        // Qwen3's reasoning is off unless the request asks for it (#789, #1355).
        let (prompt_ids, think) = self.plan(req)?;

        // Pre-flight window guard (#849): a prompt longer than the model's context
        // window overflows candle's KV cache / position embeddings and dies with an
        // opaque `forward:` error. Refuse it here — on the real, post-tokenization
        // length — so NO oversized pass ever reaches `forward`, however routing got
        // here (the `offline` short-circuit included). This is the last-line floor;
        // the router refuses / folds a too-big pass upstream, but this backstops any
        // path that slips through, with an actionable message rather than a fault.
        preflight_window(prompt_ids.len(), STANDARD_CONTEXT_TOKENS)?;
        // The same guard for GPU memory (#1355): on Metal a prompt past what the
        // model can hold fails with an opaque out-of-memory error partway in.
        preflight_memory(prompt_ids.len(), self.context_ceiling)?;

        // A prior inference that panicked mid-decode poisons this lock; recover the
        // guard rather than wedging local AI for the rest of the session — the KV
        // cache (the only mutable state) is cleared just below, so reuse is safe.
        let mut model = self
            .model
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut constraint = req.json_schema.as_ref().map(Constraint::new);

        // Each request is independent, but candle's Qwen3 KV cache is stateful and
        // persists across `forward` calls — so it must be reset here, or the prompt
        // pass (which starts at index_pos 0) would attend over stale keys from the
        // previous completion and candle would fault on the mismatched cache length
        // (#789). The old single-shot qwen2 test never issued a second completion on
        // one backend, so this latent reuse bug only surfaced with the family switch.
        model.clear_kv_cache();

        // Prompt pass → logits for the first generated token.
        let mut logits = self.prefill(&mut model, &prompt_ids)?;
        let mut pos = prompt_ids.len();

        // A reasoning request thinks first, unconstrained and never returned.
        let thought = match &think {
            Some(think) => {
                let thought = self.think(&mut model, think, &mut logits, &mut pos)?;
                // Close the block whether the model ended it or the budget did,
                // so the answer starts on a fresh line after `</think>`.
                logits = self.step(&mut model, &think.close, pos)?;
                pos += think.close.len();
                thought
            }
            None => 0,
        };

        let mut generated: Vec<u32> = Vec::new();
        let mut repetition = Repetition::default();
        let limit = answer_limit(req.max_tokens, self.context_ceiling, pos);
        for _ in 0..limit {
            let next = match &mut constraint {
                Some(c) => match self.pick_constrained(c, &logits, &generated)? {
                    Some(id) => id,
                    None => break, // nothing keeps the output valid → stop
                },
                None => argmax(&logits),
            };

            if constraint.is_none() && EOS_TOKENS.contains(&next) {
                break;
            }
            generated.push(next);
            repetition.push(next);
            if repetition.is_stuck() {
                return Err(AiError::ModelNonCompliance(format!(
                    "the on-device model's answer began repeating itself, so it was stopped \
                     after {} tokens. Try a narrower scope, a larger local model, or Claude.",
                    generated.len()
                )));
            }
            if constraint.as_ref().is_some_and(Constraint::is_complete) {
                break; // a complete schema-valid value
            }
            logits = self.step(&mut model, &[next], pos)?;
            pos += 1;
        }
        // The answer stopped at the edge of what the model can hold, not at its
        // own limit, and isn't finished: say so rather than return half of it.
        if limit < req.max_tokens
            && generated.len() as u32 >= limit
            && constraint.as_ref().is_some_and(|c| !c.is_complete())
        {
            return Err(AiError::ModelNonCompliance(format!(
                "the on-device model ran out of room for its answer after {} tokens (it \
                 holds about {} on this computer). Lower Settings > Local AI reasoning, \
                 narrow the pass's scope, or use Claude.",
                generated.len(),
                self.context_ceiling
            )));
        }

        let text = match &constraint {
            // The constraint accumulated the exact accepted text already; it can't
            // contain a <think> tag (the schema rejects it), so return it verbatim.
            Some(c) => c.text().to_string(),
            // Unconstrained: strip any residual Qwen3 <think>…</think> reasoning so
            // the author never sees chain-of-thought as prose (#789).
            None => strip_think(
                &self
                    .tokenizer
                    .decode(&generated, true)
                    .map_err(|e| internal(format!("decode: {e}")))?,
            ),
        };
        Ok(Response {
            text,
            usage: Usage {
                input_tokens: prompt_ids.len() as u32,
                output_tokens: thought + generated.len() as u32,
                reasoning_tokens: thought,
                ..Usage::default()
            },
        })
    }

    fn as_converse(&self) -> Option<&dyn Converse> {
        Some(self)
    }

    fn on_device(&self) -> bool {
        true
    }

    fn is_thinking(&self) -> bool {
        self.thinking.load(Ordering::Relaxed)
    }

    fn set_reasoning_budget(&self, budget: ReasoningBudget) {
        self.reasoning_budget
            .store(budget.max_tokens(), Ordering::Relaxed);
    }
}

/// Assistant tool-use on the local backend (#310). The local Qwen has no native
/// tool-calling, so each turn is one *constrained* choice — a JSON `{action,
/// message}` over the registry-derived tool names plus `respond` — which
/// constrained decoding ([`crate::ai::constrain`]) guarantees is valid and
/// on-list. So the same [`tool_loop`] drives the assistant offline, and the
/// prose-boundary guardrail (#308) holds identically: the model can only choose a
/// vetted tool name (none writes prose), and the execution-layer allowlist
/// re-checks it. Tool-use quality scales with the chosen model; a pass only routes
/// on-device when it fits the model's window (Qwen3's native 40960, #378/#791) —
/// a bigger pass than that goes to the cloud, since Qwen3 has no ~1M-context GGUF.
impl Converse for LocalBackend {
    fn respond(&self, body: &serde_json::Value) -> Result<Turn, AiError> {
        let names = tool_loop::tool_names(body);
        let messages = body["messages"]
            .as_array()
            .map_or([].as_slice(), Vec::as_slice);
        let transcript = tool_loop::flatten_conversation(messages);
        let tool_list = names
            .iter()
            .map(|n| format!("\"{n}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let user = format!(
            "{transcript}\nDecide the next step and reply as JSON {{\"action\", \"argument\", \"message\"}}. \
             Set action to \"{}\" and put your reply in message to answer the author, or set action to \
             one of [{tool_list}] to run that tool. When a tool needs input (e.g. a question for \
             \"ai:ask\"), put it in argument. You cannot write or edit prose.",
            tool_loop::RESPOND,
        );
        let req = Request {
            system: body["system"].as_str().map(str::to_string),
            cached_context: String::new(),
            user,
            model: body["model"].as_str().unwrap_or("auto").to_string(),
            max_tokens: body["max_tokens"].as_u64().unwrap_or(1024) as u32,
            json_schema: Some(tool_loop::choice_schema(&names)),
            reasoning: false,
        };
        let resp = self.complete(&req)?;
        tool_loop::parse_choice_turn(&resp.text)
    }
}

impl LocalBackend {
    /// The thinking phase of a reasoning request (#1355): sample the reasoning,
    /// feeding each token back, until the model writes `</think>`, ends its
    /// turn, or spends the budget. Leaves `logits` and `pos` after the last token
    /// fed; the caller closes the block. Returns how many tokens it thought for.
    ///
    /// It samples where the answer decodes greedily: Qwen3 loops on greedy
    /// decoding in thinking mode, so this uses the model card's recommended
    /// thinking settings, with a fixed seed so a pass is repeatable.
    fn think(
        &self,
        model: &mut Qwen3,
        think: &Think,
        logits: &mut Vec<f32>,
        pos: &mut usize,
    ) -> Result<u32, AiError> {
        let _thinking = Thinking::start(&self.thinking);
        let mut sampler = LogitsProcessor::from_sampling(THINK_SEED, THINK_SAMPLING);
        let mut thought = 0;
        while thought < think.budget {
            let scores = Tensor::new(min_p(logits, THINK_MIN_P).as_slice(), &Device::Cpu)
                .map_err(|e| internal(format!("logits tensor: {e}")))?;
            let next = sampler
                .sample(&scores)
                .map_err(|e| internal(format!("sample: {e}")))?;
            if next == think.close_id || EOS_TOKENS.contains(&next) {
                break;
            }
            *logits = self.step(model, &[next], *pos)?;
            *pos += 1;
            thought += 1;
        }
        Ok(thought)
    }

    /// Feed the prompt in chunks of [`PREFILL_CHUNK`] tokens and return the
    /// logits after the last one. A pass over a whole chapter-sized prompt
    /// builds activations and a causal mask in proportion to the prompt (on
    /// candle's unpatched Metal path, an attention-score buffer of about 13 GB
    /// for 10,000 tokens on 8B); in chunks they stay small, and the KV cache
    /// carries each chunk into the next.
    fn prefill(&self, model: &mut Qwen3, prompt: &[u32]) -> Result<Vec<f32>, AiError> {
        let mut logits = Vec::new();
        for (i, chunk) in prompt.chunks(PREFILL_CHUNK).enumerate() {
            logits = self.step(model, chunk, i * PREFILL_CHUNK)?;
        }
        Ok(logits)
    }

    /// One forward pass; returns the last position's logits as `f32`.
    fn step(&self, model: &mut Qwen3, tokens: &[u32], pos: usize) -> Result<Vec<f32>, AiError> {
        let input = Tensor::new(tokens, &self.device)
            .and_then(|t| t.unsqueeze(0))
            .map_err(|e| internal(format!("input tensor: {e}")))?;
        model
            .forward(&input, pos)
            .and_then(|l| l.squeeze(0))
            .and_then(|l| l.to_dtype(candle_core::DType::F32))
            .and_then(|l| l.to_vec1::<f32>())
            .map_err(|e| internal(format!("forward: {e}")))
    }

    /// Pick the highest-logit token whose detokenized piece keeps the output a
    /// viable prefix of the schema. Considers the **whole** vocabulary in
    /// descending logit order — the schema can force a low-probability token (a
    /// required key the model didn't want to emit), so a top-K cap would wrongly
    /// stop. Testing halts at the first viable token, which is usually near the
    /// top, so the deep scan only happens at genuinely forced positions.
    fn pick_constrained(
        &self,
        constraint: &mut Constraint,
        logits: &[f32],
        generated: &[u32],
    ) -> Result<Option<u32>, AiError> {
        let prev = self
            .tokenizer
            .decode(generated, true)
            .map_err(|e| internal(format!("decode: {e}")))?;
        for id in rank_desc(logits) {
            if self.accepts(constraint, generated, &prev, id)? {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    /// Whether `constraint` takes token `id` after `generated` (which decodes
    /// to `prev`), and if so, take it.
    fn accepts(
        &self,
        constraint: &mut Constraint,
        generated: &[u32],
        prev: &str,
        id: u32,
    ) -> Result<bool, AiError> {
        // The piece this token adds = decode(generated+id) minus decode(generated).
        let mut ids = generated.to_vec();
        ids.push(id);
        let whole = self
            .tokenizer
            .decode(&ids, true)
            .map_err(|e| internal(format!("decode: {e}")))?;
        let Some(piece) = whole.strip_prefix(prev) else {
            return Ok(false); // detokenization wasn't a clean extension — skip this candidate
        };
        // A token that adds no text (an end-of-turn or other special token,
        // which decodes to nothing) can't move the value forward; accepting
        // it lets a model that wants to stop fill the budget with them and
        // leave the JSON unfinished (#1355).
        if piece.is_empty() {
            return Ok(false);
        }
        // The value starts at once: whitespace before it is where a reasoning
        // model pads, and a run of it can use up the whole token budget.
        if prev.is_empty() && piece.starts_with(char::is_whitespace) {
            return Ok(false);
        }
        // JSON allows any amount of whitespace between tokens, and a model
        // that loses its place falls into it: one answer was padded with
        // 8,000 spaces (#1358), others stalled for dozens at a time (#1360).
        // Only plain formatting is allowed, so a stall has to move on.
        let mut joined = trailing_whitespace(prev).to_string();
        joined.push_str(piece);
        if !plain_whitespace(&joined) {
            return Ok(false);
        }
        Ok(constraint.pick(std::iter::once((id, piece))).is_some())
    }
}

/// GiB in bytes, for turning byte counts into whole GB.
const BYTES_PER_GB: u64 = 1024 * 1024 * 1024;

/// Probe the machine for memory-aware model selection (#728): total system RAM,
/// which accelerator a model will run on, and — crucially — the memory pool that
/// accelerator actually draws from, since that (not total RAM) is what bounds the
/// pick. On Apple Silicon that's Metal's `recommendedMaxWorkingSetSize` (unified
/// memory, capped below total RAM); on a discrete GPU it's VRAM. `Device::new_*`
/// only succeeds when candle was built with that backend, so a build without the
/// CUDA backend never reports `Cuda` — matching what it can load.
fn detect_hardware() -> Hardware {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    let total_ram_gb = (sys.total_memory() / BYTES_PER_GB) as u32;

    // Prefer Metal (Apple Silicon), then CUDA — the same order `best_device` loads
    // in — and read each accelerator's own memory pool where we can.
    if let Ok(dev) = Device::new_metal(0) {
        return Hardware {
            accel: Accel::Metal,
            total_ram_gb,
            device_mem_gb: metal_working_set_gb(&dev),
        };
    }
    if let Ok(dev) = Device::new_cuda(0) {
        return Hardware {
            accel: Accel::Cuda,
            total_ram_gb,
            device_mem_gb: cuda_vram_gb(&dev),
        };
    }
    Hardware {
        accel: Accel::Cpu,
        total_ram_gb,
        device_mem_gb: None,
    }
}

/// Metal's usable working-set budget in GB — Apple's `recommendedMaxWorkingSetSize`,
/// the largest single allocation Metal advises, which on Apple Silicon is a
/// fraction (~⅔–¾) of unified RAM. Read straight off the underlying `metal::Device`
/// candle exposes. `None` if unavailable, so the picker falls back to a fraction of
/// total RAM.
#[cfg(target_os = "macos")]
fn metal_working_set_gb(dev: &Device) -> Option<f64> {
    let Device::Metal(m) = dev else { return None };
    let bytes = m.metal_device().recommended_max_working_set_size();
    (bytes > 0).then(|| bytes as f64 / BYTES_PER_GB as f64)
}

/// Off macOS candle's Metal backend can't exist, so `Device::new_metal` never
/// succeeds and this is never reached; provided so the call site compiles.
#[cfg(not(target_os = "macos"))]
const fn metal_working_set_gb(_dev: &Device) -> Option<f64> {
    None
}

/// VRAM in GB for a discrete CUDA GPU. Quill never builds candle with its CUDA
/// backend, so `Device::new_cuda` only ever succeeds on a candle configured with
/// it; querying VRAM needs candle's re-exported cudarc, which is present only in
/// that build. Here we return `None`, so the picker uses a 0 VRAM budget (→ Claude)
/// — the safe answer for a CUDA box we can't size. A candle-CUDA build would swap
/// this for a `cudarc::driver::result::mem_get_info()` probe of total VRAM.
const fn cuda_vram_gb(_dev: &Device) -> Option<f64> {
    None
}

fn argmax(logits: &[f32]) -> u32 {
    logits
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map_or(0, |(i, _)| i as u32)
}

/// All vocabulary indices ordered by logit, highest first.
fn rank_desc(logits: &[f32]) -> Vec<u32> {
    let mut idx: Vec<u32> = (0..logits.len() as u32).collect();
    idx.sort_unstable_by(|&a, &b| logits[b as usize].total_cmp(&logits[a as usize]));
    idx
}

const fn internal(msg: String) -> AiError {
    AiError::Internal(msg)
}

/// Refuse a prompt that can't fit the model's context window (#849): candle would
/// otherwise overflow the KV cache / position embeddings mid-`forward` and surface
/// an opaque `forward:` error. A pure size check so it's unit-testable without a
/// model, and returns an actionable [`AiError::NotConfigured`] naming the size, the
/// window, and the remedy — the same shape the router's offline refusal uses.
fn preflight_window(prompt_tokens: usize, window: u32) -> Result<(), AiError> {
    if prompt_tokens as u64 > u64::from(window) {
        return Err(AiError::NotConfigured(format!(
            "this pass is {prompt_tokens} tokens, but the on-device model's window holds \
             {window} — it can't run on-device at this size. Turn off `[ai] offline` to use \
             Claude, or narrow the pass's scope."
        )));
    }
    Ok(())
}

/// Refuse a prompt that won't fit in the GPU memory this model has (#1355):
/// past [`memory::context_ceiling`], candle on Metal fails mid-pass with an
/// out-of-memory error. Like [`preflight_window`], it names the size, the limit,
/// and the remedy.
fn preflight_memory(prompt_tokens: usize, ceiling: u32) -> Result<(), AiError> {
    if prompt_tokens as u64 > u64::from(ceiling) {
        return Err(AiError::NotConfigured(format!(
            "this pass is {prompt_tokens} tokens, but on this computer the on-device model \
             has GPU memory for about {ceiling} — it can't run on-device at this size. Use a \
             smaller local model, turn off `[ai] offline` to use Claude, or narrow the pass's \
             scope."
        )));
    }
    Ok(())
}

/// Build the `hf-hub` API with its `indicatif` progress bar disabled (#727).
/// Quill owns the crossterm alternate screen, so any raw progress the library
/// writes to stderr lands on top of the TUI and corrupts it; download progress
/// is surfaced through Quill's own UI instead. Matches `Api::new()`'s cache and
/// token defaults (`ApiBuilder::new()` reads the token from the default cache),
/// changing only the progress flag.
fn build_hub() -> Result<hf_hub::api::sync::Api, hf_hub::api::sync::ApiError> {
    hf_hub::api::sync::ApiBuilder::new()
        .with_progress(false)
        .build()
}

/// An actionable error when a local model can't be fetched from HuggingFace
/// (#725/#726): name the model, the exact repo + file it needed, and how to fix it
/// (download it deliberately, or route to Claude), rather than surfacing a bare
/// `hf-hub` string. Naming the repo/file (#726) means a genuine failure — a 404
/// from a stale catalog filename, an offline machine, a full disk — points at the
/// concrete resource, so it's diagnosable without reading source; the underlying
/// cause is appended for the same reason.
fn download_error(model: &model_select::Model, cause: impl std::fmt::Display) -> AiError {
    AiError::NotConfigured(format!(
        "couldn't obtain the local model Qwen3-{} (~{:.1} GB, {}/{}) — download it from \
         \"Local AI models\" (Ctrl-K) while online, or set `backend = \"claude\"` / adjust \
         `[ai] routing`. ({cause})",
        model.id(),
        model.size_gb,
        model.gguf_repo,
        model.gguf_file,
    ))
}

#[cfg(test)]
mod tests;
