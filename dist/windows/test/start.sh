#!/usr/bin/env bash
# Tries target/dist/solene-windows-x86_64-setup.exe on a real Windows at GitHub:
# what is committed here is pushed to the branch `windows-test`, and the
# installers go into a draft release that only members of the project see.
set -euo pipefail
source "$(dirname "$0")/../../version.sh"
cd "$root"
setup="$out/solene-windows-x86_64-setup.exe"
[ -f "$setup" ] || die "run dist/build-windows.sh first"
here="$(mktemp -d)"
trap 'rm -rf "$here"' EXIT

# The same program, as version 0.1.1.
tree="$work/windows/tree"
echo 0.1.1 > "$tree/version"
trap 'echo "$version" > "$tree/version"; rm -rf "$here"' EXIT
makensis -V1 -DVERSION=0.1.1 "-DTREE=$tree" "-DICON=$root/solene-logos/solene.ico" \
    "-DART=$work/windows/art.bmp" "-DOUT=$here/solene-newer.exe" dist/windows/solene.nsi
printf '{"version":"0.1.1","files":{"windows-x86_64":{"name":"solene-windows-x86_64-setup.exe","size":%s,"sha256":"%s"}}}' \
    "$(stat -c %s "$here/solene-newer.exe")" "$(sha256sum "$here/solene-newer.exe" | cut -d ' ' -f 1)" > "$here/update.json"
openssl pkeyutl -sign -rawin -in "$here/update.json" -out "$here/update.json.sig" \
    -inkey "${SOLENE_RELEASE_KEY:-${XDG_CONFIG_HOME:-$HOME/.config}/solene-release/update-key.pem}"

gh release delete windows-test --yes 2> /dev/null || true
gh release create windows-test --draft --prerelease --title "Windows test" --notes "Made by dist/windows/test/start.sh. Delete it after the test." \
    "$setup" "$here"/*
git push -f origin HEAD:refs/heads/windows-test
echo "watch it with: gh run watch"
echo "afterwards: gh release delete windows-test; git push origin :windows-test"
