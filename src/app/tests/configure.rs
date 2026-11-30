//! Describe-to-config (#303): the AI's proposed settings are validated, the bad
//! ones reported, and nothing is staged for writing until the author confirms.

use super::*;
use crate::ai::config_gen::{ConfigChange, GeneratedConfig};
use crate::mode::Pending;
use crossterm::event::KeyCode;

fn change(key: &str, value: &str) -> ConfigChange {
    ConfigChange {
        key: key.to_string(),
        value: value.to_string(),
    }
}

#[test]
fn a_valid_proposal_stages_changes_and_opens_a_confirm() {
    let (mut app, _dir) = two_chapter_app("cfg-valid");
    let gen = GeneratedConfig {
        changes: vec![
            change("editor.vim", "true"),
            change("editor.column_width", "64"),
            change("theme.heading", "#ff8800"),
        ],
        unmapped: vec![],
    };
    app.apply_generated_config(Ok(gen));

    // Nothing applied yet — staged behind a y/N confirm.
    assert!(matches!(&app.mode, Mode::Prompt(s) if matches!(s.pending, Pending::ConfirmConfig)));
    let staged = app
        .pending_config
        .as_ref()
        .expect("changes staged for confirm");
    assert_eq!(staged.len(), 3);
    // The editor is untouched until the author confirms.
    assert!(!app.flags.vim);
    assert_eq!(app.focus_width, 72);
}

#[test]
fn invalid_values_are_rejected_and_the_rest_kept() {
    let (mut app, _dir) = two_chapter_app("cfg-mixed");
    let gen = GeneratedConfig {
        changes: vec![
            change("editor.vim", "maybe"),     // not a bool
            change("theme.heading", "banana"), // not a color
            change("theme.name", "dark"),      // valid
        ],
        unmapped: vec!["bigger font".into()],
    };
    app.apply_generated_config(Ok(gen));

    let staged = app
        .pending_config
        .as_ref()
        .expect("the one valid change is staged");
    assert_eq!(staged.len(), 1);
    assert_eq!(staged[0].0, "theme.name");
    // The confirm label surfaces what couldn't be mapped.
    let Mode::Prompt(s) = &app.mode else {
        panic!("expected a confirm prompt")
    };
    assert!(s.label.contains("couldn't map"), "{}", s.label);
    assert!(s.label.contains("bigger font"), "{}", s.label);
}

#[test]
fn nothing_mappable_reports_and_stages_nothing() {
    let (mut app, _dir) = two_chapter_app("cfg-none");
    let gen = GeneratedConfig {
        changes: vec![change("editor.vim", "perhaps")],
        unmapped: vec!["dark mode for my soul".into()],
    };
    app.apply_generated_config(Ok(gen));

    assert!(app.pending_config.is_none(), "nothing staged");
    assert!(!matches!(app.mode, Mode::Prompt(_)), "no confirm opened");
    assert!(
        app.message
            .as_deref()
            .unwrap_or("")
            .contains("couldn't map"),
        "{:?}",
        app.message
    );
}

#[test]
fn dictionary_additions_go_to_the_project_dictionary() {
    let (mut app, dir) = two_chapter_app("cfg-dict");
    app.apply_generated_config(Ok(GeneratedConfig {
        changes: vec![
            change("dictionary.add", "Aerendil"),
            change("dictionary.add", "Vashti"),
        ],
        unmapped: vec![],
    }));
    assert!(matches!(&app.mode, Mode::Prompt(s) if matches!(s.pending, Pending::ConfirmConfig)));

    app.on_key(key(KeyCode::Char('y'))); // confirm

    assert!(app.project.is_accepted("aerendil") && app.project.is_accepted("vashti"));
    let file = fs::read_to_string(dir.join("dictionary.txt")).unwrap();
    assert!(
        file.contains("Aerendil") && file.contains("Vashti"),
        "written to the project dictionary: {file}"
    );
}

