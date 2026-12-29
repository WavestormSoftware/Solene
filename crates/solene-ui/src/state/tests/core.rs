use super::*;

#[test]
fn shutdown_requested_event_requests_a_quit() {
    use rune::el::Shell;
    use rune::{Env, Runtime};

    let (state, _commands, events) = fake_state();
    queue(&events, EngineEvent::ShutdownRequested);
    let mut rt = Runtime::new(
        crate::shell::Shell::from(state),
        crate::shell::view,
        (1280.0, 800.0),
        Env::new(true, 1.0),
    );
    rt.poll = Some(crate::shell::poll);
    rt.frame(0.0);
    assert_eq!(rt.take_shell_request(), Some(Shell::Quit));
}
