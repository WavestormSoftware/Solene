# Features

What Solene can do after the second pass on phase 5. **real** = tried by mouse and
keyboard in the running browser with the real engine, in a private desktop.
**test** = only an automatic test or a rendered scene.

## Tabs

| Feature | State | Tested | Note |
|---|---|---|---|
| Open, close, reopen, duplicate, pin | works | real |  |
| Drag to reorder | works | real |  |
| Mute, sound icon | works | real, mute by test |  |
| Middle click, double click, `Ctrl+1` to `9` | works | real |  |
| `Ctrl+Tab` in recent order with pictures | works | real |  |
| Groups, multi-select, close others or below | works | real | Groups can be named, colored and folded |
| Search in open tabs | works | real |  |
| Sleeping tabs | works | real | Tabs with typed text or sound stay awake |
| Sidebar left, right, icons only, or tabs on top | works | real |  |
| Undo notice after closing | works | real |  |

## Address bar and start page

| Feature | State | Tested | Note |
|---|---|---|---|
| Suggestions, completion, switch to tab, bangs, sums | works | real |  |
| Remove a suggestion with `Shift+Delete` | works | real |  |
| Paste and go, copy clean link | works | test |  |
| Start page with sky, clock and favorites | works | real | Dropping a tab on it is not built |
| Own picture, plain, greeting | works | test |  |

## Page

| Feature | State | Tested | Note |
|---|---|---|---|
| Back and forward with scroll position and form text | works | real | A reload does not keep form text |
| Find with match count | works | real | No match case |
| Full screen | works | real |  |
| Picture in picture | partly | real | On Wayland the desktop decides if it stays on top |
| Save as PDF | works | real | No preview, no `@page` |
| Print | partly | test | Sent to the default printer with `lp`. Not tried on paper |
| Screenshot of the page or a part | works | real |  |
| Reader view, view source, developer tools | works | real |  |
| Autoscroll | works | real |  |
| Reload without cache | works | real |  |
| Dark colors for light pages | works | real | Done with a script, can miss parts |
| Lists on pages | works | real |  |
| Color and date pickers | works | test | Open at the pointer |

## Windows

| Feature | State | Tested | Note |
|---|---|---|---|
| Second window, private window | works | real |  |
| Move a tab to a new window | works | real |  |
| Split view | works | real |  |
| Remembers size and place | partly | real | Wayland lets no app choose its place |
| Transparency with blur | partly | real, without blur | My test desktop has no blur, so the blur itself is unseen. None on X11, Settings says so |

## Privacy and network

| Feature | State | Tested | Note |
|---|---|---|---|
| Ad and tracker blocking | works | real | Not active in the first half minute of a new profile. Complex cosmetic filters are left out |
| HTTPS first, HTTPS only | works | real |  |
| Proxy, with a login | works | real | HTTP. SOCKS by test only |
| Encrypted DNS | works | test |  |
| Site panel: certificate, permissions, data, zoom, scripts | works | real | Does not list extensions per site |
| Clear browsing data with a time range | works | real |  |
| Notifications, location, camera questions | works | real | Camera only the question |

## Installing and updating

| Feature | State | Tested | Note |
|---|---|---|---|
| Updates by themselves, only told, or off | works | real | A package leaves it to the system |
| Links and files from other apps open in the Solene that runs | works | real |  |
| Install script, `.deb`, `.rpm`, `PKGBUILD` | works | real, in containers |  |
| Windows installer, without a connection or an administrator | works | real, at GitHub | Not signed. Printing, notifications and media keys are missing on Windows |

## Library

| Feature | State | Tested | Note |
|---|---|---|---|
| Bookmarks with folders | works | real |  |
| Import from Firefox and Chromium | works | Chromium real, Firefox test |  |
| History by day | works | real |  |
| Downloads: ring, panel, pause, resume, retry | works | real | Never overwrites a file |
| Desktop file dialogs | works | real |  |
| Passwords in the desktop keyring | works | real | Not inside frames of other sites |

## Extensions

| Feature | State | Tested | Note |
|---|---|---|---|
| uBlock Origin and Bitwarden come along | works | real | The Firefox versions, from Mozilla at the first start with a network |
| Updates for those two | works | test | Looked for once a day, used at the next start |
| Add from addons.mozilla.org | works | real | With the button on the page |
| Add from the Chrome Web Store | partly | real | With a small card over the page. Not every extension runs, ad blockers from there can't block |
| Updates for extensions of both stores | works | test | An older version chosen by hand stays |
| Install from a file, switch on and off | works | real |  |
| Remove | works | real | Asks first. The Extensions page offers the two again |
| Popups, also on the start page | works | real |  |
| Tabs of extensions | works | real |  |
| Windows of extensions | works | real | A small window with only the page, in the size that the extension asks for. Wayland lets no app choose the place |
| Entries in the page menu | works | real | More than two get a menu of their own |
| With only a service worker | works | real | Runs as a background page that stays |

## Browser

