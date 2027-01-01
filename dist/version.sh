# Sourced by the other scripts. `version` is the one in crates/solene/Cargo.toml.
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/crates/solene/Cargo.toml" | head -n 1)"
work="${SOLENE_DIST_WORK:-${XDG_CACHE_HOME:-$HOME/.cache}/solene/dist}"
out="$root/target/dist"

die() {
    echo "error: $*" >&2
    exit 1
}
