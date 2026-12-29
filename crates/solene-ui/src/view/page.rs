//! Page card: New Tab, placeholder loaded pages, loading, error and crash states.

use rune::{
    Align, Cx, Drag, El, KeyEvent, PointerButton, PointerEvent, Tx, WheelEvent, col, el, icon, row,
    text,
};
use solene_core::{Density, LoadState, TabState};

use crate::icons::{GLOBE, LOCK, SOLENE_LOGO};
use crate::shell::Shell;
use crate::state::{PageKind, State, host_of_url};
use crate::theme::ThemeTokens;
use crate::view::extension_popup;
use crate::view::widgets::{
    letter_badge, radius_for, skeleton_block, skeleton_line, tab_initial, ui_font, ui_text,
};

fn page_padding(density: Density, spacing: f32) -> f32 {
    (match density {
        Density::Compact => 16.0,
        Density::Normal => 28.0,
        Density::Roomy => 40.0,
    }) * spacing
}

pub(crate) fn page_area(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> El {
    let scale = cx.env().scale;
    let card = page_card(s, t, cx);
    let sidebar = extension_popup::sidebar_panel(s, t, scale);
    let mut area = row()
        .key("page-area")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .fill(t.page_bg);
    match sidebar {
        Some(panel) if extension_popup::sidebar_on_left(s) => area = area.child(panel).child(card),
        Some(panel) => area = area.child(card).child(panel),
        None => area = area.child(card),
    }
    area
}

fn page_card(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> El {
    let scale = cx.env().scale;
    let (win_w, win_h) = cx.window_size();
    let mut card = if s.config.layout.page_card {
        col()
            .key("page-card")
            .role("tabpanel")
            .label("Page")
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .fill(t.page_card_bg)
            .radius(t.radius_card)
            .border(1.0, t.page_card_border)
            .padding(1.0)
            .clip_rounded(t.radius_card)
    } else {
        col()
            .key("page-card")
            .role("tabpanel")
            .label("Page")
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .fill(t.page_card_bg)
    };
    if t.grid_lines {
        card = card.child(grid_layer(t, win_w, win_h));
    }
    let content = page_content(s, t, cx, scale);
    card = card.child(content);
    if s.page_kind() == PageKind::Loading {
        // Overlay the loading line so navigation start/finish does not shift the
        // page surface height by 3 px and trigger redundant engine resizes.
        card = card.child(
            el().key("loading-line")
                .absolute(0.0, 0.0)
                .w_full()
                .h(3.0)
                .linear_gradient(
                    std::f32::consts::FRAC_PI_2,
                    [(0.0, t.gradient_start), (1.0, t.gradient_end)],
                )
                .a11y_hidden(),
        );
    }
    card
}

fn grid_layer(t: &ThemeTokens, win_w: f32, win_h: f32) -> El {
    let step = 32.0;
    let mut layer = el()
        .key("grid-lines")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .a11y_hidden();
    let mut x = step;
    while x < win_w + step {
        layer = layer.child(el().absolute(x, 0.0).w(1.0).h_full().fill(t.grid_line));
        x += step;
    }
    let mut y = step;
    while y < win_h + step {
        layer = layer.child(el().absolute(0.0, y).w_full().h(1.0).fill(t.grid_line));
        y += step;
    }
    layer
}

fn page_content(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, scale: f32) -> El {
    let pad = page_padding(s.config.appearance.density, t.spacing);
    let mut surface_shown = false;
    let inner = if let Some(tab) = s.browser.active_tab() {
        let surface = match tab.navigation.load {
            LoadState::Loading { .. } | LoadState::Loaded => s.active_surface(),
            _ => None,
        };
        if let Some(surface) = surface {
            surface_shown = true;
            el().key("page-surface-canvas")
                .w_full()
                .h_full()
                .min_h(0.0)
                .native_surface(surface, rune::SurfaceFit::Stretch)
                .a11y_hidden()
        } else {
            let path = tab.url.strip_prefix("solene://").unwrap_or_default();
            if let Some(page) = crate::parts::page(s, t, cx, path) {
                page
            } else if tab.url.starts_with("solene://history") {
                crate::view::history::history_page(s, t, tab)
            } else if tab.url.starts_with("solene://bookmarks") {
                crate::view::history::bookmarks_page(s, t, tab)
            } else if tab.url.starts_with("solene://downloads") {
                crate::view::downloads::downloads_page(s, t, tab)
            } else if tab.url.starts_with("solene://diagnostics") {
                crate::view::diagnostics::diagnostics_page(s, t, tab)
            } else if tab.url.starts_with("solene://settings") {
                crate::view::settings::settings_page(s, t, tab)
            } else if tab.url.starts_with("solene://extensions") {
                crate::view::extensions::manager_page(s, t, tab)
            } else {
                match &tab.navigation.load {
                    LoadState::NewTab => new_tab_page(t, pad),
                    LoadState::Loading { .. } => loading_page(t, tab, pad),
                    LoadState::Loaded => loaded_page(t, tab, pad),
                    LoadState::Failed { message } => {
                        crate::view::basics::error_page(s, t, tab, message)
                    }
                    LoadState::Crashed { message } => {
                        crate::view::basics::crash_page(s, t, tab, message)
                    }
                }
            }
        }
    } else {
        new_tab_page(t, pad)
    };

    let mut shell = col()
        .key("page-surface")
        .role("document")
        .label("Page content")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .focusable(true)
        .no_focus_ring()
        .on_drawn_layout_tx(crate::shell::on1(
            move |s: &mut State, rect: [f32; 4], _tx: &mut Tx| {
                // Measure the page surface shell from frame 0 (even on New Tab before
                // the first web frame arrives) so CreateView starts at the exact rect
                // and display scale that Rune will stretch frames into.
                s.update_viewport(rect, scale);
            },
        ));
    shell = shell
        .cursor(s.page_cursor())
        .on_focus_change(crate::shell::on1(
            |s: &mut State, focused: bool, _tx: &mut Tx| {
                s.on_page_focus_change(focused);
            },
        ))
        .on_pointer_move_local(crate::shell::on1(
            |s: &mut State, ev: PointerEvent, tx: &mut Tx| {
                s.on_page_pointer_move(ev, tx);
            },
        ))
        .on_hover_change(crate::shell::on1(
            |s: &mut State, inside: bool, tx: &mut Tx| {
                s.on_page_hover_change(inside, tx);
            },
        ))
        .pointer_buttons([
            PointerButton::Middle,
            PointerButton::Secondary,
            PointerButton::Back,
            PointerButton::Forward,
        ])
        .on_drag(crate::shell::on_drag(
            |s: &mut State, drag: &mut Drag, tx: &mut Tx| {
                s.on_page_pointer_drag(drag, tx);
            },
        ))
        .on_wheel(crate::shell::on1(
            |s: &mut State, ev: WheelEvent, tx: &mut Tx| s.on_page_wheel(ev, tx),
        ))
        .on_key(crate::shell::on_key(
            |s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
                tx.focused() == Some("page-surface") && s.on_page_key_down(ev, tx)
            },
        ))
        .on_key_up(crate::shell::on_key(
            |s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
                tx.focused() == Some("page-surface") && s.on_page_key_up(ev, tx)
            },
        ));
    if surface_shown && let Some([x, y, w, h]) = s.page_ime_cursor() {
        shell = shell.child(
            el().key("page-ime-cursor")
                .absolute(x, y)
                .size(w, h)
                .ime_cursor()
                .a11y_hidden(),
        );
    }
    shell.child(inner)
}

