#!/usr/bin/env bash
# Builds everything for Linux into target/dist: an archive that updates itself,
# a .deb and an .rpm. Runs in a container, so the result doesn't depend on
# the libraries of this computer. Needs Docker and the engine from
# `cargo xtask engine fetch`.
set -euo pipefail
source "$(dirname "$0")/version.sh"
cd "$root"

sdk="${SOLENE_ENGINE_SDK:-${XDG_CACHE_HOME:-$HOME/.cache}/solene/engine/$(engine/build-sdk.sh key)}"
[ -f "$sdk/manifest.toml" ] || die "no engine at $sdk; run cargo xtask engine fetch"
rust="$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)"
commit="$(git rev-parse --short=9 HEAD)"
[ -z "$(git status --porcelain)" ] || commit="$commit, changed"

docker build -q -t "solene-dist:$rust" --build-arg "RUST=$rust" dist/linux > /dev/null
mkdir -p "$work/linux" "$work/cargo" "$out"
docker run --rm --user "$(id -u):$(id -g)" --tmpfs /tmp:exec \
    -v "$root:/src:ro" -v "$sdk:/sdk:ro" -v "$work/linux:/work" -v "$work/cargo:/cargo" -v "$out:/out" \
    -e HOME=/tmp -e "RUSTUP_TOOLCHAIN=$rust" -e "VERSION=$version" -e "SOLENE_COMMIT=$commit" \
    -e "SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)" \
    "solene-dist:$rust" bash /src/dist/linux/build.sh
ls -l "$out"
