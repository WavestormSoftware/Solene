# UI audit

Work list for branch `phase-5-polish`. State of `main` at `dd16bc6`, 29 December 2026.

How it was tested: the real engine, debug build, throwaway profile, in a private
KWin session on Wayland. Clicks and keys went through the compositor, not only
through the inspector. **R** = reproduced in the running browser. **C** = read
in the code, still to be reproduced before it is fixed. Screenshots are in
`docs/audit/`.

Verdicts: works, broken, fake, partial, missing, ugly.

## Outcome, 29 December 2026

Every line above, after the second pass. **Seen** = done again in the running
browser on the real engine. **Test** = only an automatic test or a rendered scene.

| Line | Now | Proof |
|---|---|---|
| 1, 25, 26, 28 history and internal pages | One history per tab holds web and Solene pages. Form text and scroll position survive Back | Seen |
| 2 toolbar dragging | Every empty spot drags, also maximized and tiled | Seen, Wayland and X11 |
| 3, 4 site panel and lock | Real connection state, certificate, permissions, data, zoom. A lock only when the engine confirmed it | Seen |
| 5 to 11 tabs | All built | Seen |
| 12 focus ring | Only after a key press | Seen |
| 13 new window | Real second window | Seen |
| 14 profile menu | Removed. It was fake; the old toolbar item name still loads | Test |
| 15 lists, colour and date pickers | Built | Lists seen, colour and date test |
| 16 full screen page | Built | Seen |
| 17 notifications | Go to the desktop | Seen |
| 18 leave this page | Asks | Test |
| 19 links to other apps | Asks first | Seen |
| 20 Enter in the address bar | Searches or opens what you typed; completion only for addresses | Seen |
| 21, 22 mock page, fixed sites | Gone from the real browser | Seen |
| 23, 24 image actions, paste | Fixed | Test |
| 27 page menu with tabs on top | Fixed | Test |
| Toolbar and address bar table | All fixed, sidebar state is saved, tooltips on every icon button | Seen |
| Tabs table | All built | Seen, groups and multi-select partly by test |
| Menus table | One main menu with icons and shortcuts, arrow keys work | Seen |
| Internal pages table | All rebuilt. Presets are removed | Seen |
| Dialogs, find, palette table | All rebuilt. File dialogs are the desktop's own | Seen, sign in by test |
| Under the surface | One component library in `ui/`. A few old dialogs remain in `view/prompts.rs` and `view/basics.rs` | |
| The engine can't do this | All four now work, through the patches in `engine/patches/` | Seen |

## Broken or fake

| # | Item | Verdict | Proof | What happens |
|---|---|---|---|---|
| 1 | Back after an internal page | broken | R | Alpha → Beta → Settings → Back: Back looks enabled, nothing happens. `state/tabs.rs` closes the view |
| 2 | Dragging the window by the left or right part of the toolbar | broken | R | Only the gaps beside the address bar move the window |
| 3 | Site panel: cookies, permissions | fake | R `site-panel` | Labelled "Phase 3", both only close the menu |
| 4 | Lock icon | broken | R `certificate-error` | Shown on a refused certificate, on New Tab and on `solene://` pages. It only looks at `https://` |
| 5 | Middle click on a link | broken | R | Nothing opens |
| 6 | Middle click on a tab | missing | R | Tab stays |
| 7 | Drag to reorder tabs | missing | R | Tab stays in place |
| 8 | Right click on a tab | missing | R | No menu |
| 9 | Double click on empty sidebar space | missing | R | Nothing |
| 10 | Ctrl+1 to Ctrl+9 | missing | R | Nothing |
| 11 | New tab does not focus the address bar | broken | R `new-tab` | Typing after Ctrl+T goes nowhere |
| 12 | Focus ring after a mouse click | broken | R `main-menu` | Menus open with an orange ring on the first item, and it stays on the button after Escape |
| 13 | New window, Ctrl+N | fake | R | Listed as an action, returns without doing anything |
| 14 | Profile menu header | fake | R `profile-menu` | "Local profile. Not signed in. Profiles and sync arrive later." |
| 15 | `<select>` lists, colour and date pickers on pages | missing | R | LibWebView asks the host, the bridge never answers |
| 16 | Page fullscreen (video) | missing | R | Not connected in the bridge |
| 17 | Notifications a site was allowed to show | missing | C | No notification backend is returned |
| 18 | "Leave this page?" | broken | C | Always answered with yes |
| 19 | Links to other apps (`mailto:` and so on) | broken | C | Always refused, without a message |
| 20 | Enter in the address bar | broken | C | Takes the first suggestion, search is last. A plain word can open an old page |
| 21 | Mock page drawn with the real engine | fake | C | Grey blocks labelled "Secure" for a loaded tab without a surface |
| 22 | Hardcoded recent sites | fake | C | Wikipedia, GitHub and others when the engine lacks dma-buf |
| 23 | Copy, open and save image | broken | C | Uses the page address as the image address |
| 24 | Paste from the page menu | broken | C | Dropped, because focus was in the menu |
| 25 | Internal page while a view is still being created | broken | C | The late view attaches to the Settings tab |
| 26 | New Tab in a used tab | broken | C | The old page stays alive and Reload acts on it |
| 27 | Context menu with horizontal tabs | broken | C | Opens in the wrong place |
| 28 | Back on the Downloads page | broken | C | Goes to New Tab |

