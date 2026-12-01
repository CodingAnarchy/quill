//! Phone-style sync (#1233): commit, sync, and push, or park conflicting work
//! on a `phone/<date>` draft for the desktop to merge. Two working copies (the
//! desk and the phone) share a bare repo standing in for the remote.

use std::fs;
use std::path::{Path, PathBuf};

use super::temp_dir;
use crate::vcs::*;

struct Devices {
    remote: PathBuf,
    desk: PathBuf,
    phone: PathBuf,
}

impl Devices {
    /// A remote with a two-chapter project, cloned onto the phone.
    fn new(name: &str) -> Self {
        let remote = temp_dir(&format!("{name}-remote"));
        git2::Repository::init_bare(&remote).unwrap();
        let desk = temp_dir(&format!("{name}-desk"));
        init(&desk).unwrap();
        fs::write(desk.join("book.toml"), "title = \"Book\"\n").unwrap();
        fs::write(desk.join("one.md"), "One.\n").unwrap();
        fs::write(desk.join("two.md"), "Two.\n").unwrap();
        commit(&desk, "start").unwrap();
        set_remote(&desk, remote.to_str().unwrap()).unwrap();
        push(&desk).unwrap();
        let phone = temp_dir(&format!("{name}-phone")).join("book");
        clone(remote.to_str().unwrap(), &phone).unwrap();
        Self {
            remote,
            desk,
            phone,
        }
    }

    fn desk_writes(&self, file: &str, text: &str) {
        self.desk_commits(file, text);
        push(&self.desk).unwrap();
    }

    /// An edit committed on the desk and not pushed: what the desk's Sync
    /// has to send.
    fn desk_commits(&self, file: &str, text: &str) {
        fs::write(self.desk.join(file), text).unwrap();
        commit(&self.desk, "desk edit").unwrap();
    }
}

impl Drop for Devices {
    fn drop(&mut self) {
        for d in [&self.remote, &self.desk, self.phone.parent().unwrap()] {
            fs::remove_dir_all(d).ok();
        }
    }
}

fn read(dir: &Path, file: &str) -> String {
    fs::read_to_string(dir.join(file)).unwrap()
}

fn phone_sync(d: &Devices) -> DeviceSync {
    sync_or_divert(&d.phone, "Edits on iPhone").unwrap()
}

#[test]
fn edits_to_different_chapters_merge_both_ways() {
    let d = Devices::new("divert-clean");
    d.desk_writes("one.md", "One, from the desk.\n");
    fs::write(d.phone.join("two.md"), "Two, from the phone.\n").unwrap();

    let out = phone_sync(&d);
    assert!(
        matches!(out, DeviceSync::Synced { reload: true, .. }),
        "{out:?}"
    );
    assert_eq!(read(&d.phone, "one.md"), "One, from the desk.\n");
    assert_eq!(read(&d.phone, "two.md"), "Two, from the phone.\n");

    // The desk's next sync brings in the phone's chapter.
    sync(&d.desk).unwrap();
    assert_eq!(read(&d.desk, "two.md"), "Two, from the phone.\n");
    // The phone's commit says where it came from.
    let messages: Vec<String> = log(&d.desk, 10)
        .unwrap()
        .into_iter()
        .map(|c| c.summary)
        .collect();
    assert!(
        messages.iter().any(|m| m.contains("on iPhone")),
        "{messages:?}"
    );
}

#[test]
fn a_conflict_parks_the_phones_work_on_a_draft() {
    let d = Devices::new("divert-conflict");
    d.desk_writes("one.md", "One, the desk's way.\n");
    fs::write(d.phone.join("one.md"), "One, the phone's way.\n").unwrap();

    let out = phone_sync(&d);
    let DeviceSync::Diverted { draft, .. } = out else {
        panic!("expected a diversion, got {out:?}");
    };
    assert!(draft.starts_with("phone/"), "{draft}");
    // The phone is back on the remote's text, with nothing uncommitted.
    assert_eq!(read(&d.phone, "one.md"), "One, the desk's way.\n");
    assert_eq!(current_branch(&d.phone).unwrap(), "master");
    // The phone's version is on the draft, on the remote.
    let remote = git2::Repository::open_bare(&d.remote).unwrap();
    let parked = remote
        .find_branch(&draft, git2::BranchType::Local)
        .unwrap()
        .get()
        .peel_to_tree()
        .unwrap();
    let blob = parked
        .get_path(Path::new("one.md"))
        .unwrap()
        .to_object(&remote)
        .unwrap();
    assert_eq!(
        blob.as_blob().unwrap().content(),
        b"One, the phone's way.\n"
    );

    // The desk's sync lists the draft (and says so), and merging it surfaces
    // the conflict for the resolver instead of picking a side.
    let desk = sync(&d.desk).unwrap();
    assert!(desk.summary.contains(&draft), "{}", desk.summary);
    assert!(list_branches(&d.desk).unwrap().contains(&draft));
    match merge_branch(&d.desk, "master", &draft).unwrap() {
        MergeOutcome::Conflicts { conflicts } => {
            assert_eq!(conflicts[0].path, "one.md");
            assert_eq!(conflicts[0].remote, "One, the phone's way.\n");
        }
        MergeOutcome::Clean { .. } => panic!("the conflict must reach the resolver"),
    }
}

