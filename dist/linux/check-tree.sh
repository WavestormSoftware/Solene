#!/usr/bin/env bash
# Whether the installed folder needs nothing that a normal Linux lacks, and
# nothing newer than what README.md promises.
set -euo pipefail
tree="$1"
bad=false

# Part of every desktop, or listed as a dependency in the packages.
allowed="libc.so.6 libm.so.6 libstdc++.so.6 libgcc_s.so.1 ld-linux-x86-64.so.2
    libvulkan.so.1 libpulse.so.0 libdrm.so.2 libpipewire-0.3.so.0"

newest() { # NAME LIMIT
    found="$(objdump -T "${files[@]}" 2> /dev/null | grep -o "$1_[0-9.]*" | sort -uV | tail -n 1)"
    echo "needs $found (limit $2)"
    if [ "$(printf '%s\n' "$found" "$1_$2" | sort -V | tail -n 1)" != "$1_$2" ]; then bad=true; fi
}

mapfile -t files < <(find "$tree/bin" "$tree/lib" "$tree/libexec" -type f)
while read -r name; do
    if [ -e "$tree/lib/$name" ] || grep -qw -- "$name" <<< "$allowed"; then continue; fi
    echo "not in the folder and not allowed: $name"
    bad=true
done < <(for file in "${files[@]}"; do readelf -d "$file" 2> /dev/null; done | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | sort -u)
newest GLIBC 2.39
newest GLIBCXX 3.4.33

while read -r file path; do
    case "$path" in '$ORIGIN'*) ;; *) echo "$file looks for libraries in $path"; bad=true ;; esac
done < <(for file in "${files[@]}"; do
    path="$(readelf -d "$file" 2> /dev/null | sed -n 's/.*(RUNPATH).*\[\(.*\)\]/\1/p; s/.*(RPATH).*\[\(.*\)\]/\1/p')"
    [ -z "$path" ] || echo "${file#"$tree"/} $path"
done)
if $bad; then exit 1; fi
