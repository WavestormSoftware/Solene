//! How the search field and its list look.

use rune::{AutoComplete, BackdropBlur, Color, Cursor, El, ScrollSpec, col, row, text_input};
use solene_services::omnibox::{Suggestion, SuggestionKind, Target};

use super::search::{self, FIELD};
use crate::icons;
use crate::shell::{edit, on, on_field_key};
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, Mark, size, sp};

pub(super) const HEIGHT: f32 = 56.0;
const CORNER: f32 = 20.0;
const ROW: f32 = 38.0;
const LIST: &str = "start-suggestions";

/// Solid enough for the text at any hour, thin enough to feel the sky.
pub(super) fn ground(t: &ThemeTokens) -> Color {
    if t.square {
        // Theme files can give fields a see-through color.
        crate::theme::blend(t.address_bg, t.page_card_bg).alpha(0.94)
    } else if t.dark {
        super::light::hex(0x0b0e1c).alpha(0.74)
    } else {
        Color::WHITE.alpha(0.86)
    }
}

pub(super) fn field(s: &State, t: &ThemeTokens, plain: bool, [x, y, w]: [f32; 3]) -> El {
    let search = &s.parts.start.search;
    let mut input = text_input(&search.edit, ui::font(t, size::LARGE, ui::REGULAR).lh(26.0))
        .key(FIELD)
        .role("combobox")
        .label("Search or type an address")
        .single_line()
        .auto_complete(AutoComplete::List)
        .expanded(search.open)
        .controls(LIST)
        .grow(1.0)
        .min_w(0.0)
        .h(26.0)
        .color(t.address_text)
        .placeholder(
            ui::label(t, "Search or type an address"),
            t.address_placeholder,
        )
        .on_edit(edit(|s: &mut State| &mut s.parts.start.search.edit))
        .on_input_change(on(|s: &mut State, _| search::typed(s)))
        .on_input_key(on_field_key(search::key))
        .on_submit(on(search::submit));
    if let Some(at) = search.picked {
        input = input.active_descendant(row_key(at));
    }
    let lead = match lead(s, search) {
        Some(row) => mark(s, t, row),
        None => ui::glyph(&icons::SEARCH, 18.0, t.address_placeholder),
    };
    let field = row()
        .key("start-field")
        .absolute(x, y)
        .size(w, HEIGHT)
        .px(20.0)
        .gap(14.0)
        .center_y()
        .cursor(Cursor::Text)
        .fill(ground(t))
        .backdrop_blur(BackdropBlur::new(36.0).saturate(1.5))
        .child(row().size(18.0, 18.0).center().child(lead))
        .child(input);
    let field = ui::rounded(t, field, CORNER);
    if t.square {
        field.border(1.0, t.address_border)
    } else {
        let field = field.box_shadow(ui::shadow(14.0, 44.0, -12.0, 0.34));
        if t.dark || plain {
            ui::ring(t, field)
        } else {
            field
        }
    }
}

/// While the text stands for a known page, its icon leads the field.
fn lead<'a>(s: &State, search: &'a search::Search) -> Option<&'a Suggestion> {
    let row = search.rows.get(search.picked?)?;
    let known = matches!(&row.target, Target::Url(url) if s.site_icon(url).is_some());
    known.then_some(row)
}

fn row_key(at: usize) -> String {
    format!("start-suggestion-{at}")
}

fn mark(s: &State, t: &ThemeTokens, row: &Suggestion) -> El {
    let glyph = match row.kind {
        SuggestionKind::Search => &icons::SEARCH,
        SuggestionKind::Answer => &icons::CALCULATOR,
        SuggestionKind::Command => &icons::COMMAND,
        SuggestionKind::Bookmark => &icons::STAR,
        SuggestionKind::Tab => &icons::APP_WINDOW,
        SuggestionKind::History => &icons::CLOCK,
        SuggestionKind::Address => &icons::GLOBE,
    };
    let picture = match &row.target {
        Target::Url(url) if row.kind != SuggestionKind::Search => s.site_icon(url),
        _ => None,
    };
    match &picture {
        Some(picture) => ui::favicon(t, Mark::Picture(picture), ui::ICON),
        None => ui::glyph(glyph, ui::ICON, t.text_muted),
    }
}

/// The list below the field, no lower than `bottom`.
pub(super) fn list(s: &State, t: &ThemeTokens, [x, y, w]: [f32; 3], bottom: f32) -> Option<El> {
    let search = &s.parts.start.search;
    if !search.open || search.rows.is_empty() {
        return None;
    }
    let first_is_typed = !search.edit.text.is_empty();
    let rows = search.rows.iter().enumerate().map(|(at, item)| {
        let chosen =
            search.picked == Some(at) || search.picked.is_none() && at == 0 && first_is_typed;
        let hint = match (item.kind, &item.target) {
            (SuggestionKind::Tab, _) => Some("Switch to tab"),
            (SuggestionKind::Command, _) => Some("Command"),
            _ => None,
        };
        let title = match item.kind {
            SuggestionKind::Answer => format!("= {}", item.title),
            _ => item.title.clone(),
        };
        let line = row()
            .key(row_key(at))
            .role("option")
            .label(format!("{title}, {}", item.subtitle))
            .a11y_selected(chosen)
            .w_full()
            .h(ROW)
            .px(sp(t, 12.0))
            .gap(sp(t, 12.0))
            .center_y()
            .preserve_focus_on_press(true)
            .on_press(on(move |s: &mut State, tx: &mut rune::Tx| {
                search::pick(s, at, tx);
            }))
            .child(mark(s, t, item))
            .child(
                ui::plain(t, title.clone(), size::BODY, ui::MEDIUM, t.text)
                    .truncate()
                    .a11y_hidden(),
            )
            .child(
                ui::plain(
                    t,
                    item.subtitle.clone(),
                    size::SMALL,
                    ui::REGULAR,
                    t.text_muted,
                )
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .a11y_hidden(),
            )
            .children(hint.map(|hint| {
                ui::words(t, hint, size::SMALL, ui::REGULAR, t.text_muted).a11y_hidden()
            }))
            .children(
                (chosen && hint.is_none())
                    .then(|| ui::glyph(&icons::CORNER_DOWN_LEFT, 14.0, t.text_muted)),
            );
        let line = ui::rounded(t, line, CORNER - ui::POPOVER_PAD);
        if chosen {
            line.fill(t.control_pressed)
        } else {
            line.hover(t.control_hover)
        }
    });
    let top = y + HEIGHT + 8.0;
    let pad = ui::POPOVER_PAD * 2.0;
    let tall = (search.rows.len() as f32 * ROW + pad).min((bottom - top).max(ROW + pad));
    let list = col()
        .role("listbox")
        .label("Suggestions")
        .absolute(x, top)
        .size(w, tall)
        .padding(ui::POPOVER_PAD)
        .scroll(ScrollSpec::default())
        .children(rows);
    let list = ui::popover(t, LIST, list).origin(0.5, 0.0);
    Some(ui::rounded(t, list, CORNER))
}
