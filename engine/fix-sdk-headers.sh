#!/usr/bin/env bash
#
# Complete the installed SDK headers for LibWebView consumers.
#
# Usage: fix-sdk-headers.sh <sdk-prefix> <ladybird-source> <build-dir>
#
# Starts from the installed LibWebView headers, follows their project includes
# transitively, copies missing project headers out of the source/build trees,
# and fails if any project include still cannot be resolved.

set -euo pipefail

if [ "$#" -ne 3 ]; then
    echo "usage: $0 <sdk-prefix> <ladybird-source> <build-dir>" >&2
    exit 2
fi

SDK="$(cd "$1" && pwd)"
SRC="$(cd "$2" && pwd)"
BUILD="$(cd "$3" && pwd)"
INCLUDE="$SDK/include"

[ -d "$INCLUDE/LibWebView" ] || {
    echo "error: $INCLUDE/LibWebView is missing" >&2
    exit 1
}

# Search roots used by the installed target interface: include root,
# include/Libraries, and include/Services.
INCLUDE_ROOTS=("$INCLUDE" "$INCLUDE/Libraries" "$INCLUDE/Services")

log() { printf 'fix-sdk-headers: %s\n' "$*" >&2; }

die() {
    printf 'fix-sdk-headers: error: %s\n' "$*" >&2
    exit 1
}

is_project_include() {
    local inc="$1" first
    case "$inc" in
        AK/*|Lib*/*|Services/*|Compositor/*|RequestServer/*|AudioServer/*|CameraServer/*|ImageDecoder/*|VideoDecoderServer/*|WebContent/*|WebDriver/*|WebView/*|UI/*)
            return 0
            ;;
        RustFFI.h|BuildInformation.h|*RustFFI.h)
            return 0
            ;;
    esac
    if [[ "$inc" == */* ]]; then
        first="${inc%%/*}"
        if [ -d "$SRC/Services/$first" ] || [ -d "$BUILD/Services/$first" ] ||
            [ -d "$SRC/Libraries/$first" ] || [ -d "$BUILD/Libraries/$first" ]; then
            return 0
        fi
    fi
    return 1
}

# Resolve an include path against the installed SDK roots.
resolve_in_sdk() {
    local inc="$1" root candidate
    for root in "${INCLUDE_ROOTS[@]}"; do
        candidate="$root/$inc"
        if [ -f "$candidate" ]; then
            printf '%s\n' "$candidate"
            return 0
        fi
    done
    return 1
}

