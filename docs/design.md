# Design

Solene's interface is called Horizon. The window is one quiet tone, the web page lies on it as a card, and the only colorful thing is the sky on the start page. The code takes every value from `crates/solene-ui/src/theme.rs` and every control from `crates/solene-ui/src/ui/`. A screen that needs something else gets a new part in `ui/`, not a local style.

## Character

- Calm. One tone, no divider lines between toolbar, sidebar and page.
- Precise. Edges sit on pixels, icons share one stroke, text lines up.
- Color is information: accent for focus, selection and switches, red for danger. The sunset gradient appears only in the logo, the sky and the loading line.
- Words are short and plain. Buttons say what they do ("Clear data", never "OK"). Sentence case.

## Space

A 4 px grid through `ui::sp(t, n)`, which follows the density setting. Common steps: 4, 8, 12, 16, 24, 32, 48. Icon and label sit 10 apart, rows in a list 2 apart.

## Type

| Token | Size | Use |
|---|---|---|
| `TINY` | 11 | badges, keycaps, menu headings |
| `SMALL` | 12 | notes, secondary columns |
| `BODY` | 13 | everything you can click |
| `LARGE` | 15 | fields, reading text |
| `SUBTITLE` | 16 | the line below the clock |
| `TITLE` | 20 | dialog and card titles |
| `PAGE` | 28 | page titles |
| none | 40 to 104 | the clock, a ninth of the height of the page |

Weights: 400 for text, 500 for controls, 600 for headings. Titles close up a little. Numbers that change use `ui::number` (equal digit widths). `ui::words` is for our own labels, `ui::plain` for page titles, addresses and names, because a theme can put labels in capitals and never touches what a user or a site wrote.

## The start page

One column, a little above the middle: clock, date, field, favorites. Below it is the horizon, at 74 % of the height, and the picture there has no text on it.

- The sky has its own hour and not the theme's. A dark window only turns the day down. Text on it is light, and `Ink::over` adds a plate where that would be hard to read.
- The light gathers in the lowest fifth of the sky, so the rest stays deep enough for white text.
- Near the horizon the sun is the logo. Higher up it gets smaller and paler, and it leaves at the top before it reaches the clock. The moon is small and passes above the clock.
- Clouds (`scenery.rs`) are other ones every day, catch the light near the sun and are thin behind the text. `sky_at` knows them, so the contrast is measured with them.

## Icons

16 px with a 1.5 px stroke through `ui::glyph`. 14 px in small buttons, 20 to 28 px only in empty states. An icon without a word next to it has a tooltip with its name and shortcut.

## Corners

Inner radius = outer radius minus the gap, continuous where the theme is round.

- Window 16 when see-through, else the 10 that Rune cuts itself, page card 10 with a gap of 6.
- Popover = card + 4, its padding 6, its items the rest.
- Controls 8 to 9, address field 10, search field on the start page 20, favorites 16.
- Maximized, tiled and full screen windows have square outer corners.

## Edges

One hairline or one shadow per surface. Popovers and dialogs use `ui::ring`, a half pixel just outside the surface, plus a shadow. A surface never has a border and a ring. Lines inside a surface use `ui::rule`.

## Depth

Four levels and no more: window, page card, popover (`ui::popover`), dialog (`ui::dialog`, over `t.scrim`).

## States

`ui::pressable` gives rest, hover, press, focus and disabled to everything you can click. Selected things sit on `t.raised` (tabs) or `t.control_pressed` (rows, open buttons). Disabled is 40 % opacity. Keyboard focus is a 2 px accent ring; a mouse press never shows it.

## Motion

Three springs, through `t.motion` in views and `s.motion()` in handlers:

| Token | Spring | Use |
|---|---|---|
| `quick()` | 0.18 s | hover, press, fades out |
| `standard()` | 0.30 s, a little bounce | menus, tabs, switches, notices |
| `gentle()` | 0.42 s | sidebar, pages, full screen |

- Popovers grow from the control that opened them (`scale_anchor`) and leave with a fade.
- Everything can turn around halfway. Nothing waits for an animation: state changes at once, the picture follows.
- Moving a tab or opening the sidebar is a layout spring. The web page gets its new size once, at the target.
- Typing never animates.
- Reduced motion keeps fades and drops movement. Off is instant.

## Transparency

Only `t.shell()` is see-through: toolbar, sidebar and the edge around the page. Pages, popovers, fields and text stay solid. Labels on the shell keep 4.5:1 over a black and a white wallpaper, which `ThemeTokens::secure_labels` enforces and tests check. Without support the shell is solid.

## Themes of your own

Neutral is the only built-in theme. Settings, Theme creator writes theme files in `~/.config/solene/themes/`, and the window in use is the preview.

- Colors a file leaves out follow the ones it sets (`theme::follow`): window, page, text and accent are a whole theme. Text nobody chose always reads at 4.5:1. Text somebody did choose stays, with a warning and "Make readable".
- The window can be dark around a light page. Things on the toolbar and beside the tabs use `tab_text` and `tab_text_muted`, things on pages use `text` and its quieter ones. `IconButton::on_shell` picks the first pair.
- `t.square` removes corners, `t.uppercase_mono` puts labels in capitals, `t.grid_lines` draws the grid on the page card. No screen checks the theme by name.

## Messages

Nothing above the page ever moves it. What Solene has to say floats at the bottom of the window (`ui/notice.rs`) and leaves by itself. Mistakes in the settings file or a theme are told once; the settings page shows the details until they are solved.

## Sizes

Toolbar 46, controls 32, small controls 26, tab rows 32, menu rows 32, suggestion rows 38, setting rows at least 52, sidebar 200 by default, address field at most 560 wide.

## Empty, loading and error

Every list has an empty state made with `ui::empty_state`: one icon, one short sentence, at most one button. Loading that takes less than 200 ms shows nothing. Errors say what happened, what still works and what to do, in that order.
