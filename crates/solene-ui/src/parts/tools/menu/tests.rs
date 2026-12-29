use super::super::testing::*;
use super::*;
use rune::Key;
use solene_core::ViewId;

fn request(kind: ContextMenuKind) -> ContextMenuRequested {
    ContextMenuRequested {
        view_id: ViewId::new(4),
        kind,
        x: 60,
        y: 50,
        is_editable: false,
        link_url: None,
        page_url: Some("https://example.com/article".into()),
        selected_text: None,
        image_can_be_copied: false,
        image_mime_type: None,
        has_media: false,
        extension_menus_json: None,
    }
}

fn link(url: &str) -> ContextMenuRequested {
    ContextMenuRequested {
        link_url: Some(url.into()),
        ..request(ContextMenuKind::Link)
    }
}

/// Open the menu, press one of its entries and see what the engine is told.
fn pick(rt: &mut Rt, request: ContextMenuRequested, key: &str) -> Vec<EngineCommand> {
    rt.tell(EngineEvent::ContextMenuRequested(request));
    rt.take();
    rt.click(key);
    assert!(!rt.shows("context-menu"), "{key} leaves the menu open");
    rt.take()
}

fn all(rt: &Rt, keys: &str) {
    for key in keys.split_whitespace() {
        assert!(rt.shows(key), "{key} is missing");
    }
}

fn active_url(rt: &Rt) -> String {
    rt.rt.state.browser.active_tab().unwrap().url.clone()
}

#[test]
fn a_link_opens_copies_and_downloads() {
    let mut rt = Rt::with_page(4);
    rt.tell(EngineEvent::ContextMenuRequested(link(
        "https://example.com/link",
    )));
    all(
        &rt,
        "context-menu ctx-open-link-new-tab ctx-open-link-window ctx-open-link-private \
         ctx-bookmark-link ctx-copy-link ctx-download-link ctx-save-link",
    );
    assert!(!rt.shows("ctx-media-play") && !rt.shows("ctx-back"));
    assert_eq!(rt.labels("context-menu"), "Context menu");
    rt.click("ctx-copy-link");
    assert_eq!(rt.copied(), "https://example.com/link");
    assert_eq!(rt.focused().as_deref(), Some("page-surface"));

    for (key, ask) in [("ctx-download-link", false), ("ctx-save-link", true)] {
        let sent = pick(&mut rt, link("https://example.com/file.bin"), key);
        assert!(matches!(sent.as_slice(), [EngineCommand::DownloadUrl {
            view_id, url, prompt_for_path, ..
        }] if *view_id == ViewId::new(4) && url == "https://example.com/file.bin" && *prompt_for_path == ask));
    }

    let before = rt.rt.state.browser.tabs.len();
    pick(
        &mut rt,
        link("https://example.com/opened"),
        "ctx-open-link-new-tab",
    );
    assert_eq!(rt.rt.state.browser.tabs.len(), before + 1);
    assert_eq!(active_url(&rt), "https://example.com/opened");
}

#[test]
fn a_link_with_tracking_is_copied_clean_and_can_be_copied_whole() {
    let mut rt = Rt::with_page(4);
    let url = "https://example.com/a?id=1&utm_source=mail";
    pick(&mut rt, link(url), "ctx-copy-link");
    assert_eq!(rt.copied(), "https://example.com/a?id=1");
    pick(&mut rt, link(url), "ctx-copy-original-link");
    assert_eq!(rt.copied(), url);
    rt.change(|s, _| {
        s.config.set("privacy.clean_links", false);
    });
    pick(&mut rt, link(url), "ctx-copy-link");
    assert_eq!(rt.copied(), url);
    pick(&mut rt, link(url), "ctx-copy-clean-link");
    assert_eq!(rt.copied(), "https://example.com/a?id=1");
}

#[test]
fn a_bookmarked_link_can_be_undone_and_leaves_no_trace_in_private() {
    let mut rt = Rt::with_page(4);
    let url = "https://example.com/keep";
    pick(&mut rt, link(url), "ctx-bookmark-link");
    assert!(rt.rt.state.store.bookmarks().is_bookmarked(url));
    rt.tell(EngineEvent::ContextMenuRequested(link(url)));
    assert!(!rt.shows("ctx-bookmark-link"));
    rt.press(Key::Escape);
    let id = rt.rt.state.notices[0].id;
    rt.click(&format!("notice-{id}-action"));
    assert!(!rt.rt.state.store.bookmarks().is_bookmarked(url));

    rt.change(|s, _| s.set_private_window(true));
    rt.tell(EngineEvent::ContextMenuRequested(link(url)));
    assert!(!rt.shows("ctx-bookmark-link") && !rt.shows("ctx-open-link-window"));
}

