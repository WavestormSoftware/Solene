# Building Solene

## For yourself

Rust comes from `rust-toolchain.toml`. The interface needs nothing else:

```sh
cargo xtask dev --mock
```

The page engine takes hours to compile, so CI builds it once per version and
`cargo xtask engine fetch` downloads it. `cargo xtask dev` then runs the whole browser.
It needs clang, CMake, Ninja and the packages in
`dist/linux/Dockerfile`. `engine/README.md` explains the engine.

## For others

| Command | Makes, in `target/dist` | Needs |
|---|---|---|
| `dist/build-linux.sh` | archive, `.deb`, `.rpm` | Docker |
| `dist/build-windows.sh` | offline installer | clang-cl, lld, llvm-rc, cargo-xwin, makensis, jq, Python with numpy and Pillow |
| `dist/release.sh` | signatures, checksums, `update.json` | the signing key |

Both builds run on Linux and both put the version from `crates/solene/Cargo.toml` on
the result.

**Linux** is built in a container with the oldest libraries that the engine accepts
(glibc 2.39), so it runs on Ubuntu 24.04 and everything newer.

**Windows** is cross-compiled. Only the engine needs a real Windows, because its build
runs its own programs: the `engine-windows` workflow makes it on a GitHub runner. The
bridge and the interface are built here with clang-cl, against headers and libraries
that cargo-xwin downloads from Microsoft. Using them means that you accept
[Microsoft's license](https://go.microsoft.com/fwlink/?LinkId=2086102).

## A new version

1. Raise `version` in `crates/solene/Cargo.toml` and run `cargo check`.
2. Write `docs/releases/<version>.md`. It becomes the text of the release.
3. `cargo xtask check`, commit, push to `main`.
4. `dist/build-linux.sh && dist/build-windows.sh`
5. Install the files somewhere and open a few pages.
6. `dist/release.sh --publish`

Every Solene that is installed gets it within a day.

## The signing key

Solene only installs an update that is signed with the key whose public half is
`dist/update-key.pem`. The private half is at `~/.config/solene-release/update-key.pem`
on the computer of whoever makes releases, never in this repository. **Keep a copy.**
Without it, nobody who has Solene can get another update, and whoever else has it can
give them one. `SOLENE_RELEASE_KEY` names another place.

To try an update without publishing it, sign it, serve the folder in the shape of
GitHub's addresses (`latest/download/…`, `download/v<version>/…`) and start the older
Solene with `SOLENE_UPDATE_URL` set to that server.

## The source code of LGPL libraries

Every release has `solene-third-party-sources.tar`, with the code of FFmpeg, libdwarf,
libidn2 and libunistring as the engine uses them. Make it again when the engine gets a
new version, in a Ladybird folder that was built:

```sh
python3 Meta/generate-licenses.py \
    --third-party-sources ~/.cache/solene/dist/solene-third-party-sources.tar \
    --vcpkg-installed-dir Build/release/vcpkg_installed \
    --vcpkg-triplet x64-linux-dynamic --vcpkg-root Build/vcpkg-release
```

## Distributions

`dist/linux/control` (Debian), `dist/linux/solene.spec` (RPM) and `dist/aur/PKGBUILD`
(Arch) describe the packages. They all install to `/opt/solene`, because Solene brings its
own engine, with a link at `/usr/bin/solene`. The `PKGBUILD` in a release is filled in and can be
pushed to the AUR as `solene-bin` by someone with an account there.

## Pictures

`tools/art/art.py` draws the banner, the lines of the README and the picture of the
Windows installer.
