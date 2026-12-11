# AI features (Claude integration)

Quill can call [Claude](https://www.anthropic.com/) to help an author *track* and
*scaffold* a manuscript — turning a long, evolving draft into a queryable,
consistency-checked story bible. AI is **opt-in and off by default**: a
novelist's unpublished work only leaves the machine when the author enables it
and provides an API key.

## Principle: assistant, not co-writer

Quill's AI **never generates or suggests manuscript prose** — no drafting,
rewriting, tightening, expanding, or larger-edit suggestions. It is limited to
**structure** (outlines, beat sheets, scene notes), **tracking** (the story
bible), **markers** (`xxx` TODOs), **analysis** (flags and findings the author
fixes themselves), and **reference lookup** (a thesaurus / word search the author
deliberately invokes for a specific word or phrase, returning candidate words the
author chooses among — it may read the surrounding line to judge fit, but returns
only options for the requested slot and never rewrites the sentence or any other
prose). The prose is the author's. Off-manuscript artifacts like a synopsis,
query letter, or marketing blurb are the only prose the AI produces, and never
inside the manuscript.

## Turning AI on

AI stays off until you explicitly turn it on. The easiest way is **in-app**
(#602): open the AI palette with `Ctrl-A`, or run any AI action from the `Ctrl-K`
menu, and — with AI off — Quill offers a `y`/`N` prompt to enable it. Confirming
writes `[ai] enabled = true` for you and chains straight into the **Set Claude API
key** flow (you can also run **Enable AI assistance** from `Ctrl-K` directly). The
flag applies live, no restart. Declining leaves AI off — nothing is written.

You can still enable it by hand in the config file below (`enabled = true`).

## Configuration

AI is configured in a per-user file **outside the project** —
`$XDG_CONFIG_HOME/quill/config.toml` (else `~/.config/quill/config.toml`):

```toml
[ai]
enabled = true                 # opt-in; off by default
backend = "claude"             # "claude" (API) or "local" (on-device Qwen via candle)
offline = false                # true forces the local backend (nothing leaves the machine)
model = "claude-opus-4-8"      # Claude model; the local backend picks its own
cost_threshold = 0.20          # confirm before a Claude pass estimated above this (USD)
refresh_after_changes = 5      # rebuild a bible fully once this many chapters change (else revise incrementally)
embed_model = "minilm"         # on-device embedding model for grounded-Ask retrieval (#831); empty ⇒ the default
commit_messages = false        # draft each commit's message from the diff on the local model, always on-device
local_reasoning_tokens = 4096   # how long a local model thinks before the heavy passes answer; 0 = off, or "unlimited"
# The key is NOT kept here — run "Set Claude API key" from the Ctrl-K menu to
# store it in the OS keychain (see "Where the API key lives" below). A legacy
# plaintext `api_key = "sk-ant-..."` still works but is the lowest precedence.

[image]                          # image generation (#238) — its own opt-in & key
enabled = true                   # off by default
backend = "remote"               # "remote" (fal.ai) or "local" (on-device SD, #240)
offline = false                  # true forces the local backend
model = "fal-ai/flux/schnell"    # a fal.ai model id (remote backend)
# As with Claude: run "Set image API key" from the Ctrl-K menu to store it in the
# OS keychain; FAL_KEY (env) overrides; a legacy plaintext `api_key` is last.
```

Image generation (#238) is a separate opt-in with its own `[image]` section and
key (`FAL_KEY` or `api_key`), since it uses a different provider (fal.ai) and is
billed per image. Its opt-in and key are separate from the text `[ai]` settings;
the portrait action is gated on image readiness and reachable from the run-action
menu (Ctrl-K) even with text AI off (the AI palette itself opens only when text AI
is on).

**Image backends** (#240): the default `remote` backend calls fal.ai (needs a key,
billed per image). The `local` backend runs an on-device Stable-Diffusion model
with candle — no key, no per-image cost, nothing leaves the machine — and
`offline = true` forces it. Like the text local backend, it's a build-time opt-in:
a standard build is remote-only, and selecting `local` without `--features local`
tells you to rebuild. Both satisfy the same image-backend trait, so portraits and
scenes work against either; the local model loads once on first use (off the UI
thread) and downloads its weights via `hf-hub` (cached outside the project).

**Where the API key lives (#530).** Quill no longer keeps the key in
`config.toml`, where it would ride along into a synced dotfile repo, a backup, or
a casual `cat` of the file. The key is resolved by precedence:

1. **Environment variable** — `ANTHROPIC_API_KEY` (text) / `FAL_KEY` (image). The
   headless / CI escape hatch: a server or CI box has no login session to unlock
   the OS keychain, so the env var covers it.
2. **OS keychain** — the macOS Keychain, the Linux Secret Service (libsecret), or
   the Windows Credential Manager. Set it from inside Quill with **Set Claude API
   key** / **Set image API key** in the `Ctrl-K` run-action menu: you type the
   key once, Quill writes it to the OS store, and it never touches the config
   file. This is the recommended path.
3. **Plaintext `api_key`** in `config.toml` — still read, so existing setups keep
   working, but lowest precedence. To migrate: run the set-key command (which
   stores the key in the keychain) and accept its offer to strip the now-redundant
   plaintext line from your config.

On a headless Linux box with no Secret Service daemon, the keychain write fails
and Quill tells you to use the env var instead — that's the supported path there.

**Threat model.** Keychain storage protects against *accidental disclosure*: a
key leaking through a dotfile sync, a backup, or someone glancing at your config.
It does **not** protect against a local attacker who can already run Quill (or any
process) as you — the OS unlocks the store for your logged-in session, so anything
running as you can read it, exactly as you can. The goal is to stop the key from
sitting in a file that travels off the machine, not to defend a compromised login.

**Backends:** the default `claude` backend sends
the manuscript to the Anthropic API (needs a key); the `local` backend runs an
on-device Qwen with candle (#83/#124) — no key, nothing leaves the machine — and
`offline = true` forces local regardless of `backend`. The local backend is a
build-time opt-in: a standard build is Claude-only, and selecting `local` without
`--features local` tells you to rebuild. Both satisfy the same `quill-ai` trait,
so every feature works against either; the local backend's structured output is
guaranteed by constrained decoding, and it is free (no cost confirm).

**Switching backends at runtime (#371):** besides the config setting, **Switch
AI backend** in the `Ctrl-K` run-action menu flips the active backend between
Claude and local without editing `config.toml` or restarting — its menu line
shows which one is active right now (`… · now: Claude (cloud)`). The switch is
**session-only**: the next AI request uses the new backend (the local model
loads off the UI thread on first use, reusing its cached slot), and a restart
reverts to the configured `backend`. `offline = true` stays authoritative — it
pins local, so the switch reports the pin instead of overriding it — and
selecting local in a build without `--features local` gives the same rebuild
hint as the static setting rather than appearing to switch and then failing.

**Local model set (#377):** by default the local backend loads the single
hardware-recommended Qwen. Listing models in `[ai] local_models` instead makes a
*set* available, and the router picks the best of them per request — the smallest
for a quick lookup (lowest latency), the largest for a substantial pass (best
quality):

```toml
[ai]
local_models = ["1.5B", "7B"]   # ids from the model table; empty ⇒ the auto pick
```

Each model is downloaded on first use (cached and resumable) and then reused;
several can be cached at once and switched between with no reload. An empty list
keeps the prior behavior (one auto-selected model).

You needn't edit the config by hand: **Local AI models** in the `Ctrl-K` menu
opens an in-editor manager (#379) that lists the catalog — each model with its
size, RAM need, context window, a one-line description, and whether it's on disk
(`✓ downloaded`). **Enter / Space** toggles a model in your set (written back to
`[ai] local_models`); **`d`** downloads one now (off the UI thread, the editor
stays responsive); **`x`** removes a downloaded model to reclaim disk, after a
confirm (#382). A model you add but don't explicitly download is still fetched on
first use, as before.

**Context windows and whole-book passes (#378):** every model carries its real
context window, and the router routes a pass on-device only when a downloaded
model can hold it. The on-device family is Qwen3 dense (#789), whose native
window is **~40k tokens (40960)** across every size — up from Qwen2.5's 32k, but
still far short of a whole manuscript. Qwen3 ships **no** ~1M-context GGUF (longer
windows need runtime YaRN, which candle's quantized path doesn't wire up), so —
unlike the old Qwen2.5 catalog's `7B-1M` variant — there is no extended-context
tier (#791): a pass larger than 40k falls back to the cloud (with its notice)
rather than to a local long-context model. Even at 40k, Qwen3's larger KV cache
(8 KV heads at every size, vs Qwen2.5's 2 at the small tiers, #790) makes long
context memory-hungry, so the recommendation is sized against a realistic working
window and the in-editor manager (#379) surfaces each model's peak footprint.

**Reasoning on a local model (#1355):** Qwen3 can think before it answers, and
the passes that connect things across chapters use it on-device:

- timeline and continuity (and its incremental revise),
- plot threads (and its incremental revise),
- foreshadowing,
- asking a question about the manuscript.

Every other request answers straight away, as before: commit message drafts,
the thesaurus and name lookups, the assistant's choice of tool, and the other
analysis passes. The status bar reads `⟳ local · thinking` while the model
reasons, then `⟳ local` while it writes the answer. The reasoning itself is
never shown or saved; the pass returns the same findings it always did.

How long a pass may think is up to you: **Settings > Local AI reasoning**, or
`[ai] local_reasoning_tokens` in the config.

```toml
[ai]
local_reasoning_tokens = 4096        # the default; 0 turns reasoning off
# local_reasoning_tokens = "unlimited"  # think until the model stops
```

Thinking costs time, and on a laptop the cost depends on how much text the pass
reads and which model runs it. Measured on a 24 GB M5:

| Model | Pass reads | Model speed | 1,024 tokens of thinking adds |
|---|---|---|---|
| Qwen3 8B | a few paragraphs | about 18 tokens a second | up to about a minute |
| Qwen3 8B | three to six chapters (4,500 to 10,000 tokens) | 13 to 15 tokens a second | up to about 75 seconds |
| Qwen3 14B | three chapters | about 10 tokens a second | up to about 100 seconds |

Reading the chapters first takes its own time: about 23 seconds for three
chapters on 8B, 41 on 14B, and a minute for six chapters on 8B.

The model often stops well short of its limit: on a short continuity check, 8B
thought for about 280 tokens and 14B for about 190, and over six chapters 8B
stopped at about 900. Each extra 1,024 tokens it does think adds roughly the
time above, so `"unlimited"` can add many minutes.

Why 4,096 by default (#1360): on three chapters of *Pride and Prejudice* with
Bingley's family moved to Cornwall, neither 8B nor 14B saw the contradiction
without thinking; both called the text consistent. Asked to list contradictions
and given room to think, both caught it after about 2,500 to 3,000 tokens of
thinking. 1,024 cut that off.

The limit is also capped by what fits. Thinking never takes room the manuscript
or the answer needs, in the model's window or in GPU memory, so a pass that's
near either limit thinks less, or not at all, rather than failing. The room
kept for the answer is 2,048 tokens, more than any pass's answer has needed; an
answer that still runs past what the model can hold stops with a message
instead of failing partway. On a Mac,
GPU memory can be the tighter of the two: on a 24 GB M5, Qwen3 8B holds about
30,000 tokens of prompt, thinking, and answer together, and 14B about 15,000. A
prompt bigger than that is refused before it starts, with a message, rather than
failing partway. (Those figures depend on a fix to the candle library's Qwen3 on
Metal that Quill builds with, #1358; without it a Mac held about a quarter as
much and ran about a third as fast.) The smallest models reason poorly, so for these passes 8B is
the one to use. The Claude backend is unchanged.

**Oversized full-book scans when offline (#849):** normal routing sends a pass
too big for the local window to Claude with a notice, but `offline = true` has no
cloud to fall back to. Quill handles the oversized case two ways rather than
letting the pass hit the model and fault:

- **Fold it, when the pass supports it.** The persistent-bible passes (characters,
  setting, timeline & continuity, plot, theme) have an incremental-revise path, so
  an offline full rebuild that doesn't fit is done *by folding*: Quill seeds an
  empty bible and walks the chapters in manuscript order, each step revising the
  running bible with as many whole chapters as fit the window (chunk boundaries
  always land on chapter seams). The model never sees more than one window at a
  time, and the result is the same shape as a one-shot rebuild — the scan
  completes on-device, the only way it can at that size. The status line shows
  "folding on-device — chapter by chapter" while it runs.
- **Read it, for offline Q&A (#856).** "Ask the manuscript" no longer refuses the
  oversized offline case: it runs the bible-grounded agentic read-loop described
  under *Ask the manuscript* above, gathering only the passages it needs with
  read-only lookup tools and answering with chapter citations, rather than sending
  the whole book to a window that can't hold it.
- **Report it clearly, when folding can't apply.** A one-shot pass with no
  revise/merge step — the prose/style, editorial, and voice scans — can't be folded,
  and neither can a fold whose
  running bible has itself outgrown the window. Those are *refused* with a
  plain-language message: the pass needs ~N tokens, the on-device model holds
  40960, so it can't run offline at this size — turn off `[ai] offline` to use
  Claude, or narrow the scope (fewer chapters, a single book). Never an opaque
  candle `forward:` error and never a silently truncated result: a pre-flight
  window check guards the local completion path, so no oversized pass ever reaches
  the model, however routing got there.

**Hybrid routing (#372):** instead of one static backend, `[ai] routing` can pick
local vs remote *per action*, turning the cost estimator from a warning into a
decision. The policy is a pure function of (estimate, the action's local
capability, preference), so it's predictable and testable:

```toml
[ai]
routing = "configured"   # configured (default) | prefer-local | prefer-cloud | cost-ceiling | ask
```

- `configured` — always the session backend; the router is off (the historical
  behavior, so an unset config is unchanged).
- `prefer-local` — run on-device whenever the local backend is available and the
  pass fits its context budget (~24k tokens); larger passes fall back to Claude
  with a notice.
- `prefer-cloud` — always Claude (with the usual over-threshold confirm).
- `cost-ceiling` — Claude until the estimate exceeds `cost_threshold`, then route
  on-device instead of paying (falling back to Claude only when the pass is too
  big for local).
- `ask` — when the estimate is over the threshold, offer the choice at the
  confirm: **y** spend on Claude · **l** run locally · anything else cancels. The
  label compares them (`~$0.34 on claude-opus-4-8 — or free on-device`).

The decision is always visible: the confirm shows the comparison up front, and
the in-flight status tag names the backend a pass is actually running on
(`⟳ Claude` / `⟳ local`). The hard controls still win — `offline = true` keeps
everything local, and a per-action choice at the `ask` confirm overrides the
policy. A pass the local model can't hold is never silently routed to it; it
falls back to the cloud with a notice. Routing only changes *where* an action
runs — never whether it can touch manuscript prose.

With AI enabled, **Ctrl-A** opens the **AI command palette** (#98) — one entry
point listing every AI action; arrow to one and Enter runs it. (When AI is off,
Ctrl-A — or reaching for any AI action — offers to enable it in-app, #602.) The
status line shows a persistent `AI` tag
when enabled and `⟳ Claude` while a request is in flight; requests run on a worker
thread so the editor never blocks (the first local request also loads the model
there, so it can't freeze the UI).

The palette actions:

- **Brainstorm ideas** (#255) — the first *generative* pass: from a premise or
  open prompt (not the manuscript), brainstorm premise variations, "what if"
  questions, themes, and central conflicts, written as editable notes to
  `bible/brainstorm.md`. Works at chapter zero (no manuscript needed), off by
  default, off-manuscript and conflict-reviewed; idea notes, never prose scenes.
- **Draft characters** (#256) — *generative*: from a concept/premise (not the
  manuscript), invent a starter cast and write it to `bible/characters/` in the
  same #74 format (marked AI-generated, editable). Works at chapter zero; the
  drafted cast then feeds the extractive character pass and reports once prose
  exists. Scaffolding the author reshapes, never manuscript prose.
- **Draft setting** (#257) — *generative*: from a concept, invent a starter
  setting / worldbuilding bible to `bible/setting.md` in the same #77 format
  (categorized entries + gazetteer, marked AI-generated, editable). Works at
  chapter zero and later feeds the setting rule-consistency checks. Scaffolding,
  never prose.
- **Import notes** (#283, #288) — point Quill at an existing Markdown notes file
  (or a folder of them) and it preserves the source under `bible/sources/`, then
  runs one *extractive* pass over the combined text to generate/update whatever
  the notes contain: character profiles, the setting bible (incl. magic/tech
  systems, factions, world history as categories), the story timeline, and a beat
  outline — each in the project's format, merging via the usual generated markers
  + preserved Notes, with all hand-edit conflicts surfaced together in the bible
  review. Sections the notes don't cover are omitted, not fabricated. Available
  (for source preservation) even with AI off. Off-manuscript, never prose. Run it
  from the Ctrl-K menu ("Import notes → story bible").
- **Ask the manuscript** (#73, #609) — a grounded question, answered from the
  draft. The reply is structured: the answer prose plus the exact chapter titles
  it drew from, surfaced as **jumpable citations** (Enter jumps to the cited
  chapter, exactly like a revision finding). Each ask is kept in a short
  in-session **Q&A history**, browsable (and re-jumpable) from the AI menu's "Ask
  history" — no re-asking, no new request. Retrieval + citations only; the AI
  answers *about* the manuscript, never writes into it.

  When an on-device **embedding model** is available (#831; `--features local`,
  weights downloaded, `[ai] embed_model`), Ask first *retrieves* the passages most
  relevant to the question from a local semantic index over the chapters — ranked
  by embedding similarity, so it catches paraphrase/synonym matches lexical search
  misses — and sends only those (with their chapter citations) instead of the whole
  book. That lets Ask scale past a single model's context window and cite tighter.
  The index refreshes incrementally, keyed to chapter content digests like the bible
  state (#90), so re-indexing costs only the chapters that changed. When no
  embedding model is on disk (or the build has no `local` feature), Ask degrades
  gracefully to sending the whole active book, exactly as before — the citations
  stay jumpable either way. The index only ever reads prose to retrieve and cite it.

  **Offline Q&A over an oversized manuscript (#856).** The whole-book Ask fits
  Claude's 1M window but not the on-device model's ~40 960 tokens, so offline a book
  that overflows the local window used to be the non-foldable refusal of #849. Now
  the *offline* path runs a **bible-grounded agentic read-loop** instead: the model
  is seeded with the compact story bible as a global index (characters, setting,
  timeline, plot, theme, outline) plus the chapter list — never the whole
  manuscript — and calls **read-only lookup tools** to pull in only what it needs:
  `read:chapter` (one chapter's prose), `search:manuscript` (a lexical search that
  returns the chapters and excerpts where a phrase occurs — a *retrieval interface*
  behind which #831's semantic index slots with no change to the loop),
  `read:bible` (a bible section), and `list:chapters`. It accumulates excerpts,
  **compacting** older raw dumps to short notes as the running context nears the
  window (so a long sweep stays within it), then answers with **chapter citations**
  — jumpable exactly like the whole-book Ask. The loop has a higher turn cap than the
  assistant's 8 (`[ai] retrieval_max_turns`, default 24), and on hitting it still
  answers with what it gathered and discloses that coverage was incomplete rather
  than erroring. Every answer discloses it was assembled from targeted excerpts, not
  a full read, so a holistic answer stays hedged; with no story bible the loop still
  runs (search-only) and says so. Every tool is a read-only lookup — the output is an
  answer *about* the manuscript plus citations, never prose written into it — so this
  changes only *how context is gathered*, not *what the AI produces*. The cloud Ask
  path is unchanged (the novel fits Claude's window and prompt-caches). When the loop
  genuinely can't proceed (the local backend exposes no tool-use transport), the #849
  refusal remains the fallback.
- **Word search** (#290) — an in-context thesaurus: name a word or phrase (the
  word under the cursor is prefilled) plus optional plain-language constraints
  (count, closeness, syllable count, language of origin, rarity); the current
  line is sent as *context for fit only*. Returns a *pickable list* of candidate
  words/short phrases — each with a brief definition and any syllable/origin/
  rarity tags — and the one you choose is placed at the cursor (#653), exactly like
  the name generator. A **reference tool, not a co-writer** — it returns only
  candidates for the requested slot, and the author picks and Quill places one
  verbatim; it never rewrites the line or any other prose. Sends just the word +
  line (no manuscript), so it's cheap and skips the cost confirm.
- **Name generator** (#610) — the naming counterpart to the word search: pick what
  needs a name (character, place, or invented term), then give plain-language
  constraints (origin/language, syllable count, tone, era). Returns a *pickable
  list* of candidate names — each with a brief note and any syllable/origin/
  pronunciation tags — and the one you choose is placed at the cursor. An
  **option-list lookup, not a co-writer**: names only, never prose or a rewrite of
  the surrounding text; the author picks and Quill places. Sends no manuscript, so
  it's cheap and skips the cost confirm.
- **Character bible** (#74) — a profile per character (traits, arc, drift) to
  `bible/characters/<slug>.md`.
- **Timeline & continuity** (#75) — an ordered timeline (`bible/timeline.md`) plus
  contradiction findings.
- **Setting & worldbuilding** (#77) — a categorized setting bible
  (`bible/setting.md`) + a place/term gazetteer + rule-violation findings.
- **Plot & arc tracker** (#606) — a persistent plot-thread tracker
  (`bible/plot.md`): each subplot / thematic throughline with a status, its
  setup, its payoff (empty until it lands), the chapter it was last advanced in,
  and notes, plus **dangling-thread** findings (a setup with no payoff, an
  abandoned subplot) surfaced in revision triage. Incrementally updated like the
  other bibles; tracking and flags only, never prose.
- **Theme & motif tracker** (#828) — a persistent theme/motif tracker
  (`bible/theme.md`): each recurring image, symbol, or thematic figure with a
  status, the meaning it carries, the chapters it appears in, and notes, plus
  **dangling-motif** findings (an image or symbol set up but never paid off, a
  motif that drops out mid-book) surfaced in revision triage. Incrementally
  updated like the other bibles; tracking and flags only, never prose.
- **Scaffold / outline** (#76) — a structural beat outline (`bible/outline.md`) +
  structural-gap findings (no prose).
- **Name & term consistency** (#78) — a cheap Haiku scan for spelling variants,
  checked against the gazetteer + character names.
- **Prose & style** (#79) — *semantic* findings (POV / tense consistency, voice
  drift, context-aware repeated phrasing); analysis only, no rewrites. Frequency
  metrics (crutch words, etc.) are the local-analysis report's job (#70).
- **Editorial read** (#293) — a holistic editor's read across three lenses —
  **structural** (pacing, stakes, a sagging middle), **continuity**
  (contradictions across chapters), and **line** (grammar, usage, typos,
  awkwardness) — surfaced as located, plain-language flags in the revision-triage
  list, each tagged by lens (and line issues quoting the span). It *only points
  out* issues: never a fix, a corrected sentence, or replacement prose — the
  author decides what to change. The analysis category of the assistant-not-
  co-writer rule, taken to its sharpest: advice you accept or ignore, not prose to
  adopt.
- **Cultural & historical accuracy** (#973) — an **author-invoked**, opt-in
  accuracy pass. The author *names* a concern to check against — a period, place,
  or cultural/technical domain ("1850s London", "Heian-era court protocol",
  "18th-century sailing") — and the pass reads the manuscript (or the active
  book/chapter scope, like the other passes) and flags passages that read as
  factually, period, or culturally **inaccurate** *relative to that named concern*
  (an anachronism, a detail that contradicts the named setting, a cultural/technical
  detail a knowledgeable reader would find wrong). Each finding is the flagged
  passage plus a short why-it-may-be-off note, surfaced in the shared revision
  triage / findings / health dashboard like every other analysis pass. **Off by
  default, run per concern, on the author's request** (the Ctrl-K / Ctrl-A action
  prompts for the concern; the assistant supplies it as the `concern` argument).
  Analysis only, grounded in the AI boundary: it *observes and flags*, never a
  rewrite, a corrected sentence, or replacement prose — the author decides what to
  change.

  **Accuracy, not sensitivity — deliberately.** This is a *craft tool* for getting
  named details right where the author asks. It is explicitly **NOT** a sensitivity,
  representation, bias, or political-correctness review — a contrary aim that is out
  of scope for Quill. The distinction is intentional: it checks *only* the concern
  the author supplied, never makes representation judgments, never flags depictions
  as offensive, and never imposes a check the author didn't ask for. Accuracy the
  author opts into, not policing.
- **Relationship trajectory** (#1046) — an **author-invoked**, opt-in pass that
  tracks how the bond between a chosen character *pair* changes across the book,
  not just its current state. Where the character pass and the relationship index
  (#707) capture relationships as a static current-state snapshot, this reads the
  manuscript for one pair the author names ("Alice / Bob") and reconstructs the
  **trajectory** — the relationship's state per chapter (allied → estranged →
  reconciled), an arc rather than one label. From that trajectory it flags
  **inconsistencies** as findings, and only two kinds: a state that *contradicts*
  an earlier established one (a coldness with no prior break on the page), and a
  *reversal that happens off-page* (the state flips between chapters with no
  on-page beat setting it up). Each finding names the pair and the chapters
  involved and lands in the shared revision triage / findings / health dashboard
  like every other analysis pass. **Off by default, run per pair, on the author's
  request** (the palette action prompts for the pair; the assistant supplies it as
  the `pair` argument). Analysis only, grounded in the AI boundary: it *observes
  the drift and flags it*, never a rewrite, a proposed "better arc", or a suggestion
  for how to set up a missing beat — the author decides what to change.
- **Pacing & tension** (#1048) — an **author-invoked**, opt-in reading of the
  manuscript's scene-level tension/quiet **rhythm**. It reads the book as a
  sequence of scenes and chapters and reports *where* the rhythm sits and shifts — a
  sagging middle, a run of high-tension chapters with no quiet beat to breathe, a
  flat low-tension stretch, an abrupt spike or drop — as **located, plain-language
  observations**, each naming the stretch (chapters/scenes) it refers to, surfaced
  in the shared revision triage / findings / health dashboard like every other
  analysis pass. To keep the reading grounded, a deterministic per-chapter pacing
  *signal* (word count, sentence cadence, dialogue share) computed **locally** from
  the prose is fed alongside the manuscript as read-only context — measured data
  that locates the observations, not a finding in itself. **Off by default, on the
  author's request** (the palette action runs it directly; no argument).

  **The boundary is the whole point — this pass sits closest to the co-writer
  line.** It *only points out* rhythm; it **never** suggests a cut, an addition, a
  reorder, a scene to move, a beat to insert, tightening, expansion, or any reworded
  prose. Any output proposing a change to the text is out of scope. The boundary is
  enforced three ways: (1) the pass reports observations only; (2) the schema carries
  **no field** that could hold a suggested fix or prose — only the `observation` and
  the `chapters` it locates; (3) the prompt forbids proposing changes and describes a
  deliberate slow passage / quiet interlude **neutrally** as an observation, never as
  a problem to fix — the author decides what, if anything, to change.
- **Character voice** (#183) — checks the manuscript against the character
  bible's **voice profiles** (the character pass now captures speech patterns,
  vocabulary/register, verbal tics, and sentence rhythm per character, editable
  like the rest of the bible). Flags dialogue that reads out of character for its
  speaker and POV/narration whose voice has drifted or isn't distinct from another
  POV — each finding naming the character and chapters. Analysis only, grounded in
  the bible, never a rewrite; needs the character pass to have run first. Distinct
  from prose & style: this is character-grounded with dialogue attribution.
- **Submission material** (#81) — a synopsis, back-cover blurb, and query-letter
  draft written to `submission/`. Produces prose, but **off-manuscript**
  (submission/marketing artifacts, never in the novel), so it stays within the
  assistant-not-co-writer rule. Each is a conflict-reviewed bible-format file the
  author edits freely.
- **Marketing copy** (#236) — several back-cover blurb variants (different hooks,
  spoiler-free) and one-line taglines for promoting the finished book, written to
  `marketing/` (`blurbs.md`, `taglines.md`). Off-manuscript and conflict-reviewed
  like the submission material; the author edits and regenerates freely. The first
  of the indie-marketing features (epic #104).
- **Social posts** (#237) — ready-to-post promo copy shaped to each platform's
  conventions (X / Facebook / Instagram), written to `marketing/social/` (one file
  per platform). Off-manuscript and conflict-reviewed; edit and regenerate freely.
- **Ad creative** (#251) — platform-ready ad copy (headlines, primary text /
  descriptions, suggested targeting/keywords, and an ad-image brief) shaped to
  Amazon Ads, Meta, and X, written to `marketing/ads/` (one file per platform).
  Drafts from the manuscript and folds in your existing marketing copy (#236/#237)
  to stay on-brand. Off-manuscript and conflict-reviewed; paste into any ad
  manager. (The ad image is a brief — render one with the image features or supply
  your own; account/API publishing is epic #105.)
- **Character portraits** (#238, #244) — portrait images of the bible characters,
  built from their profiles and generated via the image backend, saved to
  `marketing/images/characters/`. Off-manuscript files the author owns and
  regenerates. A picker lets you generate one chosen character or the whole cast;
  the cost confirm reflects the count (each image is billed). Its own `[image]`
  opt-in + key (separate from the text `[ai]` settings). Needs the character pass
  to have run first.
- **Scene illustration** (#239, #247) — an illustration of the active chapter, via
  the same image backend, saved to `marketing/images/scenes/`. When the text AI is
  configured, a read-only pass first distills a **visual brief** of the chapter's
  most pivotal, depictable moment (setting, subjects, composition, mood) and uses
  that as the image prompt — off-manuscript, never the author's prose; otherwise it
  falls back to a prose excerpt + the setting bible. Confirms before generating
  (billed per image).
- **Revision triage** (#82) — every finding surfaced this session (continuity,
  setting, style, naming, structural gaps, cultural & historical accuracy #973),
  aggregated into one de-duplicated
  list in the findings overlay. Local only — no request. Marking a finding as an
  `xxx` TODO is the durable outcome (it lands in the chapter and feeds the
  report's TODO count); dismissals are in-session.
- **Build a workflow from a description** (#232) — from the Ctrl-X workflows
  menu, describe a routine in plain words; the model maps it onto the available
  action tokens (constrained to that closed set, so it can't invent a step) and
  reports anything it couldn't map. The proposal is shown to name and confirm
  before the `[workflows]` entry is written to `config.toml` (preserving the rest
  of the file). Configures tooling, not prose — within the assistant boundary. No
  manuscript is sent, so the request is cheap.

**Cost confirm** (#82): before any whole-manuscript pass, Quill estimates the
token/dollar cost from the manuscript size and the effective model. When the
estimate exceeds `cost_threshold`, it shows a `~12k tokens · ~$0.34 on
claude-opus-4-8 — run? (y/N)` confirm; cheaper passes run straight through. The
estimate is a local upper bound (no `count_tokens` round-trip). Ask and Revision
triage skip it — they're interactive or local. See `crates/quill-core/src/ai/cost.rs`.

Each bible file has a regenerated block (`<!-- generated:start/end -->`) and an
author-owned `<!-- notes:start/end -->` block that survives regeneration; a
`digest:` detects hand-edits so a pass shows a diff instead of overwriting. The
generated block opens with a readable provenance line (#832) naming the source
chapters and the generated / edited state (see Trust & provenance below). The
findings overlay lets the author jump to a finding's chapter, mark it as an `xxx`
TODO, or dismiss it. The shared bible machinery lives in `crates/quill-core/src/ai/bible.rs`.

### Incremental scoping (#90)

Authors edit a chapter at a time, so re-sending the whole novel on every pass is
almost all wasted work. The persistent-bible passes (character, setting,
timeline) scope themselves to what changed:

- Each pass records a `chapter file → content digest` map of the manuscript it
  was built from, in `bible/.state.toml` (one entry per tracker). The digest is
  content-addressed, so a chapter counts as changed exactly when its text
  differs — no version control or commit timing involved.
- The next run hashes the current chapters and diffs against that record:
  - **nothing changed** → the bible is already current, so no request is sent
    (and the cost confirm never fires);
  - **a few chapters changed** → an *incremental* pass feeds the existing bible
    plus only the changed chapters and asks the model to revise it;
  - **many changed** (≥ `refresh_after_changes`), a chapter was removed, or
    there's no prior record → a full whole-manuscript rebuild.
- The cost estimate reflects what will actually be sent, so an incremental update
  is correctly cheap rather than warning at whole-novel size.

The findings-only passes (naming, style, scaffold) have no persistent cache to
revise, so they always run a full pass. The scoping logic lives in
`crates/quill-core/src/ai/incremental.rs`. The state file is a derivable cache (gitignored): if it's
absent — a fresh clone, or hand-deleted — the next pass rebuilds in full.

**Force a full rebuild on demand** (#176): in the AI palette (Ctrl-A), press
**R** instead of Enter to rebuild the selected bible from the whole manuscript
regardless of the delta — the recovery path for the case an incremental revise
can't cover (an incremental pass updates and adds bible entries but doesn't delete
a profile file whose character vanishes only within the incremental window).

**Seeing what a revise changed** (#607): a clean incremental write used to
replace the tracker block silently — only a *hand-edit conflict* surfaced a diff.
Now every clean revise that changes a tracker shows the delta so the author can
trust or correct it. When the pass also produced findings, the findings overlay
still leads and a `+N/-M` summary (e.g. `Updated timeline: +3/-1`) rides the
message line; when there are none, the unified diff of the change opens directly
in the AI panel (additions green, removals red). A revise that changes nothing
surfaces nothing new — the historic clean-write summary. This stays inside the AI
boundary: it shows a diff of an already-generated tracker file, and authors no
prose. The diff is computed on the write path in `src/app/bible_review.rs`
(`stage_bible` → `Staged::Wrote`), reusing the same `unified_diff` helper the
conflict-review path uses.

**Batch API** (#176): every full rebuild — automatic past the threshold or forced
with R — runs through the Claude [Message Batches API](https://docs.anthropic.com/en/api/creating-message-batches)
at half the per-token price. It trades latency for cost (the request runs on the
worker thread and may take a few minutes), but the editor stays fully usable
while it processes; the status line shows `(batch — may take a few minutes)`.
Incremental passes stay on the normal request (they're small and want low
latency), and the local backend has no batch path (it runs the request normally).

### Series bible (#336)

A multi-book series shares **one** bible across its books, but the whole series
at once won't fit a model's context window. So each persistent-bible pass is
**book-scoped** (#339): it sends only that book's chapters (a first build, or just
its changed chapters via the incremental scoping above) plus the existing shared
bible to *revise* — never another book's prose. A book's "full" pass on a series
revises the shared bible rather than rebuilding it, so folding one book in never
discards the others.

**Refresh series bible** (#340, the Ctrl-K menu, multi-book projects only) drives
this across the whole series: it runs each book's character, timeline, and setting
pass in reading order — one book per AI call — so each book builds on the bible
the earlier books wrote. Only books with changes run; the status line shows
per-book progress and **Esc** cancels cleanly after the in-flight pass. A
standalone novel uses the per-book passes directly (the action is unavailable).
The fast active-book passes (Ctrl-A) stay as they were. *Trade-off:* a deleted
chapter in a series book leaves a stale bible entry until a full rebuild — the
cost of not re-scanning every book on each refresh.

**Cross-book findings** (#341) fall out of the same mechanism. The timeline and
setting passes already report contradictions against the bible they're given;
during a series refresh that bible is the *accumulated* one, carrying the state
the earlier books established. So when book three's pass runs, it checks book
three's chapters against a timeline that already records book one's events — and a
character who died in book one but reappears in book three, or a world rule book
two set and book four breaks, is flagged even though no single request ever holds
more than one book's prose. The revise prompts say so explicitly: the bible
records material *not shown* in this request, and contradictions with it count.

These findings accumulate into the **same revision-triage list** (the Ctrl-K
"Revision triage" action) rather than popping an overlay after every book — the
refresh's summary line reports how many landed. Each carries the book it was found
in (chapter titles repeat across books, so a bare title is ambiguous): triage
shows it as `[Book Two · Dusk]`, dedup is per-book, and pressing Enter (or `i` to
mark an `xxx`) switches to that book before jumping. A standalone novel's findings
are unchanged — they target the active book, as before.

## Integration shape

- **No official Anthropic SDK for Rust**, so Quill talks to the Messages API
  (`POST /v1/messages`) directly over HTTPS (`reqwest`), or via a community
  crate if one proves stable. A thin `quill-ai` module wraps requests, retries,
  and streaming.
- **Model:** default to **`claude-opus-4-8`** for analysis and reasoning
  (1M-token context — a whole novel fits in one request); use
  **`claude-haiku-4-5`** for cheap, high-volume mechanical passes (e.g.
  name-variant scans). Model is configurable.
- **Structured outputs** (`output_config.format` with a JSON Schema) so every
  tracking feature returns typed data Quill can store and diff — not prose to
  re-parse. The same schemas define the on-disk story-bible format.
- **Prompt caching** — the manuscript is large and changes slowly, the ideal
  cache prefix. Cache the manuscript (or the unchanged chapters) so repeated
  analyses cost ~10% of the first call. Re-analyze only chapters the
  tree-sitter parse marks dirty.
- **Batch API** (50% cost) for whole-manuscript sweeps that aren't latency
  sensitive — e.g. regenerating every character profile after a big revision.
- **Adaptive thinking** (`thinking: {type: "adaptive"}`) for the
  reasoning-heavy features (continuity, arc analysis); plain requests for
  extraction.
- **Privacy:** explicit enable, key stored outside the project, a clear
  indicator when text is about to be sent, and an offline mode that disables all
  network features. Account for a future local-model backend behind the same
  `quill-ai` trait.

## The assistant pane (#307/#392)

Every feature above is reachable from the AI palette (`Ctrl-A`), but the
**assistant pane** (`Ctrl-W a`, or from the `Ctrl-K` run-action menu — it's a
registered action like the rest, #399; docked beside the prose) is the
conversational front door: the author types a request in plain language and the assistant runs
the editor's registered actions to carry it out, keeping the conversation across
turns. It drives the tool-use loop (#306) one turn at a time from the UI thread —
network turns run off-thread so typing never freezes; tool execution runs on the
UI thread where the editor state lives.

The assistant can run the **mechanical** actions (save, export, the reports,
spelling navigation, view toggles) and the **analysis passes** (continuity,
characters, setting, scaffold, naming, style, voice, editorial, cultural &
historical accuracy). A pass runs as a
normal background request and its findings open in the editor exactly as from the
palette; the pane reports that it ran and the conversation continues.

It can also run the actions that take an **argument** (#390): ask the manuscript a
question, brainstorm from a premise, draft a character / setting bible from a
concept, or run the cultural & historical accuracy pass for a named concern (#973).
Each tool's input schema is derived from the action itself (the single
source from #306), so the model supplies the argument and the action runs with it
instead of opening a prompt the assistant couldn't answer; a Q&A answer comes back
in the conversation. (The thesaurus, name generator, and image passes stay out —
they need cursor context the assistant has no way to give.) Because a
pass costs money, the same cost gate applies: when the estimate exceeds the
threshold the assistant asks for a `y` / skip confirmation **in the conversation**
(not a modal, which would fight the pane for keys).

A conversational *loop* is many calls, not one, so it's cost-controlled too (#309).
The pane shows the run's running spend in its title (`~$0.12`), and a ceiling
estimate — the manuscript counted at the cached-prefix rate, not re-billed each
turn — accumulates across turns. The first turn always runs; once a run's
projected spend crosses the `[ai] cost_threshold`, the assistant asks `y` /
stop **before each further turn**, so an agentic loop can't run away into a
surprise bill. Esc cancels a run at any point, stopping further calls. On the
local backend every turn is free, so the loop is never gated. The interactive AI actions
that need their own typed input (ask, brainstorm, the drafts, the thesaurus, the
image passes) and the off-manuscript copy generators aren't offered to the
assistant.

The assistant runs on **either backend** (#310): it uses the session backend, so
switching to the local model (the `Ctrl-K` backend switch, or an `offline` pin)
makes the assistant work fully offline, with no change to the pane. Claude uses
its native tool-calling; the local Qwen has none, so each local turn is one
**constrained choice** — a JSON `{action, message}` over the registry-derived tool
names plus `respond`, which constrained decoding (`crates/quill-core/src/ai/constrain.rs`)
guarantees is valid and on-list. The model makes one choice per turn (it can run a
tool, see the result, then choose again), so a small model never has to juggle
several calls at once. Tool-use quality scales with the chosen model; a
whole-manuscript request wants an extended-context model (#378). The
prose-boundary guardrail holds identically offline — the local model can only
choose a vetted tool name (none writes prose), and the same execution-layer
allowlist re-checks it.

### The prose boundary, enforced (#308)

A conversational pane invites the one request Quill must never fulfil — "rewrite
this paragraph," "make this punchier," "draft the next scene." The boundary above
holds here as a **two-layer, tested contract**, not a prompt nicety:

1. **Refuse and redirect (prompt).** The system prompt tells the assistant it
   cannot write or change prose and has no tool that does; asked to draft,
   rewrite, tighten, expand, or reword, it refuses and offers what it *can* do
   instead — flag continuity / style / voice issues for the author to fix, run an
   analysis pass, or open a report.
2. **Allowlist at the execution layer (code).** Every tool call is checked against
   the registry-derived allowlist before it runs; a call to anything off-list —
   or to a tool the model simply invented — is blocked in code, regardless of what
   the model emits. The allowlist contains **no prose-writing action**, so the
   assistant has no capability to edit chapter prose. It's an allowlist, not a
   denylist: a newly added action is excluded until it's deliberately vetted in.

Tests feed prose-generation requests and off-list / invented tool calls and
assert nothing is written to the chapter and no off-list tool runs — so the
riskiest surface is a guarantee, not a hope.

## The story bible

AI features read from and write to a **story bible** — derived artifacts kept in
the project as human-readable Markdown/YAML (e.g. `bible/characters/*.md`,
`bible/timeline.yaml`, `bible/setting.md`), versioned alongside the manuscript.
Generated content is clearly marked and never overwrites the prose. The author
can edit any bible entry; edits are treated as ground truth on the next pass.

## Features

### 1. Character tracking (traits & arcs)

- AI summarization builds a profile per character: physical traits, an actionable
  **voice profile** (speech patterns, vocabulary/register, verbal tics, sentence
  rhythm — see Character voice, #183), relationships, goals, and a **per-chapter
  arc** (state and change over the book), attributed via the tree-sitter
  chapter/scene outline.
- Flags drift the author may not intend (a trait stated in ch. 3 contradicted in
  ch. 20) and surfaces "last seen" / "screen time" per character.
- Incremental: editing one chapter re-summarizes that chapter and updates the
  rolled-up arc, not the whole book.

### 2. Timeline & continuity

- Extracts dated/relative events into a timeline and orders them, separating
  story order from narrative order.
- **Continuity checks** look for contradictions — a character in two places at
  once, an age/season/eye-color that doesn't add up, an object used after it was
  destroyed — and report them with the chapters involved (rendered like the
  continuity findings in the progress report).
- Adaptive thinking does the cross-referencing reasoning; findings are
  structured so the author can dismiss or jump to each.
- **On a local model it runs in two steps (#1372).** Asked for the timeline and
  the contradictions in one answer, Qwen3 spent its effort on the timeline and
  reported no contradictions at all. So it builds the timeline first, answering
  straight away, then checks for contradictions on their own, thinking first
  (the status bar shows `⟳ local · thinking` for that step). The result is the
  same timeline and findings as before. Claude still does it in one request.

  What to expect, measured on a 24 GB M5 with the default 4,096 thinking tokens,
  on chapters 1 to 3 of *Pride and Prejudice*, over several seeds:

  | | 14B | 8B |
  |---|---|---|
  | Bingley's family planted in Cornwall (against "the north of England") | caught (3 of 3) | caught (5 of 5) |
  | Planted runs that also report something false | none | 3 of 5 |
  | The same chapters, unaltered: runs with a false alarm | most | 1 of 3 |
  | Time | about 4 minutes | about 3 to 4.5 minutes |

  The false alarms are mostly Austen's own corrected rumour (Bingley bringing
  "five sisters and a cousin") and a miscount of the party that arrives at the
  ball. Over six chapters neither model caught the four planted contradictions.
  Treat local findings as leads to check, and use Claude when the check matters.

  **Why 8B finds it now (#1375).** Before, 8B missed the plant every time. Three
  things changed, each found by comparing against llama.cpp on the same model
  file:

  - Thinking drops tokens less than a twentieth as likely as the top one before
    it samples (min-p 0.05), as llama.cpp does by default. Without it, llama.cpp
    caught the plant on 0 of 5 seeds instead of 3 of 5.
  - The reasoning prompt no longer spells out the JSON shape of the answer.
    Told the shape before thinking, 8B thought about half as long and caught the
    plant on 1 of 5 seeds. The answer is still held to the shape after thinking.
  - The check asks for the facts about each character, place, and object first,
    then compares them, and names corrected rumours as not contradictions.

  The model itself was never the problem: candle and llama.cpp pick the same
  next token on 398 of 400 positions of the same text.

### 3. Scaffolding (outlines & TODO notations)

- Generate an **outline / beat sheet** from the draft: per chapter, the key
  story beats as short structural **notes** (never prose). Written to
  `bible/outline.md` (#76).
- Surface **structural gaps** ("a chapter lacking a clear goal", "a missing
  transition", "a setup with no payoff") as findings, and let the author turn any
  finding into an **`xxx` TODO marker** in its chapter (the same token the
  progress report counts) — a note, never prose.
- Per the assistant-not-co-writer principle, scaffolding produces structure and
  notes only; it never drafts, expands, or suggests manuscript prose.

### 4. Setting & worldbuilding

- Extracts a **setting bible**: geography/locations, the rules of any
  magic/tech system, factions, cultures, and timeline of world history.
- **Rule-consistency checks** — flags where the prose violates an established
  rule the author (or a prior pass) recorded ("magic requires a focus, but ch.
  14 casts without one").
- Keeps a place/term gazetteer used by naming-consistency (below).

### 5. Plot & arc tracker (#606)

- A fourth persistent, incrementally-updated bible pass (`bible/plot.md`)
  alongside characters, timeline, and setting: it tracks the manuscript's
  **plot threads and thematic throughlines** — subplots, promises, mysteries,
  recurring themes — as structured entries.
- Each thread records a **status** (setup / open / developing / resolved /
  abandoned), its **setup**, its **payoff** (empty until it lands), the chapter
  it was **last seen** advancing in, and free notes.
- **Dangling-thread checks** — flags a setup with no payoff, an unanswered
  promise or mystery, or a subplot abandoned mid-book, surfaced as findings in
  the shared revision triage (author-editable like the other bibles).
- Reuses the incremental-scoping machinery (#90) and the shared bible file
  format: a full rebuild the first time, then revised from only the changed
  chapters. Tracking and flags only — it never writes or suggests prose.

### 6. Theme & motif tracker (#828)

- A fifth persistent, incrementally-updated bible pass (`bible/theme.md`)
  alongside characters, timeline, setting, and plot: it tracks the manuscript's
  **motifs** — recurring images, symbols, and thematic figures — as structured
  entries.
- Each motif records a **status** (seeded / established / recurring / faded /
  resolved), the **meaning** or theme it carries, the chapters it **appears in**,
  and free notes.
- **Dangling-motif checks** — flags an image or symbol set up but never developed
  or paid off, or a motif that drops out mid-book, surfaced as findings in the
  shared revision triage (author-editable like the other bibles).
- Reuses the incremental-scoping machinery (#90) and the shared bible file
  format: a full rebuild the first time, then revised from only the changed
  chapters. Tracking and flags only — it never writes or suggests prose.

### Additional features worth adding

- **Naming & term consistency** — detect spelling variants of character/place
  names and inconsistent invented terms (cheap Haiku pass over the entity list).
- **Prose & style** — POV/tense consistency per scene, crutch-word and
  repeated-phrase detection, per-POV voice drift, pacing/quiet-vs-action heatmap.
  *Analysis only* — flags and observations the author acts on, never a rewrite.
- **"Ask the manuscript"** — natural-language Q&A grounded in the cached
  manuscript ("where do I first mention the locket?", "summarize Mara's
  relationship with her brother").
- **Synopsis & query material** — generate a synopsis, back-cover blurb, or
  query-letter draft. *Off-manuscript submission material only* — never prose
  written into the book.
- **Revision triage** — turn continuity/character/setting findings into a
  prioritized, dismissible to-do list (feeds the `xxx` and report tooling).

(The rewrite/tighten/expand "selection assistant" was dropped: editing the
author's prose is out of scope per the assistant-not-co-writer principle above.)

## Open questions

- **Cost/visibility** — the pre-pass cost confirm (#82), incremental scoping
  (#90), and the on-demand full rebuild + Batch API (#176) all ship; see above.
- **Trust & provenance** — a clean revise now shows the author what the model
  changed (#607): a `+N/-M` summary and a "view changes" diff on the clean-write
  path, no longer only on a hand-edit conflict. Each generated entry also carries
  a durable provenance line at the top of its block (#832) — `> Generated from
  ch. 1–12 · AI-generated` — refreshed on every incremental pass; a reader
  relabels the state `edited by you` live from the `digest:` once the block is
  hand-edited, and the conflict review shows it above the diff.
- **Local model backend** — define the `quill-ai` trait so a future on-device
  model can satisfy the privacy-first authors who won't send drafts anywhere.
- **Determinism** — analyses should be re-runnable and diffable; pin model
  versions in the bible so a re-run's changes are attributable.