#[test]
fn links_to_solene_and_to_files_do_not_open() {
    let mut rt = Rt::with_page(4);
    for url in [
        "solene://settings",
        "SOLENE://extensions",
        "file:///etc/passwd",
        "javascript:alert(1)",
    ] {
        rt.tell(EngineEvent::ContextMenuRequested(link(url)));
        assert!(rt.shows("ctx-copy-link"));
        for key in [
            "ctx-open-link-new-tab",
            "ctx-open-link-window",
            "ctx-open-link-private",
        ] {
            assert!(!rt.shows(key), "{url} has {key}");
        }
        rt.press(Key::Escape);
    }
}

#[test]
fn images_and_media_reach_the_engine() {
    let mut rt = Rt::with_page(4);
    let image = || ContextMenuRequested {
        page_url: Some("https://example.com/image.png".into()),
        image_can_be_copied: true,
        link_url: Some("https://example.com/".into()),
        ..request(ContextMenuKind::Image)
    };
    rt.tell(EngineEvent::ContextMenuRequested(image()));
    all(
        &rt,
        "ctx-copy-image ctx-open-image-new-tab ctx-save-image ctx-open-link-new-tab",
    );
    rt.click("ctx-copy-image");
    assert!(matches!(
        rt.take().as_slice(),
        [EngineCommand::ContextMenuAction { view_id, action: ContextMenuAction::CopyImage, .. }]
            if *view_id == ViewId::new(4)
    ));
    assert!(matches!(
        pick(&mut rt, image(), "ctx-save-image").as_slice(),
        [EngineCommand::DownloadUrl { url, prompt_for_path: true, .. }]
            if url == "https://example.com/image.png"
    ));
    pick(&mut rt, image(), "ctx-copy-image-url");
    assert_eq!(rt.copied(), "https://example.com/image.png");

    let media = ContextMenuRequested {
        has_media: true,
        ..request(ContextMenuKind::Media)
    };
    rt.tell(EngineEvent::ContextMenuRequested(media.clone()));
    all(
        &rt,
        "ctx-media-play ctx-media-mute ctx-media-controls ctx-media-loop ctx-media-pip \
         ctx-media-fullscreen",
    );
    assert!(matches!(
        pick(&mut rt, media, "ctx-media-mute").as_slice(),
        [EngineCommand::ContextMenuAction {
            action: ContextMenuAction::MediaToggleMute,
            ..
        }]
    ));
}

#[test]
fn text_fields_and_selections() {
    let mut rt = Rt::with_page(4);
    let edit = |selected: Option<&str>| ContextMenuRequested {
        is_editable: true,
        selected_text: selected.map(str::to_string),
        ..request(ContextMenuKind::Page)
    };
    rt.tell(EngineEvent::ContextMenuRequested(edit(Some("hello world"))));
    all(
        &rt,
        "ctx-cut ctx-copy ctx-paste ctx-select-all ctx-search-selection ctx-copy-page-url \
         ctx-open-other-browser",
    );
    rt.click("ctx-copy");
    assert_eq!(rt.copied(), "hello world");
    assert!(matches!(
        pick(&mut rt, edit(Some("x")), "ctx-cut").as_slice(),
        [EngineCommand::CutSelection { .. }]
    ));
    assert!(matches!(
        pick(&mut rt, edit(None), "ctx-select-all").as_slice(),
        [EngineCommand::ContextMenuAction {
            action: ContextMenuAction::SelectAll,
            ..
        }]
    ));

    // Nothing selected: nothing to cut or copy.
    rt.tell(EngineEvent::ContextMenuRequested(edit(None)));
    rt.click("ctx-cut");
    assert!(rt.shows("context-menu") && rt.take().is_empty());
    rt.press(Key::Escape);

    let text = ContextMenuRequested {
        selected_text: Some("hello world".into()),
        ..request(ContextMenuKind::Page)
    };
    rt.tell(EngineEvent::ContextMenuRequested(text.clone()));
    all(&rt, "ctx-copy ctx-back ctx-forward ctx-reload");
    assert!(!rt.shows("ctx-cut"));
    rt.press(Key::Escape);
    pick(&mut rt, text, "ctx-search-selection");
    assert_eq!(active_url(&rt), "https://duckduckgo.com/?q=hello%20world");
}