# Find a missing project header in the source/build tree. Prints "path<TAB>dest_rel".
find_source_candidate() {
    local inc="$1" context="$2"
    local candidate dest_rel

    # Path-qualified project include: try likely source/build roots in order.
    if [[ "$inc" == */* ]]; then
        for candidate in \
            "$SRC/Services/$inc" \
            "$BUILD/Services/$inc" \
            "$SRC/$inc" \
            "$BUILD/$inc" \
            "$SRC/Libraries/$inc" \
            "$BUILD/Libraries/$inc"; do
            if [ -f "$candidate" ]; then
                case "$candidate" in
                    "$SRC/Services/"*|"$BUILD/Services/"*)
                        if [[ "$inc" == Services/* ]]; then
                            dest_rel="$inc"
                        else
                            dest_rel="Services/$inc"
                        fi
                        ;;
                    *)
                        dest_rel="$inc"
                        ;;
                esac
                printf '%s\t%s\n' "$candidate" "$dest_rel"
                return 0
            fi
        done
    fi

    # Bare generated headers such as RustFFI.h belong to the library whose
    # header includes them (LibWebView/SecurityKeyFFI.h -> LibWebView/RustFFI.h).
    local lib_dir=""
    if [[ "$context" == "$INCLUDE/"* ]]; then
        local rel="${context#"$INCLUDE/"}"
        local first="${rel%%/*}"
        if [ -n "$first" ] && [ -d "$SRC/Libraries/$first" ]; then
            lib_dir="$first"
        fi
    fi
    if [ -n "$lib_dir" ]; then
        for candidate in \
            "$BUILD/Libraries/$lib_dir/$inc" \
            "$SRC/Libraries/$lib_dir/$inc" \
            "$BUILD/Libraries/$lib_dir/Bindings/$inc" \
            "$BUILD/Libraries/$lib_dir/Generated/$inc" \
            "$BUILD/$lib_dir/$inc"; do
            if [ -f "$candidate" ]; then
                if [[ "$inc" == */* ]]; then
                    dest_rel="$inc"
                else
                    dest_rel="$inc"
                fi
                printf '%s\t%s\n' "$candidate" "$dest_rel"
                return 0
            fi
        done
    fi

    # Last resort for unusual generated headers: look for a path suffix in
    # the build tree, then the source tree. Keep this bounded to missing files.
    for candidate in \
        "$BUILD/Libraries/$lib_dir/$inc" \
        "$BUILD/Services/$inc" \
        "$BUILD/$inc"; do
        if [ -f "$candidate" ]; then
            printf '%s\t%s\n' "$candidate" "$inc"
            return 0
        fi
    done

    if [[ "$inc" == */* ]]; then
        candidate="$(find "$BUILD" "$SRC" -type f -path "*/$inc" -print -quit 2>/dev/null || true)"
        if [ -n "$candidate" ]; then
            case "$candidate" in
                */Services/*)
                    if [[ "$inc" == Services/* ]]; then
                        dest_rel="$inc"
                    else
                        dest_rel="Services/$inc"
                    fi
                    ;;
                *) dest_rel="$inc" ;;
            esac
            printf '%s\t%s\n' "$candidate" "$dest_rel"
            return 0
        fi
    fi

    return 1
}

declare -A SEEN=()
declare -A COPIED=()
queue=()

enqueue_file() {
    local file="$1"
    if [ -z "${SEEN[$file]+x}" ]; then
        SEEN["$file"]=1
        queue+=("$file")
    fi
}

while IFS= read -r -d '' file; do
    enqueue_file "$file"
done < <(find "$INCLUDE/LibWebView" -type f -name '*.h' -print0)

missing=()
while [ "${#queue[@]}" -gt 0 ]; do
    file="${queue[0]}"
    queue=("${queue[@]:1}")

    # Extract #include <...> and #include "..." paths.
    while IFS= read -r inc; do
        [ -n "$inc" ] || continue
        if resolve_in_sdk "$inc" >/dev/null; then
            resolved="$(resolve_in_sdk "$inc")"
            # Follow headers that live inside the SDK.
            case "$resolved" in
                "$INCLUDE"/*) enqueue_file "$resolved" ;;
            esac
            continue
        fi

        # Also try relative includes next to the including header.
        dir="$(dirname "$file")"
        if [ -f "$dir/$inc" ]; then
            enqueue_file "$dir/$inc"
            continue
        fi

        if ! is_project_include "$inc"; then
            continue
        fi

        # Generated IPC headers use `#if __has_include(<LibX/Export.h>)` with a
        # fallback macro; an absent optional Export.h is not an error.
        if grep -Fq "__has_include(<$inc>)" "$file" || grep -Fq "__has_include(\"$inc\")" "$file"; then
            continue
        fi

        if ! hit="$(find_source_candidate "$inc" "$file")"; then
            missing+=("$inc (included from ${file#"$INCLUDE"/})")
            continue
        fi

        IFS=$'\t' read -r src_file dest_rel <<<"$hit"
        dest="$INCLUDE/$dest_rel"

        if [ -e "$dest" ]; then
            # Two different libraries can generate the same bare header name.
            if ! cmp -s "$src_file" "$dest"; then
                die "conflicting destinations for $inc: $src_file and existing $dest"
            fi
        else
            mkdir -p "$(dirname "$dest")"
            cp "$src_file" "$dest"
            COPIED["$dest_rel"]=1
            log "copied $dest_rel from $src_file"
        fi
        enqueue_file "$dest"
    done < <(sed -nE 's/^[[:space:]]*#[[:space:]]*include[[:space:]]*[<"]([^>"]+)[>"].*/\1/p' "$file" | LC_ALL=C sort -u)
done

if [ "${#missing[@]}" -gt 0 ]; then
    printf 'fix-sdk-headers: unresolved project includes after copying:\n' >&2
    printf '  %s\n' "${missing[@]}" >&2
    exit 1
fi

log "headers complete; copied ${#COPIED[@]} file(s)"
