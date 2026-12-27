//! Page card: New Tab, placeholder loaded pages, loading, error and crash states.

use rune::{Align, Cx, El, Tx, col, el, icon, row, text};
use solene_core::{Density, LoadState, TabState};

use crate::icons::{GLOBE, LOCK, REFRESH_CW, SERVER_CRASH, SOLENE_LOGO, TRIANGLE_ALERT};
use crate::state::{PageKind, State, host_of_url};
use crate::theme::ThemeTokens;
use crate::view::widgets::{
    letter_badge, primary_button, radius_for, skeleton_block, skeleton_line, tab_initial, ui_font,
    ui_text,
};

fn page_padding(density: Density) -> f32 {
    match density {
        Density::Compact => 16.0,
        Density::Normal => 28.0,
        Density::Roomy => 40.0,
    }
}

pub(crate) fn page_area(s: &State, t: &ThemeTokens, cx: &mut Cx<State>) -> El {
    el().key("page-area")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .fill(t.page_bg)
        .child(page_card(s, t, cx))
}

fn page_card(s: &State, t: &ThemeTokens, cx: &mut Cx<State>) -> El {
    let scale = cx.env().scale;
    let (win_w, win_h) = cx.window_size();
    let mut card = if s.config.layout.page_card {
        col()
            .key("page-card")
            .role("tabpanel")
            .label("Page")
            .w_full()
            .h_full()
            .fill(t.page_card_bg)
            .radius(t.radius_card)
            .border(1.0, t.page_card_border)
            .clip_rounded(t.radius_card)
    } else {
        col()
            .key("page-card")
            .role("tabpanel")
            .label("Page")
            .w_full()
            .h_full()
            .fill(t.page_card_bg)
    };
    card = card.on_drawn_layout_tx(move |s: &mut State, rect: [f32; 4], _tx: &mut Tx| {
        s.update_viewport(rect, scale);
    });

    if t.grid_lines {
        card = card.child(grid_layer(t, win_w, win_h));
    }
    if s.page_kind() == PageKind::Loading {
        card = card.child(
            el().key("loading-line")
                .w_full()
                .h(3.0)
                .linear_gradient(
                    std::f32::consts::FRAC_PI_2,
                    [(0.0, t.gradient_start), (1.0, t.gradient_end)],
                )
                .a11y_hidden(),
        );
    }
    let content = page_content(s, t);
    card.child(content)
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

fn page_content(s: &State, t: &ThemeTokens) -> El {
    let pad = page_padding(s.config.appearance.density);
    let Some(tab) = s.browser.active_tab() else {
        return new_tab_page(t, pad);
    };
    let surface = match tab.navigation.load {
        LoadState::Loading { .. } | LoadState::Loaded => s.active_surface(),
        _ => None,
    };
    if let Some(surface) = surface {
        return el()
            .key("page-surface")
            .w_full()
            .h_full()
            .native_surface(surface, rune::SurfaceFit::Fit);
    }
    match &tab.navigation.load {
        LoadState::NewTab => new_tab_page(t, pad),
        LoadState::Loading { .. } => loading_page(t, tab, pad),
        LoadState::Loaded => loaded_page(t, tab, pad),
        LoadState::Failed { message } => error_page(s, t, tab, message, pad),
        LoadState::Crashed { message } => crash_page(s, t, tab, message, pad),
    }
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

fn error_page(s: &State, t: &ThemeTokens, tab: &TabState, message: &str, _pad: f32) -> El {
    let host = host_of_url(&tab.url);
    let host = if host.is_empty() {
        host_or_url(tab)
    } else {
        host
    };
    let retry_focused = s.focused_key.as_deref() == Some("page-retry");
    let compact = s.config.appearance.density == Density::Compact;
    let icon_size = if compact { 32.0 } else { 42.0 };
    page_shell("error-page")
        .gap(10.0)
        .child(
            icon(&TRIANGLE_ALERT, icon_size)
                .color(t.danger)
                .a11y_hidden(),
        )
        .child(
            ui_text("This page couldn't be loaded", t, 20.0, 650.0, t.text)
                .align(Align::Center)
                .role("heading"),
        )
        .child(ui_text(host, t, 12.5, 500.0, t.text_secondary).align(Align::Center))
        .child(
            text(message.to_string())
                .font(crate::view::widgets::ui_font(t, 13.0, 400.0))
                .color(t.text_secondary)
                .wrap()
                .max_w(460.0)
                .align(Align::Center),
        )
        .child(el().mt(6.0).child(primary_button(
            "page-retry",
            "Try again",
            Some(&REFRESH_CW),
            t,
            retry_focused,
            |s: &mut State, _tx: &mut Tx| s.retry_active_tab(),
        )))
}

fn crash_page(s: &State, t: &ThemeTokens, tab: &TabState, message: &str, _pad: f32) -> El {
    let title = if tab.title.trim().is_empty() {
        host_or_url(tab)
    } else {
        tab.title.clone()
    };
    let reload_focused = s.focused_key.as_deref() == Some("page-reload");
    let compact = s.config.appearance.density == Density::Compact;
    let icon_size = if compact { 32.0 } else { 42.0 };
    page_shell("crash-page")
        .gap(10.0)
        .child(icon(&SERVER_CRASH, icon_size).color(t.danger).a11y_hidden())
        .child(
            ui_text("This tab crashed", t, 20.0, 650.0, t.text)
                .align(Align::Center)
                .role("heading"),
        )
        .child(ui_text(title, t, 12.5, 500.0, t.text_secondary).align(Align::Center))
        .child(
            text(message.to_string())
                .font(crate::view::widgets::ui_font(t, 13.0, 400.0))
                .color(t.text_secondary)
                .wrap()
                .max_w(460.0)
                .align(Align::Center),
        )
        .child(el().mt(6.0).child(primary_button(
            "page-reload",
            "Reload page",
            Some(&REFRESH_CW),
            t,
            reload_focused,
            |s: &mut State, _tx: &mut Tx| s.retry_active_tab(),
        )))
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