#[test]
fn the_keyboard_walks_the_menu_and_leaves_it() {
    let mut rt = Rt::with_page(4);
    rt.tell(EngineEvent::ContextMenuRequested(link(
        "https://example.com/",
    )));
    assert_eq!(rt.focused().as_deref(), Some("ctx-open-link-new-tab"));
    // Opened by the pointer, no row is lit yet: the first key lights the first one.
    rt.press(Key::Down);
    assert_eq!(rt.focused().as_deref(), Some("ctx-open-link-new-tab"));
    rt.press(Key::Down);
    assert_eq!(rt.focused().as_deref(), Some("ctx-open-link-window"));
    rt.press(Key::Up);
    rt.press(Key::Up);
    assert_eq!(rt.focused().as_deref(), Some("ctx-save-link"));
    rt.press(Key::Escape);
    assert!(!rt.shows("context-menu"));
    assert_eq!(rt.focused().as_deref(), Some("page-surface"));

    // A page that goes away takes its menu along.
    rt.tell(EngineEvent::ContextMenuRequested(link(
        "https://example.com/",
    )));
    rt.tell(EngineEvent::ViewClosed {
        view_id: ViewId::new(4),
    });
    assert!(!rt.shows("context-menu"));
}

#[test]
fn extension_entries_show_their_state_and_answer() {
    let mut rt = Rt::with_page(4);
    let mut with = request(ContextMenuKind::Page);
    with.extension_menus_json = Some(
        serde_json::json!([{
            "extension_id": "demo@example",
            "extension_name": "Demo Ext",
            "items": [
                {"id": 77, "type": "checkbox", "title": "Pin this page", "checked": true},
                {"id": 78, "type": "separator"},
                {"id": 79, "type": "normal", "title": "Disabled action", "enabled": false}
            ]
        }])
        .to_string(),
    );
    rt.tell(EngineEvent::ContextMenuRequested(with.clone()));
    all(&rt, "ctx-ext-77 ctx-ext-79");
    assert!(rt.labels("ctx-ext-77").contains("Pin this page"));
    assert_eq!(rt.ticked("ctx-ext-77"), Some(true));
    assert_eq!(rt.ticked("ctx-ext-79"), None);
    rt.click("ctx-ext-79");
    assert!(rt.take().is_empty());
    rt.press(Key::Escape);
    assert!(matches!(
        pick(&mut rt, with, "ctx-ext-77").as_slice(),
        [EngineCommand::ExtensionContextMenuClick { view_id, item_id: 77, modifiers: 0, .. }]
            if *view_id == ViewId::new(4)
    ));
}

#[test]
fn long_selections_become_one_short_line() {
    assert_eq!(snippet("a\n b", 9), "a b");
    assert_eq!(snippet("één twee drie", 8), "één twee…");
}

#[test]
fn a_link_opens_beside_its_page_once() {
    let mut rt = Rt::with_page(4);
    let page = rt.rt.state.browser.active_tab_id().unwrap();
    pick(
        &mut rt,
        link("https://example.com/beside"),
        "ctx-open-link-split",
    );
    let new = rt.rt.state.browser.active_tab_id().unwrap();
    assert_eq!(active_url(&rt), "https://example.com/beside");
    let halves = [page, new].map(|tab| rt.rt.state.split_half(tab));
    assert_eq!(halves, [Some(0), Some(1)]);
    // A half can't be split again.
    rt.tell(EngineEvent::ContextMenuRequested(link(
        "https://example.com/",
    )));
    assert!(rt.shows("ctx-open-link-new-tab") && !rt.shows("ctx-open-link-split"));
}

#[test]
fn an_extension_with_many_entries_has_a_menu_of_its_own() {
    let mut rt = Rt::with_page(4);
    let mut with = request(ContextMenuKind::Page);
    let child = |id: u64, title: &str| serde_json::json!({"id": id, "parent_id": 1, "type": "normal", "title": title});
    with.extension_menus_json = Some(
        serde_json::json!([{
            "extension_id": "demo@example",
            "extension_name": "Demo Ext",
            "items": [
                {"id": 1, "type": "normal", "title": "Demo Ext"},
                child(2, "Copy name"),
                child(3, "Copy password"),
            ]
        }])
        .to_string(),
    );
    rt.tell(EngineEvent::ContextMenuRequested(with));
    assert!(!rt.shows("ctx-ext-2"));
    rt.click("ctx-ext-group-0");
    all(&rt, "ctx-ext-back ctx-ext-2 ctx-ext-3");
    assert!(!rt.shows("ctx-ext-1"), "its name is there already");
    assert!(!rt.shows("ctx-reload"));
    rt.click("ctx-ext-back");
    all(&rt, "ctx-reload ctx-ext-group-0");
    rt.click("ctx-ext-group-0");
    rt.click("ctx-ext-3");
    assert!(!rt.shows("context-menu"));
    assert!(matches!(
        rt.take().as_slice(),
        [EngineCommand::ExtensionContextMenuClick { item_id: 3, .. }]
    ));
}
