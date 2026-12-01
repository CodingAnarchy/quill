//! A branch per device (#1364). With `[quill.sync] device_branches` on, a
//! phone keeps its edits on its own long-lived branch, `phone/<device>`, until
//! the author merges them, rather than syncing straight into main. The laptop
//! writes on main.
//!
//! The merge flow mirrors itself. On the laptop, Sync sends main and keeps its
//! copy of each device branch current, and the author merges a device branch
//! into main from Drafts, through the conflict resolver. On the phone,
//! [`device_sync`] sends the device branch and reports how far main has moved
//! on, and [`merge_main`] brings main in when the author asks. That merge
//! completes on the phone when no chapter clashes; when one does, nothing
//! changes here, and merging the device branch on the laptop settles it, after
//! which the phone's merge of main is clean.

use std::path::Path;

use crate::vcs::local::{checkout_branch, commit, merge_branch, open_repo, MergeOutcome};

use super::divert::PHONE_DRAFT_PREFIX;
use super::origin::{fetch_spec, origin};
use super::sync::{send, Sending};
use super::{classify, credentials_for, current_branch, push_branch};

/// Where a repository records which branch is main, the first time its device
/// moves onto its own branch.
const MAIN_BRANCH_KEY: &str = "quill.mainBranch";

/// The branch a device named `device` writes on: `phone/` and the name in
/// lowercase, with runs of anything but letters and digits made one `-`. A
/// name with nothing usable in it becomes `phone/phone`.
pub fn device_branch(device: &str) -> String {
    let mut slug = String::new();
    for c in device.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if c != '\'' && c != '\u{2019}' && !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    format!(
        "{PHONE_DRAFT_PREFIX}{}",
        if slug.is_empty() { "phone" } else { slug }
    )
}

/// What a device sync did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceBranchSync {
    /// The device's branch.
    pub branch: String,
    /// What to tell the author.
    pub summary: String,
    /// Whether files on disk changed, so open chapters must reload.
    pub reload: bool,
    /// Whether this device's commits couldn't be sent; they go out next time.
    pub unsent: bool,
    /// How many of main's commits the device branch doesn't have yet.
    pub main_ahead: usize,
}

/// Commit this device's work (as `message`), move onto its own branch (made
/// from the current state the first time), and sync that branch with the
/// remote: take what another copy of it pushed when that's a fast-forward,
/// send this device's commits, and report how many of main's commits the
/// branch doesn't have. Main itself is never merged in here; that's
/// [`merge_main`], when the author asks.
pub fn device_sync(root: &Path, device: &str, message: &str) -> Result<DeviceBranchSync, String> {
    commit(root, message)?;
    let repo = open_repo(root)?;
    let main = main_branch(&repo)?;
    let branch = device_branch(device);
    let mut reload = false;
    if current_branch(&repo)? != branch {
        if repo.find_branch(&branch, git2::BranchType::Local).is_err() {
            let head = repo
                .head()
                .and_then(|h| h.peel_to_commit())
                .map_err(|e| e.to_string())?;
            repo.branch(&branch, &head, false)
                .map_err(|e| format!("create {branch}: {e}"))?;
        } else {
            reload = true;
        }
        checkout_branch(root, &branch)?;
    }

    fetch(&repo, &main)?;
    let head = head_id(&repo)?;
    let remote_tip = tracking(&repo, &branch);
    if let Some(tip) = remote_tip {
        if tip != head && repo.graph_descendant_of(tip, head).unwrap_or(false) {
            // Another copy of this branch moved ahead (a reinstall, say): take it.
            move_branch(&repo, &branch, tip, "sync: fast-forward")?;
            reload = true;
        } else if tip != head && !repo.graph_descendant_of(head, tip).unwrap_or(false) {
            return Err(format!(
                "This device's branch {branch} also changed somewhere else, so it can't \
                 be sent as it is. Give this device its own name, or merge {branch} on the \
                 laptop first."
            ));
        }
    }
    // A branch the remote doesn't have yet goes out whole.
    let sent = remote_tip.map_or_else(
        || match push_branch(&repo, &branch) {
            Ok(()) => Sending::Sent,
            Err(e) => Sending::Failed(e),
        },
        |tip| send(&repo, tip),
    );

    let main_ahead = match tracking(&repo, &main) {
        Some(main_tip) => {
            let local_main = format!("refs/heads/{main}");
            repo.reference(
                &local_main,
                main_tip,
                true,
                "sync: follow the remote's main",
            )
            .map_err(|e| e.to_string())?;
            repo.graph_ahead_behind(main_tip, head_id(&repo)?)
                .map_err(|e| e.to_string())?
                .0
        }
        None => 0,
    };
    Ok(DeviceBranchSync {
        summary: summary(&sent, main_ahead),
        unsent: matches!(sent, Sending::Failed(_)),
        branch,
        reload,
        main_ahead,
    })
}

/// What bringing main into a device branch did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MainMerge {
    /// The device branch already had everything on main.
    UpToDate,
    /// Main's edits are in; the merge went out unless `unsent`.
    Merged { summary: String, unsent: bool },
    /// These chapters changed on both, so nothing was merged here. Merging the
    /// device branch into main on the laptop settles them.
    Clashes { chapters: Vec<String> },
}

