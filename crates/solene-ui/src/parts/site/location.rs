//! Where this computer is, from the desktop's location service (GeoClue).
//!
//! The engine asks only for a page that the user allowed, and once at a time.

use std::collections::HashMap;
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::Poll;
use std::time::Duration;

use solene_engine::{EngineCommand, Location, LocationError};
use zbus::export::futures_core::Stream;
use zbus::export::serde;
use zbus::zvariant::{DynamicType, Type};
use zbus::{
    Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Variant, block_on, message,
};

use crate::state::State;

const SERVICE: &str = "org.freedesktop.GeoClue2";
const MANAGER: &str = "/org/freedesktop/GeoClue2/Manager";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// GeoClue's name for "as exact as you can".
const EXACT: u32 = 8;
/// Finding networks nearby takes a while. The engine waits a minute.
const PATIENCE: Duration = Duration::from_secs(40);

pub(super) fn look_up(s: &mut State) {
    s.background(
        || block_on(within(PATIENCE, find())).unwrap_or(Err(LocationError::Timeout)),
        |s, location| {
            s.tell(|request_id| EngineCommand::SetLocation {
                request_id,
                location,
            });
        },
    );
}

async fn find() -> Result<Location, LocationError> {
    if cfg!(test) {
        return Err(LocationError::Unavailable);
    }
    ask().await.map_err(|error| match error {
        zbus::Error::MethodError(name, ..) if name.ends_with(".AccessDenied") => {
            LocationError::Denied
        }
        _ => LocationError::Unavailable,
    })
}

async fn ask() -> zbus::Result<Location> {
    let bus = Connection::system().await?;
    let manager = "org.freedesktop.GeoClue2.Manager";
    let client: OwnedObjectPath = call(&bus, MANAGER, manager, "GetClient", &()).await?;
    let client = client.as_str();
    let me = "org.freedesktop.GeoClue2.Client";
    for (name, value) in [
        ("DesktopId", Variant::from("solene")),
        ("RequestedAccuracyLevel", Variant::from(EXACT)),
    ] {
        let () = call(&bus, client, PROPERTIES, "Set", &(me, name, value)).await?;
    }
    let rule = MatchRule::builder()
        .msg_type(message::Type::Signal)
        .sender(SERVICE)
        .path(client)
        .interface(me)
        .member("LocationUpdated")
        .build()?;
    let mut updates = MessageStream::for_match_rule(rule, &bus, None).await?;
    let () = call(&bus, client, me, "Start", &()).await?;
    let update = poll_fn(|cx| Pin::new(&mut updates).poll_next(cx)).await;
    let update = update.ok_or(zbus::Error::InvalidReply)??;
    let (_before, place): (OwnedObjectPath, OwnedObjectPath) = update.body().deserialize()?;
    let about = "org.freedesktop.GeoClue2.Location";
    let facts: HashMap<String, OwnedVariant> =
        call(&bus, place.as_str(), PROPERTIES, "GetAll", &(about,)).await?;
    // Leaving the bus ends the client, and with it the search.
    location(&facts).ok_or(zbus::Error::InvalidReply)
}

fn location(facts: &HashMap<String, OwnedVariant>) -> Option<Location> {
    let number = |name: &str| {
        let value = facts.get(name)?;
        f64::try_from(value).ok().filter(|value| value.is_finite())
    };
    Some(Location {
        latitude: number("Latitude")?,
        longitude: number("Longitude")?,
        accuracy: number("Accuracy")?.max(0.0),
        // The smallest number there is means that it is not known.
        altitude: number("Altitude").filter(|height| *height > f64::MIN),
    })
}

async fn call<B, R>(
    bus: &Connection,
    path: &str,
    interface: &str,
    method: &str,
    body: &B,
) -> zbus::Result<R>
where
    B: serde::Serialize + DynamicType,
    R: serde::de::DeserializeOwned + Type,
{
    bus.call_method(Some(SERVICE), path, Some(interface), method, body)
        .await?
        .body()
        .deserialize()
}

/// `work`, or nothing when it takes longer than `limit`.
async fn within<T>(limit: Duration, work: impl Future<Output = T>) -> Option<T> {
    let late = Arc::new(AtomicBool::new(false));
    let mut started = false;
    let mut work = pin!(work);
    poll_fn(move |cx| {
        if let Poll::Ready(value) = work.as_mut().poll(cx) {
            return Poll::Ready(Some(value));
        }
        if late.load(Ordering::Acquire) {
            return Poll::Ready(None);
        }
        if !started {
            started = true;
            let (late, waker) = (late.clone(), cx.waker().clone());
            let _ = std::thread::Builder::new()
                .name("solene-patience".into())
                .spawn(move || {
                    std::thread::sleep(limit);
                    late.store(true, Ordering::Release);
                    waker.wake();
                });
        }
        Poll::Pending
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::{fake_state, take_commands};

    #[test]
    fn waiting_ends() {
        let limit = Duration::from_millis(20);
        assert_eq!(block_on(within(limit, async { 1 })), Some(1));
        assert_eq!(block_on(within(limit, std::future::pending::<()>())), None);
    }

    #[test]
    fn unknown_heights_are_left_out() {
        let facts = |altitude: f64| {
            [
                ("Latitude", 52.5),
                ("Longitude", 4.25),
                ("Accuracy", 30.0),
                ("Altitude", altitude),
            ]
            .map(|(name, value)| (name.to_string(), OwnedVariant::from(value)))
            .into_iter()
            .collect::<HashMap<_, _>>()
        };
        assert_eq!(location(&facts(f64::MIN)).unwrap().altitude, None);
        assert_eq!(location(&facts(3.0)).unwrap().altitude, Some(3.0));
        assert!(location(&HashMap::new()).is_none());
    }

    #[test]
    fn the_engine_always_gets_an_answer() {
        let (mut s, log, _) = fake_state();
        look_up(&mut s);
        crate::parts::privacy::finish_jobs(&mut s);
        assert!(take_commands(&log).iter().any(|command| matches!(
            command,
            EngineCommand::SetLocation {
                location: Err(LocationError::Unavailable),
                ..
            }
        )));
    }
}
