//! The area for pages: one card or two, each with one ring and its page
//! clipped to the corner.

use rune::{
    Align, Color, Cx, Drag, El, KeyEvent, PointerButton, PointerEvent, Shadow, SurfaceFit,
    Transition, Tx, WheelEvent, col, el, row,
};
use solene_core::{LayoutConfig, LoadState, SidebarSide, TabId, TabState, TabsLayout};

use super::{loading, problems, split};
use crate::shell::{Shell, on, on_drag, on_key, on1};
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui;
use crate::view;

/// Between the page and the edge of the window, and between two pages.
pub(crate) const GAP: f32 = 6.0;
const GRID: f32 = 32.0;

/// Space around the page: `[top, right, bottom, left]`. The toolbar and the
/// sidebar bring their own, so the card only keeps off the free sides.
pub(crate) fn insets(layout: &LayoutConfig) -> [f32; 4] {
    if !layout.page_card {
        return [0.0; 4];
    }
    if layout.frameless {
        return [GAP; 4];
    }
    let sidebar = layout.tabs == TabsLayout::Vertical;
    match layout.sidebar_side {
        SidebarSide::Left if sidebar => [0.0, GAP, GAP, 0.0],
        SidebarSide::Right if sidebar => [0.0, 0.0, GAP, GAP],
        _ => [0.0, GAP, GAP, GAP],
    }
}

pub(crate) fn area(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> El {
    let scale = cx.env().scale;
    let window = cx.window_size();
    let full = s.is_page_fullscreen();
    let [top, right, bottom, left] = if full {
        [0.0; 4]
    } else {
        insets(&s.config.layout)
    };
    let card = row()
        .key("page-card")
        .role("tabpanel")
        .label("Page")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .pt(top)
        .pr(right)
        .pb(bottom)
        .pl(left)
        .child(pages(s, t, cx, scale, window));
    let mut area = row().key("page-area").grow(1.0).min_w(0.0).h_full();
    if full {
        return area.fill(Color::BLACK).child(card);
    }
    match view::extension_popup::sidebar_panel(s, t, scale) {
        Some(panel) if view::extension_popup::sidebar_on_left(s) => {
            area = area.child(panel).child(card);
        }
        Some(panel) => area = area.child(card).child(panel),
        None => area = area.child(card),
    }
    area
}

/// The one element that has the keyboard for pages, with a card per page.
fn pages(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, scale: f32, window: (f32, f32)) -> El {
    let mut shell = row()
        .key("page-surface")
        .role("document")
        .label("Page content")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .focusable(true)
        .no_focus_ring()
        .on_layout_tx(on1(move |s: &mut State, rect: [f32; 4], tx: &mut Tx| {
            s.pages_measured(rect, scale, window, tx);
        }))
        .on_focus_change(on1(|s: &mut State, focused: bool, _tx: &mut Tx| {
            s.on_page_focus_change(focused);
        }))
        .on_key(on_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
            tx.focused() == Some("page-surface") && s.on_page_key_down(ev, tx)
        }))
        .on_key_up(on_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
            tx.focused() == Some("page-surface") && s.on_page_key_up(ev, tx)
        }));
    let Some(pair) = s.split_shown() else {
        let Some(tab) = s.browser.active_tab_id() else {
            return shell;
        };
        return shell.child(half(s, t, cx, 0, tab, scale, false).grow(1.0));
    };
    let width = cx
        .layout_size("page-surface")
        .map_or(window.0, |size| size[0]);
    let first = split::left_width(pair, width);
    for (at, tab) in pair.tabs.into_iter().enumerate() {
        let page = half(s, t, cx, at, tab, scale, true);
        shell = if at == 0 {
            shell
                .child(page.w(first))
                .child(split::divider(t, pair, width))
        } else {
            shell.child(page.grow(1.0))
        };
    }
    shell
}