#[test]
fn a_second_conflict_the_same_day_gets_its_own_draft() {
    let d = Devices::new("divert-twice");
    for n in 1..=2 {
        d.desk_writes("one.md", &format!("Desk {n}.\n"));
        fs::write(d.phone.join("one.md"), format!("Phone {n}.\n")).unwrap();
        phone_sync(&d);
    }
    let drafts: Vec<String> = list_branches(&d.phone)
        .unwrap()
        .into_iter()
        .filter(|b| b.starts_with("phone/"))
        .collect();
    assert_eq!(drafts.len(), 2, "{drafts:?}");
    assert!(drafts[1].ends_with("-2"), "{drafts:?}");
}

#[test]
fn offline_work_is_kept_and_goes_out_next_time() {
    let d = Devices::new("divert-offline");
    fs::write(d.phone.join("two.md"), "Written on the train.\n").unwrap();

    // The remote is unreachable: the sync fails, but the edit is committed.
    let away = d.remote.with_extension("away");
    fs::rename(&d.remote, &away).unwrap();
    assert!(sync_or_divert(&d.phone, "Edits on iPhone").is_err());
    assert_eq!(status(&d.phone).unwrap().count(), 0, "committed, not lost");

    fs::rename(&away, &d.remote).unwrap();
    let out = phone_sync(&d);
    assert!(matches!(out, DeviceSync::Synced { .. }), "{out:?}");
    sync(&d.desk).unwrap();
    assert_eq!(read(&d.desk, "two.md"), "Written on the train.\n");
}

#[test]
fn after_the_desk_merges_the_draft_the_phone_gets_the_merged_text() {
    let d = Devices::new("divert-resolved");
    d.desk_writes("one.md", "Desk.\n");
    fs::write(d.phone.join("one.md"), "Phone.\n").unwrap();
    let DeviceSync::Diverted { draft, .. } = phone_sync(&d) else {
        panic!("expected a diversion");
    };

    // The desk merges the draft by hand (the resolver's job) and pushes.
    sync(&d.desk).unwrap();
    let MergeOutcome::Conflicts { .. } = merge_branch(&d.desk, "master", &draft).unwrap() else {
        panic!("expected a conflict");
    };
    let mut resolved = std::collections::BTreeMap::new();
    resolved.insert("one.md".to_string(), "Desk, then phone.\n".to_string());
    finalize_branch_merge(&d.desk, "master", &draft, &resolved).unwrap();
    push(&d.desk).unwrap();

    let out = phone_sync(&d);
    assert!(
        matches!(out, DeviceSync::Synced { reload: true, .. }),
        "{out:?}"
    );
    assert_eq!(read(&d.phone, "one.md"), "Desk, then phone.\n");
}

#[test]
fn a_draft_name_another_device_already_pushed_is_not_reused() {
    let d = Devices::new("divert-taken");
    d.desk_writes("one.md", "Desk 1.\n");
    fs::write(d.phone.join("one.md"), "Phone 1.\n").unwrap();
    let DeviceSync::Diverted { draft: first, .. } = phone_sync(&d) else {
        panic!("expected a diversion");
    };

    // A second device, cloned fresh, has none of the first one's drafts.
    let second = d.phone.parent().unwrap().join("second");
    clone(d.remote.to_str().unwrap(), &second).unwrap();
    d.desk_writes("one.md", "Desk 2.\n");
    fs::write(second.join("one.md"), "Second device.\n").unwrap();
    let out = sync_or_divert(&second, "Edits on iPad").expect("the work is parked");
    let DeviceSync::Diverted { draft, .. } = out else {
        panic!("expected a diversion, got {out:?}");
    };
    assert_ne!(
        draft, first,
        "a new name, not the one already on the remote"
    );

    // Both drafts are on the remote, each with its own device's text.
    let remote = git2::Repository::open_bare(&d.remote).unwrap();
    for (name, text) in [(&first, "Phone 1.\n"), (&draft, "Second device.\n")] {
        let tree = remote
            .find_branch(name, git2::BranchType::Local)
            .unwrap()
            .get()
            .peel_to_tree()
            .unwrap();
        let blob = tree
            .get_path(Path::new("one.md"))
            .unwrap()
            .to_object(&remote)
            .unwrap();
        assert_eq!(blob.as_blob().unwrap().content(), text.as_bytes(), "{name}");
    }
}

