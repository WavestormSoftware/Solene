#!/usr/bin/env bash
# Gets the Windows engine that the engine-windows workflow built, and prints
# its folder.
set -euo pipefail
source "$(dirname "$0")/../version.sh"
key="$(bash "$root/engine/build-sdk-windows.sh" key)"
sdk="${XDG_CACHE_HOME:-$HOME/.cache}/solene/engine/$key"
if [ ! -f "$sdk/manifest.toml" ]; then
    sums="$root/engine/checksums/$key.sha256"
    [ -f "$sums" ] || die "there is no checksum for the Windows engine $key; build it with the engine-windows workflow"
    name="solene-engine-$key-windows-x86_64.tar.zst"
    mkdir -p "$(dirname "$sdk")"
    new="$(mktemp -d "$sdk.XXXX")"
    trap 'rm -rf "$new"' EXIT
    curl -fL --progress-bar -o "$new/$name" \
        "https://github.com/WavestormSoftware/Solene/releases/download/engine-sdk/$name" >&2
    (cd "$new" && sha256sum -c "$sums" >&2)
    mkdir "$new/sdk"
    zstd -dcq "$new/$name" | tar -xf - -C "$new/sdk"
    mv "$new/sdk" "$sdk"
fi
grep -q "^key = \"$key\"" "$sdk/manifest.toml" || die "$sdk is another engine"
echo "$sdk"
