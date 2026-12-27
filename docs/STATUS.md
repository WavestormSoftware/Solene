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
- Toolchain: default rustc/cargo 1.97.1, rust-analyzer 1.97.1, clangd 23.1.7, cmake, ninja, zstd, gh (authenticated as `Damianttje`). `rustup` also has 1.98.0 and 1.99.0 installed; default still needs to move to 1.99+ for Rune.
- `opencode.json`: valid JSON and valid against the OpenCode v2.6.7 config schema (`https://opencode.ai/config.json`).
- Language servers: `rust-analyzer` and `clangd` both answered an LSP `initialize` request.
- `rune` CLI is not installed yet; its MCP entry is disabled until phase 1, as planned.

## Phase 0: engine SDK

Approved; interfaces committed, builders starting. Image pin: Fedora 43 by
digest (glibc 2.42, Qt 6.10.3). Key contract and SDK layout are in
`engine/README.md`; `engine/fix-sdk-headers.sh` runs from scratch and is part
of the key.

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

## What works

- Repository scaffolding, plan and agent setup (phase 0 not started).

## What does not work yet

- No engine SDK, bridge, `xtask`, Rust crates or UI exist yet.

## Measurements

None yet.
