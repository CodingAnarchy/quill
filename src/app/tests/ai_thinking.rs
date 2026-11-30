//! The status bar while a local pass reasons (#1355): the in-flight indicator
//! says the local model is thinking, so a longer wait doesn't look like a hang.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::*;

/// A cached local model whose reasoning the test switches on and off.
struct ThinkingBackend(Arc<AtomicBool>);

impl Backend for ThinkingBackend {
    fn complete(&self, _req: &ai::Request) -> Result<ai::Response, ai::AiError> {
        Err(ai::AiError::Internal("never called".into()))
    }

    fn is_thinking(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[test]
fn the_status_bar_says_when_the_local_model_is_thinking() {
    let (app, _dir) = two_chapter_app("ai-thinking");
    let thinking = Arc::new(AtomicBool::new(false));
    app.local_backend
        .lock()
        .expect("the model cache")
        .insert("auto".into(), Arc::new(ThinkingBackend(thinking.clone())));
    app.ai_in_flight.set(Some(ai::BackendKind::Local));

    assert_eq!(app.ai_in_flight_label(), "local");
    thinking.store(true, Ordering::Relaxed);
    assert_eq!(app.ai_in_flight_label(), "local · thinking");
    thinking.store(false, Ordering::Relaxed);
    assert_eq!(
        app.ai_in_flight_label(),
        "local",
        "it answers once the thinking ends"
    );
}

#[test]
fn a_cloud_pass_never_says_thinking() {
    let (app, _dir) = two_chapter_app("ai-thinking-cloud");
    let thinking = Arc::new(AtomicBool::new(true));
    app.local_backend
        .lock()
        .expect("the model cache")
        .insert("auto".into(), Arc::new(ThinkingBackend(thinking)));
    app.ai_in_flight.set(Some(ai::BackendKind::Claude));
    assert_eq!(app.ai_in_flight_label(), "Claude");
}