/// One page. Keyed by its place, so switching tabs keeps the element.
fn half(
    s: &State,
    t: &ThemeTokens,
    cx: &mut Cx<Shell>,
    at: usize,
    id: TabId,
    scale: f32,
    split: bool,
) -> El {
    let full = s.is_page_fullscreen();
    let active = s.browser.active_tab_id() == Some(id);
    let card = s.config.layout.page_card && !full;
    let corner = if card {
        ui::radius(t, t.radius_card)
    } else {
        0.0
    };
    let mut inside = col()
        .key("page-inside")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .radius(corner)
        .clip_rounded(corner);
    if corner > 0.0 {
        inside = inside.continuous_corners();
    }
    if t.grid_lines && !full {
        inside = inside.child(grid(t, cx.window_size()));
    }
    let tab = s.browser.tab(id);
    if let Some(tab) = tab {
        inside = inside.child(content(s, t, cx, tab));
    }
    if active && let Some([x, y, w, h]) = s.page_ime_cursor() {
        inside = inside.child(
            el().key("page-ime-cursor")
                .absolute(x, y)
                .size(w, h)
                .ime_cursor()
                .a11y_hidden(),
        );
    }
    inside = inside.children(loading::line(s, t, id));
    let view = tab.and_then(TabState::shown_view);
    let page = col()
        .key(format!("page-half-{at}"))
        .min_w(0.0)
        .h_full()
        .fill(if full { Color::BLACK } else { t.page_card_bg })
        .transition(Transition::none())
        .cursor(view.map(|view| s.aux_cursor(view)).unwrap_or_default())
        .on_layout_tx(on1(move |s: &mut State, rect: [f32; 4], tx: &mut Tx| {
            s.half_measured(at, rect, scale, tx);
        }))
        .on_pointer_move_local(on1(move |s: &mut State, ev: PointerEvent, tx: &mut Tx| {
            s.point_at_page(id);
            s.on_page_pointer_move(ev, tx);
        }))
        .on_hover_change(on1(move |s: &mut State, inside: bool, tx: &mut Tx| {
            s.point_at_page(id);
            s.on_page_hover_change(inside, tx);
        }))
        .pointer_buttons([
            PointerButton::Middle,
            PointerButton::Secondary,
            PointerButton::Back,
            PointerButton::Forward,
        ])
        .on_drag(on_drag(
            move |s: &mut State, drag: &mut Drag, tx: &mut Tx| {
                if drag.phase == rune::Phase::Down {
                    s.focus_page(id);
                }
                s.on_page_pointer_drag(drag, tx);
            },
        ))
        .on_wheel(on1(move |s: &mut State, ev: WheelEvent, tx: &mut Tx| {
            s.point_at_page(id);
            s.on_page_wheel(ev, tx)
        }))
        .on_press_within(on(move |s: &mut State, _tx: &mut Tx| s.focus_page(id)))
        .child(inside);
    let page = if corner > 0.0 {
        page.radius(corner).continuous_corners()
    } else {
        page
    };
    if split && active {
        return page.box_shadow(Shadow {
            x: 0.0,
            y: 0.0,
            blur: 0.0,
            spread: 1.0,
            color: t.accent.alpha(0.7),
            inset: false,
        });
    }
    if card || split {
        ui::ring(t, page)
    } else {
        page
    }
}

fn content(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, tab: &TabState) -> El {
    let shows_picture = matches!(
        tab.navigation.load,
        LoadState::Loading { .. } | LoadState::Loaded
    );
    if shows_picture
        && let Some(view) = tab.shown_view()
        && let Some(surface) = s.surface_of(view)
    {
        let picture = el()
            .key("page-surface-canvas")
            .w_full()
            .h_full()
            .min_h(0.0)
            .native_surface(surface, SurfaceFit::Stretch)
            .a11y_hidden();
        return if s.picture_is_exact(view) {
            // Pixel for pixel from the top left: a card that grows shows more
            // page as soon as there is more, and never a stretched one.
            picture
                .surface_unscaled(true)
                .surface_anchor(Align::Start, Align::Start)
        } else {
            picture
        };
    }
    let path = tab.url.strip_prefix("solene://").unwrap_or_default();
    if let Some(page) = crate::parts::page(s, t, cx, path) {
        return page;
    }
    match path.split(['/', '?', '#']).next().unwrap_or_default() {
        "history" => return view::history::history_page(s, t, tab),
        "bookmarks" => return view::history::bookmarks_page(s, t, tab),
        "downloads" => return view::downloads::downloads_page(s, t, tab),
        "diagnostics" => return view::diagnostics::diagnostics_page(s, t, tab),
        "settings" => return view::settings::settings_page(s, t, tab),
        "extensions" => return view::extensions::manager_page(s, t, tab),
        _ => {}
    }
    match &tab.navigation.load {
        LoadState::NewTab => new_tab(t),
        LoadState::Loading { .. } | LoadState::Loaded => blank(tab),
        LoadState::Failed { message } => problems::failed(s, t, tab, message),
        LoadState::Crashed { message } => problems::crashed(s, t, tab, message),
    }
}

/// Nothing to show yet: the plain page colour, and words for a screen reader.
fn blank(tab: &TabState) -> El {
    let loading = tab.navigation.load.is_loading();
    let page = el().key("page-blank").w_full().h_full();
    if loading {
        page.role("status").label("Loading")
    } else {
        page
    }
}

/// Until the start page draws itself.
fn new_tab(t: &ThemeTokens) -> El {
    col().key("new-tab-page").w_full().h_full().center().child(
        rune::icon(&crate::icons::SOLENE_LOGO, 96.0)
            .role("img")
            .label(if t.uppercase_mono { "SOLENE" } else { "Solene" }),
    )
}

fn grid(t: &ThemeTokens, (width, height): (f32, f32)) -> El {
    let line = |at: usize| at as f32 * GRID;
    let columns = (1..(width / GRID) as usize + 1).map(|at| {
        el().absolute(line(at), 0.0)
            .w(1.0)
            .h_full()
            .fill(t.grid_line)
    });
    let rows = (1..(height / GRID) as usize + 1).map(|at| {
        el().absolute(0.0, line(at))
            .w_full()
            .h(1.0)
            .fill(t.grid_line)
    });
    el().key("grid-lines")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .a11y_hidden()
        .children(columns)
        .children(rows)
}
