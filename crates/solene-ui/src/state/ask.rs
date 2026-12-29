//! Questions to the engine whose answer arrives later, and short notices.

use super::*;

type Answer = Box<dyn FnOnce(&mut State, EngineEvent)>;

/// Callbacks by request. An answer that never comes costs one entry.
#[derive(Default)]
pub(crate) struct Answers {
    waiting: HashMap<RequestId, Answer>,
    /// Requests that the reply itself answers.
    plain: HashSet<RequestId>,
}

impl State {
    pub(crate) fn apply_pending_focus(&mut self, tx: &mut Tx) {
        if let Some(key) = self.pending_focus.take() {
            tx.focus(key, true);
        }
    }

    /// Send a command and forget the reply.
    pub(crate) fn tell(&mut self, command: impl FnOnce(RequestId) -> EngineCommand) {
        let request_id = self.next_request();
        self.send_untracked(command(request_id));
    }

    /// Send a command and run `then` with its answer: the event that carries
    /// the same request id. A failed command gives the reply.
    pub(crate) fn query(
        &mut self,
        command: impl FnOnce(RequestId) -> EngineCommand,
        then: impl FnOnce(&mut State, EngineEvent) + 'static,
    ) {
        let request_id = self.next_request();
        let command = command(request_id);
        if let Err(error) = self.engine.send(command) {
            let reply = EngineEvent::Reply {
                request_id,
                reply: Err(error),
            };
            then(self, reply);
            return;
        }
        self.answers.waiting.insert(request_id, Box::new(then));
    }

    /// Hand an event to the question it answers. Gives it back when there is none.
    pub(super) fn take_answer(&mut self, event: EngineEvent) -> Result<(), EngineEvent> {
        let Some(id) = event.request_id() else {
            return Err(event);
        };
        if matches!(&event, EngineEvent::Reply { reply: Ok(_), .. })
            && !self.answers.plain.contains(&id)
        {
            // "Accepted". The answer itself follows.
            return Err(event);
        }
        match self.answers.waiting.remove(&id) {
            Some(then) => {
                self.answers.plain.remove(&id);
                then(self, event);
                Ok(())
            }
            None => Err(event),
        }
    }

    /// [`State::query`] for commands without an answer of their own.
    pub(crate) fn request(
        &mut self,
        command: impl FnOnce(RequestId) -> EngineCommand,
        then: impl FnOnce(&mut State, Result<(), EngineError>) + 'static,
    ) {
        self.answers
            .plain
            .insert(RequestId::new(self.peek_request()));
        self.query(command, |s, event| {
            let result = match event {
                EngineEvent::Reply { reply, .. } => reply.map(|_| ()),
                _ => Ok(()),
            };
            then(s, result);
        });
    }
}

/// A short message at the bottom of the window, with at most one action.
pub(crate) struct Notice {
    pub(crate) id: u64,
    pub(crate) text: String,
    pub(crate) icon: Option<&'static rune::Icon>,
    pub(crate) action: Option<NoticeAction>,
    /// When it leaves, in poll time. Set on the first poll that sees it.
    until: Option<f64>,
    seconds: f64,
}

pub(crate) struct NoticeAction {
    pub(crate) label: String,
    pub(crate) run: std::rc::Rc<dyn Fn(&mut State, &mut Tx)>,
}

impl Notice {
    pub(crate) fn new(text: impl Into<String>) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self {
            id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            text: text.into(),
            icon: None,
            action: None,
            until: None,
            seconds: 5.0,
        }
    }

    pub(crate) fn icon(mut self, icon: &'static rune::Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub(crate) fn action(
        mut self,
        label: impl Into<String>,
        run: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> Self {
        self.action = Some(NoticeAction {
            label: label.into(),
            run: std::rc::Rc::new(run),
        });
        self.seconds = 8.0;
        self
    }
}

const MAX_NOTICES: usize = 3;

impl State {
    pub(crate) fn notify(&mut self, notice: Notice) {
        // The same words again only start the clock over.
        self.notices.retain(|old| old.text != notice.text);
        self.notices.push(notice);
        while self.notices.len() > MAX_NOTICES {
            self.notices.remove(0);
        }
        self.notices_moved = true;
    }

    pub(crate) fn dismiss_notice(&mut self, id: u64, tx: &mut Tx) {
        self.notices.retain(|notice| notice.id != id);
        tx.motion(self.motion().standard());
    }

    pub(crate) fn poll_notices(&mut self, t: f64, tx: &mut Tx) -> bool {
        for notice in &mut self.notices {
            let until = *notice.until.get_or_insert(t + notice.seconds);
            tx.wake_after(Duration::from_secs_f64((until - t).max(0.01)));
        }
        let before = self.notices.len();
        self.notices
            .retain(|notice| notice.until.is_none_or(|until| t < until));
        let changed = std::mem::take(&mut self.notices_moved) || before != self.notices.len();
        if changed {
            tx.motion(self.motion().standard());
        }
        changed
    }
}
