//! One tab: a row in the sidebar, a cell in the rail or the pinned grid, or a
//! tab on top.

use rune::{Color, El, Icon, Key, LoopSpec, Side, Transition, Tx, el, row};
use solene_core::{LoadState, TabId, TabState};

use super::layout::{Form, Frame};
use crate::icons;
use crate::shell::{Shell, on, on_key};
use crate::state::{State, host_of_url};
use crate::theme::ThemeTokens;
use crate::ui::{self, MEDIUM, size};

const MARK: f32 = 16.0;
const PAD: f32 = 8.0;
const LEAD: f32 = 10.0;
/// Close and sound: a 22 px button in a 32 px row leaves 5 on each side.
const TOOL: f32 = 24.0;

pub(super) fn key(id: TabId) -> String {
    format!("tab-{}", id.get())
}

/// The name of a tab, also while the page has none.
pub(super) fn title(tab: &TabState) -> String {
    let title = tab.title.trim();
    if tab.is_new_tab() || (title.is_empty() && host_of_url(&tab.url).is_empty()) {
        return if tab.private {
            "New private tab".to_string()
        } else {
            "New tab".to_string()
        };
    }
    if title.is_empty() {
        host_of_url(&tab.url)
    } else {
        title.to_string()
    }
}

fn own_icon(tab: &TabState) -> Option<&'static Icon> {
    match &tab.navigation.load {
        LoadState::Failed { .. } | LoadState::Crashed { .. } => {
            return Some(&icons::TRIANGLE_ALERT);
        }
        _ => {}
    }
    if tab.is_new_tab() {
        return Some(if tab.private {
            &icons::VENETIAN_MASK
        } else {
            &icons::SEARCH
        });
    }
    let page = tab.url.strip_prefix("solene://")?;
    Some(match page.split(['/', '?', '#']).next().unwrap_or("") {
        "settings" => &icons::SETTINGS,
        "history" => &icons::HISTORY,
        "bookmarks" => &icons::BOOKMARK,
        "downloads" => &icons::DOWNLOAD,
        "extensions" => &icons::PUZZLE,
        "passwords" => &icons::KEY_ROUND,
        "tasks" | "diagnostics" => &icons::ACTIVITY,
        _ => &icons::FILE,
    })
}

/// What stands for the page: a ring while it loads, else its icon.
pub(super) fn mark(s: &State, t: &ThemeTokens, tab: &TabState, size: f32) -> El {
    if tab.is_loading() {
        return el()
            .key("ring")
            .size(size, size)
            .center()
            .child(ui::progress_ring(t, size - 2.0, None).looping(LoopSpec::rotation(0.9)))
            .a11y_hidden();
    }
    let icon = match own_icon(tab) {
        Some(icon) => ui::glyph(icon, size, t.tab_text_muted),
        None => match s.tab_icon(tab) {
            Some(picture) => ui::favicon(t, ui::Mark::Picture(&picture), size),
            None => {
                let (title, host) = (title(tab), host_of_url(&tab.url));
                let mark = ui::Mark::Letter {
                    title: if host.is_empty() { &title } else { &host },
                    host: &host,
                };
                ui::favicon(t, mark, size)
            }
        },
    };
    let icon = el().key("icon").size(size, size).child(icon);
    if tab.is_asleep() {
        icon.opacity(0.45)
    } else {
        icon
    }
}

fn describe(s: &State, tab: &TabState) -> String {
    let host = host_of_url(&tab.url);
    let mut parts = Vec::new();
    if !host.is_empty() {
        parts.push(host);
    }
    if tab.pinned {
        parts.push("Pinned".to_string());
    }
    if let Some(group) = tab.group.and_then(|id| s.store.groups().get(id)) {
        parts.push(format!("In group {}", super::groups::name(&group)));
    }
    if let Some(other) = s.split_partner(tab.id).and_then(|id| s.browser.tab(id)) {
        parts.push(format!("Split view with {}", title(other)));
    }
    if tab.is_asleep() {
        parts.push("Asleep".to_string());
    }
    if tab.muted {
        parts.push("Muted".to_string());
    } else if plays(s, tab) {
        parts.push("Playing sound".to_string());
    }
    parts.join(", ")
}

pub(super) fn plays(s: &State, tab: &TabState) -> bool {
    tab.view
        .and_then(|view| s.page(view))
        .is_some_and(|page| page.indicators.playing_audio)
}

/// A small button inside a tab. It shows no surface of the row it is in.
fn tool(
    t: &ThemeTokens,
    key: String,
    name: String,
    icon: &'static Icon,
    press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let base = el()
        .key(key)
        .role("button")
        .label(name)
        .size(TOOL, TOOL)
        .center();
    ui::pressable(t, ui::rounded(t, base, 6.0), Color::TRANSPARENT, true)
        .hover(t.control_pressed)
        .on_press(on(press))
        .child(ui::glyph(icon, 14.0, t.tab_text_muted))
}

pub(super) struct Tab<'a> {
    pub(super) tab: &'a TabState,
    pub(super) active: bool,
    pub(super) picked: bool,
    pub(super) frame: Frame,
    pub(super) index: usize,
    pub(super) count: usize,
}

