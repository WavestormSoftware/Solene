//! Work that must not hold up the window: pictures, files, long texts.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use rune::Tx;

use crate::state::State;

type Then = Box<dyn FnOnce(&mut State, &mut Tx) + Send>;

pub(super) struct Jobs {
    send: Sender<Then>,
    done: Receiver<Then>,
    running: usize,
}

impl Default for Jobs {
    fn default() -> Self {
        let (send, done) = channel();
        Self {
            send,
            done,
            running: 0,
        }
    }
}

/// Do `work` on a thread of its own, then hand what it made to `then`.
pub(super) fn run<R: Send + 'static>(
    s: &mut State,
    work: impl FnOnce() -> R + Send + 'static,
    then: impl FnOnce(&mut State, R, &mut Tx) + Send + 'static,
) {
    let send = s.parts.tools.jobs.send.clone();
    s.parts.tools.jobs.running += 1;
    let job = move || {
        // A job that panics still answers, so nothing waits for ever.
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
        let _ = send.send(match made {
            Ok(made) => Box::new(move |s: &mut State, tx: &mut Tx| then(s, made, tx)),
            Err(_) => Box::new(|_: &mut State, _: &mut Tx| {}),
        });
    };
    if let Err(error) = std::thread::Builder::new()
        .name("solene-tools".into())
        .spawn(job)
    {
        s.parts.tools.jobs.running -= 1;
        super::problem(s, format!("That didn't start: {error}"));
    }
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let mut changed = false;
    while let Ok(then) = s.parts.tools.jobs.done.try_recv() {
        s.parts.tools.jobs.running -= 1;
        then(s, tx);
        changed = true;
    }
    if s.parts.tools.jobs.running > 0 {
        tx.wake_after(Duration::from_millis(30));
    }
    changed
}

#[cfg(test)]
pub(super) fn busy(s: &State) -> bool {
    s.parts.tools.jobs.running > 0
}
