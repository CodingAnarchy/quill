//! Commit messages drafted from the diff on the local model, with `[ai]
//! commit_messages` on. Hermetic: the draft is applied the way the worker
//! delivers it, so no test loads or downloads a model.

use super::*;

/// The open prompt's label and text.
fn prompt(app: &App) -> (String, String) {
    match &app.mode {
        Mode::Prompt(p) => (p.label.clone(), p.input.clone()),
        _ => panic!("expected the commit prompt to be open"),
    }
}

/// A project with a history and an unsaved change to commit, the review open.
fn reviewing(tag: &str) -> (App, impl Drop) {
    let (mut app, dir) = two_chapter_app(tag);
    git_menu(&mut app, 0); // Initialize
    commit_via_menu(&mut app, "base");
    type_str(&mut app, "The night was long.");
    app.on_key(ctrl('s'));
    git_menu(&mut app, 0); // Commit → the pre-commit review
    assert!(app.overlay.is_some(), "the review opens");
    (app, dir)
}

/// Confirming the review closes it; the draft lands on a later poll.
fn draft_lands(app: &mut App, draft: Result<String, ai::AiError>) {
    app.overlay = None;
    app.apply_commit_message(draft);
}

#[test]
fn a_drafted_message_prefills_the_prompt_and_commits_as_accepted() {
    let (mut app, _dir) = reviewing("vcs-ai-draft");
    draft_lands(&mut app, Ok("Add a line to chapter one".into()));
    let (label, text) = prompt(&app);
    assert!(label.contains("drafted"), "{label}");
    assert_eq!(text, "Add a line to chapter one");

    // Enter accepts it as written.
    app.on_key(key(KeyCode::Enter));
    assert!(
        app.message
            .as_deref()
            .unwrap_or("")
            .starts_with("Committed"),
        "{:?}",
        app.message
    );
    let log = crate::vcs::log(&app.project.root, 1).expect("a log");
    assert_eq!(log[0].summary, "Add a line to chapter one");
}

#[test]
fn the_author_can_edit_the_draft_before_committing() {
    let (mut app, _dir) = reviewing("vcs-ai-edit");
    draft_lands(&mut app, Ok("Add a line".into()));
    type_str(&mut app, " at the end");
    app.on_key(key(KeyCode::Enter));
    let log = crate::vcs::log(&app.project.root, 1).expect("a log");
    assert_eq!(log[0].summary, "Add a line at the end");
}

#[test]
fn a_failed_draft_opens_an_empty_prompt_and_keeps_the_reason() {
    let (mut app, _dir) = reviewing("vcs-ai-fail");
    draft_lands(&mut app, Err(ai::AiError::NotConfigured("no model".into())));
    let (label, text) = prompt(&app);
    assert!(label.contains("no AI draft"), "{label}");
    assert!(text.is_empty());
    assert!(
        app.message.as_deref().unwrap_or("").contains("no model"),
        "{:?}",
        app.message
    );
}

#[test]
fn with_the_setting_off_the_prompt_opens_empty_with_no_request() {
    let (mut app, _dir) = reviewing("vcs-ai-off");
    app.ai.enabled = true;
    app.ai.commit_messages = false;
    app.on_key(key(KeyCode::Enter)); // confirm the review
    let (label, text) = prompt(&app);
    assert_eq!((label.as_str(), text.as_str()), ("Commit message: ", ""));
    assert!(!app.ai_busy(), "no AI request was started");
}

/// In a build without the local model, turning the mode on still lets the
/// author commit: the prompt opens empty and says why there's no draft. (With
/// the `local` feature this would start a real model load, so it only runs in
/// the default build.)
#[cfg(not(feature = "local"))]
#[test]
fn without_a_local_model_the_prompt_opens_empty_and_says_why() {
    let (mut app, _dir) = reviewing("vcs-ai-nolocal");
    app.ai.enabled = true;
    app.ai.commit_messages = true;
    app.on_key(key(KeyCode::Enter)); // confirm the review
    let (label, text) = prompt(&app);
    assert!(label.contains("no AI draft"), "{label}");
    assert!(text.is_empty());
    assert!(!app.ai_busy(), "nothing was sent to a worker");
    assert!(
        app.message
            .as_deref()
            .unwrap_or("")
            .starts_with("Couldn't draft a commit message"),
        "{:?}",
        app.message
    );
}

#[test]
fn with_ai_off_the_mode_never_reaches_a_model() {
    let (mut app, _dir) = reviewing("vcs-ai-disabled");
    app.ai.enabled = false;
    app.ai.commit_messages = true;
    app.on_key(key(KeyCode::Enter));
    let (label, _) = prompt(&app);
    assert!(label.contains("no AI draft"), "{label}");
    assert!(!app.ai_busy());
    assert!(
        app.message.as_deref().unwrap_or("").contains("AI is off"),
        "{:?}",
        app.message
    );
}
