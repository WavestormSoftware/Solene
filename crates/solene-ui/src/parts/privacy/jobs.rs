//! Slow work away from the UI thread.

use std::sync::mpsc::{TryRecvError, channel};

use crate::state::State;

type Then = Box<dyn FnOnce(&mut State)>;

enum Look {
    Waiting,
    Done(Then),
    /// The worker died. Nobody can answer any more.
    Gone,
}

#[derive(Default)]
pub(super) struct Jobs(Vec<Box<dyn FnMut() -> Look>>);

impl State {
    /// Run `work` on a thread of its own and `then` in this window with the
    /// result. Closing the window drops the answer.
    pub(crate) fn background<T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&mut State, T) + 'static,
    ) {
        let (send, receive) = channel();
        let waker = self.waker();
        let run = move || {
            // The window can be closed by now.
            let _ = send.send(work());
            if let Some(wake) = waker {
                wake();
            }
        };
        if cfg!(test) {
            run();
        } else {
            let _ = std::thread::Builder::new()
                .name("solene-worker".into())
                .spawn(run);
        }
        let mut then = Some(then);
        self.parts
            .privacy
            .jobs
            .0
            .push(Box::new(move || match receive.try_recv() {
                Ok(value) => match then.take() {
                    Some(then) => Look::Done(Box::new(move |s| then(s, value))),
                    None => Look::Gone,
                },
                Err(TryRecvError::Empty) => Look::Waiting,
                Err(TryRecvError::Disconnected) => Look::Gone,
            }));
    }
}

/// Hand over the answers that are there.
pub(crate) fn finish(s: &mut State) -> bool {
    let mut done = Vec::new();
    s.parts.privacy.jobs.0.retain_mut(|look| match look() {
        Look::Waiting => true,
        Look::Done(then) => {
            done.push(then);
            false
        }
        Look::Gone => false,
    });
    let any = !done.is_empty();
    for then in done {
        then(s);
    }
    any
}
