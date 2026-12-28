#![allow(unused_imports)]
use super::*;

#[test]
fn shutdown_requested_event_requests_a_quit() {
    use rune::el::Shell;
    use rune::{Env, Runtime};

    let (state, _commands, events) = fake_state();
    queue(&events, EngineEvent::ShutdownRequested);
    let mut rt = Runtime::new(
        state,
        crate::view::view,
        (1280.0, 800.0),
        Env::new(true, 1.0),
    );
    rt.poll = Some(poll_state);
    rt.frame(0.0);
    assert_eq!(rt.take_shell_request(), Some(Shell::Quit));
}
