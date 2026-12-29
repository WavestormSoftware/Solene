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
| Engine protocol | One schema (`bridge/protocol.schema`) generates both sides. Every command has a C++ handler. Tested with the unpatched engine (`bridge-smoke`, `bridge-features`, `real-smoke`, `extension-smoke`, ASan). The branches that call the patches are only type-checked against the patched headers, never built or run |
| Ladybird patches | Five in `engine/patches/`: PDF, proxy, blocking, page state, host hooks. **Not yet through CI** |
| Storage | `solene-store` (SQLite): history, bookmarks, sites, icons, downloads, session, groups. Imports the old files once |
| Services | `solene-services`: address ranking, sun, filter lists, sleep rules, reader, file names, passwords |
| Tabs and history | One trail per tab, pages survive behind Solene's own pages, sleep and wake with state (mock tested) |
| Several windows | One engine through `shell.rs`; size and place remembered. Not yet tried by hand |
| Screens | Being rebuilt, one folder per feature in `crates/solene-ui/src/parts/` |

## What works and what doesn't

Until the new engine is built, only the mock runs the new code. The real browser
was last tested at tag `polish-0`; its faults are in `docs/ui-audit.md`.

Engine limits the interface has to live with:

- No headers or page ranges in a PDF, and no proxy scripts: these commands
  reply with an error.
- Suggestions of a text field (`<datalist>`) are not shown; the bridge closes
  the list, as there is no event for one yet.
- Long screenshots are encoded on the engine thread, so frames wait meanwhile.
- `SetPreferences` allows a default zoom of 0.3 to 5; 0 is refused.
- A manual `socks5://` proxy also looks up the names.

Measured 29 December 2026, release build: one mouse event costs 60 ns to encode
and decode in Rust and 52 ns in C++. A click needs about half of each.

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
