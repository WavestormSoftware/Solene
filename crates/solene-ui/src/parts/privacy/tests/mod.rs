//! What the engine hears about privacy, through an engine that only listens.
//! Nothing here touches the network, the desktop or its keyring.

mod browsing;
mod engine;
mod screen;

use std::path::PathBuf;
use std::time::Instant;

use solene_core::{TabId, ViewId};
use solene_engine::{EngineCommand, EngineEvent};

use super::*;
use crate::state::next_test_id;
use crate::state::tests::{CommandLog, fake_state, take_commands};

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        let name = format!("solene-filters-{}-{}", std::process::id(), next_test_id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const VIEW: ViewId = ViewId::new(7);

/// A window with one page and its settings in place. Nothing is sent yet.
fn window(settings: &[(&str, solene_core::Value)]) -> (State, CommandLog) {
    let (mut s, log, _) = fake_state();
    configure(&mut s, settings);
    let tab = active(&s);
    s.browser.set_view(tab, Some(VIEW));
    take_commands(&log);
    (s, log)
}

fn configure(s: &mut State, settings: &[(&str, solene_core::Value)]) {
    for (key, value) in settings {
        s.config.set(key, value.clone());
    }
}

fn active(s: &State) -> TabId {
    s.browser.active_tab_id().unwrap()
}

/// The clock work of one frame, without the frame.
fn tick(s: &mut State) {
    jobs::finish(s);
    if s.parts.privacy.leads() {
        sync(s);
    }
    jobs::finish(s);
}

fn words(value: &str) -> solene_core::Value {
    solene_core::Value::text(value)
}

fn navigated(commands: &[EngineCommand]) -> Vec<&str> {
    commands
        .iter()
        .filter_map(|command| match command {
            EngineCommand::Navigate { url, .. } => Some(url.as_str()),
            _ => None,
        })
        .collect()
}

fn failed(url: &str, message: &str) -> EngineEvent {
    EngineEvent::LoadFailed {
        view_id: VIEW,
        url: url.into(),
        message: message.into(),
    }
}

fn started(url: &str) -> EngineEvent {
    EngineEvent::LoadStarted {
        view_id: VIEW,
        url: url.into(),
    }
}

fn arrived(url: &str) -> EngineEvent {
    EngineEvent::UrlChanged {
        view_id: VIEW,
        url: url.into(),
    }
}

/// Skip a wait of the downloads.
fn hurry(s: &State) {
    s.parts.privacy.shared.borrow_mut().blocking.skip_wait();
}

fn notices(s: &State) -> Vec<&str> {
    s.notices
        .iter()
        .map(|notice| notice.text.as_str())
        .collect()
}