| Feature | State | Tested | Note |
|---|---|---|---|
| Settings with search, reset, toolbar editor, shortcut recorder | works | real |  |
| Colors from websites: subtle or full, off per site | works | real | Off until you turn it on. Choose the strength, where the color comes from, and whether a light site may turn a dark theme light. Names stay readable on every color |
| Theme creator: colors, corners, spacing, transparency, fonts, undo | works | mock | A theme has one set of colors for light and dark |
| Command palette, task manager | works | real |  |
| Default browser | works | real |  |
| Motion: full, reduced, off | works | test |  |
| Autoplay per site | skipped |  | Needs an engine change |

## Shortcuts

All can be changed in Settings, Shortcuts. `Ctrl+/` shows them in the browser.

| | Action | Keys |
|---|---|---|
| Tabs | New tab | `Ctrl+T` |
|  | Close tab | `Ctrl+W`, `Ctrl+F4` |
|  | Reopen closed tab | `Ctrl+Shift+T` |
|  | Mute tab | `Ctrl+M` |
|  | Next tab | `Ctrl+Tab` |
|  | Previous tab | `Ctrl+Shift+Tab` |
|  | Tab below | `Ctrl+Page Down` |
|  | Tab above | `Ctrl+Page Up` |
|  | Move tab down | `Ctrl+Shift+Page Down` |
|  | Move tab up | `Ctrl+Shift+Page Up` |
|  | Go to tab 1 to 8 | `Ctrl+1` to `Ctrl+8` |
|  | Go to the last tab | `Ctrl+9` |
|  | Search open tabs | `Ctrl+Shift+A` |
| Windows | New window | `Ctrl+N` |
|  | New private window | `Ctrl+Shift+N` |
|  | Close window | `Ctrl+Shift+W` |
|  | Full screen | `F11` |
|  | Quit Solene | `Ctrl+Q` |
|  | Split view | `Ctrl+Alt+S` |
|  | Go to the other side | `Ctrl+Alt+O` |
|  | Toggle sidebar | `Ctrl+\` |
|  | Focus mode | `Ctrl+Alt+H` |
| Address bar | Focus address bar | `Ctrl+L`, `Alt+D`, `F6` |
|  | Search the web | `Ctrl+K` |
|  | Copy link | `Ctrl+Shift+C` |
| Page | Back | `Alt+Left` |
|  | Forward | `Alt+Right` |
|  | Reload | `Ctrl+R`, `F5` |
|  | Reload without cache | `Ctrl+Shift+R`, `Ctrl+F5` |
|  | Homepage | `Alt+Home` |
|  | Save page | `Ctrl+S` |
|  | Print or save as PDF | `Ctrl+P` |
|  | Take a screenshot | `Ctrl+Shift+S` |
|  | Reader view | `F9` |
|  | View page source | `Ctrl+U` |
|  | Developer tools | `F12`, `Ctrl+Shift+I` |
|  | Find in page | `Ctrl+F` |
|  | Find next | `F3`, `Ctrl+G` |
|  | Find previous | `Shift+F3`, `Ctrl+Shift+G` |
|  | Zoom in | `Ctrl++`, `Ctrl+=` |
|  | Zoom out | `Ctrl+-` |
|  | Reset zoom | `Ctrl+0` |
| Library | Bookmark this page | `Ctrl+D` |
|  | Bookmark all tabs | `Ctrl+Shift+D` |
|  | Bookmarks | `Ctrl+Shift+O` |
|  | History | `Ctrl+H` |
|  | Downloads | `Ctrl+J` |
|  | Clear browsing data | `Ctrl+Shift+Delete` |
| Solene | Command palette | `Ctrl+Shift+P` |
|  | Keyboard shortcuts | `Ctrl+/` |
|  | Settings | `Ctrl+,` |
|  | Extensions | `Ctrl+Shift+E` |
|  | Task manager | `Shift+Escape` |
|  | Main menu | `Alt+F`, `F10` |

## Ten things to try first

1. Open a new tab at different times of the day and type a sum such as `12*8`.
2. Fill in a form, open a link, press Back. Your text is still there.
3. Drag tabs around, then drag a whole group.
4. Press the lock or slider icon in the address bar and switch something off for that site.
5. Download a big file. Watch the ring, pause it, resume it.
6. Press `Ctrl+Shift+P` and type the name of a setting, a tab or an old page.
7. Hold `Ctrl` and press `Tab` a few times.
8. Press `Ctrl+Alt+S` for two pages side by side.
9. Press `F9` on a long article.
10. Settings, Appearance: try the transparency. Then make a theme in Theme creator.

## Moving the window, by hand

Try these on your own desktop, on Wayland and on X11.

- Drag from an empty spot left and right of the address bar, and above the tabs.
- Double click there: maximize, and again to go back.
- Right click there: the window menu of the desktop.
- Drag a maximized window away from the top. Tile it to a side. The corners are square.
- Resize from every edge and corner.
- Press a toolbar button, move, release. The window must not move.
- Make the window as narrow as it goes and drag it again.