fn page_shell(key: &'static str) -> El {
    col()
        .key(key)
        .w_full()
        .h_full()
        .min_h(0.0)
        .center()
        .padding(24.0)
}

fn new_tab_page(t: &ThemeTokens, _pad: f32) -> El {
    page_shell("new-tab-page")
        .gap(14.0)
        .child(
            icon(&SOLENE_LOGO, 96.0)
                .role("img")
                .label("Solene split sun logo"),
        )
        .child(
            text(if t.uppercase_mono { "SOLENE" } else { "Solene" })
                .font(crate::view::widgets::ui_font(t, 24.0, 650.0))
                .color(t.text)
                .role("heading"),
        )
        .child(
            ui_text(
                "Search or enter an address to begin",
                t,
                13.0,
                400.0,
                t.text_secondary,
            )
            .align(Align::Center),
        )
}

fn loaded_page(t: &ThemeTokens, tab: &TabState, pad: f32) -> El {
    let title = if tab.title.trim().is_empty() {
        host_or_url(tab)
    } else {
        tab.title.clone()
    };
    let host = host_of_url(&tab.url);
    let page_pad = pad.max(20.0);
    let mut page = col()
        .key("mock-page")
        .w_full()
        .max_w(680.0)
        .gap(14.0)
        .child(page_header(t, &title, &host, &tab.url));
    let host_lower = host.to_ascii_lowercase();
    if host_lower.contains("github") {
        page = page.child(github_blocks(t));
    } else if host_lower.contains("wikipedia") {
        page = page.child(article_blocks(t));
    } else {
        page = page.child(generic_blocks(t));
    }
    col()
        .key("loaded-page")
        .w_full()
        .h_full()
        .min_h(0.0)
        .items_center()
        .padding(page_pad)
        .child(page)
}

