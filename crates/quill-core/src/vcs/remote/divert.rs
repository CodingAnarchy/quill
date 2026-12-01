//! Sync for a device that never resolves a prose conflict (#1233): the iPhone.
//! Resolving two versions of a chapter on a small touch screen is where words
//! get lost, so the phone doesn't try. When its work conflicts with the
//! desktop's, the work goes onto a draft named for the day (`phone/2026-10-26`),
//! pushed to the remote, and the desktop merges the draft later with its
//! conflict resolver (#963). The phone keeps its edits to every chapter that
//! didn't conflict, on top of the remote's work, so writing carries on; only
//! the contested chapters show the remote's version until the merge. Every word
//! from both sides stays in history the whole time.

use crate::vcs::local::open_repo;
use std::collections::BTreeMap;
use std::path::Path;

use super::super::local::{commit, signature};
use super::merge::{adopt, collect_blobs, index_from_tree};
use super::sync::{send, sync_fetched, Sending};
use super::{current_branch, push_branch};

/// Drafts a device parked its conflicting work on start with this.
pub const PHONE_DRAFT_PREFIX: &str = "phone/";

/// What a device sync did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceSync {
    /// The remote's work is here, and this device's went out unless `unsent`.
    /// `reload` is true when files on disk changed (the remote's edits came
    /// in), so open chapters must reload. `unsent` is true when this device's
    /// commits couldn't be sent (another device pushed first, or the network
    /// dropped); they stay committed and go out on the next sync.
    Synced {
        summary: String,
        reload: bool,
        unsent: bool,
    },
    /// Some of this device's chapters conflicted with the remote's. All its
    /// work was pushed to `draft` for the desktop to merge; here, the
    /// `conflicts` show the remote's version, and the chapters in `kept` (this
    /// device's edits that didn't conflict) stay, on top of the remote's work.
    /// `unsent` is true when the kept edits couldn't be sent yet.
    Diverted {
        draft: String,
        conflicts: Vec<String>,
        kept: Vec<String>,
        unsent: bool,
    },
}

/// Commit this device's work (as `message`), then sync it with the remote:
/// merge what doesn't conflict and push, or divert to a draft when chapters
/// conflict. On any failure (no network, a rejected token) the work stays
/// committed here and goes out on the next successful sync; nothing is lost.
pub fn sync_or_divert(root: &Path, message: &str) -> Result<DeviceSync, String> {
    commit(root, message)?;
    let (outcome, fetched) = sync_fetched(root)?;
    let repo = open_repo(root)?;
    if !outcome.conflicts.is_empty() {
        let conflicts = outcome.conflicts.into_iter().map(|c| c.path).collect();
        return divert(&repo, fetched, conflicts);
    }
    // The merge has landed, so a failed send still reports a sync: the caller
    // must reload what came in, or a stale open chapter could be saved over it.
    let sent = send(&repo, fetched);
    let summary = match (&sent, outcome.reload) {
        (Sending::Sent, true) => "Synced: sent your edits and brought in the remote's.".to_string(),
        (Sending::Sent, false) => "Synced: sent your edits to the remote.".to_string(),
        (Sending::Nothing, true) => "Synced: brought in the remote's edits.".to_string(),
        (Sending::Nothing, false) => "Already in sync with the remote.".to_string(),
        (Sending::Failed(why), true) => format!(
            "Brought in the remote's edits, but yours weren't sent ({why}); they go out on \
             the next sync."
        ),
        (Sending::Failed(why), false) => format!(
            "Your edits are saved on this device but weren't sent ({why}); they go out on \
             the next sync."
        ),
    };
    Ok(DeviceSync::Synced {
        summary,
        reload: outcome.reload,
        unsent: matches!(sent, Sending::Failed(_)),
    })
}

