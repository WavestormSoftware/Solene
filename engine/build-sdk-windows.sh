#!/usr/bin/env bash
#
# Build the Solene Ladybird engine SDK for Windows.
#
# Runs in Git Bash, inside a Visual Studio x64 command prompt. CI does this on a
# GitHub runner, see .github/workflows/engine-windows.yml.
#
# Commands:
#   key     print the Windows engine key (no build, works on every system)
#   build   configure, build, install, fix headers, and package the SDK

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PIN="$ROOT/engine/pin.toml"
# Keep this path short: MSVC tools still trip over paths longer than 260 characters.
WORK_DIR="${SOLENE_ENGINE_WORK:-/c/e}"
SRC_DIR="$WORK_DIR/l"
BUILD_DIR="$SRC_DIR/Build/r"
VCPKG_DIR="$SRC_DIR/Build/vcpkg-release"
STAGE_DIR="$WORK_DIR/sdk"
DIST_DIR="$WORK_DIR/dist"
TRIPLET="x64-windows"
JOBS="${SOLENE_ENGINE_JOBS:-$(nproc 2>/dev/null || echo 4)}"

die() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}

log() {
    printf '==> %s\n' "$*" >&2
}

pin_string() {
    sed -nE "s/^[[:space:]]*$1[[:space:]]*=[[:space:]]*\"([^\"]*)\".*/\1/p" "$PIN" | head -n1
}

# The Linux key covers the pin and the shared patches. The Windows key adds what
# only the Windows build uses, so a change here never invalidates the Linux SDK.
compute_key() {
    local rel
    (
        cd "$ROOT"
        printf 'solene-engine-windows-key-v1\n'
        printf 'linux %s\n' "$(bash engine/build-sdk.sh key)"
        printf 'file engine/build-sdk-windows.sh\n'
        cat engine/build-sdk-windows.sh
        printf '\0'
        while IFS= read -r -d '' rel; do
            printf 'file %s\n' "$rel"
            cat "$rel"
            printf '\0'
        done < <(find engine/patches-windows -type f -print0 | LC_ALL=C sort -z)
    ) | sha256sum | cut -d' ' -f1
}

fetch_source() {
    local version commit url patch
    version="$(pin_string version)"
    commit="$(pin_string commit)"
    url="$(pin_string source_url)"
    [ -n "$version" ] && [ -n "$commit" ] && [ -n "$url" ] || die "missing fields in $PIN"

    mkdir -p "$WORK_DIR"
    if [ ! -d "$SRC_DIR/.git" ]; then
        log "Cloning $url"
        # The folder can already hold a restored vcpkg cache.
        git init -q "$SRC_DIR"
        git -C "$SRC_DIR" remote add origin "$url"
    fi
    git -C "$SRC_DIR" config core.autocrlf false
    git -C "$SRC_DIR" config core.longpaths true
    if [ "$(git -C "$SRC_DIR" rev-parse HEAD 2>/dev/null || true)" != "$commit" ]; then
        log "Fetching Ladybird $version ($commit)"
        git -C "$SRC_DIR" fetch -q --depth 1 origin "refs/tags/$version:refs/tags/$version"
        git -C "$SRC_DIR" checkout -q --detach "$commit"
    fi
    [ "$(git -C "$SRC_DIR" rev-parse HEAD)" = "$commit" ] || die "Ladybird checkout does not match pin"

    git -C "$SRC_DIR" reset -q --hard
    git -C "$SRC_DIR" clean -q -fd -e Build
    while IFS= read -r -d '' patch; do
        log "Applying ${patch#"$ROOT"/}"
        git -C "$SRC_DIR" apply --index --whitespace=nowarn "$patch" || die "patch does not apply: $patch"
    done < <(
        find "$ROOT/engine/patches" -type f -name '*.patch' -print0 | LC_ALL=C sort -z
        find "$ROOT/engine/patches-windows" -type f -name '*.patch' -print0 | LC_ALL=C sort -z
    )
}

