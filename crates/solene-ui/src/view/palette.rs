//! Command palette overlay: one search box over the shared action list.

use rune::{Color, Cx, El, Key, KeyEvent, ScrollSpec, Tx, col, el, row, text_input};

use crate::shell::Shell;
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::view::widgets::{focus_border, input_font, sp, ui_text};

pub(crate) fn overlay(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Option<El> {
    if !s.palette.open {
        return None;
    }
    let filtered = s.palette_filtered();
    let selected = s.palette.selected.min(filtered.len().saturating_sub(1));
    let active_descendant = if filtered.is_empty() {
        None
    } else {
        Some(format!("palette-item-{selected}"))
    };

    let input = text_input(&s.palette.query, input_font(t, 14.0, 450.0).lh(26.0))
        .key("palette-input")
        .role("combobox")
        .label("Command palette")
        .description("Type to filter commands. Up and Down choose, Enter runs, Escape closes.")
        .single_line()
        .expanded(true)
        .auto_complete(rune::AutoComplete::List)
        .controls("palette-list")
        .active_descendant(active_descendant.unwrap_or_else(|| "palette-list".to_string()))
        .w_full()
        .h(36.0)
        .px(10.0)
        .radius(t.radius_button)
        .fill(t.address_bg)
        .color(t.address_text)
        .placeholder(
            crate::view::widgets::ui_label("Type a command…", t),
            t.address_placeholder,
        )
        .on_edit(crate::shell::edit(|s: &mut State| &mut s.palette.query))
        .on_input_change(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
            s.palette_on_typed();
        }))
        .on_input_key(crate::shell::on_key(
            |s: &mut State, ev: &KeyEvent, tx: &mut Tx| match ev.key {
                Key::Down => s.palette_move(1),
                Key::Up => s.palette_move(-1),
                Key::Escape => {
                    s.palette_close();
                    s.apply_pending_focus(tx);
                    true
                }
                Key::Enter => s.palette_run_selected(tx),
                _ => false,
            },
        ));
    let input_focused = s.focused_key.as_deref() == Some("palette-input");
    let input = focus_border(input, t, input_focused, Some(t.address_border));

    let mut list = col()
        .key("palette-list")
        .role("listbox")
        .label("Commands")
        .w_full()
        .max_h(340.0)
        .gap(2.0)
        .scroll(ScrollSpec::default());
    if filtered.is_empty() {
        list = list.child(
            ui_text("No matching commands", t, 12.5, 450.0, t.text_muted)
                .key("palette-empty")
                .px(10.0)
                .py(10.0),
        );
    }
    for (index, spec) in filtered.iter().enumerate() {
        let is_selected = index == selected;
        let key = format!("palette-item-{index}");
        let shortcut = solene_core::keys::chords_for(&s.config, spec.id)
            .first()
            .map(|chord| solene_core::keys::chord_label(chord));
        let label = spec.label.to_string();
        let action_id = spec.id.to_string();
        let mut item = row()
            .key(key)
            .role("option")
            .label(label.clone())
            .description(action_id.clone())
            .checked(is_selected)
            .w_full()
            .h(32.0)
            .px(10.0)
            .gap(8.0)
            .center_y()
            .radius(t.radius_button)
            .fill(if is_selected {
                t.accent_soft
            } else {
                Color::TRANSPARENT
            })
            .hover(t.control_hover)
            .press(t.control_pressed)
            .focusable(true)
            .press_on_return()
            .on_press(crate::shell::on(move |s: &mut State, tx: &mut Tx| {
                let _ = s.palette_run_action(&action_id, tx);
            }))
            .child(
                ui_text(
                    label,
                    t,
                    13.0,
                    if is_selected { 600.0 } else { 450.0 },
                    t.text,
                )
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
            );
        if let Some(shortcut) = shortcut {
            item = item.child(ui_text(shortcut, t, 11.5, 450.0, t.text_muted).truncate());
        }
        list = list.child(item);
    }

    let card = col()
        .key("palette-card")
        .role("dialog")
        .label("Command palette")
        .modal_tx(
            true,
            crate::shell::on(|s: &mut State, tx: &mut Tx| {
                s.palette_close();
                s.apply_pending_focus(tx);
            }),
        )
        .w(540.0)
        .padding(sp(t, 10.0))
        .gap(sp(t, 8.0))
        .radius(t.radius_card)
        .fill(t.page_card_bg)
        .border(1.0, t.page_card_border)
        .shadow(
            10.0,
            28.0,
            Color::BLACK.alpha(if t.dark { 0.5 } else { 0.18 }),
        )
        .child(input)
        .child(list)
        .child(
            ui_text(
                "↑↓ choose · Enter run · Esc close",
                t,
                11.0,
                450.0,
                t.text_muted,
            )
            .px(4.0)
            .a11y_hidden(),
        );

    Some(
        el().key("palette-scrim")
            .role("presentation")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .center()
            .hit()
            .fill(Color::BLACK.alpha(if t.dark { 0.45 } else { 0.3 }))
            .child(card),
    )
}
