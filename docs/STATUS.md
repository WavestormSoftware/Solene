# Solene status

Last updated: 29 December 2026, branch `phase-5-polish`. Older detail: `docs/history.md`.

## Pins

| Component | Version |
|---|---|
| Ladybird | `2026.52.0`, `839165a3e293f736395ac4268ce3c5ea1f489e99`, unpatched |
| Engine key | `cd1fb1dde71a6beef22314cbd402ddc486cc0159dc7de2e47dee594fc48e7e70` |
| Rune | `dev`, `46d482a99c575cacd11a435662526dd2b35d618f` |
| Bridge API | 8 |

## Where we are

Phases 0 to 5 are merged into `main`. Now: a second pass on phase 5.

| Part | State |
|---|---|
| 0 Clean start | Done: `docs/ui-audit.md` is the work list |
| 1 Design | Three directions built. **Waiting for a choice** |
| 2 Foundations | Not started |
| 3 Start page | Not started |
| 4 Motion | Not started |
| 5 Transparency | Not started |
| 6 Comforts | Not started |

## What works and what doesn't

`docs/ui-audit.md` is the honest list. In short: pages load, scroll and take input
with GPU frames, sessions restore, and uBlock Origin, Bitwarden and Dark Reader ran.
Back after an internal page, dragging the toolbar, the site panel, `<select>` lists
and most tab handling are broken or missing.

## Commands

```text
cargo xtask check                                   fmt, clippy, tests, repo rules
cargo xtask dev                                     real browser
cargo test -p solene-engine --features real --lib   real engine tests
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
