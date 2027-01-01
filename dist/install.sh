#!/bin/sh
# Installs Solene on Linux.
#
#   curl -fsSL https://github.com/WavestormSoftware/Solene/releases/latest/download/install.sh | sh
#
# Without options it goes in your home folder, needs no root and updates itself.
# Options go after `sh -s --`:
#   --package      install the .deb or .rpm for the whole computer (asks for sudo)
#   --uninstall    remove it again; your bookmarks and settings stay
#   --version 1.2.3
#   --from FOLDER  use files that are there already, for a computer without internet
set -eu

releases="https://github.com/WavestormSoftware/Solene/releases"
home="${SOLENE_HOME:-$HOME/.local/opt/solene}"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
link="$HOME/.local/bin/solene"
key="-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEAIaV8oMoDcmn2VlB7ecH7E1nBAa5IIMM5wDtpTWp9msI=
-----END PUBLIC KEY-----"

say() { printf '%s\n' "$*"; }
die() { printf 'Solene was not installed: %s\n' "$*" >&2; exit 1; }
has() { command -v "$1" > /dev/null 2>&1; }

uninstall() {
    [ -d "$home/versions" ] || [ -L "$link" ] || die "there is no Solene in $home"
    [ -d "$home/versions" ] && rm -rf "$home"
    [ -L "$link" ] && rm -f "$link"
    rm -f "$data/applications/solene.desktop" "$data"/icons/hicolor/*/apps/solene.png \
        "$data/icons/hicolor/scalable/apps/solene.svg"
    say "Solene is gone. Your bookmarks, history and settings are still in"
    say "$data/solene and ${XDG_CONFIG_HOME:-$HOME/.config}/solene."
}

# Into the folder $work, from the release or from the folder somebody has.
get() {
    if [ -n "$from" ]; then
        cp "$from/$1" "$work/$1" || die "$from has no $1"
    elif has curl; then
        curl -fL --proto '=https' --retry 3 ${2:--sS} -o "$work/$1" "$base/$1" || die "$1 can't be downloaded"
    elif has wget; then
        wget -q -O "$work/$1" "$base/$1" || die "$1 can't be downloaded"
    else
        die "curl or wget is needed"
    fi
}

check_signature() {
    if ! has openssl; then
        say "There is no openssl here, so only the checksum is compared."
        return
    fi
    printf '%s\n' "$key" > "$work/key.pem"
    openssl pkeyutl -verify -pubin -inkey "$work/key.pem" -rawin -in "$work/SHA256SUMS" \
        -sigfile "$work/SHA256SUMS.sig" > /dev/null 2>&1 || die "the signature is wrong"
}

# A file of the release, compared with its signed checksum.
fetch() {
    get SHA256SUMS
    get SHA256SUMS.sig
    check_signature
    say "Getting $1"
    get "$1" --progress-bar
    (cd "$work" && grep "  $1\$" SHA256SUMS | sha256sum -c - > /dev/null 2>&1) || die "$1 is damaged"
}

root() {
    if [ "$(id -u)" = 0 ]; then "$@"; elif has sudo; then sudo "$@"; else die "this needs root"; fi
}

install_package() {
    if has apt-get; then
        fetch solene_amd64.deb
        # apt reads the file as a user of its own.
        chmod 755 "$work"
        root apt-get install -y "$work/solene_amd64.deb"
    elif has dnf; then
        fetch solene_x86_64.rpm
        root dnf install -y --nogpgcheck "$work/solene_x86_64.rpm"
    elif has zypper; then
        fetch solene_x86_64.rpm
        root zypper --non-interactive install --allow-unsigned-rpm "$work/solene_x86_64.rpm"
    elif has pacman; then
        die "on Arch, build the package with dist/aur/PKGBUILD from the source code, or leave out --package"
    else
        die "there is no package for this system; leave out --package"
    fi
    say "Solene is installed. It tells you when there is a new version."
}

install_here() {
    has zstd || die "zstd is needed to unpack it; install the package with that name"
    if [ -e "$home" ] && [ ! -d "$home/versions" ]; then
        die "$home exists and is something else; set SOLENE_HOME to another folder"
    fi
    fetch solene-linux-x86_64.tar.zst
    mkdir -p "$home/versions"
    rm -rf "$home/new"
    mkdir "$home/new"
    zstd -dcq "$work/solene-linux-x86_64.tar.zst" | tar -xf - -C "$home/new"
    version="$(cat "$home/new/solene/version")"
    case "$version" in '' | *[!0-9.]*) die "the archive has no version" ;; esac
    if [ -e "$home/versions/$version" ]; then
        # A Solene that runs keeps its open files. Only the newest version can be this one.
        mv "$home/versions/$version" "$home/new/before"
    fi
    mv "$home/new/solene" "$home/versions/$version"
    ln -s "versions/$version" "$home/new/current"
    mv -Tf "$home/new/current" "$home/current"
    rm -rf "$home/new"

    mkdir -p "$(dirname "$link")" "$data/applications"
    ln -sfn "$home/current/bin/solene" "$link"
    files="$home/current/share/solene"
    # The path is quoted for the file format, in case of a space.
    sed "s|^Exec=solene|Exec=\"$home/current/bin/solene\"|" "$files/solene.desktop" \
        > "$data/applications/solene.desktop"
    for icon in "$files"/icons/solene-*.png; do
        size="${icon##*-}"
        size="${size%.png}"
        mkdir -p "$data/icons/hicolor/${size}x$size/apps"
        cp "$icon" "$data/icons/hicolor/${size}x$size/apps/solene.png"
    done
    mkdir -p "$data/icons/hicolor/scalable/apps"
    cp "$files/icons/solene.svg" "$data/icons/hicolor/scalable/apps/"
    if has update-desktop-database; then
        update-desktop-database "$data/applications" > /dev/null 2>&1 || true
    fi

    say "Solene $version is installed. Start it from your app menu, or with: solene"
    case ":$PATH:" in
        *":$HOME/.local/bin:"*) ;;
        *) say "Your shell doesn't look in ~/.local/bin yet. Until it does, use $link" ;;
    esac
    missing="$(LD_LIBRARY_PATH='' ldd "$home/current/lib/libsolene_bridge.so" 2> /dev/null \
        | sed -n 's/^[[:space:]]*\(.*\) => not found/\1/p' | sort -u | tr '\n' ' ')"
    # These are only looked for when a window opens.
    loaded="$(PATH="$PATH:/sbin:/usr/sbin" ldconfig -p 2> /dev/null || true)"
    for name in libwayland-client.so.0 libxkbcommon.so.0 libxkbcommon-x11.so.0; do
        case "$loaded" in '' | *"$name"*) ;; *) missing="$missing$name " ;; esac
    done
    [ -z "$missing" ] || say "Solene needs these libraries of your system too: $missing"
}

# In a function, so that half a download of this script does nothing.
main() {
    package=false
    from=""
    base="$releases/latest/download"
    while [ $# -gt 0 ]; do
        case "$1" in
            --package) package=true ;;
            --uninstall) uninstall; exit ;;
            --version) base="$releases/download/v${2:?a version is needed}"; shift ;;
            --from) from="${2:?a folder is needed}"; shift ;;
            *) die "unknown option $1" ;;
        esac
        shift
    done

    [ "$(uname -s)" = Linux ] || die "this script is for Linux"
    [ "$(uname -m)" = x86_64 ] || die "there is only a version for x86_64 processors"
    libc="$(getconf GNU_LIBC_VERSION 2> /dev/null | cut -d ' ' -f 2)"
    [ -n "$libc" ] || die "this system has no glibc"
    [ "$(printf '%s\n' 2.39 "$libc" | sort -V | head -n 1)" = 2.39 ] \
        || die "this system is too old: it has glibc $libc, and Solene needs 2.39"

    work="$(mktemp -d)"
    trap 'rm -rf "$work"' EXIT
    trap 'exit 1' INT TERM
    if $package; then install_package; else install_here; fi
}

main "$@"
