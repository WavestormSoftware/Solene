# Solene status

Last updated: 1 January 2027, branch `main`. Older detail: `docs/history.md`.

## Pins

| Component | Version |
|---|---|
| Ladybird | `2026.52.0`, `839165a3e293f736395ac4268ce3c5ea1f489e99`, ten patches |
| Engine key | `e1fc6cf56574feb274ba7a0cb7d60a50ad1fd3a9123f5f9441964d5e6220b1e9`, built by CI |
| Rune | `dev`, `46d482a99c575cacd11a435662526dd2b35d618f` |

## Where we are

Phases 0 to 5 are merged, with the second pass on phase 5, into
`main`. Next is phase 6; don't start
it without being asked.

- Design: `docs/design.md` (Horizon). Work list with outcomes: `docs/ui-audit.md`.
- All features, how each was tested, and all shortcuts: `docs/features.md`.
- Themes: Neutral is the only built-in one. Settings, Theme creator makes others
  (`parts/settings/creator.rs`). Checked on the mock engine only.
- Engine limits: `docs/engine-capabilities.md`.
- Extensions are added from their pages on addons.mozilla.org and the Chrome Web
  Store. Code: `parts/extras/extensions/stores.rs`. People see `solene-extension://`,
  the engine keeps `moz-extension://` (`solene-services/src/extension_url.rs`).
- uBlock Origin and Bitwarden (the Firefox versions) come with Solene. Code:
  `parts/extras/extensions/defaults.rs` and `solene-services/src/addons.rs`.
  Solene's own ad blocker rests while uBlock Origin runs, unless its settings
  were changed. Solene's own passwords stay on until the user makes Bitwarden
  the password manager.

## Known weak points

- **Memory.** 442 MB for one article on the first start, 261 MB before. About
  150 MB of it is left over from preparing the ad block lists. The next start
  uses the prepared copy, and the main process drops from 269 to 161 MB.
- **First start.** Ads are not blocked until the lists are ready, about half a
  minute on this machine.
- **Picture in picture on Wayland.** An app can't keep its own window on top or
  choose its place there. Right-click the title in the taskbar and choose "Keep above".
- **uBlock Origin and Bitwarden** are downloaded from Mozilla, so a first start
  without a network has neither until there is one. Bitwarden was tested against
  a self-hosted server, never with an account on bitwarden.com.
- **Theme creator.** A theme has one set of colours, also when it follows the
  system between light and dark. `sidebar_border` and `page_card_border` in a
  theme file draw nothing. A theme file with `base = "wavestorm"` is an error now.
- **Extension scripts** get only plain values from `wrappedJSObject`, no objects
  or functions. An extension that needs those doesn't work fully.
- **Windows of extensions** show as tabs.
- **Extensions of the Chrome Web Store.** Dark Reader, Vimium, Google Translate
  and React Developer Tools were tried and work. MetaMask is added, but its button
  opens nothing. Rule-based blocking (`declarativeNetRequest`) is missing, so ad
  blockers from there don't block. `importScripts` needs literal file names.
- **Extension stores** offer nothing in private windows. Daily updates of
  extensions from the stores are only covered by unit tests.
- **A page can cancel a load** by stepping back in its history while the next page
  is on its way. Solene no longer provokes it by giving the old page the focus.
- **Printing** has no preview and ignores `@page`. PDF headers leave out titles
  in non-Latin letters.
- **Dark pages** and **JavaScript off** work around the engine: a script, and a
  filter rule. `<noscript>` text stays hidden.
- **Passwords** are not offered inside frames from another site.
- **Proxy:** WebRTC has no network while a proxy is on. `socks5` looks up names
  locally, `socks5h` doesn't.
- **Reload** restores no form text. A tab with typed text never goes to sleep.
- A page from the cache says "Connection not checked" until it is reloaded.
- Not built: match case in find, undo and redo in menus, a colour dropper,
  dropping a tab on the start page, autoplay per site, which extensions act on
  a site in the site panel.
- Old dialogs left in the old code style: `view/prompts.rs`, `view/basics.rs`.

## Measured

Release builds, 60 Hz, private KWin desktop, real engine. Old is `dd16bc6`.

| | Old | New |
|---|---|---|
| Idle start page, CPU in 20 s | 10 ms | 20 ms |
| Idle article, CPU in 20 s | 10 ms | 20 ms |
| Memory, start page, first start | 149 MB | 294 MB |
| Memory, article, first start | 261 MB | 442 MB |

CPU time for one frame. A frame may take 16.7 ms at 60 Hz, 8.3 ms at 120 Hz.

| | Old median | Old slowest | New median | New slowest |
|---|---|---|---|---|
| Scroll a page | 0.6 ms | 0.9 ms | 1.0 ms | 1.4 ms |
| Switch between 50 tabs | 0.3 ms | 1.4 ms | 0.8 ms | 5.7 ms |
| Scroll 50 tabs | 0.5 ms | 1.5 ms | 0.9 ms | 3.2 ms |
| Sidebar in and out | 0.9 ms | 2.5 ms | 1.4 ms | 7.1 ms |
| Open and close a tab | 0.5 ms | 1.6 ms | 0.9 ms | 4.8 ms |

No frame was late. To measure again: build with `--features real,measure` and
set `RUNE_FRAME_LOG=FILE`.

## Commands

```text
cargo xtask check                                   fmt, clippy, tests, repo rules
cargo xtask dev                                     real browser
cargo test -p solene-engine --features real --lib   real engine tests
cargo xtask protocol                                write both sides of the schema
target/solene-bridge/bridge-features                engine commands on local pages
```

## Notes for the next session

- Debug builds optimise the dependencies and, lightly, `solene-ui` (`Cargo.toml`).
  Without it 60 pointer moves cost 1200 to 2200 ms of CPU, with it 150 to 210 ms
  (1 January 2027, real window, mock and real engine). The version before the
  theme creator measured the same as the one after it.
- `--inspect-socket` works in debug builds only, and replaces file dialogs with
  virtual ones. Test real dialogs without it.
- Inspector events skip the compositor. Test window dragging with real pointer input.
- `solene_store::now()` is in milliseconds, `solene-services` and the engine use seconds.
- Tests must never start other programs or use the desktop's bus, see `launch.rs`.
