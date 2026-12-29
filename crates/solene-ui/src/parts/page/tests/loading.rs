use super::super::problems::{Problem, classify, is_security_error};
use super::*;

#[test]
fn the_loading_line_shows_only_for_a_load_that_takes_a_while() {
    let mut window = Window::new(1);
    let tab = window.tabs[0];
    let load = |window: &mut Window, load: LoadState| {
        window.rt.update(move |s, _| {
            s.browser.tab_mut(tab).unwrap().navigation.load = load;
        });
    };
    load(&mut window, LoadState::Loading { progress: None });
    window.run(0.1);
    assert!(window.rt.find("loading-line").is_none());
    load(&mut window, LoadState::Loaded);
    window.run(0.5);
    assert!(window.rt.find("loading-line").is_none());

    load(
        &mut window,
        LoadState::Loading {
            progress: Some(0.4),
        },
    );
    window.run(0.8);
    let part = window.rect("loading-part")[2];
    assert!((part - 1074.0 * 0.4).abs() < 2.0, "{part}");
    window.run(1.0);
    assert_eq!(window.rect("loading-part")[2], part, "no made up progress");
    load(&mut window, LoadState::Loaded);
    window.run(1.0);
    assert!(window.rt.find("loading-line").is_none());
}

#[test]
fn a_loaded_tab_without_a_picture_is_blank() {
    let window = Window::new(1);
    assert!(window.rt.find("page-blank").is_some());
}

#[test]
fn security_error_messages_are_detected() {
    assert!(is_security_error(
        "Can’t connect securely to self-signed.example"
    ));
    assert!(is_security_error("The server's certificate has expired"));
    assert!(is_security_error("SSL handshake failed"));
    assert!(is_security_error("TLS negotiation failed"));
    assert!(!is_security_error("Can’t reach offline.example"));
    assert!(!is_security_error("Can’t reach ssl.example"));
    assert!(!is_security_error("Timeout reached"));
}

#[test]
fn engine_messages_become_problems() {
    let site = "https://site.example/";
    for (message, problem) in [
        ("Unable to resolve proxy", Problem::Proxy),
        ("Unable to resolve host", Problem::NameNotFound),
        ("Unable to connect", Problem::Refused),
        ("Timeout reached", Problem::TimedOut),
        (
            "The server's certificate is self-signed",
            Problem::Certificate,
        ),
        ("SSL handshake failed", Problem::Certificate),
        (
            "Can’t connect securely to site.example",
            Problem::Certificate,
        ),
        ("Can’t reach site.example", Problem::Unreachable),
        ("Blocked by the content blocker", Problem::Blocked),
        ("An unexpected network error occurred", Problem::Other),
        ("", Problem::Other),
    ] {
        assert_eq!(classify(site, message), problem, "{message}");
    }
    // A host can't choose its own error page.
    assert_eq!(
        classify(
            "https://certificate-proxy.example/",
            "Can’t reach certificate-proxy.example"
        ),
        Problem::Unreachable
    );
    assert_eq!(
        classify("file:///nowhere", "Can’t reach"),
        Problem::FileNotFound
    );
}

fn label(window: &Window, key: &str) -> String {
    let tree = window.rt.accessibility_tree();
    tree.nodes
        .iter()
        .find(|(_, node)| node.author_id() == Some(key))
        .and_then(|(_, node)| node.label().map(|label| label.to_string()))
        .unwrap_or_default()
}

#[test]
fn a_certificate_problem_offers_no_way_around_it() {
    let mut window = Window::new(1);
    window.event(EngineEvent::LoadFailed {
        view_id: ViewId::new(1),
        url: "https://self-signed.example/".into(),
        message: "Can’t connect securely to self-signed.example".into(),
    });
    assert!(window.rt.find("error-page").is_some());
    assert!(label(&window, "error-heading").contains("secure connection"));
    let buttons: Vec<_> = window
        .rt
        .elements()
        .into_iter()
        .filter_map(|element| element.key)
        .filter(|key| key.starts_with("page-re") || key.starts_with("error-details"))
        .collect();
    assert_eq!(buttons, ["page-retry", "error-details"]);
}

#[test]
fn a_crash_can_be_reloaded_and_a_repeated_one_says_so() {
    let mut window = Window::new(1);
    let crash = || EngineEvent::Crashed {
        view_id: ViewId::new(1),
        reason: "web content process crashed".into(),
    };
    window.event(crash());
    assert!(window.rt.find("crash-page").is_some());
    assert!(label(&window, "page-reload").contains("Reload page"));
    let says = |window: &Window| {
        let tree = window.rt.accessibility_tree();
        tree.nodes.iter().any(|(_, node)| {
            [node.label(), node.value()]
                .into_iter()
                .flatten()
                .any(|text| text.contains("keeps crashing"))
        })
    };
    assert!(!says(&window));
    window.rt.state.retry_active_tab();
    window.event(crash());
    assert!(says(&window));
    window.sent();
    let (x, y) = window.rt.find("page-reload").unwrap();
    window.click(x, y);
    assert!(
        window
            .sent()
            .iter()
            .any(|command| matches!(command, EngineCommand::Reload { .. }))
    );
}
