#!/usr/bin/env bash
#
# Build the Solene Ladybird engine SDK in a pinned Fedora image.
#
# Commands:
#   key     print the engine key (no build)
#   deps    install Fedora build tools and build vcpkg dependencies
#   build   configure, build, install, fix headers, and package the SDK
#   all     deps then build

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PIN="$ROOT/engine/pin.toml"
WORK_DIR="${SOLENE_ENGINE_WORK:-$ROOT/.engine-work}"
SRC_DIR="$WORK_DIR/ladybird"
BUILD_DIR="$SRC_DIR/Build/release"
VCPKG_DIR="$SRC_DIR/Build/vcpkg-release"
STAGE_DIR="$WORK_DIR/sdk"
DIST_DIR="$WORK_DIR/dist"
JOBS="${SOLENE_ENGINE_JOBS:-$(nproc 2>/dev/null || echo 4)}"
BUILD_USER="solene"
BUILD_HOME="/home/$BUILD_USER"

die() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}

log() {
    printf '==> %s\n' "$*" >&2
}

usage() {
    cat >&2 <<'EOF'
usage: engine/build-sdk.sh <key|deps|build|all>
EOF
}

pin_string() {
    local key="$1"
    sed -nE "s/^[[:space:]]*${key}[[:space:]]*=[[:space:]]*\"([^\"]*)\".*/\1/p" "$PIN" | head -n1
}

compute_key() {
    local rel
    (
        cd "$ROOT"
        printf 'solene-engine-key-v1\n'
        for rel in engine/pin.toml engine/build-sdk.sh engine/fix-sdk-headers.sh; do
            printf 'file %s\n' "$rel"
            cat "$rel"
            printf '\0'
        done
        if [ -d engine/patches ]; then
            while IFS= read -r -d '' rel; do
                printf 'file %s\n' "$rel"
                cat "$rel"
                printf '\0'
            done < <(find engine/patches -type f -print0 | LC_ALL=C sort -z)
        fi
    ) | sha256sum | cut -d' ' -f1
}

install_packages() {
    command -v dnf >/dev/null 2>&1 || die "this build expects a Fedora image with dnf (pinned in engine/pin.toml)"
    log "Installing Fedora build dependencies"
    dnf install -y --setopt=install_weak_deps=False \
        autoconf \
        autoconf-archive \
        automake \
        ca-certificates \
        ccache \
        clang \
        cmake \
        compiler-rt \
        curl \
        file \
        findutils \
        gcc-c++ \
        git \
        glslang \
        libavcodec-free \
        libdrm-devel \
        liberation-mono-fonts \
        liberation-sans-fonts \
        liberation-serif-fonts \
        libglvnd-devel \
        libstdc++-devel \
        libtool \
        libva-devel \
        libxkbcommon-devel \
        lld \
        llvm \
        mold \
        nasm \
        ncurses-devel \
        ninja-build \
        patchelf \
        perl-FindBin \
        perl-IPC-Cmd \
        perl-lib \
        perl-Time-Piece \
        pipewire-devel \
        procps-ng \
        pulseaudio \
        pulseaudio-libs-devel \
        python3 \
        qt6-qtbase-devel \
        qt6-qtpositioning-devel \
        qt6-qttools-devel \
        qt6-qtwayland-devel \
        rpm-build \
        sccache \
        tar \
        unzip \
        vulkan-headers \
        vulkan-loader-devel \
        wayland-devel \
        which \
        xcb-util-wm-devel \
        xz \
        zip \
        zlib-ng-compat-static \
        zstd
}

ensure_build_user() {
    if ! id -u "$BUILD_USER" >/dev/null 2>&1; then
        useradd --create-home --home-dir "$BUILD_HOME" --shell /bin/bash "$BUILD_USER"
    fi
}

