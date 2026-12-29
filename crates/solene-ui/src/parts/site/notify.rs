//! Notifications of pages, shown by the desktop.
//!
//! Each one has a thread that waits for the user to press or close it. Pages
//! can close theirs too.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use solene_engine::{EngineCommand, PageNotification};
use zbus::export::futures_core::Stream;
use zbus::export::serde;
use zbus::{Connection, MatchRule, MessageStream, Variant, block_on, message};

use crate::state::State;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// A page that sends more than this at once gets the rest closed.
const MOST: usize = 20;

/// The number the desktop has for each one, by the engine's; 0 until it answers.
#[derive(Default)]
pub(super) struct Shown(HashMap<u64, Arc<AtomicU32>>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Pressed,
    Closed,
}

pub(super) fn show(s: &mut State, note: &PageNotification) {
    let id = note.notification_id;
    if s.parts.site.shown.0.len() >= MOST {
        return ended(s, id, None, End::Closed);
    }
    let number = Arc::new(AtomicU32::new(0));
    s.parts.site.shown.0.insert(id, number.clone());
    let (title, body, view) = (note.title.clone(), text(note), note.view_id);
    s.background(
        // Without a service for them the page hears that it was closed.
        move || block_on(wait(&title, &body, &number)).unwrap_or(End::Closed),
        move |s, end| {
            if s.parts.site.shown.0.remove(&id).is_some() {
                ended(s, id, view, end);
            }
        },
    );
}

/// The page took it back.
pub(super) fn close(s: &mut State, id: u64) {
    let Some(number) = s.parts.site.shown.0.remove(&id) else {
        return;
    };
    s.background(
        move || {
            let number = number.load(Ordering::Acquire);
            if number != 0 {
                let _ = block_on(take_back(number));
            }
        },
        |_, ()| {},
    );
}

fn ended(s: &mut State, notification_id: u64, view: Option<solene_core::ViewId>, end: End) {
    match end {
        End::Pressed => {
            s.tell(|request_id| EngineCommand::ClickNotification {
                request_id,
                notification_id,
            });
            if let Some(tab) = view.and_then(|view| s.tab_for_view(view)) {
                s.select_tab(tab);
            }
            s.asks.push(crate::shell::Ask::Raise);
        }
        End::Closed => s.tell(|request_id| EngineCommand::CloseNotification {
            request_id,
            notification_id,
        }),
    }
}

/// The site always stands below what it says, so that no page can pass for
/// another one or for the desktop.
fn text(note: &PageNotification) -> String {
    let origin = note.origin.trim_start_matches("https://");
    match note.body.trim() {
        "" => origin.to_string(),
        body => format!("{body}\n{origin}"),
    }
}

/// Some desktops read the text as markup.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

async fn wait(title: &str, body: &str, number: &AtomicU32) -> zbus::Result<End> {
    if cfg!(test) {
        return Ok(End::Closed);
    }
    let bus = Connection::session().await?;
    let rule = MatchRule::builder()
        .msg_type(message::Type::Signal)
        .sender(SERVICE)
        .path(PATH)
        .interface(SERVICE)
        .build()?;
    // Before it is shown, so that no answer is missed.
    let mut signals = MessageStream::for_match_rule(rule, &bus, None).await?;
    let features: Vec<String> = call(&bus, "GetCapabilities", &()).await?;
    let has = |name: &str| features.iter().any(|feature| feature == name);
    let body = if has("body-markup") {
        escape(body)
    } else {
        body.to_string()
    };
    let actions = if has("actions") {
        vec!["default", "Open"]
    } else {
        Vec::new()
    };
    let hints = HashMap::from([("desktop-entry", Variant::from("solene"))]);
    let request = ("Solene", 0u32, "solene", title, body, actions, hints, -1i32);
    let mine: u32 = call(&bus, "Notify", &request).await?;
    number.store(mine, Ordering::Release);
    loop {
        let next = std::future::poll_fn(|cx| Pin::new(&mut signals).poll_next(cx)).await;
        let Some(signal) = next.transpose()? else {
            return Ok(End::Closed);
        };
        let header = signal.header();
        match header.member().map(|name| name.as_str()) {
            Some("ActionInvoked") => {
                let (id, _action): (u32, String) = signal.body().deserialize()?;
                if id == mine {
                    return Ok(End::Pressed);
                }
            }
            Some("NotificationClosed") => {
                let (id, _reason): (u32, u32) = signal.body().deserialize()?;
                if id == mine {
                    return Ok(End::Closed);
                }
            }
            _ => {}
        }
    }
}

async fn take_back(number: u32) -> zbus::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    call(&Connection::session().await?, "CloseNotification", &number).await
}

async fn call<B, R>(bus: &Connection, method: &str, body: &B) -> zbus::Result<R>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
    R: serde::de::DeserializeOwned + zbus::zvariant::Type,
{
    bus.call_method(Some(SERVICE), PATH, Some(SERVICE), method, body)
        .await?
        .body()
        .deserialize()
}

#[cfg(test)]
mod tests {
    use solene_core::ViewId;

    use super::*;
    use crate::state::tests::{fake_state, take_commands};

    fn note(id: u64, body: &str) -> PageNotification {
        PageNotification {
            notification_id: id,
            view_id: Some(ViewId::new(7)),
            origin: "https://chat.example".into(),
            title: "Robin".into(),
            body: body.into(),
        }
    }

    #[test]
    fn the_site_is_always_named() {
        assert_eq!(text(&note(1, "Hello\n")), "Hello\nchat.example");
        assert_eq!(text(&note(1, "")), "chat.example");
        assert_eq!(escape("<b>1 & 2</b>"), "&lt;b&gt;1 &amp; 2&lt;/b&gt;");
    }

    #[test]
    fn the_page_hears_what_happened() {
        let (mut s, log, _) = fake_state();
        let first = s.browser.active_tab_id().unwrap();
        s.browser.set_view(first, Some(ViewId::new(7)));
        s.new_tab();
        assert_ne!(s.browser.active_tab_id(), Some(first));
        take_commands(&log);

        // A press brings the page to the front.
        ended(&mut s, 3, Some(ViewId::new(7)), End::Pressed);
        assert_eq!(s.browser.active_tab_id(), Some(first));
        assert!(matches!(s.asks.as_slice(), [crate::shell::Ask::Raise]));
        assert!(take_commands(&log).iter().any(|command| matches!(
            command,
            EngineCommand::ClickNotification {
                notification_id: 3,
                ..
            }
        )));

        // The desktop closes it, here at once.
        show(&mut s, &note(4, "Hello"));
        assert_eq!(s.parts.site.shown.0.len(), 1);
        crate::parts::privacy::finish_jobs(&mut s);
        assert!(s.parts.site.shown.0.is_empty());
        let closed = |id: u64| move |command: &EngineCommand| matches!(command, EngineCommand::CloseNotification { notification_id, .. } if *notification_id == id);
        assert!(take_commands(&log).iter().any(closed(4)));

        // One that the page took back says nothing more.
        show(&mut s, &note(5, "Hello"));
        close(&mut s, 5);
        crate::parts::privacy::finish_jobs(&mut s);
        assert!(!take_commands(&log).iter().any(closed(5)));

        // A page can't fill the desktop with them.
        for id in 10..40 {
            show(&mut s, &note(id, ""));
        }
        assert_eq!(s.parts.site.shown.0.len(), MOST);
        assert!(take_commands(&log).iter().any(closed(39)));
    }
}