/// Park this device's committed work on a new `phone/<date>` draft and push
/// it, then move the current branch onto the remote's commit `fetched` plus
/// this device's edits to the chapters that didn't conflict, and send that.
/// The branch only moves once the draft is safely on the remote; if the draft's
/// push fails, the draft is removed again and the work stays where it was.
fn divert(
    repo: &git2::Repository,
    fetched: git2::Oid,
    conflicts: Vec<String>,
) -> Result<DeviceSync, String> {
    let head = repo
        .head()
        .and_then(|h| h.peel_to_commit())
        .map_err(|e| e.to_string())?;
    let draft = draft_name(repo, &crate::date::iso(crate::date::today()));
    let mut created = repo
        .branch(&draft, &head, false)
        .map_err(|e| format!("create draft: {e}"))?;
    if let Err(e) = push_branch(repo, &draft) {
        let _ = created.delete();
        return Err(e);
    }

    let theirs = repo.find_commit(fetched).map_err(|e| e.to_string())?;
    let (target, kept) = keep_clean_work(repo, &head, &theirs, &draft)?;
    let branch = current_branch(repo)?;
    repo.find_reference(&format!("refs/heads/{branch}"))
        .and_then(|mut r| {
            r.set_target(target, "sync: conflicting work parked on a draft")
                .map(|_| ())
        })
        .map_err(|e| e.to_string())?;
    repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .map_err(|e| e.to_string())?;
    let unsent = matches!(send(repo, fetched), Sending::Failed(_));
    Ok(DeviceSync::Diverted {
        draft,
        conflicts,
        kept,
        unsent,
    })
}

/// The remote's commit `theirs` with this device's edits to every chapter the
/// remote didn't change since the two diverged, committed on top of it, and
/// those chapters' paths. Just `theirs` when there are none.
///
/// The new commit's only parent is `theirs`, never this device's `head`: with
/// `head` as a parent the draft would count as merged already, and the
/// desktop's merge of it would find nothing to do and drop this device's side
/// of the conflicts. As it is, the desktop's merge sees the kept chapters as
/// identical on both sides and brings only the conflicts to the resolver.
fn keep_clean_work(
    repo: &git2::Repository,
    head: &git2::Commit,
    theirs: &git2::Commit,
    draft: &str,
) -> Result<(git2::Oid, Vec<String>), String> {
    let base_tree = repo
        .merge_base(head.id(), theirs.id())
        .and_then(|base| repo.find_commit(base))
        .and_then(|c| c.tree())
        .ok();
    let their_tree = theirs.tree().map_err(|e| e.to_string())?;
    let mut base = BTreeMap::new();
    if let Some(t) = &base_tree {
        collect_blobs(t, &mut base);
    }
    let mut ours = BTreeMap::new();
    collect_blobs(&head.tree().map_err(|e| e.to_string())?, &mut ours);
    let mut remote = BTreeMap::new();
    collect_blobs(&their_tree, &mut remote);

    let mut index = index_from_tree(&their_tree)?;
    let mut kept = Vec::new();
    let mut paths: Vec<&String> = base.keys().chain(ours.keys()).collect();
    paths.sort();
    paths.dedup();
    for path in paths {
        let (b, o, t) = (base.get(path), ours.get(path), remote.get(path));
        // Changed here, untouched there: this device's edit stands.
        if o != b && t == b {
            adopt(&mut index, path, o.copied())?;
            kept.push(path.clone());
        }
    }
    if kept.is_empty() {
        return Ok((theirs.id(), kept));
    }
    let tree_id = index.write_tree_to(repo).map_err(|e| e.to_string())?;
    let tree = repo.find_tree(tree_id).map_err(|e| e.to_string())?;
    let sig = signature(repo)?;
    let message = format!(
        "{}\n\nThe chapters that conflicted are on the draft {draft}.",
        head.summary().unwrap_or("Edits")
    );
    let oid = repo
        .commit(None, &sig, &sig, &message, &tree, &[theirs])
        .map_err(|e| format!("keep edits: {e}"))?;
    Ok((oid, kept))
}

/// `phone/<day>`, or `phone/<day>-2`, `-3`… when the day already has one.
fn draft_name(repo: &git2::Repository, day: &str) -> String {
    let taken = |name: &str| repo.find_branch(name, git2::BranchType::Local).is_ok();
    let base = format!("{PHONE_DRAFT_PREFIX}{day}");
    if !taken(&base) {
        return base;
    }
    // A thousand conflicts in a day is no real day; past that, the timestamp.
    (2..1000)
        .map(|n| format!("{base}-{n}"))
        .find(|name| !taken(name))
        .unwrap_or_else(|| format!("{base}-{}", crate::date::file_stamp()))
}