reexec_from_root() {
    command -v runuser >/dev/null 2>&1 || die "runuser is required when running as root"
    install_packages
    ensure_build_user
    mkdir -p "$WORK_DIR"
    chown -R "$BUILD_USER:$BUILD_USER" "$WORK_DIR"
    if [ -d "$BUILD_HOME" ]; then
        chown -R "$BUILD_USER:$BUILD_USER" "$BUILD_HOME"
    fi
    log "Re-running as unprivileged user $BUILD_USER"
    exec runuser -u "$BUILD_USER" -- env \
        HOME="$BUILD_HOME" \
        USER="$BUILD_USER" \
        LOGNAME="$BUILD_USER" \
        PATH="$BUILD_HOME/.cargo/bin:/usr/local/bin:/usr/bin:/bin" \
        SOLENE_ENGINE_REEXEC=1 \
        SOLENE_ENGINE_WORK="$WORK_DIR" \
        SOLENE_ENGINE_JOBS="$JOBS" \
        SOLENE_SKIP_DEPS="${SOLENE_SKIP_DEPS:-0}" \
        bash "$ROOT/engine/build-sdk.sh" "$@"
}

fetch_source() {
    local version commit url
    version="$(pin_string version)"
    commit="$(pin_string commit)"
    url="$(pin_string source_url)"
    [ -n "$version" ] && [ -n "$commit" ] && [ -n "$url" ] || die "missing fields in $PIN"

    mkdir -p "$WORK_DIR"
    if [ ! -d "$SRC_DIR/.git" ]; then
        log "Cloning $url"
        git init -q "$SRC_DIR"
        git -C "$SRC_DIR" remote add origin "$url"
    fi

    if [ "$(git -C "$SRC_DIR" rev-parse HEAD 2>/dev/null || true)" != "$commit" ]; then
        log "Fetching Ladybird $version ($commit)"
        git -C "$SRC_DIR" fetch -q --depth 1 origin "refs/tags/$version:refs/tags/$version"
        git -C "$SRC_DIR" checkout -q --detach "$commit"
    fi
    [ "$(git -C "$SRC_DIR" rev-parse HEAD)" = "$commit" ] || die "Ladybird checkout does not match pin"
    apply_patches
}

# Applies engine/patches/*.patch in bytewise order, the same order compute_key()
# hashes them in. Always starts from the pinned sources, so a second command in
# the same work directory sees each patch exactly once.
apply_patches() {
    local patch
    git -C "$SRC_DIR" reset -q --hard
    git -C "$SRC_DIR" clean -q -fd -e Build
    while IFS= read -r -d '' patch; do
        log "Applying ${patch#"$ROOT"/}"
        git -C "$SRC_DIR" apply --index --whitespace=nowarn "$patch" || die "patch does not apply: $patch"
    done < <(find "$ROOT/engine/patches" -type f -name '*.patch' -print0 | LC_ALL=C sort -z)
}

ensure_rust() {
    export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
    export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
    export PATH="$CARGO_HOME/bin:$PATH"
    export CCACHE_DIR="${CCACHE_DIR:-$HOME/.cache/ccache}"
    export SCCACHE_DIR="${SCCACHE_DIR:-$HOME/.cache/sccache}"

    local channel
    channel="$(sed -nE 's/^channel[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' "$SRC_DIR/rust-toolchain.toml" | head -n1)"
    [ -n "$channel" ] || die "could not read Ladybird rust-toolchain.toml"

    if [ ! -x "$CARGO_HOME/bin/rustup" ]; then
        log "Installing rustup and Rust $channel"
        curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- \
            -y --no-modify-path --profile minimal \
            --default-toolchain "$channel" \
            --component rustfmt --component clippy
    fi
    if ! rustup toolchain list | grep -q "^${channel}"; then
        log "Installing Rust $channel"
        rustup toolchain install "$channel" --profile minimal --component rustfmt --component clippy
    fi
    rustup default "$channel" >/dev/null
    rustup component add --toolchain "$channel" rustfmt clippy >/dev/null 2>&1 || true
}

