---
name: solene-engine
description: Use for any work on the Ladybird engine SDK, engine CI, the C++ bridge, the solene-engine crate, page frames, input, or extensions.
---

# Solene engine work

## Find the truth first

Look in this order, at the commit pinned in `engine/pin.toml`:

1. Headers inside the fetched SDK, under `include/`.
2. Ladybird source: `Libraries/LibWebView/`, then `Services/Hub/Application.*` and `Services/Hub/View.*` as the worked host, plus `Tests/LibWebView/HeadlessTest.h` and `Libraries/LibWebView/HeadlessWebView.h`.
3. The smoke host in `tools/sdk-smoke/` for how to link and start the SDK.

LibWebView is not a stable interface. API names in `plan.md` may have changed.

## Which layer am I in?

| Change | Rebuilds |
|---|---|
| `engine/` | The whole engine, in CI. Avoid. Ask first. |
| `bridge/` | The bridge only |
| `crates/` | Rust only |

If a change outside `engine/` alters the engine key, that is a bug.

## Bridge rules

- Compile with the flags in the SDK's `engine-flags.cmake`. A mismatch changes class layouts and crashes far from the cause.
- Only C types cross the interface. No C++ exceptions, references or templates.
- Every string has a pointer and a length. State who frees every pointer, in the header.
- Ladybird objects are touched only on the engine thread. The UI thread sends commands.
- Every request has an ID and every reply returns it. Drop replies for closed views.
- Shut down in this order: close views, stop the application, join the thread.

## Frames

- Frames: `backing_stores().displayed_frame()->shared_image_buffer`; on Linux with `USE_VULKAN_DMABUF_IMAGES`, `SharedImageBuffer::linux_dmabuf_handle()` gives the dma-buf. Override the protected `did_accept_presented_backing_store()` and `release_backing_store()` hooks in the view subclass.
- Return a backing store only after Rune has finished reading it (`Dmabuf::on_read` / `GpuFrame::on_release`).
- Keep the CPU path working. GPU import must fall back to it without a restart.

## Test it

1. Load `https://example.com`, a long Wikipedia article and a page with video.
2. Resize quickly, switch tabs during a load, close a tab during a load.
3. Kill one render process. Solene must keep running.
4. Quit with pages open. No process may stay behind: check with `pgrep -af ladybird`.
5. For bridge changes, run once with AddressSanitizer on the bridge if the SDK allows it.
