//! The commit lifecycle (#131, #704): begin a commit, the pre-commit review of
//! the changed files and their diff, and the commit itself. Child module of
//! `vcs_actions`, so these `impl App` methods keep access to `App`'s private
//! fields and reuse the parent's [`diff_lines`](super::diff_lines) colorizer.

use ratatui::style::Modifier;

use super::super::*;
use super::diff_lines;
use crate::theme;

/// The commit prompt's label when no draft was asked for.
const COMMIT_LABEL: &str = "Commit message: ";

impl App {
    /// Begin a commit (#131, #704): flush unsaved edits so the snapshot captures
    /// them, then open a pre-commit review — the changed-file list and the diff of
    /// what the commit would capture — before the message prompt, so the author
    /// never commits blind. A no-op (with a hint) if the project isn't under version
    /// control, a save fails, or there's nothing to commit.
    pub(super) fn start_commit(&mut self) {
        if !self.under_vc {
            self.message = Some("Not under version control — Ctrl-v to initialize.".into());
            return;
        }
        self.save_edit(); // commit the latest edits, not the last-saved state
        if self.edit_dirty() {
            return; // a save failed; save_edit already set the error message
        }
        match self.commit_review_lines() {
            Ok(None) => self.message = Some("Nothing to commit — working tree clean.".into()),
            Ok(Some(lines)) => self.overlay = Some(Overlay::commit_review(lines)),
            Err(e) => self.message = Some(format!("Commit review failed: {e}")),
        }
    }

    /// The pre-commit review's rows (#704): a header counting the changed files, the
    /// changed-file list, then the colorized diff of what a commit would capture
    /// (working tree vs. the last commit). `Ok(None)` when the tree is clean — there
    /// is nothing to review or commit. Reuses the existing `status` / `diff` helpers.
    pub(crate) fn commit_review_lines(&self) -> Result<Option<Vec<Line<'static>>>, String> {
        let root = &self.project.root;
        let changed = crate::vcs::status(root)?.changed;
        if changed.is_empty() {
            return Ok(None);
        }
        let dim = theme::current().dim;
        let n = changed.len();
        let header = format!(
            "{n} file{} will be committed:",
            if n == 1 { "" } else { "s" }
        );
        let mut lines = vec![Line::from(Span::styled(
            header,
            Style::default().add_modifier(Modifier::BOLD),
        ))];
        // The changed-file list, one dimmed path per row.
        for path in &changed {
            lines.push(Line::from(Span::styled(
                format!("  {}", path.display()),
                Style::default().fg(dim),
            )));
        }
        lines.push(Line::raw(""));
        // The diff of what the commit captures, colorized like the "Changes" view.
        let patch = crate::vcs::diff(root)?;
        if patch.trim().is_empty() {
            lines.push(Line::from(Span::styled(
                "(no textual diff)".to_string(),
                Style::default().fg(dim),
            )));
        } else {
            lines.extend(diff_lines(&patch));
        }
        Ok(Some(lines))
    }

    /// Proceed from the pre-commit review (#704) to the commit-message prompt. The
    /// overlay is already closed by the key handler; here we open the prompt so the
    /// confirmed commit flows through the existing message → [`App::commit`] path.
    /// With `[ai] commit_messages` on, the local model drafts the message first and
    /// the prompt opens with it when the draft lands.
    pub(crate) fn confirm_commit_review(&mut self) {
        if self.ai.commit_messages {
            self.draft_commit_message();
        } else {
            self.open_prompt(Pending::Commit, COMMIT_LABEL, "", None);
        }
    }

    /// Ask the local model for a commit message from the diff, on the AI worker.
    /// It always runs on-device: a log line isn't worth sending an unpublished
    /// book's diff off the machine. When it can't start (the worker is busy, or
    /// the local model isn't set up), the prompt opens empty and says why.
    fn draft_commit_message(&mut self) {
        if self.ai_task.is_busy() {
            self.open_undrafted_commit("another AI request is running");
            return;
        }
        let root = &self.project.root;
        let changed: Vec<String> = match crate::vcs::status(root) {
            Ok(status) => status
                .changed
                .iter()
                .map(|p| p.display().to_string())
                .collect(),
            Err(e) => return self.open_undrafted_commit(&e),
        };
        let patch = match crate::vcs::diff(root) {
            Ok(patch) => patch,
            Err(e) => return self.open_undrafted_commit(&e),
        };
        let spec = match self.local_backend_spec() {
            Ok(spec) => spec,
            Err(e) => return self.open_undrafted_commit(&e.to_string()),
        };
        let req = ai::commit_message::build_request(&changed, &patch, &self.ai.model);
        self.ai_task.spawn(move || {
            Outcome::CommitMessage(spec.build().and_then(|backend| {
                backend
                    .complete(&req)
                    .and_then(|r| ai::commit_message::parse(&r.text))
            }))
        });
        self.ai_in_flight.set(Some(ai::BackendKind::Local));
        self.message = Some("Drafting a commit message on the local model…".into());
    }

    /// Open the commit prompt with the local model's draft, or empty with the
    /// reason there's none.
    pub(crate) fn apply_commit_message(&mut self, draft: Result<String, ai::AiError>) {
        match draft {
            Ok(message) => self.open_prompt(
                Pending::Commit,
                "Commit message (drafted, edit or Enter): ",
                &message,
                None,
            ),
            Err(e) => self.open_undrafted_commit(&e.to_string()),
        }
    }

    /// The commit prompt, empty, when no draft could be made. The status bar is
    /// hidden while a prompt is open, so the label says there's no draft and the
    /// reason waits in the message for when the prompt closes.
    fn open_undrafted_commit(&mut self, why: &str) {
        self.open_prompt(Pending::Commit, "Commit message (no AI draft): ", "", None);
        self.message = Some(format!("Couldn't draft a commit message: {why}"));
    }

    /// Commit the staged project with `message` and report the result.
    pub(crate) fn commit(&mut self, message: &str) {
        self.message = Some(match crate::vcs::commit(&self.project.root, message) {
            Ok(Some(id)) => format!("Committed {id}"),
            Ok(None) => "Nothing to commit — working tree clean.".into(),
            Err(e) => format!("Commit failed: {e}"),
        });
        self.refresh_vc_status(); // the tree is clean now (or unchanged on failure)
    }
}