#[test]
fn a_mix_of_settings_and_dictionary_words_stages_both() {
    let (mut app, _dir) = two_chapter_app("cfg-mix");
    app.apply_generated_config(Ok(GeneratedConfig {
        changes: vec![
            change("editor.column_width", "64"),
            change("dictionary.add", "Vashti"),
        ],
        unmapped: vec![],
    }));
    let staged = app.pending_config.as_ref().expect("both staged");
    assert_eq!(staged.len(), 2);
}

#[test]
fn dictionary_add_rejects_a_multi_word_value() {
    let (mut app, _dir) = two_chapter_app("cfg-dict-bad");
    app.apply_generated_config(Ok(GeneratedConfig {
        changes: vec![change("dictionary.add", "Star Crystal")], // two words, not a token
        unmapped: vec![],
    }));
    assert!(app.pending_config.is_none(), "nothing staged");
    assert!(
        app.message
            .as_deref()
            .unwrap_or("")
            .contains("couldn't map"),
        "{:?}",
        app.message
    );
}

// A project's `[quill]` overrides in book.toml apply the moment the editor opens
// it (#710): here the global config leaves Vim off, but the project turns it on,
// so the freshly-built App rests in Vim's Normal mode. Hermetic (#528/#531): the
// global config points at an empty scratch dir, and the project override is the
// only thing switching Vim on.
#[test]
fn a_project_override_applies_when_the_editor_opens_the_project() {
    let dir = app_scratch_dir("per-project-vim");
    fs::write(
        Project::manifest_path(&dir),
        "title = \"Book\"\n\n\
         [quill.editor]\nvim = true\n\n\
         [[chapters]]\ntitle = \"One\"\nfile = \"one.md\"\n",
    )
    .unwrap();
    fs::write(dir.join("one.md"), "first chapter\n").unwrap();
    // Point the global config at an empty scratch dir so Vim is off globally; only
    // the project override can turn it on.
    crate::config::set_config_dir(Some(app_scratch_dir("per-project-vim-cfg")));

    let project = Project::open(&dir).unwrap();
    let buffer = Buffer::from_path(project.active_path()).unwrap();
    let app = App::new(buffer, project);
    assert!(
        app.flags.vim,
        "the project's [quill.editor] vim = true applies at open"
    );
    assert!(
        matches!(app.mode, Mode::Normal),
        "Vim on means the editor opens in Normal mode"
    );

    crate::config::set_config_dir(None);
    crate::config::set_project_dir(None);
    let _keep = TempProject::new(dir);
}

#[test]
fn declining_the_confirm_changes_nothing() {
    let (mut app, _dir) = two_chapter_app("cfg-decline");
    app.apply_generated_config(Ok(GeneratedConfig {
        changes: vec![change("editor.column_width", "64")],
        unmapped: vec![],
    }));
    assert!(app.pending_config.is_some());
    // 'n' (anything but y) cancels.
    app.on_key(key(KeyCode::Char('n')));
    assert!(app.pending_config.is_none(), "staged changes cleared");
    assert_eq!(app.focus_width, 72, "column width untouched");
    assert!(!matches!(app.mode, Mode::Prompt(_)), "prompt closed");
}

#[test]
fn every_setting_offered_to_the_model_is_one_quill_can_validate() {
    // A vocabulary key with no `validate_change` arm is offered to the model and
    // then rejected as unknown whenever it's proposed.
    for (key, _) in crate::app::configure::settings_vocab() {
        let err = crate::app::configure::validate_change(&key, "\u{0}").err();
        assert!(
            !err.as_deref().unwrap_or("").contains("unknown setting"),
            "{key} is offered but never validates"
        );
    }
}

#[test]
fn the_ai_settings_validate() {
    let ok = |k: &str, v: &str| crate::app::configure::validate_change(k, v);
    assert_eq!(ok("ai.commit_messages", "on").as_deref(), Ok("true"));
    assert_eq!(
        ok("ai.local_reasoning_tokens", "4096").as_deref(),
        Ok("4096")
    );
    assert_eq!(ok("ai.local_reasoning_tokens", "0").as_deref(), Ok("0"));
    assert_eq!(
        ok("ai.local_reasoning_tokens", "Unlimited").as_deref(),
        Ok("\"unlimited\"")
    );
    assert!(ok("ai.local_reasoning_tokens", "lots").is_err());
}