/// Bring main's edits into this device's branch (#1364), the phone's side of
/// the merge flow. A clean merge lands as a commit with both lines as parents
/// and is sent. When a chapter changed on both, nothing changes here: the
/// phone never resolves a clash itself, and the laptop's merge of this branch
/// into main settles it, after which this merge is clean.
pub fn merge_main(root: &Path) -> Result<MainMerge, String> {
    let repo = open_repo(root)?;
    let branch = current_branch(&repo)?;
    if !branch.starts_with(PHONE_DRAFT_PREFIX) {
        return Err(format!(
            "This device is writing on {branch}, not its own branch; sync first."
        ));
    }
    let main = main_branch(&repo)?;
    fetch(&repo, &main)?;
    let Some(main_tip) = tracking(&repo, &main) else {
        return Ok(MainMerge::UpToDate);
    };
    repo.reference(
        &format!("refs/heads/{main}"),
        main_tip,
        true,
        "sync: follow the remote's main",
    )
    .map_err(|e| e.to_string())?;
    let head = head_id(&repo)?;
    if head == main_tip || repo.graph_descendant_of(head, main_tip).unwrap_or(false) {
        return Ok(MainMerge::UpToDate);
    }
    match merge_branch(root, &branch, &main)? {
        MergeOutcome::Conflicts { conflicts } => Ok(MainMerge::Clashes {
            chapters: conflicts.into_iter().map(|c| c.path).collect(),
        }),
        MergeOutcome::Clean { .. } => {
            let (summary, unsent) = match push_branch(&repo, &branch) {
                Ok(()) => (
                    "Brought in main's edits and sent the merge.".to_string(),
                    false,
                ),
                Err(why) => (
                    format!(
                        "Brought in main's edits. The merge is saved here but wasn't sent \
                         ({why}); it goes out on the next sync."
                    ),
                    true,
                ),
            };
            Ok(MainMerge::Merged { summary, unsent })
        }
    }
}

/// The branch this repository treats as main: the one recorded the first time
/// its device moved onto its own branch, or else the current branch, recorded
/// now. A repository already on a device branch with nothing recorded falls
/// back to `main` or `master`, whichever the remote has.
fn main_branch(repo: &git2::Repository) -> Result<String, String> {
    let mut config = repo.config().map_err(|e| e.to_string())?;
    if let Ok(name) = config.get_string(MAIN_BRANCH_KEY) {
        return Ok(name);
    }
    let current = current_branch(repo)?;
    let main = if current.starts_with(PHONE_DRAFT_PREFIX) {
        ["main", "master"]
            .into_iter()
            .find(|name| tracking(repo, name).is_some())
            .unwrap_or("master")
            .to_string()
    } else {
        current
    };
    config
        .set_str(MAIN_BRANCH_KEY, &main)
        .map_err(|e| e.to_string())?;
    Ok(main)
}

/// Fetch main and every `phone/` branch from `origin`, so the tracking refs
/// show where main and each device branch stand.
fn fetch(repo: &git2::Repository, main: &str) -> Result<(), String> {
    let mut remote = origin(repo)?;
    let mut cbs = git2::RemoteCallbacks::new();
    cbs.credentials(credentials_for(Some(repo)));
    let mut opts = git2::FetchOptions::new();
    opts.remote_callbacks(cbs);
    let phones =
        format!("+refs/heads/{PHONE_DRAFT_PREFIX}*:refs/remotes/origin/{PHONE_DRAFT_PREFIX}*");
    remote
        .fetch(&[&fetch_spec(main), &phones], Some(&mut opts), None)
        .map_err(|e| classify(&e).message())
}

/// Where the remote's copy of `branch` stood at the last fetch.
fn tracking(repo: &git2::Repository, branch: &str) -> Option<git2::Oid> {
    repo.refname_to_id(&format!("refs/remotes/origin/{branch}"))
        .ok()
}

fn head_id(repo: &git2::Repository) -> Result<git2::Oid, String> {
    repo.head()
        .and_then(|h| h.peel_to_commit())
        .map(|c| c.id())
        .map_err(|e| e.to_string())
}

/// Point the checked-out `branch` at `to` and bring the working tree along.
fn move_branch(
    repo: &git2::Repository,
    branch: &str,
    to: git2::Oid,
    why: &str,
) -> Result<(), String> {
    repo.find_reference(&format!("refs/heads/{branch}"))
        .and_then(|mut r| r.set_target(to, why).map(|_| ()))
        .map_err(|e| e.to_string())?;
    repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .map_err(|e| e.to_string())
}

/// The sentence for a device sync: what the send did, then whether main has
/// edits the device branch doesn't.
fn summary(sent: &Sending, main_ahead: usize) -> String {
    let sent = match sent {
        Sending::Sent => Some("Sent your edits to this device's branch.".to_string()),
        Sending::Nothing => None,
        Sending::Failed(why) => Some(format!(
            "Your edits are saved here but weren't sent ({why}); they go out on the next sync."
        )),
    };
    let main = (main_ahead > 0)
        .then_some("Main has edits this device doesn't; bring them in when you're ready.");
    match (sent, main) {
        (Some(sent), Some(main)) => format!("{sent} {main}"),
        (Some(sent), None) => sent,
        (None, Some(main)) => main.to_string(),
        (None, None) => "Already in sync.".to_string(),
    }
}
