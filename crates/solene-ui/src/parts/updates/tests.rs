use super::*;
use crate::state::tests::{CommandLog, fake_state, take_commands};

fn fetches(log: &CommandLog) -> Vec<(solene_core::RequestId, String)> {
    take_commands(log)
        .into_iter()
        .filter_map(|command| match command {
            EngineCommand::Fetch {
                request_id, url, ..
            } => Some((request_id, url)),
            _ => None,
        })
        .collect()
}

fn answer(s: &mut State, request_id: solene_core::RequestId, bytes: &[u8]) {
    s.handle_engine_event(EngineEvent::Fetched {
        request_id,
        status: 200,
        bytes: bytes.to_vec(),
        error: String::new(),
    });
}

#[test]
fn a_list_without_a_valid_signature_is_refused() {
    let (mut s, log, _) = fake_state();
    take_commands(&log);
    look(&mut s, true);
    // A second click while it looks asks nothing.
    look(&mut s, true);
    let [(id, url)] = &fetches(&log)[..] else {
        panic!("one question expected");
    };
    assert!(url.starts_with("https://github.com/") && url.ends_with("/update.json"));
    answer(&mut s, *id, br#"{"version": "99.0.0", "files": {}}"#);
    let [(id, url)] = &fetches(&log)[..] else {
        panic!("the signature is missing");
    };
    assert!(url.ends_with("/update.json.sig"));
    answer(&mut s, *id, &[0; 64]);
    assert!(matches!(&*s.parts.updates.phase(), Phase::Failed(why) if why.contains("signature")));
    assert!(fetches(&log).is_empty());
}

#[test]
fn no_network_is_said_in_plain_words() {
    let (mut s, log, _) = fake_state();
    take_commands(&log);
    look(&mut s, false);
    let (request_id, _) = fetches(&log).remove(0);
    s.handle_engine_event(EngineEvent::Fetched {
        request_id,
        status: 0,
        bytes: Vec::new(),
        error: "CURLE_6".into(),
    });
    let failed = Phase::Failed("GitHub can't be reached.".into());
    assert_eq!(*s.parts.updates.phase(), failed);
    assert!(s.notices.is_empty() && s.parts.updates.0.borrow().next.is_some());
}

#[test]
fn a_development_build_never_looks() {
    let (s, _, _) = fake_state();
    assert!(s.parts.updates.0.borrow().next.is_none() && !s.parts.updates.is_ready());
}