build() {
    local flag
    local -a cmake_flags=()
    while IFS= read -r flag; do
        cmake_flags+=("-D${flag%$'\r'}")
    done < <(python - "$(cygpath -m "$PIN")" <<'PY'
import sys, tomllib
with open(sys.argv[1], "rb") as f:
    print("\n".join(tomllib.load(f)["build"]["flags"]))
PY
    )
    [ "${#cmake_flags[@]}" -gt 0 ] || die "no CMake flags in $PIN"

    export LADYBIRD_SOURCE_DIR LADYBIRD_MAIN_SOURCE_DIR VCPKG_ROOT
    LADYBIRD_SOURCE_DIR="$(cygpath -m "$SRC_DIR")"
    LADYBIRD_MAIN_SOURCE_DIR="$LADYBIRD_SOURCE_DIR"
    VCPKG_ROOT="$(cygpath -m "$VCPKG_DIR")"

    log "Preparing Python and Rust"
    local python_bin
    python_bin="$(python "$LADYBIRD_SOURCE_DIR/Meta/Utils/python_environment.py" --print-bin | tr -d '\r' | tail -n1)"
    PATH="$(cygpath -u "$python_bin"):$PATH"
    (cd "$SRC_DIR" && rustup toolchain install && rustc --version)

    # Git's own `link` makes hard links, and Rust would take it for the linker.
    PATH="$(cygpath -u "$VCToolsInstallDir")/bin/Hostx64/x64:$PATH"
    case "$(command -v link)" in
        */Hostx64/x64/link*) ;;
        *) die "the linker of Visual Studio is not the first on the PATH" ;;
    esac

    log "Bootstrapping vcpkg"
    (
        cd "$SRC_DIR/Meta"
        python -c 'import pathlib, sys; from Utils.build_vcpkg import build_vcpkg; build_vcpkg(pathlib.Path(sys.argv[1]))' "$VCPKG_ROOT"
    )

    log "Configuring Ladybird SDK (this builds the vcpkg dependencies first)"
    cmake -G Ninja \
        -S "$LADYBIRD_SOURCE_DIR" \
        -B "$(cygpath -m "$BUILD_DIR")" \
        -DCMAKE_BUILD_TYPE="$(pin_string cmake_build_type)" \
        -DCMAKE_C_COMPILER=clang-cl \
        -DCMAKE_CXX_COMPILER=clang-cl \
        -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
        -DLADYBIRD_VCPKG_TYPE=release \
        -DCMAKE_INSTALL_PREFIX="$(cygpath -m "$STAGE_DIR")" \
        -DCMAKE_INSTALL_BINDIR=bin \
        -DCMAKE_INSTALL_LIBDIR=lib \
        -DCMAKE_INSTALL_INCLUDEDIR=include \
        -DCMAKE_INSTALL_DATADIR=share \
        "${cmake_flags[@]}"

    log "Building Ladybird SDK"
    # Keep going after an error, so one CI run reports every broken file.
    cmake --build "$(cygpath -m "$BUILD_DIR")" --parallel "$JOBS" -- -k 0
}

