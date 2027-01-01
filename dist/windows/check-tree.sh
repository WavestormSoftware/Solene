#!/usr/bin/env bash
# Whether every library that the programs need is in the folder or in Windows.
set -euo pipefail
bin="$1/bin"
have="$(ls "$bin" | tr '[:upper:]' '[:lower:]')"
# Parts of Windows 10 itself.
windows="advapi32 bcrypt bcryptprimitives cfgmgr32 combase comctl32 comdlg32 crypt32 cryptui d2d1 d3d9 d3d11 d3d12 d3dcompiler_47
    dbghelp dcomp dnsapi dwmapi dwrite dxgi dxva2 fontsub gdi32 hid imm32 iphlpapi kernel32 kernelbase mf mfplat mfreadwrite mmdevapi
    mswsock msvcrt ncrypt netapi32 normaliz ntdll ole32 oleacc oleaut32 opengl32 powrprof propsys psapi rpcrt4 secur32
    setupapi shcore shell32 shlwapi synchronization ucrtbase uiautomationcore urlmon user32 userenv usp10 uxtheme version winhttp
    wininet winmm winspool.drv wintrust wldap32 ws2_32 wtsapi32 xinput1_4 xinput9_1_0 avrt"
bad=false
while read -r name; do
    if grep -Fxq "$name" <<< "$have"; then continue; fi
    case "$name" in api-ms-win-*) continue ;; esac
    if grep -qw -- "${name%.dll}" <<< "$windows"; then continue; fi
    echo "not in the folder and not in Windows: $name"
    bad=true
done < <(for file in "$bin"/*.{dll,exe}; do llvm-readobj --coff-imports "$file" | sed -n 's/^  Name: //p'; done \
    | tr '[:upper:]' '[:lower:]' | sort -u)
if $bad; then exit 1; fi
echo "every library is there"
