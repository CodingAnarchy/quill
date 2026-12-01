//! A branch per device (#1364): the phone writes on `phone/<device>`, the desk
//! on main, and each side merges the other's line deliberately. Two working
//! copies share a bare repo standing in for the remote.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::temp_dir;
use crate::config::SyncConfig;
use crate::vcs::*;

const PHONE: &str = "Matt's iPhone";
const BRANCH: &str = "phone/matts-iphone";

struct Devices {
    remote: PathBuf,
    desk: PathBuf,
    phone: PathBuf,
}

impl Devices {
    /// A remote with a two-chapter book that keeps device branches, cloned
    /// onto the phone.
    fn new(name: &str) -> Self {
        let remote = temp_dir(&format!("{name}-remote"));
        git2::Repository::init_bare(&remote).unwrap();
        let desk = temp_dir(&format!("{name}-desk"));
        init(&desk).unwrap();
        fs::write(
            desk.join("book.toml"),
            "title = \"Book\"\n\n[quill.sync]\ndevice_branches = true\n",
        )
        .unwrap();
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

    /// The desk edits a chapter on main, commits, and syncs.
    fn desk_writes(&self, file: &str, text: &str) -> String {
        fs::write(self.desk.join(file), text).unwrap();
        commit(&self.desk, "desk edit").unwrap();
        sync(&self.desk).unwrap().summary
    }

    /// The phone edits a chapter and syncs its branch.
    fn phone_writes(&self, file: &str, text: &str) -> DeviceBranchSync {
        fs::write(self.phone.join(file), text).unwrap();
        device_sync(&self.phone, PHONE, "Edits on iPhone").unwrap()
    }

    /// The tip of `branch` on the remote.
    fn remote_tip(&self, branch: &str) -> Option<git2::Oid> {
        let remote = git2::Repository::open_bare(&self.remote).unwrap();
        let tip = remote.refname_to_id(&format!("refs/heads/{branch}"));
        tip.ok()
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

#[test]
fn a_device_name_becomes_its_branch() {
    assert_eq!(device_branch("Matt's iPhone"), "phone/matts-iphone");
    assert_eq!(
        device_branch("Matt\u{2019}s iPad Pro (13-inch)"),
        "phone/matts-ipad-pro-13-inch"
    );
    assert_eq!(device_branch("  "), "phone/phone");
}

#[test]
fn the_setting_is_read_from_the_book() {
    let d = Devices::new("device-setting");
    assert!(SyncConfig::for_project(&d.desk).device_branches);
    let plain = temp_dir("device-setting-plain");
    fs::write(plain.join("book.toml"), "title = \"Book\"\n").unwrap();
    assert!(!SyncConfig::for_project(&plain).device_branches);
    fs::remove_dir_all(plain).ok();
}

#[test]
fn the_phones_edits_go_to_its_own_branch_not_main() {
    let d = Devices::new("device-own-branch");
    let main_before = d.remote_tip("master");

    let out = d.phone_writes("one.md", "One, from the phone.\n");
    assert_eq!(out.branch, BRANCH);
    assert!(!out.unsent, "{out:?}");
    assert_eq!(current_branch(&d.phone).unwrap(), BRANCH);
    assert!(d.remote_tip(BRANCH).is_some(), "the branch went out");
    assert_eq!(d.remote_tip("master"), main_before, "main is untouched");

    // The desk's sync lists the branch and says it has work main doesn't,
    // but main on the desk keeps its own text.
    let summary = d.desk_writes("two.md", "Two, from the desk.\n");
    assert!(summary.contains(BRANCH), "{summary}");
    assert_eq!(read(&d.desk, "one.md"), "One.\n");
    assert!(list_branches(&d.desk)
        .unwrap()
        .contains(&BRANCH.to_string()));
}

#[test]
fn the_phones_edits_reach_main_when_the_desk_merges_them() {
    let d = Devices::new("device-desk-merges");
    d.phone_writes("one.md", "One, from the phone.\n");
    sync(&d.desk).unwrap();

    let MergeOutcome::Clean { .. } = merge_branch(&d.desk, "master", BRANCH).unwrap() else {
        panic!("nothing clashes");
    };
    assert_eq!(read(&d.desk, "one.md"), "One, from the phone.\n");
    sync(&d.desk).unwrap();

    // The phone hears main moved on, and bringing it in changes nothing it
    // doesn't already have.
    let out = device_sync(&d.phone, PHONE, "Edits on iPhone").unwrap();
    assert!(out.main_ahead > 0, "{out:?}");
    assert!(matches!(
        merge_main(&d.phone).unwrap(),
        MainMerge::Merged { .. }
    ));
    assert_eq!(read(&d.phone, "one.md"), "One, from the phone.\n");
}

#[test]
fn the_desks_edits_reach_the_phone_when_it_brings_main_in() {
    let d = Devices::new("device-phone-merges");
    d.phone_writes("one.md", "One, from the phone.\n");
    d.desk_writes("two.md", "Two, from the desk.\n");

    // Syncing alone doesn't bring main in.
    let out = device_sync(&d.phone, PHONE, "Edits on iPhone").unwrap();
    assert_eq!(out.main_ahead, 1, "{out:?}");
    assert!(out.summary.contains("Main has edits"), "{}", out.summary);
    assert_eq!(read(&d.phone, "two.md"), "Two.\n");

    let merged = merge_main(&d.phone).unwrap();
    assert!(
        matches!(merged, MainMerge::Merged { unsent: false, .. }),
        "{merged:?}"
    );
    assert_eq!(read(&d.phone, "two.md"), "Two, from the desk.\n");
    assert_eq!(read(&d.phone, "one.md"), "One, from the phone.\n");
    assert_eq!(current_branch(&d.phone).unwrap(), BRANCH);
    assert_eq!(merge_main(&d.phone).unwrap(), MainMerge::UpToDate);
}

#[test]
fn a_clash_waits_for_the_desk_and_then_merges_cleanly() {
    let d = Devices::new("device-clash");
    d.phone_writes("one.md", "One, the phone's way.\n");
    d.desk_writes("one.md", "One, the desk's way.\n");

    // The phone won't resolve it: nothing changes there.
    let clash = merge_main(&d.phone).unwrap();
    assert_eq!(
        clash,
        MainMerge::Clashes {
            chapters: vec!["one.md".to_string()]
        }
    );
    assert_eq!(read(&d.phone, "one.md"), "One, the phone's way.\n");
    assert_eq!(status(&d.phone).unwrap().count(), 0);

    // The desk merges the phone's branch with the resolver, and syncs.
    let MergeOutcome::Conflicts { .. } = merge_branch(&d.desk, "master", BRANCH).unwrap() else {
        panic!("the clash must reach the resolver");
    };
    let mut resolved = BTreeMap::new();
    resolved.insert("one.md".to_string(), "One, both ways.\n".to_string());
    finalize_branch_merge(&d.desk, "master", BRANCH, &resolved).unwrap();
    sync(&d.desk).unwrap();

    // Now the phone's merge of main is clean.
    assert!(matches!(
        merge_main(&d.phone).unwrap(),
        MainMerge::Merged { .. }
    ));
    assert_eq!(read(&d.phone, "one.md"), "One, both ways.\n");
}

#[test]
fn the_desk_follows_the_phones_branch_as_it_moves() {
    let d = Devices::new("device-follow");
    d.phone_writes("one.md", "First.\n");
    sync(&d.desk).unwrap();
    d.phone_writes("one.md", "Second.\n");

    let summary = sync(&d.desk).unwrap().summary;
    assert!(summary.contains(BRANCH), "{summary}");
    let repo = git2::Repository::open(&d.desk).unwrap();
    let local = repo.refname_to_id(&format!("refs/heads/{BRANCH}")).unwrap();
    assert_eq!(
        Some(local),
        d.remote_tip(BRANCH),
        "the desk's copy moved on"
    );
}
