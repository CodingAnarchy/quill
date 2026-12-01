//! Getting a project onto the phone and keeping it current (#1231): clone it
//! from the author's HTTPS remote, then pull the desktop's pushes. The access
//! token comes from the iOS Keychain through [`set_git_token`] and stays in
//! memory; nothing here writes it to disk.

use std::path::Path;
use std::sync::Arc;

use quill_core::config::SyncConfig;
use quill_core::vcs;

use crate::{QuillError, QuillProject};

/// Use `token` (a personal access token) for HTTPS remotes, or clear it.
#[uniffi::export]
pub fn set_git_token(token: Option<String>) {
    vcs::set_token(token);
}

/// The folder a clone of `url` lands in, inside `projects_dir`.
#[uniffi::export]
pub fn clone_destination(url: &str, projects_dir: &str) -> String {
    Path::new(projects_dir)
        .join(vcs::folder_name(url))
        .to_string_lossy()
        .into_owned()
}

/// Clone the project at `url` into `projects_dir` and return its folder. On
/// any failure nothing is left behind, and the message says what to fix.
#[uniffi::export]
pub fn clone_project(url: &str, projects_dir: &str) -> Result<String, QuillError> {
    let url = url.trim();
    if !url.starts_with("https://") {
        return Err(QuillError::Remote {
            message: "Enter the repository's HTTPS address (it starts with https://).".into(),
        });
    }
    let dest = clone_destination(url, projects_dir);
    vcs::clone(url, Path::new(&dest)).map_err(|message| QuillError::Remote { message })?;
    Ok(dest)
}

/// What a sync did, for the app to tell the author.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SyncReport {
    /// The sentence to show.
    pub message: String,
    /// The draft this phone's conflicting work was parked on, if it was.
    pub draft: Option<String>,
    /// Whether chapters on disk changed, so an open chapter must reload.
    pub reload: bool,
    /// Whether this phone's edits are still waiting to go out: the remote's
    /// came in, but the push failed. They go out on the next sync.
    pub unsent: bool,
    /// In a book that keeps a branch per device (#1364), how many of main's
    /// commits this phone's branch doesn't have yet; 0 otherwise.
    pub main_waiting: u32,
}

/// What bringing main into this phone's branch did (#1364).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MainMergeReport {
    /// The sentence to show.
    pub message: String,
    /// Whether chapters on disk changed, so an open chapter must reload.
    pub reload: bool,
    /// Whether the merge couldn't be sent yet; it goes out on the next sync.
    pub unsent: bool,
    /// The chapters that changed on both, when nothing could be merged here.
    pub clashes: Vec<String>,
}

#[uniffi::export]
impl QuillProject {
    /// Sync with the remote (#1233): commit this phone's edits (as
    /// `commit_message`, which names the device), merge the remote's, and
    /// push. When a chapter changed on both sides, this phone's work goes to a
    /// `phone/<date>` draft for the desktop to merge; the phone keeps its other
    /// edits and shows the remote's version of the contested chapters.
    ///
    /// A book that keeps a branch per device (#1364) syncs `device`'s own
    /// branch instead, and never merges main in here; that's [`merge_main`].
    ///
    /// The project is reopened after, so cached counts are current. The
    /// caller saves any open chapter first.
    ///
    /// [`merge_main`]: QuillProject::merge_main
    pub fn sync(
        self: Arc<Self>,
        commit_message: &str,
        device: &str,
    ) -> Result<SyncReport, QuillError> {
        let root = self.lock().get()?.root.clone();
        if SyncConfig::for_project(&root).device_branches {
            let out = vcs::device_sync(&root, device, commit_message)
                .map_err(|message| QuillError::Remote { message })?;
            self.reopen()?;
            return Ok(SyncReport {
                message: out.summary,
                draft: None,
                reload: out.reload,
                unsent: out.unsent,
                main_waiting: u32::try_from(out.main_ahead).unwrap_or(u32::MAX),
            });
        }
        let outcome = vcs::sync_or_divert(&root, commit_message)
            .map_err(|message| QuillError::Remote { message })?;
        self.reopen()?;
        Ok(match outcome {
            vcs::DeviceSync::Synced {
                summary,
                reload,
                unsent,
            } => SyncReport {
                message: summary,
                draft: None,
                reload,
                unsent,
                main_waiting: 0,
            },
            vcs::DeviceSync::Diverted {
                draft,
                conflicts,
                kept,
                unsent,
            } => SyncReport {
                message: diverted_message(&draft, &conflicts, &kept),
                draft: Some(draft),
                reload: true,
                unsent,
                main_waiting: 0,
            },
        })
    }

    /// Whether this book keeps a branch per device (#1364), so the phone
    /// offers to bring main's edits in.
    pub fn device_branches(&self) -> Result<bool, QuillError> {
        Ok(SyncConfig::for_project(&self.lock().get()?.root).device_branches)
    }

    /// Bring main's edits into this phone's branch (#1364), when the author
    /// asks. A clean merge lands and is sent. When a chapter changed on both,
    /// nothing changes here and the message says to merge this phone's branch
    /// on the desktop first. The project is reopened after a merge.
    pub fn merge_main(self: Arc<Self>) -> Result<MainMergeReport, QuillError> {
        let root = self.lock().get()?.root.clone();
        let out = vcs::merge_main(&root).map_err(|message| QuillError::Remote { message })?;
        Ok(match out {
            vcs::MainMerge::UpToDate => MainMergeReport {
                message: "This phone already has everything on main.".to_string(),
                reload: false,
                unsent: false,
                clashes: Vec::new(),
            },
            vcs::MainMerge::Merged { summary, unsent } => {
                self.reopen()?;
                MainMergeReport {
                    message: summary,
                    reload: true,
                    unsent,
                    clashes: Vec::new(),
                }
            }
            vcs::MainMerge::Clashes { chapters } => MainMergeReport {
                message: format!(
                    "{} changed here and on main, so nothing was merged. Merge this phone's \
                     branch on the desktop first; then bring main in again.",
                    chapters.join(", ")
                ),
                reload: false,
                unsent: false,
                clashes: chapters,
            },
        })
    }

    /// The `origin` this project syncs with, if it has one.
    pub fn remote_url(&self) -> Result<Option<String>, QuillError> {
        Ok(vcs::remote_url(&self.lock().get()?.root))
    }

    /// Pull the remote's changes, then reopen the project so its chapter list
    /// and word counts reflect them. Returns a message for the author.
    pub fn pull(self: Arc<Self>) -> Result<String, QuillError> {
        let root = self.lock().get()?.root.clone();
        let message = vcs::pull(&root).map_err(|message| QuillError::Remote { message })?;
        self.reopen()?;
        Ok(message)
    }
}

#[cfg(test)]
mod tests;

/// What to tell the author when some chapters conflicted: which ones, where
/// their versions went, and that the rest of their edits stayed.
fn diverted_message(draft: &str, conflicts: &[String], kept: &[String]) -> String {
    let mut message = format!(
        "{} changed here and on the remote. Your version is saved on the draft \
         \u{201c}{draft}\u{201d} for the desktop to merge; this phone shows the remote's for now.",
        conflicts.join(", ")
    );
    if !kept.is_empty() {
        message.push_str(" Your other edits stay here.");
    }
    message
}