## Toolbar and address bar

| Item | Verdict | Proof | Note |
|---|---|---|---|
| Sidebar button, Ctrl+S | partial | R `collapsed` | Works, not saved. New Tab jumps to the bottom of the rail. No effect with horizontal tabs |
| Back, Forward, Reload, Stop | partial | R | Fine for web pages. See 1 |
| Mouse back button | partial | R | Works on web pages, dead on internal pages |
| Minimize, Maximize, Close, double click | works | R | Double click only in the two gaps |
| Window edges resize | works | R | Top edge covers 4 to 5 px of the toolbar |
| Star | partial | C | Colour change only, active on internal pages, dead in private windows |
| Zoom label | partial | C | Only shown when it isn't 100% |
| Suggestions | partial | R `suggestions` | No tab switching, no inline completion, no remove |
| Tooltips | missing | C | None on any icon button |
| Shortcut hints | partial | R `main-menu` | Only "New tab" shows one |

## Tabs

| Item | Verdict | Proof | Note |
|---|---|---|---|
| Select, close, pin on hover, new, reopen | works | R | Reopen is in no menu |
| Link with `target=_blank` | works | R | |
| Site icons | missing | R | A letter for every site |
| Loading, sound, mute, sleeping, duplicate, groups, multi-select | missing | C | |
| Ctrl+Tab | partial | C | Raw order instead of what is on screen |
| Sidebar width | partial | C | Not saved, lost on config reload |

## Menus

| Item | Verdict | Proof | Note |
|---|---|---|---|
| Main menu | partial | R `main-menu` | Seven items, some with icons and some without |
| Profile menu | partial | R `profile-menu` | Mostly duplicates the main menu |
| Extensions menu | partial | R `extensions-menu` | Item opens the manager, not the extension |
| Page, link and text menus | partial | R `link-menu` | No view source, print, screenshot, private window |
| Arrow keys in toolbar menus | missing | C | |

## Internal pages

| Page | Verdict | Proof | Note |
|---|---|---|---|
| New tab | ugly | R `new-tab` | Logo and one sentence, no search |
| Settings | ugly | R `settings` | Radio lists over the full width, gradient on every selected row, content cut off above the bottom, no search |
| Shortcut editor | partial | C | Type the shortcut as text, can't unbind, accepts bare letters |
| Presets | broken | C | Overwrite layout, toolbar and appearance without asking |
| History | partial | R `history` | UTC times, no groups by day, no clear |
| Bookmarks | partial | R `bookmarks` | No edit, folders, search. Import wants a typed path |
| Downloads | partial | R `downloads` | Saves without asking here. No button, ring, speed or clear |
| Extensions | partial | R `extensions` | Install wants a typed absolute path. Remove doesn't ask |
| Diagnostics | partial | R `diagnostics` | No link to it anywhere, doesn't scroll |
| Load error | ugly | R `load-error` | Works, very plain |
| Certificate error | partial | R `certificate-error` | No details, a lock in the address bar |

## Dialogs, find, palette

| Item | Verdict | Proof | Note |
|---|---|---|---|
| Find bar | works | R `find` | Has a match count. Not in any menu. Count goes stale on tab switch (C) |
| Palette | partial | R `palette` | Actions only, lists "Main menu" twice (C) |
| File picker | ugly | C | Own directory browser, 200 entries, no filter |
| Save as, sign in | partial | C | Focus starts on Cancel |
| Permission prompt | partial | C | "Allow always" can't be undone anywhere |
| Page dialogs | partial | C | A background tab can cover any tab |
| Notices | ugly | C | Three kinds in the same corner, they can overlap |

## Under the surface

- Six button builders in four heights, two switches, one page padding copied five times.
- `focus_border` ignores its arguments. `primary_button` isn't primary.
- Page card border next to the sidebar and toolbar border: doubled lines.
- No motion anywhere except Rune's defaults.

## The engine can't do this

Checked in LibWebView at the pinned commit, see `docs/engine-capabilities.md`.

- Certificate issuer, dates and TLS version. The panel can say how the connection was made, not show the certificate.
- Print and save as PDF.
- Keep typed form text when a page is loaded again. It stays only while its view is alive.
- "Blocked" counts hosts, not requests.
