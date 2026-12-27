//! Mock engine implementation (filled in by the core/mock builder).

use crate::{Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback};

#[derive(Debug, Default)]
pub struct MockEngine;

impl MockEngine {
    pub fn new() -> Self {
        Self
    }
}

impl Engine for MockEngine {
    fn capabilities(&self) -> EngineCapabilities {
        EngineCapabilities {
            cpu_frames: true,
            dmabuf_frames: false,
            popups: true,
            crash_events: true,
        }
    }

    fn send(&self, _command: EngineCommand) -> Result<(), EngineError> {
        Err(EngineError::Unsupported(
            "mock engine not implemented yet".into(),
        ))
    }

    fn poll_event(&self) -> Option<EngineEvent> {
        None
    }

    fn set_wake_callback(&self, _callback: Option<WakeCallback>) {}

    fn shutdown(&self) -> Result<(), EngineError> {
        Ok(())
    }
}
