# sdk-smoke

A tiny C++ host that proves a fetched Solene engine SDK works outside its
build/install folder:

- links the installed `Lagom` CMake package (`Lagom::WebView`, `Lagom::Gfx`,
  `Lagom::URL`, `Lagom::Core`, `Lagom::Main`, `Lagom::AK`, `Lagom::FileSystem`),
- compiles with the SDK's `engine-flags.cmake` and C++23,
- starts a headless `WebView::Application` with `<sdk>/bin` (not the SDK root)
  so Ladybird finds `<sdk>/share/Lagom` and `<sdk>/libexec/ladybird-*`,
- loads `https://example.com`, takes a full-page screenshot, verifies the PNG
  magic bytes, and exits 0 only if the load and screenshot succeed.

It never builds Ladybird. Do not run `engine/build-sdk.sh build`,
`Meta/ladybird.py`, or any CMake build of the engine here. The SDK is built in
CI and fetched locally:

```sh
key="$(engine/build-sdk.sh key)"
sdk="$HOME/.cache/solene/engine/$key"
cargo xtask engine fetch
```

## Build

```sh
key="$(engine/build-sdk.sh key)"
sdk="$HOME/.cache/solene/engine/$key"

cmake -S tools/sdk-smoke -B target/sdk-smoke -G Ninja \
    -DCMAKE_BUILD_TYPE=Release \
    -DSOLENE_ENGINE_SDK="$sdk"
cmake --build target/sdk-smoke
```

`SOLENE_ENGINE_SDK` may be set in the environment instead of passing
`-DSOLENE_ENGINE_SDK=...`. `clang++` matches the CI build; pass
`-DCMAKE_CXX_COMPILER=clang++` if it is not your default compiler.

If `CMAKE_BUILD_TYPE` is not set on a single-config generator, the CMakeLists
defaults it to `Release` to match the SDK's exported configuration.

The build embeds `$sdk` as the default `--sdk` directory and writes the SDK
`lib/` directory into the executable's RPATH, so no `LD_LIBRARY_PATH` is
needed. Building in `target/sdk-smoke` keeps the binary outside the SDK (and
inside the repo's ignored `target/` directory).

## Run

```sh
./target/sdk-smoke/sdk-smoke --output /tmp/sdk-smoke.png
```

Options:

- `--output <path>`: PNG output path (default: `sdk-smoke.png` in the current
  directory).
- `--sdk <dir>`: fetched SDK directory to use instead of the compile-time
  default. The binary still loads its shared libraries through its RPATH, so
  this is for a relocated or alternate fetch of the same SDK.
- `--help`: usage.

The host creates a temporary `XDG_CONFIG_HOME`, `XDG_DATA_HOME`,
`XDG_CACHE_HOME`, `APPDATA`, and `LOCALAPPDATA` directory, passes
`--temporary-profile` and `--screenshot-path` to the application, and removes
the temporary directory after shutting down. A bounded 60 second timeout makes
a failed load or screenshot exit non-zero instead of hanging.

## Expected SDK layout

```text
<sdk>/bin/                 pass this directory to WebView::Application
<sdk>/lib/                 shared libraries (binary RPATH target)
<sdk>/libexec/ladybird-*   helper processes
<sdk>/include/             installed and header-fixed C++ headers
<sdk>/share/Lagom/         resources, themes, and LagomConfig.cmake
<sdk>/engine-flags.cmake   compile definitions matching the engine build
```

The CMake build expects `share/Lagom/LagomConfig.cmake` to export headers under
`<sdk>/include` (via the exported targets' include directories) and libraries
under `<sdk>/lib`. It also calls `find_package(Vulkan QUIET)` when needed to
provide `Vulkan::Headers`, because `Lagom::Gfx` exposes that imported target
when the engine was built with Vulkan while `LagomConfig.cmake` does not call
`find_dependency()` itself.
