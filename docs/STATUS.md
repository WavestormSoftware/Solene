# Solene status

Last updated: 29 December 2026 (11:00), branch `phase-5-polish`. Older detail: `docs/history.md`.

## Pins

| Component | Version |
|---|---|
| Ladybird | `2026.52.0`, `839165a3e293f736395ac4268ce3c5ea1f489e99`, five patches |
| Engine key | changes with every patch, see `cargo xtask engine status`. Last unpatched: `cd1fb1dde71a6beef22314cbd402ddc486cc0159dc7de2e47dee594fc48e7e70` |
| Rune | `dev`, `46d482a99c575cacd11a435662526dd2b35d618f` |
| Bridge API | 9 |

## Where we are

Phases 0 to 5 are merged into `main`. Now: a second pass on phase 5, with the
Horizon design (`docs/design.md`) and Ladybird patches allowed.

| Part | State |
|---|---|
| Work list | `docs/ui-audit.md`, all visible faults of the old version |
| Design tokens and component library | In `theme.rs` and `ui/`, used by the new screens only |
| Engine protocol | One schema generates both sides. The C++ handlers exist (branch `try-engine`); **an independent review is still due before they go into `phase-5-polish`** |
| Ladybird patches | Five in `engine/patches/`, built by CI, key `e6a293d2...`. Branch `engine-next` fixes form text that was lost when a link left the page; its build has to be fetched and tested |
| Storage, services | `solene-store` (times in **milliseconds**) and `solene-services` (times in **seconds**) |
| Screens done | page area, toolbar, tabs, start page, privacy, page tools (`parts/`) |
| Screens to do | settings, downloads, library, site panel with permissions and dialogs (started in worktree `agent-a22c5018fe53d5aac`), passwords, extras (palette, extensions, tasks) |

## What works and what doesn't

Branch `try-engine` holds everything together: 398 interface tests pass on the
mock engine.

Tried by real mouse and keyboard on the patched engine: dragging and maximizing
the window by the toolbar, back and forward across web and Solene pages, split
view, sums in the address bar, the sky and clock, select lists, find, the link
menu, view source, reader view, opening the print dialog.

Not tried on the real engine: saving a PDF, screenshots, ad blocking, proxy,
HTTPS-only, clearing data, sleeping tabs, a second window, the keyring.

## Commands

```text
cargo xtask check                                   fmt, clippy, tests, repo rules
cargo xtask dev                                     real browser
cargo test -p solene-engine --features real --lib   real engine tests
cargo xtask protocol                                write both sides of the schema
target/solene-bridge/bridge-features                engine commands on local pages
cargo run -p solene-ui --example directions         the three design directions
```

## Baseline (`dd16bc6`)

- `cargo xtask check`: pass.
- Release build with the real engine: 1 min 33 s, 70 MB binary.
- Idle, scroll and tab switch numbers will be measured from a saved copy of this build.

## Notes for the next session

- `--inspect-socket` works in debug builds only.
- Inspector events skip the compositor. Test window dragging with real pointer input.
- File dialogs need Rune's `native-file-dialog` feature. It is off now.
