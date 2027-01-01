# Engine SDK

This directory holds the Ladybird engine SDK pin and build inputs. The SDK is
built in CI or on a computer, in the same pinned image, and fetched from the
release. Nobody who only wants to build Solene has to build Ladybird.

## Key

The engine key is the SHA-256 of this byte stream:

1. the literal string `solene-engine-key-v1\n`
2. for each file in this exact order:
   - `engine/pin.toml`
   - `engine/build-sdk.sh`
   - `engine/fix-sdk-headers.sh`
   - every file under `engine/patches/`, sorted by relative path in bytewise
     (`LC_ALL=C`) order

   each file contributes `file <relative-path>\n`, its exact bytes, then a
   single NUL byte (`\0`).

`engine/build-sdk.sh key` prints the key. The key covers everything that can
change the SDK contents. `engine/README.md` and `engine/checksums/` are not
part of the key and must not trigger `engine.yml`.

## Pin

`engine/pin.toml` holds the Ladybird version and commit, the build image digest,
and the CMake flags. The build image is pinned by manifest-list digest and has
glibc 2.42, older than Artix's 2.44, so the SDK runs on this machine and other
distros with glibc 2.42 or newer. `CMAKE_BUILD_TYPE=Release` is passed
explicitly; do not use Ladybird's `Release` preset, which is `RelWithDebInfo`.

## SDK layout and cache

The fetched SDK lives at `~/.cache/solene/engine/<key>/` with this layout:

```text
bin/                 helper path target (host may pass this directory)
lib/                 shared libraries (LibWebView, helpers' dependencies)
libexec/             Ladybird helper processes (ladybird-gpu, -net, -render, ...)
include/             installed and header-fixed C++ headers
share/Lagom/         resources, themes, and CMake package files
engine-flags.cmake   compile definitions matching the built engine
manifest.toml        version, commit, key
```

Ladybird resolves the prefix from the directory passed to
`WebView::Application(Optional<ByteString> ladybird_binary_path)`. Pass the
SDK's `bin/` (or `libexec/`) directory; it strips the final component to find
`<prefix>/share/Lagom` and looks for helpers in `<prefix>/libexec/` then
`<prefix>/bin/`. It does not search `PATH`. The smoke host documents this.

The tarball is released as GitHub release asset
`solene-engine-<key>-linux-x86_64.tar.zst` on the `engine-sdk` release tag:

```text
https://github.com/WavestormSoftware/Solene/releases/download/engine-sdk/solene-engine-<key>-linux-x86_64.tar.zst
```

Its SHA-256 is committed at `engine/checksums/<key>.sha256` in `sha256sum`
format (`<hex>  solene-engine-<key>-linux-x86_64.tar.zst`). `engine fetch`
verifies the committed value, never a checksum downloaded beside the asset.

## Build script

```text
engine/build-sdk.sh key      print the engine key
engine/build-sdk.sh deps     install Fedora build tools and build vcpkg deps
engine/build-sdk.sh build    build, install, fix headers, and package the SDK
engine/build-sdk.sh all      deps then build (local fallback)
```

Environment variables:
- `SOLENE_ENGINE_WORK` — work root, default `<repo>/.engine-work`. Contains
  `ladybird/` (source + `Build/`) and `dist/`.
- `SOLENE_ENGINE_JOBS` — build parallelism, default `nproc`.
- `SOLENE_SKIP_DEPS=1` — skip the `deps` invocation inside `build` (only when
  the workflow has already restored the complete vcpkg state).

The script installs packages on Fedora and runs Ladybird's build as an
unprivileged user (`solene`) because `Meta/ladybird.py` refuses to run as root.
It never runs as part of `engine fetch`; local Ladybird builds require asking
first. The build script writes the tarball and `.sha256` under
`$SOLENE_ENGINE_WORK/dist/`.

## Header fix

`engine/fix-sdk-headers.sh <sdk-prefix> <ladybird-source> <build-dir>` is run
after `cmake --install`. It starts from installed `LibWebView` headers, walks
their project includes transitively, copies missing project headers from the
source or build tree into the SDK include tree, and exits non-zero if any
project include still cannot be resolved. It is written from scratch and is
part of the key.

## Publish an SDK from your computer

A strong computer builds the SDK faster than CI. Ask the lead first. Run the same
script in the image that `engine/pin.toml` names:

```text
IMAGE=$(sed -n 's/^image = "\(.*\)"/\1/p' engine/pin.toml)
docker run --rm --shm-size=2g -v "$PWD:/solene:ro" -v "$HOME/.cache/solene/engine-work:/work" \
  -e SOLENE_ENGINE_WORK=/work "$IMAGE" bash /solene/engine/build-sdk.sh all
```

Then load the packed SDK with `tools/sdk-smoke`, like the workflow does, and upload
both files from `dist/`:

```text
gh release upload engine-sdk dist/solene-engine-<key>-linux-x86_64.tar.zst{,.sha256}
```

Upload before you push. `engine.yml` looks for the key on the release first and
builds nothing when both files are there. A published SDK never changes.

## Checksums

Commit the hash of a new SDK as `engine/checksums/<key>.sha256`. Checksums and the
README are excluded from the workflow triggers.

## Windows

`engine/build-sdk-windows.sh` builds the same Ladybird with clang-cl, in the
`engine-windows` workflow on a GitHub runner. It uses `engine/patches/` and then
`engine/patches-windows/`. Its key contains the Linux key, so a change that only
concerns Windows leaves the Linux SDK alone. The layout differs: libraries and helper
programs are together in `bin/`, import libraries in `lib/`, and `deps/` has the OpenSSL
headers and import libraries that the bridge needs. `dist/windows/fetch-engine.sh` downloads it.