run_ladybird_deps() {
    log "Building Ladybird vcpkg dependencies"
    (
        cd "$SRC_DIR"
        export LADYBIRD_SOURCE_DIR="$SRC_DIR"
        export LADYBIRD_MAIN_SOURCE_DIR="$SRC_DIR"
        export VCPKG_ROOT="$VCPKG_DIR"
        export CC=clang
        export CXX=clang++
        export CCACHE_DIR="${CCACHE_DIR:-$HOME/.cache/ccache}"
        export SCCACHE_DIR="${SCCACHE_DIR:-$HOME/.cache/sccache}"
        python3 Meta/ladybird.py deps --preset Release --cc clang --cxx clang++ --jobs "$JOBS"
    )
    [ -d "$BUILD_DIR/vcpkg_installed/x64-linux-dynamic" ] || die "vcpkg dependencies were not installed"
}

generate_engine_flags() {
    local compile_commands="$BUILD_DIR/compile_commands.json"
    [ -f "$compile_commands" ] || die "missing $compile_commands"
    python3 - "$compile_commands" "$STAGE_DIR/engine-flags.cmake" <<'PY'
import json
import shlex
import sys

compdb_path, out_path = sys.argv[1:3]
with open(compdb_path) as f:
    entries = json.load(f)

defs = set()
for entry in entries:
    file_name = entry.get("file", "")
    if "/Libraries/LibWebView/" not in file_name:
        continue
    args = entry.get("arguments")
    if args is None:
        args = shlex.split(entry.get("command", ""))
    for arg in args:
        if not arg.startswith("-D"):
            continue
        value = arg[2:]
        if not value or "/" in value:
            continue
        name = value.split("=", 1)[0]
        if name == "NDEBUG":
            continue
        if name.startswith(("USE_", "HAVE_", "LADYBIRD_HAS_")):
            defs.add(value)

if not defs:
    raise SystemExit("no engine compile definitions found for LibWebView")

lines = [
    "# Generated by engine/build-sdk.sh. Do not edit.",
    "add_compile_definitions(",
]
for value in sorted(defs):
    lines.append(f"    {value}")
lines.append(")")
with open(out_path, "w") as f:
    f.write("\n".join(lines) + "\n")
PY
}