package() {
    local key installed name
    key="$(compute_key)"
    installed="$BUILD_DIR/vcpkg_installed/$TRIPLET"

    log "Installing SDK staging tree"
    rm -rf "$STAGE_DIR"
    mkdir -p "$STAGE_DIR"
    cmake --install "$(cygpath -m "$BUILD_DIR")" --prefix "$(cygpath -m "$STAGE_DIR")"

    # Only the helper processes and the libraries are of use to Solene.
    find "$STAGE_DIR/bin" -maxdepth 1 -type f -name '*.pdb' -delete
    for name in ladybird WebDriver; do
        rm -f "$STAGE_DIR/bin/$name.exe"
    done

    log "Fixing SDK headers"
    bash "$ROOT/engine/fix-sdk-headers.sh" "$STAGE_DIR" "$SRC_DIR" "$BUILD_DIR"

    log "Writing engine-flags.cmake"
    python - "$(cygpath -m "$BUILD_DIR/compile_commands.json")" "$(cygpath -m "$STAGE_DIR/engine-flags.cmake")" <<'PY'
import json, re, sys

with open(sys.argv[1]) as f:
    entries = json.load(f)
values = set()
for entry in entries:
    if "/Libraries/LibWebView/" not in entry["file"].replace("\\", "/"):
        continue
    command = entry.get("command") or " ".join(entry.get("arguments", []))
    # Everything but export macros and paths changes class layouts or the meaning of headers.
    for value in re.findall(r"(?:^|\s)[-/]D\s*([A-Za-z_]\w*(?:=[^\s\"\\]*)?)(?=\s|$)", command):
        name = value.split("=", 1)[0]
        if name != "NDEBUG" and not name.endswith("_EXPORTS") and "/" not in value:
            values.add(value)
if not values:
    raise SystemExit("no engine compile definitions found for LibWebView")
with open(sys.argv[2], "w", newline="\n") as f:
    f.write("# Generated by engine/build-sdk-windows.sh. Do not edit.\nadd_compile_definitions(\n")
    f.writelines(f"    {value}\n" for value in sorted(values))
    f.write(")\n")
PY

    # The bridge is cross-built on Linux, which has no Windows copies of these.
    log "Adding third-party headers and import libraries"
    mkdir -p "$STAGE_DIR/deps/include" "$STAGE_DIR/deps/lib"
    cp -r "$installed/include/openssl" "$STAGE_DIR/deps/include/"
    cp "$installed"/lib/*.lib "$STAGE_DIR/deps/lib/"
    cp "$installed/bin/"*.dll "$STAGE_DIR/bin/" -n || true

    # A new Windows lacks the C++ runtime. Microsoft allows to ship these files next to a program.
    cp "$(cygpath -u "$VCToolsRedistDir")"/x64/Microsoft.VC*.CRT/*.dll "$STAGE_DIR/bin/"
    [ -f "$STAGE_DIR/bin/vcruntime140.dll" ] || die "the C++ runtime is missing"

    cat > "$STAGE_DIR/manifest.toml" <<TOML
version = "$(pin_string version)"
commit = "$(pin_string commit)"
key = "$key"
TOML

    [ -f "$STAGE_DIR/share/Lagom/themes/Default.ini" ] || die "SDK resources are missing"
    [ -d "$STAGE_DIR/include/LibWebView" ] || die "SDK LibWebView headers are missing"
    compgen -G "$STAGE_DIR/bin/*.exe" >/dev/null || die "SDK helper processes are missing"
    compgen -G "$STAGE_DIR/bin/lagom-webview*.dll" >/dev/null || die "SDK libraries are missing"
    compgen -G "$STAGE_DIR/lib/lagom-webview*.lib" >/dev/null || die "SDK import libraries are missing"

    mkdir -p "$DIST_DIR"
    local tarball="solene-engine-$key-windows-x86_64.tar.zst"
    log "Packaging $tarball"
    tar --sort=name --owner=0 --group=0 --numeric-owner -C "$STAGE_DIR" -cf - . |
        zstd -T0 -10 -q -f -o "$DIST_DIR/$tarball"
    (cd "$DIST_DIR" && sha256sum "$tarball" | sed 's/ \*/  /' > "$tarball.sha256")
    printf 'KEY=%s\n' "$key"
    printf 'TARBALL=%s\n' "$DIST_DIR/$tarball"
}

case "${1:-}" in
    key) compute_key ;;
    build)
        command -v clang-cl >/dev/null || die "clang-cl is not on the PATH"
        [ -n "${VCINSTALLDIR:-}" ] && [ -n "${VCToolsRedistDir:-}" ] || die "run this inside a Visual Studio x64 command prompt"
        fetch_source
        build
        package
        ;;
    *)
        echo "usage: engine/build-sdk-windows.sh <key|build>" >&2
        exit 2
        ;;
esac
