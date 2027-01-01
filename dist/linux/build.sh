#!/usr/bin/env bash
# Runs in the container of build-linux.sh. /src and /sdk are read-only.
set -euo pipefail
cd /src
target=x86_64-unknown-linux-gnu
tree=/work/tree/solene

say() { printf '\n==> %s\n' "$*"; }

say "Bridge"
cmake -G Ninja -S bridge -B /work/bridge -DCMAKE_CXX_COMPILER=clang++ -DCMAKE_BUILD_TYPE=Release \
    -DSOLENE_ENGINE_SDK=/sdk -DSOLENE_BRIDGE_BUILD_TESTS=OFF '-DSOLENE_BRIDGE_RPATH=$ORIGIN'
cmake --build /work/bridge

say "Solene $VERSION"
export CARGO_TARGET_DIR=/work/target SOLENE_BRIDGE_LIB_DIR=/work/bridge SOLENE_BRIDGE_RPATH='$ORIGIN/../lib'
# No path of the computer that builds it in the program.
export RUSTFLAGS="--remap-path-prefix=/cargo=cargo --remap-path-prefix=/src=solene"
cargo build --release --locked --target "$target" -p solene --no-default-features --features real

say "Files"
rm -rf /work/tree
mkdir -p "$tree"/{bin,lib,libexec,share/solene}
install -m 755 "/work/target/$target/release/solene" "$tree/bin/"
install -m 755 /work/bridge/libsolene_bridge.so "$tree/lib/"
# Programs look for the name with the major version. The other links and the
# static libraries are for building.
cp -a /sdk/lib/*.so* "$tree/lib/"
rm -f "$tree"/lib/liblagom-*.so
cp -a /sdk/libexec/. "$tree/libexec/"
mkdir -p "$tree/share/Lagom"
cp -a /sdk/share/Lagom/. "$tree/share/Lagom/"
rm -f "$tree"/share/Lagom/*.cmake
cp LICENSE THIRD_PARTY_NOTICES.md "$tree/share/solene/"
dist/licenses.sh "$target" > "$tree/share/solene/LICENSES-RUST.txt"
cp dist/linux/solene.desktop "$tree/share/solene/"
cp -r solene-logos/icon-sizes "$tree/share/solene/icons"
cp solene-logos/favicon.svg "$tree/share/solene/icons/solene.svg"
echo "$VERSION" > "$tree/version"
chmod -R u=rwX,go=rX "$tree"
find "$tree" -type f \( -path '*/bin/*' -o -path '*/lib/*' -o -path '*/libexec/*' \) -print0 \
    | xargs -0 strip --strip-unneeded

say "Check"
dist/linux/check-tree.sh "$tree"

say "Archive"
echo portable > "$tree/package"
tar -C /work/tree --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$SOURCE_DATE_EPOCH" -cf - solene \
    | zstd -q -19 -T0 --force -o /out/solene-linux-x86_64.tar.zst

# The packages put the same folder in /opt, with the usual names around it.
system=/work/system
rm -rf "$system"
mkdir -p "$system"/{opt,usr/bin,usr/share/applications,usr/share/metainfo,usr/share/doc/solene}
cp -a "$tree" "$system/opt/"
ln -s /opt/solene/bin/solene "$system/usr/bin/solene"
cp dist/linux/solene.desktop "$system/usr/share/applications/"
sed "s/@VERSION@/$VERSION/; s/@DATE@/$(date -u -d "@$SOURCE_DATE_EPOCH" +%F)/" dist/linux/solene.metainfo.xml \
    > "$system/usr/share/metainfo/solene.metainfo.xml"
for icon in solene-logos/icon-sizes/solene-*.png; do
    size="$(basename "$icon" .png)"
    size="${size#solene-}"
    install -Dm 644 "$icon" "$system/usr/share/icons/hicolor/${size}x$size/apps/solene.png"
done
install -Dm 644 solene-logos/favicon.svg "$system/usr/share/icons/hicolor/scalable/apps/solene.svg"
cp LICENSE "$system/usr/share/doc/solene/copyright"
desktop-file-validate "$system/usr/share/applications/solene.desktop"
appstreamcli validate --no-net "$system/usr/share/metainfo/solene.metainfo.xml"

say "Package for Debian and Ubuntu"
echo deb > "$system/opt/solene/package"
mkdir -p "$system/DEBIAN"
sed "s/@VERSION@/$VERSION/; s/@SIZE@/$(du -sk --exclude=DEBIAN "$system" | cut -f1)/" dist/linux/control \
    > "$system/DEBIAN/control"
dpkg-deb --root-owner-group -Zxz -b "$system" /out/solene_amd64.deb
rm -r "$system/DEBIAN"

say "Package for Fedora and openSUSE"
echo rpm > "$system/opt/solene/package"
rpmbuild --quiet -bb --define "_topdir /work/rpm" --define "version $VERSION" --define "tree $system" \
    --define "_rpmdir /work/rpm" --define '_rpmfilename solene.rpm' dist/linux/solene.spec
cp /work/rpm/solene.rpm /out/solene_x86_64.rpm
