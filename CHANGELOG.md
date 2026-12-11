# Changelog

All notable changes to Quill are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- Local AI passes on a Mac are several times faster over chapter-sized text and
  hold several times more of it. On a 24 GB M5, Qwen3 8B now writes 13 to 15
  tokens a second over three to six chapters (it slowed to 3 or 4 before) and
  holds about 30,000 tokens, and 14B can run a three-chapter pass that used to
  run out of memory. Quill builds with a fix to the candle library's Qwen3 on
  Metal until a candle release includes it (#1358).
- Sync on the desktop now sends your work to the remote once it has merged the
  remote's, as the iPhone app's sync always has, so writing on both a laptop and
  a phone needs only Sync on each. Finishing a conflict resolution sends the
  merge too. Push is still there for a one-way backup.
- When a phone sync finds a chapter changed on both sides, the phone now keeps
  your edits to every other chapter and sends them, instead of setting all of
  them aside. Only the chapters that clashed go to the draft for the desktop to
  merge, and the message names them.

### Added

- A book can keep the iPhone's edits on the phone's own branch until you merge
  them, for writing different things on the phone and the laptop. Turn on
  Settings > iPhone edits on their own branch for the book (it's saved in
  `book.toml` as `[quill.sync] device_branches`). The phone's Sync sends
  its branch, named for the phone in Settings; the desktop's Sync lists it in
  Drafts, marked "edits to merge" while it has edits main doesn't, and you
  merge it there. The
  phone brings main's edits in with **Bring In Main**, which waits for the
  desktop's merge when a chapter changed on both (#1364).
- On a local model, the passes that connect things across chapters now reason
  before they answer: timeline and continuity, plot threads, foreshadowing, and
  asking a question about the manuscript. The status bar shows `⟳ local ·
  thinking` while the model works it through. You only ever see the result,
  never the reasoning. Quick requests (commit messages, the thesaurus, name
  lookups, the assistant's choice of tool) still answer straight away (#1355).
  Settings > Local AI reasoning sets how long they may think: off, a number of
  tokens (4,096 by default), or unlimited (`[ai] local_reasoning_tokens`). In
  testing, 8B and 14B only caught a planted contradiction after about 2,500 to
  3,000 tokens of thinking, so the default leaves room for that. Over three to
  six chapters, 14B on a 24 GB Mac thinks too, instead of quietly answering
  straight away because room was held back for a far longer answer than any
  pass writes.

### Fixed

- A continuity check on the local Qwen3 8B model now finds contradictions
  instead of reporting none. On three chapters with a planted contradiction it
  caught it on every run, where it missed it on every run before. It still
  raises a false alarm on about one run in three, so treat local findings as
  leads to check (#1375).
- A phone sync that brought in the remote's edits but couldn't send its own (the
  desktop pushed in between) no longer reports a failure and leaves the open
  chapter showing the old text, where the next save could overwrite what came
  in. The chapter reloads, the status line says the edits weren't sent, and the
  next sync sends them.
- A local AI pass over a chapter or more no longer runs out of GPU memory on a
  Mac as it reads the text. Quill now feeds the text to the model in small
  pieces. A pass too big for the memory the model has is refused up front,
  saying how big it is and what fits, instead of failing partway.
- A local AI pass no longer stops partway through its JSON when the model
  reaches for an escape character inside a field name or a fixed value, or
  tries to end its turn early; it finishes the answer instead.
- A local AI pass no longer fills its answer with blank space or breaks a
  string across lines, which left the result unreadable on longer passes.
- A local AI pass over more than about 2,000 tokens of text no longer drops
  words, mixes up its fields, or repeats itself until it runs out of room. The
  candle library built the model's sense of word position at half precision,
  so past 2,000 tokens it couldn't tell neighbouring words apart; Quill builds
  with a fix until a candle release includes it. The local model is also shown
  the shape its answer should take, and a pass that still starts repeating
  itself stops early with a clear message instead of running on (#1360).
- Re-running `install.sh` to upgrade on a Mac no longer leaves a `quill` that
  is killed as soon as it starts. The script now swaps in a new file instead
  of overwriting the old binary in place.
- On a local model, the timeline and continuity pass now reports
  contradictions. It used to ask for the timeline and the contradictions in one
  answer, and the model spent its effort on the timeline and reported none. It
  now builds the timeline first, then checks for contradictions on their own,
  thinking first. On three chapters with a contradiction planted, 14B caught it
  and 8B didn't; on the same chapters unaltered, 14B reported nothing and 8B one
  false alarm. The pass takes about twice as long. Claude passes are unchanged
  (#1372).
- "Configure by description" can now turn AI commit messages on or off. It
  offered the setting but then rejected it as unknown.

## [1.5.0] - 2026-11-30

Quill drafts commit messages on the local model, verse scansion accepts
ballad-style loosening and stanzas that stretch through the middle, and the
larger local models now finish their AI passes.

### Added

- Quill can draft your commit messages. With Settings > AI commit messages on
  (`[ai] commit_messages = true`), confirming the pre-commit review asks the
  local model for a one-line summary of the diff, and the message prompt opens
  with it for you to edit or accept. The draft always runs on this computer,
  whatever backend is set, and it only describes what changed; it never quotes
  or writes prose for the book.

- Verse stanzas can stretch through the middle. A meter length or a rhyme
  letter marked `+` repeats through every stanza's middle, however long it runs
  (`iambic tetrameter/trimeter/tetrameter+/trimeter`, `ABC+B`), so a ballad
  stanza extended by extra lines before its closing rhyme is checked as written.
  `extended ballad stanza` names that form and sets both the meter and the
  rhyme scheme (#1348).
- An iambic line loosened by a double offbeat, two unstressed syllables where
  the meter has one (*and he RODE to the GATE*), now fits the meter with a
  licence instead of being flagged, the way ballad verse loosens. Under
  `strict` it counts as a fault, and a line with the wrong number of beats is
  still flagged (#1349). With scansion shown, the word holding each extra
  syllable is colored like the other licences, so you can see where a passage
  loosens.

### Fixed

- AI passes on the larger local models (Qwen3 8B and 14B) now return their
  results. They spent their whole output on blank lines where their hidden
  reasoning would go and failed before writing an answer; Quill now turns that
  reasoning off the way the model's own template does.

## [1.4.1] - 2026-11-16

Quill now pushes and pulls over HTTPS wherever `git` itself can, and a long
status message, such as a failed push, is now readable.

### Changed

- A status message too long to fit beside the status bar's tags, such as a
  failed push, now gets its own row above the bar at full brightness. It used
  to be dimmed, crowded against the tags, and cut off at the edge of the screen.

### Fixed

- Pushing, pulling, and syncing over HTTPS no longer fail as an authentication
  error when `git push` works. Quill now finds a credential helper set in the
  project's own git config, and reaches a remote whose URL names a user
  (`https://you@host/…`) on Forgejo or Gitea.

## [1.4.0] - 2026-11-11

Verse comes to Quill. A chapter, a short story, or a poem inside prose can now
name the meter and rhyme scheme it's written in, and Quill reports how closely
each line keeps to them, marks the lines that stray as you write, and keeps a
poem's line breaks and stanzas in every export. Like the rest of Quill's
revision aids, it only observes: it never changes a line. This release also gives every book version
history with no setup, makes saving and crash recovery stop stalling the editor
on a busy disk, and brings the Word and print PDF exports up to what agents,
publishers, and printers expect. Every existing 1.x project opens as before.

### Added

- **Meter report** (#1324). Give a chapter a target meter with `V` in the chapter
  browser (iambic pentameter, trochaic tetrameter, blank verse, common meter,
  and others), then open the Verse report from Ctrl-K. Each line is scanned
  against the target: its stress reading, its syllable count, the licences it
  takes (a feminine ending, a headless line, an initial inversion), and what
  puts it off the meter. A strict setting counts licences as faults.
- **Rhyme report** (#1325). Give a chapter a target rhyme scheme with `H`
  (couplets, ABAB quatrains, the Shakespearean sonnet, terza rima, or a
  scheme you write out). The Verse report letters each line's ending
  as it is actually heard, and tells perfect, slant, eye, and identical rhymes
  apart.
- **Scansion marks in the editor** (#1326). F3 shows each verse line's stress
  reading, syllable count, and rhyme letter in a gutter beside it, and marks the
  words that break the meter or the scheme, with licences shown apart from
  faults. `]m` and `[m` step between the lines that stray. Quill remembers the
  toggle for each project.
- **Verse keeps its shape on export** (#1327). Mark a chapter as verse with `L`
  (any chapter with a target meter or scheme already is), and its line breaks,
  stanza gaps, and indents come through in Markdown, EPUB, Word, PDF, and
  Scrivener.
- **Set how a word sounds** (#1328). When the bundled pronouncing dictionary
  gets a name, a coinage, or an older stress wrong, "Set how the word at the
  cursor sounds" records its stress and what it rhymes with in the project's
  `pronunciations.txt`, which the reports and marks then follow. Verse
  spellings such as `belovèd` and `heav'n` are read as written.
- **Verse inside prose** (#1337). Fence a song or poem in a prose chapter as
  ```` ```verse iambic tetrameter abab ```` and it's checked on its own: the
  Verse report gives it a section, numbered as lines of the chapter, F3 marks its
  lines and none of the prose, and every export sets it as verse rather than
  code. "Check the selected lines as verse" (Ctrl-K) checks the selected lines,
  or the stanza at the cursor, against a meter and scheme you type, without
  changing the chapter.
- **Automatic version history** (#1314). Opening a book with no history starts
  a local Git history for it, and Quill takes a snapshot a few minutes after you
  stop saving and when you close the book. Nothing is pushed anywhere. A new
  `[history]` config section (and a Settings row) turns it off, changes the
  delay, or opts in a repository you manage yourself.
- **More print trims, as PDF/X-4** (#1321). Print interiors and wrap covers are
  PDF/X-4, as IngramSpark asks for and KDP accepts, in thirteen common paperback
  trims instead of three.
- **Writing in iCloud Drive from the Mac and the iPhone** (#1322). A book in
  iCloud Drive keeps its version history and per-device state (lock, crash
  recovery, stats) outside the shared folder. An open chapter picks up the other
  device's edits, and a conflicting edit is kept as a copy rather than lost.
- Sync brings in drafts that the iPhone app parked its conflicting edits on
  (`phone/<date>`): they appear in the Drafts list, the sync message names
  them, and merging one opens the conflict resolver (#1233).

### Changed

- **A novel's Word export is a standard submission manuscript** (#1323): contact
  details and the rounded word count on the title page, each chapter a third of
  the way down a new page, END after the last chapter, and a
  `Surname / Title / page` header. The half-title, copyright page, and contents
  stay in the EPUB and PDF.
- Quill is now a Cargo workspace. The editing core (projects, chapters,
  parsing, analysis, export, version control, and the AI backends) builds as
  the `quill-core` library with no terminal UI, so other front ends can share
  it, starting with an iPhone app (#1229). The `quill` binary, its install
  methods, and its project files are unchanged.
- The bundled pronouncing dictionary (the CMU Pronouncing Dictionary, BSD
  licensed) adds about 3.6 MB to the binary.

### Fixed

- Typing no longer stutters, and saves no longer freeze the editor, when the
  disk is busy: the crash-recovery sidecar (#1226) and autosave and Ctrl-S
  saves (#1227) are written on a background thread.
- Word manuscripts keep their formatting in Pages, which ignored every page
  break, indent, and centering, and their contents page lists the chapters in
  every program instead of waiting to be updated (#1323).

### Security

- The `zip` dependency is on 9.2.2, with the older 8.x copy that the optional
  offline-model backend pulled in removed, closing five zip advisories (#1294,
  #1313).

## [1.3.0] - 2026-10-27

Short fiction comes to Quill. A project can now be a short story (one piece of
prose structured by its scenes) or a collection that gathers existing stories
into one volume, and both export the way short fiction is submitted and
published. Novels are unchanged, and every existing 1.x project opens as before;
the new `form` and `[[stories]]` keys are only written for the new project kinds.

### Added

- **Short story projects** (#1239). Choose the "Short story" structure or run
  `quill --short PATH`. A story has no chapter list, parts, or chapter commands;
  the outline pane shows its scenes, Ctrl-G focuses them, and the status bar
  names its length category (flash fiction, short story, novelette, novella
  length) beside the word count. Renaming the book renames the story.
- **Scenes split by scene breaks** (#1240). In a short story, a scene break
  (`* * *`, `***`, `---`) starts a new scene, and a `##` heading does too if you
  title scenes. The corkboard, outline, and quick switch list the scenes
  (untitled ones by their first line); moving a scene keeps exactly one break
  between scenes; a scene's synopsis and status stay with it when scenes are
  reordered, added, or removed.
- **Standard short story submission format** (#1241). A short story's Word export
  puts your contact details and the rounded word count on page one, the title and
  byline a third of the way down, and the story right beneath, with `#` scene
  breaks, a closing END, and a `Surname / Title / page` header. Contact details
  come from a new `[author]` config section. The Markdown, EPUB, and PDF exports
  don't repeat a story's title as a chapter heading or add a one-line contents.
- **Convert a one-chapter novel into a short story** (#1243), and **grow a short
  story into a novel** (#1242) with one chapter per scene, carrying each scene's
  synopsis and status and every annotation to its new chapter. Both ask first and
  record a restore point (a milestone under version control, otherwise a backup
  zip). A story passing 17,500 words mentions the conversion once in the status
  bar.
- **Collections** (#1244). A collection links existing short story projects
  instead of copying them, so a story has one source of truth. Ctrl-G lists its
  stories with word counts and status; from there you can open a story (its own
  project), link an existing one, write a new one inside the collection, reorder,
  set a credit line such as "First published in …", relocate a story whose folder
  moved, or unlink one without deleting it.
- **Collection exports** (#1245). Every export format compiles a collection into
  one book: its introduction, each story on a new page under its title and credit
  line, and its back matter, with every story in the contents. Stories are read
  at export time, so the latest edits are always included.

## [1.2.1] - 2026-10-06

A performance and reliability release. Typing, drawing, saving, and startup are
all substantially faster, and three ways an edit could silently lose data are
fixed. No project format changes; every 1.x project opens unchanged.

### Fixed

- **Annotations are no longer erased on disk when switching chapters quickly.**
  Switching *through* a chapter in one burst of input (holding Ctrl-n), saving
  right after switching into a chapter, or adding a note right after switching
  could overwrite that chapter's saved annotations with an empty set.
- **Per-project settings in `book.toml` survive a save.** Any structural edit
  (adding, renaming, or reordering a chapter, setting a goal, converting to a
  series) rewrote `book.toml` without its `[quill.*]` overrides, silently
  dropping them. Top-level keys this version doesn't recognize (for example from
  a newer Quill) are now kept as well, and a save refuses to overwrite a
  `book.toml` that no longer parses.
- **Undo takes back a whole burst of typing again.** At normal typing speed
  each keystroke had become its own undo step, so undo went back one character
  at a time and could reach only the last ~256 characters typed.
- **The outline pane scrolls in large projects.** With more chapters than fit,
  the active or selected chapter could sit below the pane with no way to reach
  it, and the total-words line was never visible. The pane now follows the
  selection and keeps the total pinned at the bottom.
- **Plot, Theme, Semantic find, and Echo offer to turn AI on** when it's off,
  like every other AI action, instead of stopping at "AI is disabled".
- **The status bar's right-hand count lines up with the edge** when the bar
  contains symbols such as ● or ✓.

### Changed

- **Typing is near-instant on long chapters.** Only the paragraph being edited
  is re-parsed for highlighting (about 0.1ms per keystroke on a 6,000-word
  chapter, down from ~10ms), and the heavier follow-up work — spell check, style
  and repetition marks, the word tally, the crash-recovery snapshot — runs once
  you pause rather than after every key, and is skipped entirely when nothing
  it depends on changed.
- **Drawing styled text is ~10× faster** (about 0.25ms per frame), including
  with an active search or many spelling and annotation marks.
- **The crash-recovery file is written only when the text changed**, at most
  every two seconds, instead of being fully rewritten and flushed to disk after
  every key.
- **Saves and chapter switches do less disk work.** `annotations.toml` and the
  remembered-position file are rewritten only when they change (a save is about
  3× faster; a continuous-view save about 5×).
- **Startup opens the project once** and loads the remembered chapter directly
  (a 1,500-chapter project starts about twice as fast).

## [1.2.0] - 2026-10-05

A small feature release centered on annotations, plus two fixes for edits and
cues that could quietly disappear. No project format changes; every 1.x project
opens unchanged. One new optional config key, `annotation_margin` (on by default).

### Added

- **Annotations show in the margin.** Each inline note now appears to the right
  of the prose column, level with the line it's anchored to, so your notes stay
  in view while you write. Notes that would collide stack downward; long ones are
  clipped with `…` (the review list has the full thread). On a narrow terminal the
  prose shifts left to make room, and the margin hides when there's none. Turn it
  off with "Annotation margin (toggle)" in the Ctrl-K palette, in Settings, or
  with `annotation_margin = false` under `[editor]`.
- **Remove annotations from the editor.** "Remove annotation at cursor" deletes
  the note you're on (or every note a Visual selection overlaps), and "Remove all
  annotations here…" clears the chapter's notes after a y/N confirm. Previously a
  note could only be deleted from inside the review list.
- **Daily goal cue toggle.** "Daily goal cue (toggle)" in the palette hides or
  restores the "◈ N to daily goal" status-bar cue for the session, and a new
  Settings row saves the choice as `daily_nudge`.

### Changed

- **Long prompts wrap.** A note (or any other status-bar prompt) longer than the
  screen is wide now wraps upward over the editor instead of running off the
  right edge where you couldn't see what you were typing.
- **Esc no longer dismisses the daily goal cue.** Use the new toggle instead; an
  accidentally hidden cue can now be brought back.

### Fixed

- **The daily goal cue no longer vanishes when you start cutting text in Vim
  mode.** The Esc you press to leave Insert was being taken as "dismiss the cue"
  for the rest of the session, and you stayed in Insert. Esc now always drops to
  Normal; the cue stays (showing a larger shortfall on a net-negative day).
- **Esc in Vim Insert no longer exits composition mode.** It drops to Normal
  first; a second Esc leaves composition mode, as intended.
- **A failed save no longer discards a split pane's unsaved edits.** Closing or
  swapping panes (`Ctrl-w c`, `:q`, `Ctrl-w w`) when the chapter couldn't be
  written used to drop the buffer anyway (and could report "Closed the pane." over
  the save error). These now stop and keep your work, like every other switch-away
  path.
- **`daily_nudge` is documented** in the configuration reference, and changing
  it now takes effect without a restart.

## [1.1.0] - 2026-08-13

A feature-and-reliability release. It adds a few small conveniences and closes
two whole classes of latent bug — one around editing beside a reference pane, and
a batch of correctness fixes found in a systematic sweep. No project or config
format changes; every 1.0 project opens unchanged.

### Added

- **Story-bible browser is navigable and has a shortcut.** Press **F2** to open
  it from anywhere (also shown on the Ctrl-K "Browse story bible" row), and its
  entries are now grouped by folder (characters, timeline, setting, …) with clean
  names instead of a flat list of paths.
- **Progress report shows revision status.** Below the story line, a `revised`
  and a `final` line report how much of the manuscript has reached each stage of
  the draft → revised → final cycle (cumulative, against the body-word total).
- **Vim search steps through matches from the prompt.** While the `/` or `?`
  search prompt is open, Tab and Shift-Tab move forward and back through the
  matches (wrapping) before you commit with Enter.

### Changed

- **Automatic backup now commits, then pushes.** Previously the opt-in `[backup]`
  push only sent already-committed work, so prose you hadn't committed by hand
  never left the machine even though the status bar said "backed up." Each backup
  now makes an automatic commit of any uncommitted changes and then pushes (a
  clean tree makes no commit), so the off-site copy is genuinely current.

### Fixed

- **Editing beside a story-bible entry or note no longer misreads it as the
  active chapter.** When a reference pane was focused, Quill could treat that
  file as the open chapter: the AI plot summary / synopsis and word/marker counts
  read the bible's text, the outline pane nested its headings under a chapter, the
  corkboard and quick-switcher showed its sections as the chapter's scenes, a
  project-wide replace targeted it, splitting the chapter corrupted it, and the
  crash-recovery snapshot mislabeled it. All of these now operate on the real
  active chapter (or refuse cleanly when a chapter isn't focused).
- **Sync no longer silently drops a co-author's edit.** If the remote changed a
  chapter again while you were resolving a conflict on it, finalizing the sync
  could discard that newer remote edit; it now refuses and asks you to sync again.
- **Version-control operations keep the manuscript consistent.** After a pull,
  sync, draft switch/merge, or restore that changed `book.toml`, Quill now reloads
  the manifest (not just the open chapter), so navigation and saves can't land on
  a stale or orphaned file; and "Restore" is refused in a read-only second
  instance, like the other checkout operations.
- **Project word total is correct after switching books in a series** (it could
  read ~0 after a book switch, and underflow if a file had shrunk on disk).
- **Front-matter values that start with `|` or `>` round-trip** instead of being
  misread as YAML block scalars and lost.
- **The daily writing tally no longer double-counts across midnight** for a
  session left open past the date boundary.
- **`[style]` and `[print]` settings survive converting a book to a series**
  (they were dropped from the series manifest).
- **Find-and-replace in the continuous view no longer corrupts prose across a
  chapter break.** A match spanning a chapter seam is skipped with a notice
  rather than truncated, and no-op replacements are no longer counted.
- **Annotation positions no longer drift in the continuous view** when the window
  re-centers mid-keystroke or when entering/leaving the continuous view.
- **Scrolling and folds render correctly.** Wheel-scrolling no longer overshoots
  the bottom of a chapter into blank rows, and a scene break inside a collapsed
  section no longer throws off the viewport's centering.
- **Typing a combining mark, emoji variation selector, or flag no longer
  desyncs the cursor** (which had made the next Backspace do nothing and left a
  spurious unsaved-changes marker).

## [1.0.1] - 2026-07-13

A patch release fixing a crash on non-ASCII input.

### Fixed

- **Opening or editing text with certain non-ASCII characters could crash Quill
  on Linux.** The Markdown parser's ordered-list scanner (in the
  tree-sitter-markdown dependency) tested a character with a routine defined only
  for ASCII; on Linux's C library a Unicode codepoint (an emoji, or CJK text) at
  the start of a line read out of bounds and segfaulted the editor. Quill now
  hands the parser an ASCII-folded *view* of the text: byte offsets and every
  Markdown marker are unchanged, and the document itself is never altered, so any
  content parses safely. macOS was unaffected. Surfaced by the new Linux CI and
  root-caused from a core dump.

## [1.0.0] - 2026-07-12

**Quill 1.0.** A novelist can trust it with a manuscript: the on-disk format is
stable, the reliability work of the 0.8/0.9 series is in, and the project is now
packaged like a tool you can depend on. Under Semantic Versioning, 1.0 is a
promise — the project directory (`book.toml`, the series manifest, `bible/`,
chapter front matter) and the configuration keys stay compatible across every
1.x release, and a future breaking format change is migrated on open rather than
silently downgraded. See [COMPATIBILITY.md](COMPATIBILITY.md) for the full
commitment.

This release is the distribution-and-maturity milestone on top of that
foundation; the editing, analysis, and export features shipped across the 0.7
through 0.9 releases.

### Added

- **Prebuilt binaries** — every release now attaches ready-to-run binaries for
  macOS (Intel and Apple Silicon) and Linux (x86_64 and aarch64), each with a
  `.sha256` sidecar, so installing no longer requires a Rust toolchain. A
  release workflow builds and publishes them automatically on each version tag.
- **Continuous integration** — a GitHub Actions workflow gates every change on
  the full check suite (formatting, clippy, and the test suite on Linux and
  macOS, plus the performance guards on merge to master).
- **A documented compatibility commitment** — `COMPATIBILITY.md` spells out what
  1.0 guarantees about the on-disk format and config across 1.x, and how a
  breaking change would be migrated.
- **Contributor onboarding** — `CONTRIBUTING.md`, a `CODE_OF_CONDUCT.md`
  (Contributor Covenant), and issue and pull-request templates.
- **A dedicated export & publishing guide** — `docs/export.md` gathers the
  formats, the `[style]`/`[print]` design system, preflight, and the
  KDP/IngramSpark bundle in one place, and the docs index now separates the user
  guides from the internal design notes.
- **An `LICENSE` file** — the project's MIT license is now spelled out in full.

### Changed

- **The install docs lead with the prebuilt binary** — download and run, no
  toolchain needed; building from source (`./install.sh`, or `cargo install
  --git`) remains the path for the offline-AI `local` feature.

## [0.9.2] - 2026-07-12

A second reliability patch on the road to 1.0. A six-front adversarial bug hunt —
across storage, the editor core, export, import, the AI boundary, and
config/startup — turned up a cluster of *silent-failure* bugs, each one then
independently reproduced before it was fixed. The theme was data that vanished
without a word: chapters lost on a malformed import, settings wiped by an in-app
config edit, a manuscript emptied on series convert. All fixed here with
regression tests; the AI-prose boundary was audited and confirmed intact.

### Changed

- **A project saved by a newer Quill is now refused instead of silently
  downgraded** — opening a manuscript whose `format_version` is newer than the
  running build fails with a clear message naming both versions, rather than
  loading it and stripping the future fields on the next save. Series manifests
  are now stamped with a format version too, closing the same gap for multi-book
  projects.
- **Converting a book to a series warns when per-book design can't carry over** —
  series-level `[style]`/`[print]` remain managed per standalone (unchanged), but
  the editor now says so on convert instead of dropping the settings silently.

### Fixed

- **A malformed or hostile manuscript import could silently swallow the whole
  book** — a single unbalanced element (a Scrivener `<BinderItem>` or a Word
  `<w:p>` missing its close tag) collapsed the entire import to one empty fallback
  chapter while reporting success; import now recovers the well-formed chapters
  and surfaces a count of anything it couldn't read, honoring the importer's
  "surface it, never silently drop" contract.
- **A hostile `.scriv` bundle could read files from outside itself** — a binder
  entry whose `UUID` contained `..`, a path separator, or an absolute path was
  joined and read directly, pulling unrelated files on disk into the manuscript;
  such entries are now rejected before any read.
- **Converting a standalone to a series silently lost its language and analysis
  settings** — the EPUB language and the word-list/stopword overrides had no slot
  in the series manifest, so they vanished the moment a book became a series; they
  are now preserved across the conversion.
- **One in-app settings or key-binding change could wipe a hand-maintained
  config** — if `config.toml` wrote a section as an inline table
  (`editor = { … }`) or with dotted keys (`keys.down = …`), the in-place editor
  appended a duplicate table, producing invalid TOML that reset *every* setting to
  defaults on the next launch; the splicer now keeps the file valid and preserves
  the author's other values.
- **Repeating a counted edit with `.` dropped the count** — `3x` then `.` deleted
  one character instead of three, and `2dw` then `.` changed one word instead of
  two; the count is now part of what `.` replays.
- **`quill --series` with a punctuation-only title created the project in the
  wrong place** — a title like `...` sanitized to an empty folder name and
  scaffolded into the projects-home root (risking an existing `book.toml`); such a
  title is now rejected, matching the single-book flow.
- **A cited chapter wouldn't jump when the AI answer varied its capitalization** —
  an offline Q&A citation of `chapter 7` for a chapter titled `Chapter 7` passed
  validation but failed the exact-match jump; citations now carry the chapter's
  canonical title.
- **Malformed foreign documents could corrupt imported prose** — an unclosed ODT
  `<text:span>` leaked its raw markup into the text, and an out-of-range RTF `\uc`
  count could eat the rest of a sentence; both are now handled without losing or
  garbling prose.
- **Hardened two low-severity edges** — the style/print preview now writes a
  unique temp file per preview (no collision between repeated or concurrent
  previews), and a grapheme lookup snaps a non-boundary byte instead of risking a
  panic.

## [0.9.1] - 2026-07-11

A reliability patch. A pre-1.0 bug hunt across the editor core, the export
pipeline, the structural layer, and the AI subsystem turned up seven real bugs —
including a crash on reopen and a silent prose-loss edge — all fixed here with
regression tests. No feature or format changes.

### Fixed

- **Reopening a project could crash before the first draw** — a saved cursor
  position whose byte offset fell inside a multibyte character (an em-dash, a
  curly quote) after the file changed panicked on startup; the cursor byte is now
  snapped to a character boundary, which also fixes the same class on mark/jump
  restore and fold navigation.
- **Text typed on the very last line in the continuous view could be lost on save**
  — the trailing line of a multi-chapter window belonged to no chapter's save
  span, so a final sentence typed there never reached disk (or the crash-recovery
  snapshot); the last chapter now saves through the end of the buffer.
- **A straight double-quote in the book title could corrupt the EPUB** — the XML
  escaper didn't escape `"`, producing invalid XHTML in image alt-text attributes
  that readers and epubcheck reject; quotes and forbidden control characters are
  now escaped/stripped, and export preflight validates the ISBN check digit.
- **Importing a foreign Scrivener/Word `.scriv` doubled accented and smart-
  punctuation characters** — a Unicode-escape/byte-fallback pair was decoded twice;
  fixed, along with correct Windows-1252 decoding of high bytes and preservation of
  line breaks in preformatted blocks.
- **Offline Q&A could falsely claim it read the whole manuscript** — the coverage
  disclosure trusted the model's own citation list, so a hallucinated citation
  inflated the reported coverage; citations are now validated against the chapters
  the loop actually read, keeping the "read N of M chapters" disclosure honest.
- **Parts didn't follow chapter reorganization** — adding, deleting, moving,
  merging, or splitting a chapter left `[[parts]]` ranges pointing at the wrong
  chapters (mis-grouping them and mis-counting per-part words); part ranges now
  track their chapters through every structural edit.
- **Verify-on-idle could permanently skip a re-check** — if the AI backend wasn't
  ready when an idle re-verify was due, the change baseline advanced anyway and the
  finding was never re-checked; the baseline now updates only after a pass actually
  runs (and is keyed per book so a shared filename across books can't collide).

## [0.9.0] - 2026-07-11

The Standing Read. Where 0.6.0 taught the assistant to *see* the manuscript and
0.8.0 made revision fast, this release turns its one-shot passes into a
continuous, relational, offline-capable analytical read — deeper author-invoked
checks, findings that move over time, and Q&A that works fully on-device. Ask a
question and Quill answers it offline by reading only the chapters it needs, with
citations and an honest note on how much it covered. New passes track a
relationship's arc across the book, flag concrete setups that never pay off, read
pacing and tension as located observations, check the manuscript against your own
research notebook, and catch out-of-character dialogue line by line — every one an
observation you asked for, never a rewrite. Findings gain a history: diff them
between two points, watch the health trend across drafts, re-verify only what an
edit touched, scope a check to a single scene, and export a chapter-ordered
revision plan. Under the hood, the AI pass mechanism was collapsed behind a single
descriptor and the codebase went through three technical-quality passes that fixed
a reachable crash and several silent-failure edges before they could ship.

### Added

- **Offline agentic Q&A** — when a question exceeds the on-device model's context,
  Quill answers it with a bible-seeded read-loop that reads chapters, searches the
  manuscript, and consults the story bible as read-only tools, then answers with
  chapter citations — fully offline, instead of refusing.
- **Q&A coverage disclosure** — an offline answer says which chapters it read and
  how completely, so a holistic answer is honestly hedged rather than presented as
  exhaustive.
- **Relationship trajectory** — an author-invoked pass that tracks a character
  pair's relationship state chapter by chapter (allied → estranged → reconciled)
  and flags inconsistencies — a bond that contradicts an earlier one, a reversal
  with no on-page setup.
- **Foreshadow & payoff** — flags concrete seeded details (an object, a named
  threat, a promised meeting, a planted clue) introduced and then never paid off,
  as findings you can resolve — distinct from the thematic-thread tracking, and it
  never drafts the payoff.
- **Pacing observations** — reads the manuscript's scene-level tension and quiet
  rhythm and reports located, plain-language observations (a sagging middle, a run
  of high-tension chapters with no breath) — observations only, never a suggested
  cut or rewrite.
- **Research-notebook fact-check** — checks the manuscript against the facts you
  wrote in your own research notebook and flags contradictions, citing the note. It
  checks only your notes; it is deliberately not a sensitivity or accuracy-of-the-
  world review.
- **In-character dialogue check** — deepens the voice pass to flag specific spoken
  lines that read out of character for their speaker, naming the line and chapter.
- **Findings diff between two points in history** — pick two milestones or drafts
  and see which findings a revision resolved, introduced, or left open — a local
  comparison bridging the version-control suite with the analysis surface.
- **Manuscript-health trend** — the health dashboard now shows how finding counts
  by kind have moved across recent runs, so you can tell whether revision is
  actually converging.
- **Verify findings on idle** — an opt-in that re-checks only the findings whose
  chapters changed since they were generated, clearing the ones an edit resolved,
  so the triage list stays honest without a full re-run.
- **Scope a pass to a selection** — run a continuity or setting check on just a
  selected scene or chapter range, for a fast, focused re-verify without analyzing
  the whole book (and at a lower cost).
- **Revision-plan export** — export the open findings as a chapter-ordered,
  confidence-ranked revision plan you can work top to bottom.

### Changed

- **The findings store is versioned and auto-committed** — the durable findings
  store is now tracked and committed as each pass writes it, so the findings diff
  can read it at a past point in history and an analysis pass no longer leaves the
  tree dirty enough to block a sync.
- **Internal quality pass** — the AI analysis-pass mechanism (~15 passes) was
  collapsed behind a single `FindingsPass` descriptor, so adding a pass is one
  registration instead of edits across a dozen parallel tables, and the hand-
  maintained lists that could silently drop a finding kind are now compiler- and
  CI-enforced. Several oversized files were split into cohesive submodules, the
  `cargo perf` gate's render guard was extended to cover previously-unexercised
  allocation paths, and per-frame render allocations (epigraph headers, scene
  breaks, the assistant transcript) were eliminated.

### Fixed

- **Version-control merge silently dropped some documented outcomes** — the
  chapter-level three-way merge's delete/add branches are now covered on both the
  sync and draft-merge paths (they were correct but untested); the finding-kind
  ordering that had silently dropped five newer finding kinds from the health
  dashboard, trend, and revision plan is now derived from the type so it can't
  drift.
- **A reachable crash in offline retrieval search** — a case-insensitive search
  computed a match offset in a lowercased copy but sliced the original text; a
  character that changes length when lowercased could slice mid-character and
  panic. Fixed, and the excerpt renderer is hardened against non-character-boundary
  slices.
- **Reflow/join no longer reach across a chapter seam** — a paragraph reflow in the
  first paragraph of a chapter (continuous view) walked backward across the seam
  into the previous chapter; the paragraph scan is now clamped to the chapter on
  both sides.
- **Chapter merge/delete no longer report success on a real failure** — merging a
  chapter whose source can't be read, or deleting an active chapter whose pre-delete
  save fails, now aborts with an error instead of silently losing content and
  reporting success.
- **Background work no longer touches the wrong book or races the repo** — an
  automatic backup push won't run while a manual sync/pull holds the repository (or
  from a read-only instance), and a background character pass computes its mention
  counts from its own book rather than whichever book happens to be active.
- **Hand-edited project files degrade gracefully** — an inverted part range in
  `book.toml` is normalized instead of silently mapping to no part, and a findings
  record with no chapters is skipped on load instead of risking a panic.

## [0.8.0] - 2026-07-10

The Revision Desk. Quill has always been a strong tool for *drafting*; this
release makes the second and third pass — proofing, tightening, restructuring,
and hitting goals — just as first-class and keyboard-fast. Repeat an edit with
`.`, join and reflow, transpose and case-fix, auto-pair quotes; step through the
style report's flags in the buffer like a spelling sweep and catch words echoed a
few sentences apart; jump by line, scene, or annotation and trace your recent
edits; restructure a chapter from the outline; read a galley in a paginated
proofing mode; watch live word goals fill and get a quiet session recap. It's all
author-driven mechanics: Quill flags, jumps, counts, moves, and formats — the
words stay yours. Alongside the editor work, the AI gains an opt-in **cultural &
historical accuracy** pass (author-invoked, findings only — accuracy you ask for,
never a sensitivity or representation review), and the version-control workflow
shipped in 0.7.0 is now fully documented. Before release, the new
gestures — folding navigation, cross-chapter moves, the reflow/restructure
paths — went through an adversarial reliability audit; the fixes below close a
reachable crash and two continuous-view data-loss edge cases it surfaced.

### Added

- **Repeat the last change with `.`** — Vim's repeat command, for both Normal-mode
  changes and Visual-mode operations, so a repetitive revision edit (cut a filler
  word, fix a punctuation habit) is one keystroke instead of a manual re-do.
- **Step through the style report's flags in the editor** — walk each occurrence
  of a chosen category (passive voice, filter words, long sentences, over-used
  words) with `]r`/`[r`, the current hits underlined in place like a misspelling —
  navigation only, never a rewrite.
- **Flag near-proximity word repeats** — surface a content word echoed within a few
  sentences (the local repetition a global word count misses) as a dim mark while
  you revise; toggleable, purely lexical and offline.
- **Join lines and reflow a paragraph** — `J` joins, `gq`/`gw` re-wraps the
  paragraph, collapsing ragged line breaks after a cut. Whitespace only; never
  alters a word or crosses a scene/chapter boundary.
- **Transpose and case-fix** — `gs`/`gS` swap characters/words (the classic `xp`),
  `~`/`g~`/`gu`/`gU` toggle or set case over a motion or text object, for fast typo
  cleanup.
- **Opt-in auto-pair for quotes and brackets** — typing an opener inserts its closer
  with the cursor between; over-typing a closer skips past it. Off by default
  (`[editor] auto_pair`), composes with smart typography.
- **Restructure headings and sections from the outline** — promote/demote a heading
  (`<`/`>`) and move a section with its whole body (`K`/`J`) without opening the
  corkboard; one undoable, gesture-scoped rewrite.
- **Scene-heading and open-annotation motions** — `]]`/`[[` step to the next/previous
  scene heading and `]a`/`[a` to the next/previous unresolved annotation, across
  chapters, without opening an overlay.
- **Go to a line, and step back through recent edits** — a go-to-line prompt plus a
  bounded ring of recent edit locations (and a `gi`-style jump to the last
  insertion) so returning to where you were is automatic.
- **Live per-chapter and per-session word goals** — a chapter fills toward its stored
  goal as you write, and an optional session target fills alongside it, updated
  from cached counts with no per-frame file work.
- **Session recap and a gentle below-target nudge** — a quiet summary of the session
  and the day's net on quit, and an optional dismissible status-bar cue when the
  day is under the `[goals] daily` target.
- **Word-level diff in the history and milestone compare view** — a changed line now
  highlights the specific words that differ, so a prose revision reads the way a
  novelist thinks about it rather than lighting the whole line.
- **Preview per-chapter match counts before a project-wide replace** — a manuscript-wide
  find-and-replace shows how many matches are in each chapter, with context, to
  confirm or cancel before it rewrites files.
- **Paginated galley proofreading mode** — a distinct read-only mode that renders the
  chapter one screen-page at a time (with optional line numbers), so a proofing
  pass reads like a printed galley instead of a scroll.
- **Opt-in cultural & historical accuracy analysis** — an author-invoked pass that
  checks the manuscript against a concern you *name* ("1850s London", "18th-century
  sailing") and flags passages that read as factually, period, or culturally
  inaccurate for it — as findings you act on, never a rewrite. It checks only the
  concern you asked for; it is deliberately **not** a sensitivity, representation,
  or bias review.

### Changed

- **Version-control workflow is now documented** — the README and a new
  `docs/version-control.md` cover two-way sync, drafts, in-app conflict resolution,
  the branch/merge history graph, and milestones, so the 0.7.0 suite is
  discoverable instead of implied to be push-only.
- **Internal quality pass** — the oversized `vcs` modules and five other files past
  the size guideline were split into cohesive submodules, and the `cargo perf` gate
  was made hermetic (the network model-catalog check no longer runs with the timing
  guards) and contention-resilient, so a green perf run is reproducible offline.

### Fixed

- **`J`/`gq` no longer crash, corrupt, or mangle across boundaries** — a reachable
  panic on a paragraph ending in a multibyte character with no trailing newline, a
  continuous-view join/reflow that duplicated the next chapter's text across the
  seam, and reflow folding a heading into adjacent prose are all fixed.
- **Outline restructure and jump-back respect the continuous view** — restructuring
  is refused in the continuous view (it previously edited and saved an invisible
  stale buffer, losing on-screen edits), and the recent-edit ring / marks now record
  the correct chapter and offset there.
- **Navigating into a folded section keeps the cursor visible** — stepping a style or
  spell flag, `:{line}`, and the annotation-review jump now reveal the fold at the
  cursor, and switching chapters clears the previous chapter's highlight caches so no
  phantom marks render.
- **Vim edit-mechanics edge cases** — `.` no longer misfires while a `g~`/`gu`/`gU`
  operator is armed, a no-op case/transpose no longer marks the buffer dirty or
  retargets `.`, and a failed operator+motion (`df<absent>`) is now a true no-op.
- **Revision highlights no longer lag while typing** — the style-flag and
  proximity-repeat caches are invalidated on edit, so a mark never briefly sits on
  shifted offsets during an active typing burst.
- **Word-diff is guarded against pathological line lengths** — a very long single-line
  paragraph in the compare view falls back to plain line coloring instead of building
  a huge LCS table, and each line pair is diffed once rather than twice.

## [0.7.0] - 2026-07-09

Version control for prose. Quill now backs the manuscript with real git-grade
history that reads like a writing tool, not a developer one: write on two
machines and reconcile, keep parallel drafts of a chapter and merge the one you
like, and resolve any overlap chapter-by-chapter without leaving the editor.
Alongside it, structural authoring gets sharper — move scenes across chapters on
the corkboard, fold a long chapter down to its scene headings (or drop into a
distraction-free composition mode), jump anywhere by fuzzy name, and read
project-wide find results grouped by chapter. Before shipping, the new
sync/merge, cross-chapter move, and folding paths went through an adversarial
reliability audit; the fixes below close every data-loss and merge-failure edge
case it surfaced, so the two-machine and multi-draft workflows are safe on real
manuscripts (nested story-bible files and all).

### Added

- **Two-way sync** — fetch and merge remote chapter edits, not just push, so two
  machines (or two people) can each write and reconcile their changes into one
  history.
- **In-app conflict resolution** — when a sync or draft merge overlaps, resolve
  it chapter-by-chapter inside Quill (keep mine, keep theirs, or open the
  conflicting versions) instead of dropping to a git command line.
- **Branch-as-draft** — keep parallel drafts of the manuscript as named branches
  you can create, switch between, list, and merge, so you can try an alternate
  version of a chapter and fold back the one you keep.
- **Branch/merge commit graph in history** — the history view draws the branch
  and merge structure of the project's timeline, so a manuscript with drafts and
  merges is legible at a glance.
- **Milestone notes** — attach an optional note to a milestone to record what it
  marks, so a tagged point in the history carries its own context.
- **Actionable remote-error taxonomy** — sync/push failures are triaged into
  clear categories (auth, rejected, offline, other) with guidance, instead of a
  raw libgit2 message.
- **Move scenes across chapters on the corkboard** — drag a scene card from one
  chapter to another and both chapter files are rewritten together atomically,
  with undo, so restructuring across chapter seams is a single safe gesture.
- **Heading/scene folding and distraction-free composition** — collapse a chapter
  to its headings (or a section under a heading) to navigate a long chapter by
  structure, and toggle a distraction-free composition mode for drafting.
- **Fuzzy chapter/scene quick-switcher (Ctrl-D)** — jump to any chapter or scene
  heading across the project by typing part of its name.
- **Grouped results pane in project find** — project-wide find results are grouped
  by chapter, so a match list across a large manuscript is easy to scan and jump
  through.

### Changed

- **Internal quality pass** — five oversized modules were split into cohesive
  submodules (`mode`, `project/series`, the spell-check methods out of `app`,
  `ui/list_overlay`, and `ai/embed`), keeping files under the size guideline as
  the version-control surface grew.

### Fixed

- **Sync and draft-merge on real projects with a story bible** — the three-way
  merge built the merged tree with a flat builder that rejected nested paths, so
  any diverged sync or draft merge touching a `bible/…` (or other nested) file
  failed. It now builds through the git index and handles nested files, with the
  merge exercised across a story bible.
- **Cross-chapter scene move no longer risks prose on a read error** — a move now
  aborts (and records no undo) if a chapter can't be read, instead of composing
  the destination onto empty content and overwriting real prose; the multi-file
  swap also rolls back on a partial failure and preserves a symlinked chapter.
- **Sync conflicts never clobber the current view or misroute a resolution** — a
  background sync that lands with conflicts is deferred until you're back in an
  editing context rather than overwriting an open prompt or overlay, and a stale
  pending draft merge can no longer route a sync resolution to the wrong refs.
- **No silent drop when the remote moves mid-resolution** — if the remote gains a
  new conflicting edit while you're resolving a sync, Quill now aborts and asks
  you to sync again instead of quietly discarding the remote change.
- **Cursor stays visible when navigating into a folded section** — jumping or
  arrowing into a collapsed region reveals it so the caret is never stranded on a
  hidden line, and clicking a collapsed heading now lands on the right character.
- **Background git operations respect the read-only instance lock** — sync, pull,
  and draft checkout refuse to run from a secondary read-only instance, mirroring
  the save-path guard.

## [0.6.0] - 2026-07-08

A semantic-manuscript release, built on an on-device embedding index of the
book. Quill can now find scenes by meaning, catch passages that echo each other,
and feed the right nearby prose into its continuity and setting passes instead of
guessing. The AI-assist surface hardens inside the assistant boundary: findings
gain cross-pass consensus and durable, span-anchored dismissals; the story bible
can cite an author-written research notebook; multi-pass runs queue and resume;
each pass routes to the right-sized cloud model; and an opt-in background bible
update runs through Claude's asynchronous Batch API (half price, reconciled
across sessions). The editor gains multi-reviewer annotation triage, a
decluttered run-action palette, a richer reference-file pane, and a per-project
spell dictionary — and, on the safety side, you can browse and restore local
backups in-app.

### Added

- **Semantic "find similar scenes"** — search the manuscript by meaning over the
  on-device embedding index and jump to the scenes closest to a passage or query,
  not just ones that share the same words.
- **Echo / near-duplicate detection** — surface passages that read too much like
  each other (unintended repetition, a description reused across chapters) as
  findings the author can review and revise.
- **Motif & character co-occurrence report** — a report over the index that shows
  which motifs and characters recur and where they appear together, as an
  analysis surface — never a rewrite.
- **Author-maintained research notebook** — keep an author-written research
  notebook in the project that the bibles cite, so tracked facts trace back to a
  source the author controls.
- **Queued, resumable multi-pass AI runs** — run several AI passes as a durable
  queue with per-pass progress that survives a restart, so a long batch of passes
  resumes where it left off instead of starting over.
- **Opt-in background bible update via the Batch API** — an explicit, opt-in
  action rebuilds the bibles from the full manuscript through Claude's
  asynchronous Message Batches API (about 50% cheaper), returning immediately and
  reconciling the finished result out-of-band on a later launch or idle tick.
  Off by default; gated on the `[ai] background-batch-update` flag and a ready
  cloud backend.
- **Cross-pass consensus and span-anchored dismissals for findings** — findings
  corroborated across passes are marked as consensus, and dismissing a finding
  persists against the anchored span so it stays dismissed across re-runs.
- **Multi-reviewer annotation triage** — sort annotations, filter by reviewer or
  by status, and jump to the next open one, so a manuscript marked up by several
  reviewers is workable at a glance.
- **Per-project spell dictionary** — the project's custom spell dictionary is now
  viewable and editable in-app, so book-specific names and terms are managed in
  one place.
- **Browse and restore local backups in-app** — list the local backup archives,
  inspect them, and restore one without leaving Quill; opening a project with a
  newer backup on disk offers to restore it.

### Changed

- **Retrieval-backed continuity and setting passes** — the incremental continuity
  and setting passes pull the most relevant nearby prose from the embedding index
  as context instead of a fixed window, so their observations are grounded in the
  passages that actually bear on the check.
- **Per-question retrieval breadth for grounded Ask** — a grounded-Ask question
  can choose how widely to retrieve, trading focus for coverage per question.
- **Per-pass model routing** — each AI pass routes to the right-sized cloud model
  (a heavier model where it earns its keep, a lighter one elsewhere), rather than
  one model for everything.
- **Reference-file pane improvements** — the reference-file pane gains grouping,
  mouse focus, a resizable divider, and Vim-style close, making a large set of
  reference files easier to navigate.
- **Wheel scroll re-reads earlier prose** — scrolling the wheel up now pages back
  through earlier prose in a chapter rather than stopping at the viewport top.
- **Run-action palette declutter** — the Ctrl-K run-action palette hides actions
  that don't apply in the current context, and remembers group collapse state
  (staying collapsed, and reopening collapsed) between sessions.
- **Internal quality pass** — four oversized modules were split into cohesive
  submodules (`app/vcs_actions`, `export/exporting/manuscript`, `export/pdf/mod`,
  `export/epub/tests`).

### Fixed

- **"Refresh all bibles" runs synchronously** — the interactive "refresh all
  bibles" action now runs synchronously and no longer reports a false batch
  "timed out"; a too-complex character schema that could break the refresh was
  also fixed.
- **Pass-queue resume under `--features local`** — resuming the multi-pass queue
  no longer fails when built with the `local` feature.

[1.5.0]: https://github.com/CodingAnarchy/quill/releases/tag/v1.5.0
[1.4.1]: https://github.com/CodingAnarchy/quill/releases/tag/v1.4.1
[1.4.0]: https://github.com/CodingAnarchy/quill/releases/tag/v1.4.0
[1.3.0]: https://github.com/CodingAnarchy/quill/releases/tag/v1.3.0
[1.2.1]: https://github.com/CodingAnarchy/quill/releases/tag/v1.2.1
[1.2.0]: https://github.com/CodingAnarchy/quill/releases/tag/v1.2.0
[1.1.0]: https://github.com/CodingAnarchy/quill/releases/tag/v1.1.0
[1.0.1]: https://github.com/CodingAnarchy/quill/releases/tag/v1.0.1
[1.0.0]: https://github.com/CodingAnarchy/quill/releases/tag/v1.0.0
[0.9.2]: https://github.com/CodingAnarchy/quill/releases/tag/v0.9.2
[0.9.1]: https://github.com/CodingAnarchy/quill/releases/tag/v0.9.1
[0.9.0]: https://github.com/CodingAnarchy/quill/releases/tag/v0.9.0
[0.8.0]: https://github.com/CodingAnarchy/quill/releases/tag/v0.8.0
[0.7.0]: https://github.com/CodingAnarchy/quill/releases/tag/v0.7.0
[0.6.0]: https://github.com/CodingAnarchy/quill/releases/tag/v0.6.0

## [0.5.0] - 2026-07-07

A collaboration- and safety-focused release. It closes the editorial loop —
import a marked-up review copy so an editor's Word comments arrive as live
annotations, then reply to and resolve those annotation threads without leaving
Quill — and it takes the fear out of losing work: opt-in automatic backup to a
Git remote on a cadence, opt-in scheduled local archives with retention, and
automatic recovery of a stale project lock. Around that, the editor gains
typeset scene-break dividers and regex in project-wide find, the offline AI
gives a real answer on oversized full-book scans, and a documentation and
tech-debt pass lands an authoritative configuration reference and splits the
largest modules.

### Added

- **Import a marked-up review copy** — bring an editor's marked-up `.docx`
  (the review copy Quill exports) back into the project so their Word comments
  land as inline annotations anchored to the exact phrase, closing the
  round-trip from export to editorial feedback.
- **Annotation threads** — reply to an annotation and resolve it, so editorial
  back-and-forth lives on the annotation itself rather than in a separate tool.
- **Automatic backup to a Git remote** — opt in and Quill pushes the project to
  a configured remote on a cadence in the background, so a working copy lives
  off-machine without a manual step.
- **Scheduled local backups** — opt in to automatic local archives on a cadence,
  keeping the N most recent and pruning the rest.
- **Automatic stale-lock recovery** — a project lock left behind by a crashed or
  killed session is detected as stale and reclaimed automatically, instead of
  forcing a manual unlock.
- **Typeset scene-break dividers** — a scene break renders as a centered
  divider in the editor (revealed as raw marks when the cursor is on the line),
  with the following paragraph set flush-left after a break or a code block.
- **Regex in project-wide find** — project-wide find gains regular-expression
  search, at parity with chapter find.
- **Authoritative configuration reference** — `docs/configuration.md` documents
  every configuration key, with a drift-guard that keeps it in sync with the
  code.

### Changed

- **Oversized offline full-book scans fold chapter-by-chapter** — when an
  offline model can't fit the whole book, the full-book scan now folds the
  analysis chapter by chapter on-device (or refuses with a clear message)
  instead of failing with an opaque error.
- **Configuration types consolidated** — the `[ai]` and `[image]` config data
  moved into `config/`, single-sourcing the configuration model.
- **Internal quality pass** — five oversized modules were split into cohesive
  submodules (`project`, `ui/editor`, `buffer/tests`, `export/style`,
  `frontmatter`).

### Fixed

- **Longest-sentences report** — the sentence splitter no longer fuses sentences
  across a scene or paragraph break, and no longer leaks a closing quote onto
  the next sentence.
- **Continuous-view read** — a failed chapter read while reading in the
  continuous view no longer strands the cursor at the boundary; it rewinds
  instead.
- **Onboarding + lock banner** — the read-only lock banner stays visible under
  the first-run onboarding card instead of being hidden by it.
- **Annotation remap** — remapping annotations across an edit burst is now
  linear rather than O(edits × annotations).

[0.5.0]: https://github.com/CodingAnarchy/quill/releases/tag/v0.5.0

## [0.4.0] - 2026-07-07

A publishing- and reliability-focused release. It carries a book from draft to a
store-ready print/ebook bundle in one pass (preflight, one-click KDP/IngramSpark,
a print-conformant interior and a wrap cover), sharpens the editor (system
clipboard, mouse selection, more Vim), grows the AI tracking surface within the
assistant boundary (a theme tracker, a manuscript-health dashboard, grounded Ask
over an on-device index), and closes a hardening pass on the write path,
background work, and per-frame cost.

### Added

- **Export preflight (publish health check)** — audits the book against what
  KDP / IngramSpark reject or flag (missing ISBN, no cover or a sub-300-DPI
  cover, no copyright page, an invalid BCP-47 language, bleed set with no
  full-bleed cover, empty chapters, unbalanced emphasis markers) into one
  PASS / WARN / FAIL checklist, saved to `export/preflight-<date>.md`. It only
  validates — it never changes the export.
- **One-click "Prepare for KDP" / "Prepare for IngramSpark"** — sets each
  store's sane defaults (trim, full-bleed allowance, a default language),
  runs the preflight, and — if it passes — emits the print-interior PDF and the
  EPUB together; a failing preflight blocks the export and points at the report.
- **PDF wrap-cover generator** — a single press-ready cover sheet (back + spine
  + front) sized to `2×trim + spine + bleed`, with the spine width computed from
  the interior page count × paper caliper, a reserved barcode/ISBN box, and fold
  guides; written as a PDF/X-3 grayscale file (`export/<book>.cover.pdf`).
- **PDF/X-3:2003 print conformance** — the print interior now carries the
  output-intent, metadata, and color/transparency invariants a print-on-demand
  service expects.
- **Review-copy DOCX export** — a `.docx` built to be marked up: every line
  numbered down the margin, generous 2-inch note margins, and — uniquely among
  the exports — your inline annotations rendered as Word comments anchored to
  the exact phrase.
- **Half-title and "also in this series" front matter** — `half_title = true`
  in `[style]` adds a bare half-title leaf ahead of the title page; a book
  exported from a multi-book series gets an auto-generated "also in this series"
  page (on by default; `series_list = false` to suppress).
- **EPUB image alt text** — author-supplied `*_alt` keys emit as each image's
  `alt`; an image with no alt is declared decorative (`role="presentation"`),
  and the cover always carries a description.
- **Per-book series publishing metadata** — each book in a `[[books]]` series
  gets its own title, subtitle, author, ISBN, and the rest, so an omnibus and
  each volume export with the right identifiers.
- **System clipboard copy/paste** — a Vim yank/delete and a Visual copy place
  the text on the OS clipboard (via OSC 52, so it works over SSH and tmux), and
  your terminal's paste inserts the clipboard at the cursor as one undoable edit.
- **Mouse drag-to-select** — press and drag the left button to make a Visual
  selection (correct across the centered margin, soft-wrap, paragraph indent,
  and fenced-code rows); a plain click still just positions the cursor.
- **Paragraph and sentence Vim motions and text objects** — `}` / `{` jump by
  paragraph, and the prose text objects `ip` / `ap` (paragraph) and
  `is` / `as` (sentence) compose with `d` / `c` / `y`.
- **Vim marks and a jump-back list** — `m{letter}` sets a global (chapter-aware)
  mark, `` `{letter} `` / `'{letter}` jumps to it, and the big jumps (outline,
  corkboard, find/search, go-to-chapter) now record where you left so ``` `` ```
  / `''` pops back a step at a time.
- **`:{N}` line jump and `:%s///` substitute ex-commands** — a bare number jumps
  to that line, and `:%s/old/new/` runs a document-wide substitution.
- **Type-to-filter on the review overlays** — `/` narrows the findings, history,
  annotations, and outline lists as you type.
- **Selected word/char count in Visual mode** — the status bar shows the size of
  the current Visual selection.
- **Snippet caret placeholder** — a `$0` in a snippet sets where the cursor lands
  after insertion (`$$0` for a literal `$0`).
- **Theme/motif tracker** — a fifth incremental story bible that tracks a book's
  themes and motifs and where they recur, the same track-only way as the
  character, timeline, setting, and plot-thread bibles.
- **Manuscript-health dashboard** — a one-screen overview of the open findings,
  now carrying a `kind` field so they group by category (continuity,
  consistency, style, and the rest).
- **On-device embedding index for grounded Ask** — an on-device semantic index
  retrieves the most relevant chapters for an "ask the manuscript" question, so
  grounded Q&A cites the right passages without a cloud round-trip.
- **Export the findings list + re-check all open findings** — write the current
  findings to a file, and re-run every open finding in one pass.
- **Bible-entry provenance line** — each AI-generated bible entry carries a
  readable note of the pass and revision that produced it.
- **Local-model download progress** — downloading an on-device model shows live
  progress inside Quill's own UI instead of a silent wait.
- **Named manuscript milestones + whole-project restore/diff** — name a point in
  the project's history, then restore the whole project to it or diff against it.
- **Deadline-aware goals + completion projection** — set a target date and the
  progress report projects your finish date and the daily pace it implies.
- **Calendar / per-session writing analytics** — a month calendar heatmap of
  daily activity and per-session writing records (words, time, words-per-minute).
- **ODT manuscript import** — import an OpenDocument Text (`.odt`) manuscript
  into a new chaptered project, alongside the existing Markdown / DOCX /
  Scrivener importers.
- **First-run onboarding / quick-start card** — a dismissible card on first
  launch that points at the core keys and next steps.

### Changed

- **Save cost is now independent of project size** — a save touches only the
  chapter(s) being written, so it stays flat whether the project is one chapter
  or a series of thousands.
- **Live word count is maintained incrementally** — each edit adjusts the count
  by re-segmenting only the touched line(s) rather than recounting the whole
  document every frame, and the cold rebuild no longer materializes the whole
  document into one string.
- **Per-frame and idle allocation cleanups** — the conceal list, header/epigraph
  blocks, and other per-draw work are cached and reused across unchanged frames,
  and the idle git-status walk backs off when nothing changes.
- **A dead VCS worker surfaces its real cause** instead of a generic failure
  message.
- **Internal quality pass** — the no-panic policy holds (bare `unwrap` / `expect`
  stay `deny` in production code) and the large `app/worker.rs` was split into
  cohesive submodules to stay under the file-size budget.

### Fixed

- **Symlink-safe atomic save, a multi-process instance lock, and a read-error
  distinction** — an atomic save through a symlinked chapter now replaces the
  link's real target instead of orphaning it; an advisory `.quill/lock` stops two
  Quill processes from racing writes (a live holder opens read-only); and a hard
  read error is distinguished from an empty/missing file, so a transient failure
  no longer zero-word-caches a chapter or over-offers recovery.
- **Stale-context guards on background results** — a `git pull` that lands after
  you've navigated away or typed no longer clobbers unsaved edits; switching
  books is refused while an AI pass is in flight (so its result files under the
  right book); and quitting with an AI pass, push/pull, or model download in
  flight warns first instead of silently dropping the work.
- **Front-matter round-trip edge cases** — a duplicate key and a bare `CR` line
  ending in a front-matter block now round-trip correctly.
- **First-line paragraph indent no longer overflows the wrap column.**
- A batch of reliability and performance quick-wins from the audit.

[0.4.0]: https://github.com/CodingAnarchy/quill/releases/tag/v0.4.0

## [0.3.0] - 2026-07-03

A large release across the editor, publishing exports, AI assistance, and
project management, plus a round of reliability and internal-quality work.

### Added

- **Mouse support** — click to position the cursor and scroll with the wheel,
  alongside the existing keyboard-first bindings.
- **Corkboard** — an index-card overview of a chapter's scenes (one card per
  heading), navigable and editable: reorder scenes (heading and prose move
  together), cycle a scene's status, and write a one-line synopsis, all kept in
  front matter. A **manuscript-wide corkboard** spans every chapter of the book.
- **Outline jump-to-heading** — the `Ctrl-O` outline is navigable; pick a
  heading to jump the editor there.
- **First-line paragraph indent** — an opt-in editor display mode that indents
  the first line of each prose paragraph, matching how the designed exports look.
- **Fenced-code preview** — ` ``` ` blocks render as a set-apart, tinted box
  with the fences hidden, revealing the raw markup only when the cursor is
  inside.
- **Resume last position** on open, and **go to a chapter** by number or title
  without scrolling the browser; opt into reopening the last project on a bare
  launch with `[projects] open_last`.
- **Spell suggestions** — pick an offline correction for a flagged word
  (`z=` / `Alt-=`).
- **Continuous-view undo/redo** and Vim operators, find, and range edits now
  work across the continuous manuscript.
- **Modeless editing keys** — forward-delete, word-delete, word motion, and
  paging in the default (non-Vim) insert mode.
- **In-app series management** — create a series, add / remove / reorder books,
  and switch the active book from within Quill (`[[books]]` manifest).
- **Import preview** — a preview / mapping step before an import writes
  chapters, with a report of any footnotes, images, or tables dropped.
- **New-project structure templates** offered when creating a project.
- **Project browser** — filter, rename, and delete projects from the library.
- **Story bible export** to one clean document, plus a **Browse story bible**
  editor, a **plot-thread / arc tracker** as a fourth incremental bible, an
  **AI name generator**, a **character-relationship index**, and a **thesaurus**
  that picks and places a chosen candidate.
- **Grounded Ask** — jumpable chapter citations and a persisted session Q&A
  history; **re-check** a single finding or a plot dangling-thread scoped to its
  chapters; a **bible delta view** after a clean revise; and a **Refresh all
  bibles** command with one combined cost confirmation.
- **In-app on-ramp to enable AI** (and a plain offline **Settings** menu).
- **On-device local models** on candle 0.11 with the **Qwen3** dense family,
  memory-aware model selection, and a **Local AI models** manager to download,
  choose, and remove models.
- **Print PDF** front matter numbered in Roman with the body restarting at
  Arabic 1, a **printed Contents page**, **cover bleed** / full-bleed cover, and
  `/TrimBox` / `/BleedBox` / `/Info` on print PDFs.
- **EPUB** accessibility metadata (`schema:*`), EPUB 3 landmarks and
  `epub:type` semantics (including role-specific types), and embedded-font
  subsetting.
- **DOCX** running header, page-number field, and a TOC field.
- **New section roles** — dedication, also-by, about-the-author, colophon — and
  a per-book copyright page reprinted in a series omnibus.
- **Offline project archive & restore** to a single `.zip`, and **save reports
  to a file** (progress and analysis snapshots).
- **Per-project config** — override any global setting for a single book under a
  `[quill]` table in `book.toml`.
- **Ctrl-C to quit** (with the same unsaved-changes guard as `Ctrl-Q`).
- **Pre-commit diff / status review** before committing to version history, and
  in-app resolution of a diverged branch on pull.

### Changed

- **Justified body text with hyphenation** and widow/orphan control in the
  designed exports.
- **Smaller, correct exports** — embedded font and content streams compressed
  with FlateDecode, PDF images compressed with a low-DPI cover warning, the
  `/ToUnicode` CMap compressed, EPUB fonts subsetted, and multi-style
  (emphasis) font resolution and embedding fixed.
- **More accurate AI cost estimates**, single-sourced Claude rates from a model
  catalog, and a lazy, memoized keychain read for the API key.
- **Internal quality pass** — a curated clippy lint set promoted from warn to
  deny (including a no-panic policy: bare `unwrap`/`expect` are denied in
  production code), and large modules split to stay under the size budget.

### Fixed

- Guard `git pull` against clobbering a dirty working tree, and prune deleted
  chapters from a series' incremental bible state.
- Extend crash recovery to the continuous view, route AI-artifact and recovery
  writes through the atomic layer, and abort writes derived from a failed read.
- Harden archive restore against zip bombs and OOM, tolerate CRLF front-matter
  fences, and stop the setup wizard and notes-import from clobbering existing
  files.
- Sync the book title when renaming a project, and keep a focused outline from a
  stale, out-of-range selection.

[0.3.0]: https://github.com/CodingAnarchy/quill/releases/tag/v0.3.0

## [0.2.0] - 2026-06-29

The first version bump since the initial `0.1.0`, collecting the user-facing
features that have landed since.

### Added

- **Export to EPUB** with a `[style]` styling seam: scene-break/title/part
  ornaments, body and heading font selection, chapter-heading treatments, drop
  caps, and image ornaments.
- **Export to PDF**, including a print-ready interior for print-on-demand,
  `[style]` support, image ornaments, and full-Unicode text via embedded Type0
  fonts.
- **Export style presets** — a preset library plus a pre-export style preview.
- **Import a Word (.docx) manuscript** into a project.
- **Import a Scrivener (.scriv) project** into a project.
- **Author-defined text snippets** for fixed insertions.
- **Rename a project's folder** from within Quill.
- **Bare launch** names a new project in the projects home rather than the
  current working directory.

### Changed

- Tree-wide `rustfmt` adoption with documented conventions and a blame-ignore
  revision list.
- A round of tech-debt cleanups: de-duplicated AI pass machinery, single-source
  struct/enum/theme/config tables, shared serializers, and faster history
  persistence.

[0.2.0]: https://github.com/CodingAnarchy/quill/releases/tag/v0.2.0
