# Solene status

Last updated: 2 January 2027, version 0.1.0. Older detail: `docs/history.md`.

## Pins

| Component | Version |
|---|---|
| Ladybird | `2026.53.1`, `bfaa25584bf46c235452176ab9225e4927d68e03`, thirteen patches |
| Engine key | `79642883464a3d36907533b5aab587e8fc4edca03b9ceaa41b353b9857dea298`, built on this computer with `engine/build-sdk.sh`, in the pinned image |
| Engine key, Windows | `b81a59b8cbff97c1bd4b11a5d236cdee8959d4b2806458a7d8f439145f054d96`, built by the `engine-windows` workflow |
| Rune | `dev`, `46d482a99c575cacd11a435662526dd2b35d618f` |

## Where we are

Phases 0 to 5 are done, and so is phase 6, the release. Of phase 7 the Windows build is
done. `docs/building.md` tells how to make and publish a release.

- Packages: `dist/`. Updates: `crates/solene-update` (files and signatures) and
  `parts/updates` (when, and what you see). One Solene runs per profile; a second one
  hands its page to the first (`crates/solene-ui/src/started.rs`).
- Start page: clouds of the day, an island and a column with clock, field and
  favorites. Painting the clouds takes 10 ms once a day and 3 ms a minute (release
  build); nothing between.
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

- **Windows.** Printing, notifications, media keys and sleeping tabs when memory runs
  low are not built. Tried on Windows Server 2025 at GitHub only, without a graphics
  card or sound, never on a computer of a person. The installer is not signed.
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
- **Theme creator.** A theme has one set of colors, also when it follows the
  system between light and dark. `sidebar_border` and `page_card_border` in a
  theme file draw nothing. A theme file with `base = "wavestorm"` is an error now.
- **Windows of extensions** open at the size they ask for, without tabs or an
  address field. Wayland lets no app choose where its window goes, so the
  position only counts on X11. `drawAttention` does nothing.
- **Websites can still ask for a captcha.** Solene tells them honestly that it is
  Ladybird. Posing as Chrome was tried and is worse: the Cloudflare check failed 4 of 4
  times, against 1 of 4 with the honest name.
- **Extensions of the Chrome Web Store.** Dark Reader, Vimium, Google Translate
  and React Developer Tools were tried and work. MetaMask is added, but its button
  opens nothing. The engine has rule-based blocking (`declarativeNetRequest`)
  since 2026.53; no ad blocker from there was tried yet. `importScripts` needs
  literal file names.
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
- Not built: match case in find, undo and redo in menus, a color dropper,
  dropping a tab on the start page, autoplay per site, which extensions act on
  a site in the site panel.
- Old dialogs left in the old code style: `view/prompts.rs`, `view/basics.rs`.

## Measured

From starting Solene until a local page is asked for and painted. Release builds, medians
of 5, 1 January 2027. "Old" is `019df44` with the engine 2026.52.0.

| | Old | New |
|---|---|---|
| New profile | 644 / 687 ms | 365 / 393 ms |
| Next start, uBlock Origin has its lists ready | 2746 / 2803 ms | 597 / 654 ms |
| Next start, the session before was under a minute | 4045 / 4169 ms | 1568 / 1678 ms |

In the last row uBlock Origin builds its lists again and holds the page until it has them.


Older measurements: release builds, 60 Hz, private KWin desktop, real engine. Old is `dd16bc6`.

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

## Checked with engine 2026.53.1

- `bridge-smoke`, `bridge-features`, and `bridge-features --profile`, which alone runs the
  extension tests.
- Ladybird's own tests with the patches: 25,000 page tests pass. What fails needs a
  desktop, D-Bus or AT-SPI that the build container lacks.
- A test extension opens a popup window from a web page and from a start page, hears that
  it closes, and sees both windows of a restored session. No process stays behind.
- Not tried: a passkey with a real Bitwarden account, and AddressSanitizer on the bridge.

## Checked for 0.1.0

On Linux, with the files of the release:

| System | Installed from | Result |
|---|---|---|
| Ubuntu 24.04 | `.deb`, install script, uninstall | loads pages |
| Debian 13 | `.deb` | loads pages |
| Fedora 43 | `.rpm`, install script | loads pages, also without a graphics driver |
| openSUSE Tumbleweed | `.rpm` | loads pages |
| Arch | `PKGBUILD` | starts; the page was not seen there |

- These ran in containers with a virtual screen, not on a real desktop of that system.
- An update from a server on the same computer: found after a minute, installed, and after
  "Restart" the new version runs with the same tabs.
- A long Wikipedia article, a video that plays, a link from another app while Solene runs,
  a file from this computer, switching tabs during a load, a killed page process, and
  quitting with six pages open. No process stays behind.

On Windows Server 2025 at GitHub (`dist/windows/test/start.sh` does it again, in about
seven minutes): install without a question, pages, typing, a video, a download, a local
file, links into the running window, uBlock Origin and Bitwarden, a second installer, an
update from 0.1.0 to 0.1.1 with the tabs kept, and uninstall. No process stays behind.

## Notes for the next session

- Colors from websites: a page counts once it has painted something, and a change between light
  and dark needs two looks that agree. Websites hear whether the theme is dark, never whether
  the colored window is. Tried on GitHub, Wikipedia, rust-lang.org and MDN.
- Measure a second start with extensions that really run, and after a session of more than
  a minute. uBlock Origin saves its prepared lists only then.

- Debug builds optimize the dependencies and, lightly, `solene-ui` (`Cargo.toml`).
  Without it 60 pointer moves cost 1200 to 2200 ms of CPU, with it 150 to 210 ms
  (1 January 2027, real window, mock and real engine). The version before the
  theme creator measured the same as the one after it.
- `--inspect-socket` works in debug builds only, and replaces file dialogs with
  virtual ones. Test real dialogs without it.
- Inspector events skip the compositor. Test window dragging with real pointer input.
- `solene_store::now()` is in milliseconds, `solene-services` and the engine use seconds.
- Tests must never start other programs or use the desktop's bus, see `launch.rs`.