configure_build_package() {
    local version commit key cmake_build_type
    version="$(pin_string version)"
    commit="$(pin_string commit)"
    key="$(compute_key)"
    cmake_build_type="$(pin_string cmake_build_type)"
    [ -n "$cmake_build_type" ] || die "missing cmake_build_type in $PIN"

    local -a flags=()
    mapfile -t flags < <(python3 - "$PIN" <<'PY'
import sys, tomllib
with open(sys.argv[1], "rb") as f:
    data = tomllib.load(f)
for flag in data["build"]["flags"]:
    print(flag)
PY
)
    [ "${#flags[@]}" -gt 0 ] || die "no CMake flags in $PIN"

    local -a cmake_flags=()
    local flag
    for flag in "${flags[@]}"; do
        [[ "$flag" == *=* ]] || die "invalid CMake flag '$flag'"
        cmake_flags+=("-D$flag")
    done

    log "Configuring Ladybird SDK ($cmake_build_type)"
    cmake -G Ninja \
        -S "$SRC_DIR" \
        -B "$BUILD_DIR" \
        -DCMAKE_BUILD_TYPE="$cmake_build_type" \
        -DCMAKE_C_COMPILER=clang \
        -DCMAKE_CXX_COMPILER=clang++ \
        -DLADYBIRD_VCPKG_TYPE=release \
        -DVCPKG_MANIFEST_INSTALL=OFF \
        -DVCPKG_TARGET_TRIPLET=x64-linux-dynamic \
        -DVCPKG_HOST_TRIPLET=x64-linux-dynamic \
        -DCMAKE_INSTALL_PREFIX="$STAGE_DIR" \
        -DCMAKE_INSTALL_BINDIR=bin \
        -DCMAKE_INSTALL_LIBDIR=lib \
        -DCMAKE_INSTALL_LIBEXECDIR=libexec \
        -DCMAKE_INSTALL_INCLUDEDIR=include \
        -DCMAKE_INSTALL_DATADIR=share \
        "${cmake_flags[@]}"

    log "Building Ladybird SDK"
    # Keep going after an error, so one CI run reports every broken file.
    cmake --build "$BUILD_DIR" --parallel "$JOBS" -- -k 0

    log "Installing SDK staging tree"
    rm -rf "$STAGE_DIR"
    mkdir -p "$STAGE_DIR"
    cmake --install "$BUILD_DIR" --prefix "$STAGE_DIR"

    # The SDK is for embedding LibWebView; the browser, WebDriver and CLI utilities
    # are not needed and would add Qt/system runtime dependencies to the SDK.
    rm -rf "$STAGE_DIR/bin"
    mkdir -p "$STAGE_DIR/bin"
    # libedit is an unreferenced vcpkg port and expects libncurses.so.6, which is
    # not present on all target distros (Artix has libncursesw only).
    rm -f "$STAGE_DIR"/lib/libedit.so*

    log "Fixing SDK headers"
    "$ROOT/engine/fix-sdk-headers.sh" "$STAGE_DIR" "$SRC_DIR" "$BUILD_DIR"

    log "Writing engine-flags.cmake"
    generate_engine_flags

    cat > "$STAGE_DIR/manifest.toml" <<EOF
version = "$version"
commit = "$commit"
key = "$key"
EOF

    [ -f "$STAGE_DIR/share/Lagom/themes/Default.ini" ] || die "SDK resources are missing"
    [ -d "$STAGE_DIR/include/LibWebView" ] || die "SDK LibWebView headers are missing"
    [ -f "$STAGE_DIR/engine-flags.cmake" ] || die "engine-flags.cmake is missing"
    compgen -G "$STAGE_DIR/libexec/ladybird-*" >/dev/null || die "SDK helper processes are missing"

    mkdir -p "$DIST_DIR"
    local tarball="solene-engine-$key-linux-x86_64.tar.zst"
    local out="$DIST_DIR/$tarball"
    log "Packaging $tarball"
    tar --sort=name --owner=0 --group=0 --numeric-owner \
        -C "$STAGE_DIR" -cf - . | zstd -T0 -3 -q -f -o "$out"
    (cd "$DIST_DIR" && sha256sum "$tarball" > "$tarball.sha256")

    printf 'KEY=%s\n' "$key"
    printf 'TARBALL=%s\n' "$out"
    printf 'SHA256=%s\n' "$(cut -d' ' -f1 "$out.sha256")"
    printf 'SDK_BYTES=%s\n' "$(du -sb "$STAGE_DIR" | cut -f1)"
}

main() {
    local command="${1:-}"
    if [ "$command" = "key" ]; then
        compute_key
        exit 0
    fi
    case "$command" in
        deps|build|all) ;;
        *) usage; exit 2 ;;
    esac

    [ -f "$PIN" ] || die "missing $PIN"
    [ "$(uname -m)" = "x86_64" ] || die "engine SDK is built for x86_64 only"

    if [ "${EUID:-$(id -u)}" -eq 0 ] && [ "${SOLENE_ENGINE_REEXEC:-0}" != "1" ]; then
        reexec_from_root "$@"
    fi

    fetch_source
    ensure_rust

    case "$command" in
        deps)
            run_ladybird_deps
            ;;
        build)
            if [ "${SOLENE_SKIP_DEPS:-0}" != "1" ]; then
                run_ladybird_deps
            fi
            configure_build_package
            ;;
        all)
            run_ladybird_deps
            configure_build_package
            ;;
    esac
}

main "$@"
