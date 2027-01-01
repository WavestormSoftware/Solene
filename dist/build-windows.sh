#!/usr/bin/env bash
# Builds the Windows installer on Linux into target/dist. Needs clang-cl, lld,
# llvm-rc, cargo-xwin, makensis, jq, and Python with numpy and Pillow. cargo-xwin downloads the headers
# and libraries of the Windows SDK; using it means that you accept Microsoft's license.
set -euo pipefail
source "$(dirname "$0")/version.sh"
cd "$root"
for program in clang-cl lld-link llvm-rc llvm-readobj cargo-xwin makensis jq python3; do
    command -v "$program" > /dev/null || die "$program is missing"
done
target=x86_64-pc-windows-msvc
xwin="${XDG_CACHE_HOME:-$HOME/.cache}/cargo-xwin/xwin"
here="$work/windows"
tree="$here/tree"
mkdir -p "$here" "$out"

say() { printf '\n==> %s\n' "$*"; }

say "Engine"
sdk="${SOLENE_WINDOWS_SDK:-$(dist/windows/fetch-engine.sh)}"
[ -f "$xwin/DONE" ] || cargo xwin cache xwin

say "Bridge"
# As a variable of the environment, because -DCMAKE_CXX_FLAGS replaces those of the toolchain file.
maps="/clang:-ffile-prefix-map=$sdk=engine /clang:-ffile-prefix-map=$root=solene"
CXXFLAGS="$maps" cmake --fresh -G Ninja -S bridge -B "$here/bridge" -DCMAKE_TOOLCHAIN_FILE="$root/dist/windows/toolchain.cmake" \
    -DXWIN="$xwin" -DCMAKE_BUILD_TYPE=Release -DSOLENE_ENGINE_SDK="$sdk" -DSOLENE_BRIDGE_BUILD_TESTS=OFF \
    -DSOLENE_BRIDGE_DEFAULT_SDK_DIR=. \
    -DOPENSSL_ROOT_DIR="$sdk/deps" -DOPENSSL_INCLUDE_DIR="$sdk/deps/include" \
    -DLIB_EAY_RELEASE="$sdk/deps/lib/libcrypto.lib" -DSSL_EAY_RELEASE="$sdk/deps/lib/libssl.lib"
cmake --build "$here/bridge"

say "Solene $version"
commit="$(git rev-parse --short=9 HEAD)"
[ -z "$(git status --porcelain)" ] || commit="$commit, changed"
export CARGO_TARGET_DIR="$here/target" SOLENE_BRIDGE_LIB_DIR="$here/bridge" SOLENE_COMMIT="$commit"
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$root=solene --remap-path-prefix=$(rustc --print sysroot)=rust"
cargo xwin build --release --locked --target "$target" -p solene --no-default-features --features real

say "Files"
rm -rf "$tree"
mkdir -p "$tree"/{bin,share/solene}
# Windows looks for libraries next to the program, so everything is in one folder.
cp "$sdk"/bin/*.dll "$sdk"/bin/*.exe "$here/bridge/solene_bridge.dll" \
    "$here/target/$target/release/solene.exe" "$tree/bin/"
cp -r "$sdk/share/Lagom" "$tree/share/"
rm -f "$tree"/share/Lagom/*.cmake
cp LICENSE THIRD_PARTY_NOTICES.md "$tree/share/solene/"
dist/licenses.sh "$target" > "$tree/share/solene/LICENSES-RUST.txt"
echo windows > "$tree/package"
echo "$version" > "$tree/version"
dist/windows/check-tree.sh "$tree"
! grep -rlF "$HOME" "$tree" || die "these files name a folder of this computer"

say "Installer"
python3 tools/art/art.py setup "$here/art.bmp"
makensis -V2 "-DVERSION=$version" "-DTREE=$tree" "-DICON=$root/solene-logos/solene.ico" \
    "-DART=$here/art.bmp" "-DOUT=$out/solene-windows-x86_64-setup.exe" dist/windows/solene.nsi
ls -l "$out/solene-windows-x86_64-setup.exe"