impl Tab<'_> {
    /// Only an icon fits.
    fn is_cell(&self) -> bool {
        self.tab.pinned || self.frame.form == Form::Rail
    }

    pub(super) fn build(&self, s: &State, t: &ThemeTokens, rect: [f32; 4]) -> El {
        let id = self.tab.id;
        let name = title(self.tab);
        let ground = if self.active {
            // The marker is its surface.
            Color::TRANSPARENT
        } else if self.picked {
            t.control_pressed
        } else if self.tab.pinned && self.frame.form == Form::Rows {
            t.control_hover
        } else {
            Color::TRANSPARENT
        };
        let base = el()
            .key(key(id))
            .role("tab")
            .label(name.clone())
            .description(describe(s, self.tab))
            .checked(self.active)
            .focus_selected(self.active)
            .position_in_set(self.index + 1, self.count)
            .absolute(rect[0], rect[1])
            .size(rect[2], rect[3])
            .hover_group();
        let mut base = ui::pressable(t, ui::rounded(t, base, t.radius_tab), ground, true)
            .hover(if self.active {
                Color::TRANSPARENT
            } else {
                t.tab_hover_bg
            })
            .press(if self.active {
                Color::TRANSPARENT
            } else {
                t.control_pressed
            })
            .on_press(on(move |s, tx| s.tab_pressed(id, tx)))
            .on_middle_press(on(move |s, tx| s.close_tabs(&[id], tx)))
            .a11y_action(
                "pin",
                if self.tab.pinned {
                    "Unpin tab"
                } else {
                    "Pin tab"
                },
                move |shell: &mut Shell, tx: &mut Tx| {
                    let s = shell.window_mut(tx.window_key());
                    s.toggle_pins(&[id]);
                    tx.motion(s.motion().standard());
                },
            )
            .on_key(on_key(move |s, event, tx| match event.key {
                Key::Delete => {
                    s.close_tabs(&[id], tx);
                    true
                }
                _ => false,
            }))
            .transition(Transition::opacity())
            .transition_motion(t.motion.standard(), t.motion.quick());
        let plain_tip = !s.config.on("tabs.previews");
        if plain_tip && self.is_cell() {
            let side = match self.frame.form {
                Form::Top => Side::Bottom,
                _ => s.away_from_sidebar(),
            };
            base = base.help(name).help_side(side);
        }
        base.child(self.body(s, t, rect[2], rect[3]))
    }

    /// The inside, also of the copy that follows the pointer.
    pub(super) fn body(&self, s: &State, t: &ThemeTokens, w: f32, h: f32) -> El {
        let id = self.tab.id;
        let base = row()
            .key("body")
            .matched(format!("tab-body-{}", id.get()))
            .matched_crop()
            .size(w, h)
            .center_y();
        let mark = mark(s, t, self.tab, MARK);
        let sounds = self.tab.muted || plays(s, self.tab);
        if self.is_cell() {
            let mut cell = base.center().child(mark);
            if sounds {
                cell = cell.child(self.sound_dot(t, w, h));
            }
            return cell;
        }
        let name = title(self.tab);
        let text_x = PAD + MARK + LEAD;
        let close = tool(
            t,
            format!("close-tab-{}", id.get()),
            format!("Close {name}"),
            &icons::X,
            move |s, tx| s.close_tabs(&[id], tx),
        );
        let right = 5.0;
        let ink = if self.active {
            t.tab_text
        } else if self.tab.is_asleep() {
            t.tab_text_muted.alpha(0.85)
        } else {
            t.tab_text_muted
        };
        let words = |width: f32| {
            row()
                .absolute(text_x, 0.0)
                .size(width.max(0.0), h)
                .center_y()
                .child(
                    ui::plain(t, name.clone(), size::BODY, MEDIUM, ink)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate_fade()
                        .a11y_hidden(),
                )
        };
        let mut line = base.child(el().absolute(PAD, (h - MARK) / 2.0).child(mark));
        // Sound keeps its place, so it doesn't run from the pointer.
        let short = w - text_x - right - TOOL * if sounds { 2.0 } else { 1.0 };
        let full = if sounds { short } else { short + TOOL };
        let fits = name.chars().count() as f32 * 6.2 < short;
        if self.active || sounds || fits {
            line = line.child(words(short).key("title"));
        } else {
            // The same words twice: only their end changes when the close
            // button comes in, at once, so nothing seems to move.
            let swap = |element: El| element.group_motion(rune::Anim::INSTANT, rune::Anim::INSTANT);
            line = line
                .child(swap(words(full)).key("title").group_opacity(1.0, 0.0))
                .child(
                    swap(words(short))
                        .key("title-short")
                        .group_opacity(0.0, 1.0),
                );
        }
        let y = (h - TOOL) / 2.0;
        if sounds {
            let x = w - right - TOOL * 2.0;
            line = line.child(self.sound(t).absolute(x, y));
        }
        let close = if self.active {
            close
        } else {
            close.group_opacity(0.0, 1.0)
        };
        line.child(close.absolute(w - right - TOOL, y))
    }

    fn sound(&self, t: &ThemeTokens) -> El {
        let (id, muted) = (self.tab.id, self.tab.muted);
        let (icon, name) = if muted {
            (&icons::VOLUME_X, "Unmute tab")
        } else {
            (&icons::VOLUME_2, "Mute tab")
        };
        let button = tool(
            t,
            format!("sound-tab-{}", id.get()),
            name.to_string(),
            icon,
            move |s, _| s.set_tab_muted(id, !muted),
        );
        ui::tooltip(t, button, name.to_string(), None, Side::Bottom)
    }

    /// In the corner of a tab that is only an icon.
    fn sound_dot(&self, t: &ThemeTokens, w: f32, h: f32) -> El {
        let icon = if self.tab.muted {
            &icons::VOLUME_X
        } else {
            &icons::VOLUME_2
        };
        let edge = 14.0;
        el().absolute(w / 2.0 + 3.0, h / 2.0 + 1.0)
            .size(edge, edge)
            .center()
            .radius(ui::radius(t, edge / 2.0))
            .fill(if self.active {
                t.tab_active_bg
            } else {
                t.sidebar_bg
            })
            .child(ui::glyph(icon, 11.0, t.tab_text))
            .a11y_hidden()
    }
}
