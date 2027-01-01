#!/usr/bin/env bash
# The licenses of the Rust code in Solene: dist/licenses.sh TARGET > file
# Those of the engine are in its own LICENSES.txt, which Ladybird's build makes.
set -euo pipefail
cd "$(dirname "$0")/.."
target="$1"
options=(--no-default-features --features real)

cat <<'HEAD'
Solene is distributed under the Mozilla Public License 2.0, see LICENSE. The
source code is at https://github.com/WavestormSoftware/Solene.

It includes the Rust packages below, each under its own license. The page
engine and its libraries are listed in LICENSES-ENGINE.txt.
HEAD

used="$(cargo tree --locked -p solene "${options[@]}" -e normal --target "$target" --prefix none -f '{p}' \
    | sed -E 's/ v/ /; s/ \(.*//' | sort -u)"
# No empty field: `read` takes two tabs for one.
cargo metadata --locked --format-version 1 --filter-platform "$target" \
    | jq -r '.packages[] | select(.source != null)
        | [.name, .version, (.license // "see its files"), (.repository // "" | if . == "" then "(no address given)" else . end), .manifest_path] | @tsv' \
    | sort -u \
    | while IFS=$'\t' read -r name version license repository manifest; do
        grep -Fxq "$name $version" <<< "$used" || continue
        printf '\n%s\n%s %s\n%s\n%s\n%s\n\n' "$(printf '=%.0s' {1..80})" \
            "$name" "$version" "$license" "$repository" "$(printf '=%.0s' {1..80})"
        folder="$(dirname "$manifest")"
        found=false
        # A package from a repository may keep its license at the top.
        for place in "$folder" "$folder/.." "$folder/../.."; do
            while IFS= read -r -d '' file; do
                cat "$file"
                echo
                found=true
            done < <(find "$place" -maxdepth 1 -type f -regextype posix-extended \
                -iregex '.*/(licen[cs]e|copying|copyright|notice|unlicense)[^/]*' -print0 | sort -z)
            if $found; then break; fi
            # Not out of the package, into the folder with all of them.
            case "$folder" in */registry/src/*) break ;; esac
        done
        if ! $found; then
            echo "The package has no license file. It says: $license"
            echo "licenses: $name $version has no license file" >&2
        fi
    done