#[test]
fn each_device_only_syncs_and_both_end_up_with_both_edits() {
    let d = Devices::new("divert-both-sync");
    d.desk_commits("one.md", "One, from the desk.\n");
    let desk = sync(&d.desk).unwrap();
    assert!(desk.summary.contains("Sent your edits"), "{}", desk.summary);

    fs::write(d.phone.join("two.md"), "Two, from the phone.\n").unwrap();
    phone_sync(&d);
    assert_eq!(read(&d.phone, "one.md"), "One, from the desk.\n");

    sync(&d.desk).unwrap();
    assert_eq!(read(&d.desk, "two.md"), "Two, from the phone.\n");
    assert_eq!(read(&d.desk, "one.md"), "One, from the desk.\n");
}

#[test]
fn a_conflict_the_desk_resolves_reaches_the_phone_without_a_push() {
    let d = Devices::new("divert-desk-resolves");
    fs::write(d.phone.join("one.md"), "Phone.\n").unwrap();
    phone_sync(&d);
    d.desk_commits("one.md", "Desk.\n");

    let found = sync(&d.desk).unwrap();
    assert_eq!(found.conflicts.len(), 1, "{}", found.summary);
    let mut resolved = std::collections::BTreeMap::new();
    resolved.insert("one.md".to_string(), "Desk, then phone.\n".to_string());
    let summary = finalize_sync(&d.desk, &resolved).unwrap();
    assert!(summary.contains("Sent your edits"), "{summary}");

    phone_sync(&d);
    assert_eq!(read(&d.phone, "one.md"), "Desk, then phone.\n");
}

#[test]
fn a_merge_whose_send_fails_still_reports_the_merge() {
    let d = Devices::new("divert-unsent");
    d.desk_writes("one.md", "One, from the desk.\n");
    fs::write(d.phone.join("two.md"), "Two, from the phone.\n").unwrap();

    // The remote's branch is locked: fetching works, pushing doesn't.
    let lock = d.remote.join("refs/heads/master.lock");
    fs::write(&lock, "").unwrap();
    let out = phone_sync(&d);
    let DeviceSync::Synced { reload, unsent, .. } = &out else {
        panic!("expected a sync, got {out:?}");
    };
    assert!(*reload, "what came in must reload: {out:?}");
    assert!(*unsent, "{out:?}");
    assert_eq!(read(&d.phone, "one.md"), "One, from the desk.\n");

    // Unlocked, the next sync sends what was held back.
    fs::remove_file(&lock).unwrap();
    let out = phone_sync(&d);
    assert!(
        matches!(out, DeviceSync::Synced { unsent: false, .. }),
        "{out:?}"
    );
    sync(&d.desk).unwrap();
    assert_eq!(read(&d.desk, "two.md"), "Two, from the phone.\n");
}

#[test]
fn a_conflict_keeps_the_phones_other_edits_and_parks_only_the_contest() {
    let d = Devices::new("divert-partial");
    d.desk_writes("one.md", "One, the desk's way.\n");
    fs::write(d.phone.join("one.md"), "One, the phone's way.\n").unwrap();
    fs::write(d.phone.join("two.md"), "Two, from the phone.\n").unwrap();

    let out = phone_sync(&d);
    let DeviceSync::Diverted {
        draft,
        conflicts,
        kept,
        unsent,
    } = out
    else {
        panic!("expected a diversion, got {out:?}");
    };
    assert_eq!(conflicts, ["one.md"]);
    assert_eq!(kept, ["two.md"]);
    assert!(!unsent);
    // The phone keeps writing on its own chapter two; chapter one shows the
    // desk's until the merge.
    assert_eq!(read(&d.phone, "two.md"), "Two, from the phone.\n");
    assert_eq!(read(&d.phone, "one.md"), "One, the desk's way.\n");
    assert_eq!(status(&d.phone).unwrap().count(), 0);

    // The kept edit went out: the desk's sync brings it in.
    sync(&d.desk).unwrap();
    assert_eq!(read(&d.desk, "two.md"), "Two, from the phone.\n");

    // Merging the draft brings only the contested chapter to the resolver,
    // and the result keeps the phone's chapter two.
    let MergeOutcome::Conflicts { conflicts } = merge_branch(&d.desk, "master", &draft).unwrap()
    else {
        panic!("the contested chapter must reach the resolver");
    };
    let paths: Vec<&str> = conflicts.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(paths, ["one.md"]);
    assert_eq!(conflicts[0].remote, "One, the phone's way.\n");
    let mut resolved = std::collections::BTreeMap::new();
    resolved.insert("one.md".to_string(), "One, both ways.\n".to_string());
    finalize_branch_merge(&d.desk, "master", &draft, &resolved).unwrap();
    assert_eq!(read(&d.desk, "two.md"), "Two, from the phone.\n");

    // And the phone's next sync gets the resolution.
    sync(&d.desk).unwrap();
    phone_sync(&d);
    assert_eq!(read(&d.phone, "one.md"), "One, both ways.\n");
    assert_eq!(read(&d.phone, "two.md"), "Two, from the phone.\n");
}