fn loading_page(t: &ThemeTokens, tab: &TabState, pad: f32) -> El {
    let host = host_of_url(&tab.url);
    let host = if host.is_empty() {
        host_or_url(tab)
    } else {
        host
    };
    let page_pad = pad.max(20.0);
    let page = col()
        .key("loading-page")
        .w_full()
        .max_w(680.0)
        .gap(14.0)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(letter_badge(&tab_initial(&host), false, t).a11y_hidden())
                .child(ui_text(host.clone(), t, 12.5, 500.0, t.text_secondary))
                .child(icon(&GLOBE, 13.0).color(t.text_muted).a11y_hidden()),
        )
        .child(ui_text(format!("Loading {host}…"), t, 14.0, 500.0, t.text).role("status"))
        .child(skeleton_line(420.0, 22.0, t))
        .child(skeleton_line(620.0, 10.0, t))
        .child(skeleton_line(580.0, 10.0, t))
        .child(skeleton_line(600.0, 10.0, t))
        .child(skeleton_line(360.0, 10.0, t))
        .child(skeleton_block(150.0, t))
        .child(skeleton_line(560.0, 10.0, t))
        .child(skeleton_line(420.0, 10.0, t));
    col()
        .key("loading-shell")
        .w_full()
        .h_full()
        .min_h(0.0)
        .items_center()
        .padding(page_pad)
        .child(page)
}

fn host_or_url(tab: &TabState) -> String {
    let host = host_of_url(&tab.url);
    if host.is_empty() {
        if tab.url.trim().is_empty() {
            "New Tab".to_string()
        } else {
            tab.url.clone()
        }
    } else {
        host
    }
}

fn page_header(t: &ThemeTokens, title: &str, host: &str, url: &str) -> El {
    let secure = url.starts_with("https://");
    let badge_host = if host.is_empty() { title } else { host };
    let mut host_row = row()
        .gap(8.0)
        .center_y()
        .child(letter_badge(&tab_initial(badge_host), false, t).a11y_hidden());
    if !host.is_empty() {
        host_row = host_row.child(ui_text(host, t, 12.5, 500.0, t.text_secondary));
    }
    if secure {
        host_row = host_row
            .child(icon(&LOCK, 12.0).color(t.text_muted).a11y_hidden())
            .child(ui_text("Secure", t, 11.0, 450.0, t.text_muted));
    }
    col()
        .key("page-header")
        .w_full()
        .gap(8.0)
        .child(host_row)
        .child(
            ui_text(title, t, 22.0, 650.0, t.text)
                .wrap()
                .role("heading"),
        )
        .child(
            text(url.to_string())
                .font(ui_font(t, 11.5, 400.0))
                .color(t.text_muted)
                .truncate()
                .a11y_hidden(),
        )
        .child(el().w_full().h(1.0).fill(t.divider).a11y_hidden())
}

fn line(frac: f32, height: f32, t: &ThemeTokens) -> El {
    el().w_frac(frac)
        .h(height)
        .radius(radius_for(t, height.min(6.0) * 0.5))
        .fill(t.control_hover)
}

fn article_blocks(t: &ThemeTokens) -> El {
    col()
        .key("mock-article")
        .w_full()
        .gap(10.0)
        .child(line(0.95, 10.0, t))
        .child(line(0.92, 10.0, t))
        .child(line(0.88, 10.0, t))
        .child(line(0.94, 10.0, t))
        .child(line(0.56, 10.0, t))
        .child(el().h(6.0))
        .child(skeleton_block(148.0, t))
        .child(el().h(2.0))
        .child(line(0.9, 10.0, t))
        .child(line(0.85, 10.0, t))
        .child(line(0.62, 10.0, t))
}

fn github_blocks(t: &ThemeTokens) -> El {
    let mut list = col()
        .key("mock-github")
        .w_full()
        .gap(10.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .child(
                    col()
                        .grow(1.0)
                        .h(84.0)
                        .radius(radius_for(t, 6.0))
                        .fill(t.control_hover),
                )
                .child(
                    col()
                        .grow(1.0)
                        .h(84.0)
                        .radius(radius_for(t, 6.0))
                        .fill(t.control_hover),
                ),
        )
        .child(line(0.42, 12.0, t));
    for index in 0..5 {
        let width = match index {
            0 => 0.58,
            1 => 0.46,
            2 => 0.64,
            3 => 0.52,
            _ => 0.38,
        };
        list = list.child(
            row()
                .key(format!("mock-file-{index}"))
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    el().size(14.0, 14.0)
                        .radius(radius_for(t, 3.0))
                        .fill(t.control_hover),
                )
                .child(line(width, 9.0, t)),
        );
    }
    list
}

fn generic_blocks(t: &ThemeTokens) -> El {
    col()
        .key("mock-generic")
        .w_full()
        .gap(12.0)
        .child(
            el().w_full()
                .h(136.0)
                .radius(radius_for(t, 8.0))
                .fill(t.control_hover),
        )
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(
                    col()
                        .grow(1.0)
                        .h(92.0)
                        .radius(radius_for(t, 6.0))
                        .fill(t.control_hover),
                )
                .child(
                    col()
                        .grow(1.0)
                        .h(92.0)
                        .radius(radius_for(t, 6.0))
                        .fill(t.control_hover),
                )
                .child(
                    col()
                        .grow(1.0)
                        .h(92.0)
                        .radius(radius_for(t, 6.0))
                        .fill(t.control_hover),
                ),
        )
        .child(line(0.9, 10.0, t))
        .child(line(0.84, 10.0, t))
        .child(line(0.58, 10.0, t))
}
