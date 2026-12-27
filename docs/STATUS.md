# Solene status

Last updated: 27 December 2026.

## Pins

| Component | Pin | Commit | Date |
|---|---|---|---|
| Ladybird | `2026.52.0` | `839165a3e293f736395ac4268ce3c5ea1f489e99` | tag `2026.52.0` |
| Rune | `dev` | `46d482a99c575cacd11a435662526dd2b35d618f` | 2026-12-27T14:35:43Z |

Rune pin commit message: `feat(rune-cli): add profile-guided startup splitting to rune split (#12762) (#12780)`.
The Rune skill was copied from `skills/rune/SKILL.md` at that commit
(sha256 `363ea9e83f469b2b60831c488b102c1c311b27278ec4bc5a14614a1843740b35`).

## Setup checks

- System: Artix Linux, x86-64, glibc 2.44, 32 cores, 30 GiB RAM, 382 GiB free on `/home`.
- Toolchain: `rust-toolchain.toml` pins Rust 1.99.0 with rust-analyzer, rustfmt and clippy; 1.98.0 and 1.99.0 toolchains are installed. clangd 23.1.7, cmake, ninja, zstd, gh (authenticated as `Damianttje`).
- `opencode.json`: valid JSON and valid against the OpenCode v2.6.7 config schema (`https://opencode.ai/config.json`).
- Language servers: `rust-analyzer` and `clangd` both answered an LSP `initialize` request.
- `rune` CLI is not installed yet; its MCP entry is disabled until phase 1, as planned.

## Phase 0: engine SDK

**Gate passed on Artix Linux (glibc 2.44), 27 Dec 2026.** Current engine key:
`cd1fb1dde71a6beef22314cbd402ddc486cc0159dc7de2e47dee594fc48e7e70`. Image pin:
Fedora 43 by manifest-list digest (glibc 2.42, Qt 6.10.3). Key contract and SDK
layout are in `engine/README.md`; `engine/fix-sdk-headers.sh` is written from
scratch, runs after install, and is part of the key. CI run
[52151292141](https://github.com/WavestormSoftware/Solene/actions/runs/52151292141)
succeeded and published the SDK release asset. The cache was emptied, then
`cargo xtask engine fetch` verified checksum `5db5ae07…` and extracted the SDK
outside its build folder. Phase 1 has not been started.

### Source-check findings (27 Dec 2026)

Contradictions between `plan.md` and the pinned sources, recorded in
`docs/api-notes.md`:

- `UI/Qt/Application.cpp` and `UI/Qt/RemoteView.cpp` are Hub IPC clients/proxies,
  not subclasses of `WebView::Application`/`ViewImplementation`. Real examples:
  `Services/Hub/Application.h`, `Services/Hub/View.h`,
  `Tests/LibWebView/HeadlessTest.h`, `Libraries/LibWebView/HeadlessWebView.h`.
  Solene hosts LibWebView in its own process.
- Frame handoff: `ViewImplementation::backing_stores()` is public;
  `displayed_frame()->shared_image_buffer->linux_dmabuf_handle()` exposes the
  dma-buf with `USE_VULKAN_DMABUF_IMAGES`. `did_accept_presented_backing_store()`
  and `release_backing_store()` are protected virtuals to override in the view
  subclass. Rune exposes `NativeSurface::push_bytes(ByteFrame, u64)`,
  `NativeSurface::push_dmabuf(linux::Dmabuf, u64)`, `Dmabuf::on_read(...)` and
  `GpuFrame::on_release(...)`.
- Header install omissions include `RustFFI.h`, LibMediaCodecs FFI headers,
  `Services/RequestServer/SiteBinding.h`, `Compositor/*Endpoint.h` include path,
  and `LibWebView/BuildInformation.h`.
- Rune `dx` hot reload additionally requires `[features] hot` and the exact
  `dx 0.7.10`; Windows defaults to watch-and-restart.
- Rune MSRV matches `plan.md` (1.99), but the machine default Rust is 1.97.1;
  rustup has 1.99.0 available. A workspace `rust-toolchain.toml` is needed.
- Reference-project findings that need private names are recorded in `plan.md`.
- `.gitignore` keeps `plan.md` and `kickoff.md` private and untracked.

## Phase 1: UI on the mock engine

Working branch `phase-1` (main stays at the approved phase 0 state). Housekeeping
commit added `/reference/` to `.gitignore`, changed `engine.yml` to skip
existing release assets without `--clobber`, smoke-test the packed SDK before
publish, and set `persist-credentials: false`. `plan.md` corrected from
`docs/api-notes.md`.

- Rune CLI installed from the pinned commit: `rune 0.0.1 (46d482a99c57)`;
  `opencode.json` rune MCP enabled (pending a live `--inspect-socket`).
- Interfaces committed: `solene-core` IDs/state/config types, `solene-engine`
  Engine trait/commands/events/frames, `solene-ui` theme tokens, workspace
  pins for Rune, `crates/solene` stub.
- `cargo xtask dev --mock` and boundary/licence/notice checks added to
  `cargo xtask check`.
- Three builders running: core+mock engine, Rune UI, bridge+real engine
  (headless phase 2 half). Real engine is not connected to the UI.

## What works

- Repository scaffolding, setup checks, clean root history.
- Engine pin, key script, header-fix script, SDK layout documentation.
- `cargo xtask engine status/fetch/build` and `cargo xtask check`; 28 unit
  tests pass, including key parity with `engine/build-sdk.sh key`.
- `.github/workflows/engine.yml`: pinned container, split deps/engine jobs,
  caches, release publication; publishes the SDK on the `engine-sdk` release.
- `engine fetch` from an empty `~/.cache/solene/engine`: verifies the committed
  checksum and extracts the SDK atomically.
- `ldd` check on every SDK ELF (99 files in `lib/`, `libexec/`, `bin/`): all
  dependencies resolved on Artix glibc 2.44.
- `tools/sdk-smoke`: compiles and links against the fetched SDK outside its
  folder; loads `https://example.com` and writes an 800×726 PNG; exits 0 with
  no leftover helper processes.
- Phase 1 interfaces, Rune CLI/MCP setup, xtask dev/check scaffolding.

## What does not work yet

- Phase 1 UI, mock engine, config loader and bridge are in progress; gate not
  yet reached.
- Real engine is deliberately not connected to the UI yet.

## Measurements

- SDK tarball asset: 120,766,669 bytes (115.2 MiB).
- Extracted SDK: 399,867,428 bytes; `lib/` 310,396,383 bytes, `include/`
  11,589,016 bytes (203 entries in `lib/`, 12 helpers in `libexec/`).
- Gate CI run `52151292141`: total 12m53s. Dependency job 2m23s with warm
  caches (cold first build 19m58s); engine job 10m16s with warm ccache (cold
  compile reached 53m03s before the header-fix iteration). The first cold
  deps job built 75 vcpkg ports.
- `cargo xtask engine fetch` on this machine: ~55 s download (network
  dependent), checksum verified.
- `tools/sdk-smoke` clean configure + build with Clang 23.1.7: 2.46 s;
  runtime output PNG `800 x 726`, 53,273 bytes.
- Bridge build time: not applicable yet; there is no bridge until phase 2.
- `engine-flags.cmake`: `USE_FONTCONFIG=1`, `USE_VULKAN=1`,
  `USE_VULKAN_DMABUF_IMAGES=1`, `USE_VAAPI=1`, `HAVE_PULSEAUDIO=1`.
