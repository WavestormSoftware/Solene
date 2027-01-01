#!/usr/bin/env bash
# Signs what is in target/dist and, with --publish, puts it on GitHub as a
# release. The key is not in the repository: without the same key nobody who
# has Solene gets another update, so keep a copy of it somewhere safe.
set -euo pipefail
source "$(dirname "$0")/version.sh"
key="${SOLENE_RELEASE_KEY:-${XDG_CONFIG_HOME:-$HOME/.config}/solene-release/update-key.pem}"
[ -f "$key" ] || die "no signing key at $key"
cmp -s <(openssl pkey -in "$key" -pubout) "$root/dist/update-key.pem" || die "$key is not the key in dist/update-key.pem"
grep -qF "$(sed -n 2p "$root/dist/update-key.pem")" "$root/dist/install.sh" || die "install.sh has another key"
cd "$out"

[ "$(tar --zstd -xOf solene-linux-x86_64.tar.zst solene/version)" = "$version" ] \
    || die "the archive in target/dist is not version $version"
cp "$root/dist/install.sh" .
sed "s/@VERSION@/$version/; s/@SHA256@/$(sha256sum solene-linux-x86_64.tar.zst | cut -d ' ' -f 1)/" \
    "$root/dist/aur/PKGBUILD" > PKGBUILD

entry() { # PLATFORM FILE
    printf '    "%s": { "name": "%s", "size": %s, "sha256": "%s" }' \
        "$1" "$2" "$(stat -c %s "$2")" "$(sha256sum "$2" | cut -d ' ' -f 1)"
}
files=(solene-linux-x86_64.tar.zst solene_amd64.deb solene_x86_64.rpm install.sh PKGBUILD)
{
    printf '{\n  "version": "%s",\n  "files": {\n' "$version"
    entry linux-x86_64 solene-linux-x86_64.tar.zst
    if [ -f solene-windows-x86_64-setup.exe ]; then
        printf ',\n'
        entry windows-x86_64 solene-windows-x86_64-setup.exe
        files+=(solene-windows-x86_64-setup.exe)
    fi
    printf '\n  }\n}\n'
} > update.json
jq -e . update.json > /dev/null
# The source code of the libraries under the LGPL goes with every release.
if [ -f "$work/solene-third-party-sources.tar" ]; then cp "$work/solene-third-party-sources.tar" .; fi
[ -f solene-third-party-sources.tar ] || die "solene-third-party-sources.tar is missing, see docs/building.md"
files+=(update.json solene-third-party-sources.tar)
sha256sum "${files[@]}" > SHA256SUMS
for file in update.json SHA256SUMS; do
    openssl pkeyutl -sign -inkey "$key" -rawin -in "$file" -out "$file.sig"
    openssl pkeyutl -verify -pubin -inkey "$root/dist/update-key.pem" -rawin -in "$file" -sigfile "$file.sig" > /dev/null
done
files+=(update.json.sig SHA256SUMS SHA256SUMS.sig)
printf '%s\n' "${files[@]}"

if [ "${1:-}" = --publish ]; then
    cd "$root"
    [ -z "$(git status --porcelain)" ] || die "there are changes that are not committed"
    git fetch -q origin main
    [ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || die "this is not what is on main"
    notes="docs/releases/$version.md"
    [ -f "$notes" ] || die "$notes is missing"
    # Uploaded before it is public, so nobody finds half a release.
    gh release create "v$version" --draft --target "$(git rev-parse HEAD)" --title "Solene $version" --notes-file "$notes"
    gh release upload "v$version" "${files[@]/#/$out/}"
    gh release edit "v$version" --draft=false --latest
fi
