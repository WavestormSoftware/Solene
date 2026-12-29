use rune::PointerButton;

use super::*;

fn press(window: &mut Window, button: PointerButton, x: f32, y: f32) {
    window.rt.pointer_move(x, y);
    window.rt.button_down(x, y, button);
    window.rt.button_up(x, y, button);
    window.run(0.05);
}

#[test]
fn a_middle_click_scrolls_until_the_next_click() {
    let mut window = Window::new(1);
    window.sent();
    press(&mut window, PointerButton::Middle, 700.0, 300.0);
    assert!(window.rt.find("autoscroll-mark").is_some());
    window.rt.pointer_move(700.0, 420.0);
    window.run(0.3);
    let sent = window.sent();
    assert!(mouse(&sent, MouseEventType::Down).is_empty());
    let down: f32 = sent
        .iter()
        .filter_map(|command| match command {
            EngineCommand::MouseInput { event, .. } => Some(event.wheel_delta_y),
            _ => None,
        })
        .sum();
    assert!(down > 50.0, "{down}");
    window.click(700.0, 420.0);
    let sent = window.sent();
    assert!(window.rt.find("autoscroll-mark").is_none());
    assert!(
        mouse(&sent, MouseEventType::Down).is_empty(),
        "that click only stops"
    );
    window.run(0.2);
    assert!(mouse(&window.sent(), MouseEventType::Wheel).is_empty());
}

#[test]
fn a_middle_click_on_a_link_goes_to_the_page() {
    let mut window = Window::new(1);
    window.event(EngineEvent::LinkHovered {
        view_id: ViewId::new(1),
        url: Some("https://next.example/".into()),
    });
    window.sent();
    press(&mut window, PointerButton::Middle, 700.0, 300.0);
    let sent = window.sent();
    assert_eq!(mouse(&sent, MouseEventType::Down), [1]);
    assert_eq!(mouse(&sent, MouseEventType::Up), [1]);
    assert!(window.rt.find("autoscroll-mark").is_none());
}

#[test]
fn side_buttons_go_through_the_history_of_the_tab() {
    let mut window = Window::new(1);
    window
        .rt
        .update(|s, _| s.navigate_active("solene://settings"));
    window.run(0.2);
    window.sent();
    press(&mut window, PointerButton::Back, 700.0, 300.0);
    assert_eq!(window.rt.state.active_view(), Some(ViewId::new(1)));
    let sent = window.sent();
    assert!(mouse(&sent, MouseEventType::Down).is_empty());
    press(&mut window, PointerButton::Forward, 700.0, 300.0);
    assert_eq!(window.rt.state.active_view(), None);
}

#[test]
fn the_link_preview_waits_and_leaves() {
    let mut window = Window::new(1);
    let hover = |url: Option<&str>| EngineEvent::LinkHovered {
        view_id: ViewId::new(1),
        url: url.map(str::to_string),
    };
    window.event(hover(Some("https://next.example/page")));
    assert!(window.rt.find("link-preview").is_none());
    window.run(0.6);
    assert!(window.rt.find("link-preview").is_some());
    // It steps aside for a pointer in its corner.
    let [x, y, _, h] = window.rect("page-half-0");
    window.rt.pointer_move(x + 40.0, y + h - 12.0);
    window.run(0.5);
    assert!(window.rt.find("link-preview-aside").is_some());
    window.event(hover(None));
    window.run(0.8);
    assert!(window.rt.find("link-preview-aside").is_none());
    // One of our own pages comes in front of the link.
    window.event(hover(Some("https://next.example/page")));
    window.run(0.6);
    window
        .rt
        .update(|s, _| s.navigate_active("solene://settings"));
    window.run(0.8);
    for key in ["link-preview", "link-preview-aside"] {
        assert!(window.rt.find(key).is_none(), "{key}");
    }
}

#[test]
fn a_context_menu_opens_over_its_own_half() {
    let mut window = Window::new(2);
    split(&mut window);
    let [x, y, ..] = window.rect("page-half-1");
    window.event(EngineEvent::ContextMenuRequested(
        solene_engine::ContextMenuRequested {
            view_id: ViewId::new(2),
            kind: solene_engine::ContextMenuKind::Page,
            x: 40,
            y: 60,
            is_editable: false,
            link_url: None,
            page_url: None,
            selected_text: None,
            image_can_be_copied: false,
            image_mime_type: None,
            has_media: false,
            extension_menus_json: None,
        },
    ));
    window.run(0.5);
    assert_eq!(window.rect("context-menu")[..2], [x + 40.0, y + 60.0]);
}
