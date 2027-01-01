<p align="center">
  <img src="docs/art/banner.png" alt="Solene" width="100%">
</p>

<p align="center">
  <b>A calm web browser for Linux and Windows.</b><br>
  Written in Rust, on top of the independent <a href="https://ladybird.org">Ladybird</a> engine.
</p>

<p align="center">
  <a href="#install">Install</a> &nbsp;·&nbsp;
  <a href="#what-it-does">What it does</a> &nbsp;·&nbsp;
  <a href="docs/features.md">All features</a> &nbsp;·&nbsp;
  <a href="docs/building.md">Build it</a>
</p>

<br>

<p align="center">
  <img src="docs/art/start.webp" alt="The start page of Solene, seven minutes before sunset: a sun sinks into the sea beside an island, and its reflection is the other half of the logo" width="900">
</p>

Open a new tab and you see the sky as it is outside. The sun moves with the day,
goes down when it does where you live, and for a few minutes each evening it is
Solene's logo. Then come the stars, and the moon in its real phase. The clouds are
other ones every day.

The rest of the window stays out of the way. One quiet tone, no lines, and the page
on top of it.

<img src="docs/art/strip.png" alt="" width="100%">

## What it does

**It takes on the colors of the page.** Toolbar and tabs follow the website you are
on, steadily, without a white flash in between. You choose how far that goes, or turn
it off.

<p align="center">
  <img src="docs/art/light.webp" alt="Solene in white around a light page" width="49%">
  <img src="docs/art/dark.webp" alt="Solene in dark grey around a dark page" width="49%">
</p>

**It keeps your tabs in hand.** In a sidebar or on top, in groups, side by side in a
split view, asleep when you don't use them.

**It is quiet by default.** Ads and trackers are blocked, connections use HTTPS, and
there is no telemetry. uBlock Origin and Bitwarden are set up for you, and other
extensions from the Chrome and Firefox stores can be installed.

**It bends to you.** Every color, corner and shortcut can be changed, in a theme
creator or in a text file. Focus mode hides everything but the page. `Ctrl+Shift+P`
finds any command by name.

**It stands on the work of others.** Pages are drawn by [Ladybird](https://ladybird.org),
an independent engine that its own community writes from scratch. Solene is not part of
that project: it is a different browser around the same engine, with a few
[changes](engine/patches) of its own. The interface is made with
[Rune](https://github.com/anomalyco/rune).

<img src="docs/art/strip.png" alt="" width="100%">

## Install

Solene is young. Many websites work well, some don't yet, and it is wise to keep
another browser around.

### Linux

```sh
curl -fsSL https://github.com/WavestormSoftware/Solene/releases/latest/download/install.sh | sh
```

This installs Solene for you alone, without root, and it keeps itself up to date. Add
`-s -- --package` after `sh` to install the package of your distribution instead, or
`-s -- --uninstall` to remove it. You can also download a file yourself:

| System | File | Install with |
|---|---|---|
| Ubuntu 24.04, Debian 13 and newer | [solene_amd64.deb][deb] | `sudo apt install ./solene_amd64.deb` |
| Fedora | [solene_x86_64.rpm][rpm] | `sudo dnf install ./solene_x86_64.rpm` |
| openSUSE Tumbleweed | [solene_x86_64.rpm][rpm] | `sudo zypper install --allow-unsigned-rpm ./solene_x86_64.rpm` |
| Arch | [PKGBUILD][pkgbuild] | `makepkg -si` in its folder |
| Others with glibc 2.39 or newer | [solene-linux-x86_64.tar.zst][tar] | unpack it and run `solene/bin/solene` |

### Windows

Download [solene-windows-x86_64-setup.exe][exe] and open it. It works without an
internet connection or an administrator, on 64-bit Windows 10 and 11. The installer has
no paid certificate, so Windows warns about it: choose *More info*, then *Run anyway*.

### Updates

Solene looks for a new version twice a day, checks its signature, and installs it for
the next start. In *Settings, General, Updates* you can have it only tell you, or not
look at all. Installed as a package, it tells you and leaves the rest to your system.

[deb]: https://github.com/WavestormSoftware/Solene/releases/latest/download/solene_amd64.deb
[rpm]: https://github.com/WavestormSoftware/Solene/releases/latest/download/solene_x86_64.rpm
[tar]: https://github.com/WavestormSoftware/Solene/releases/latest/download/solene-linux-x86_64.tar.zst
[pkgbuild]: https://github.com/WavestormSoftware/Solene/releases/latest/download/PKGBUILD
[exe]: https://github.com/WavestormSoftware/Solene/releases/latest/download/solene-windows-x86_64-setup.exe

<img src="docs/art/strip.png" alt="" width="100%">

## Build it

```sh
cargo xtask dev --mock     # the interface alone, with pictures of pages
cargo xtask engine fetch   # the page engine, built by CI
cargo xtask dev            # the real thing
```

[docs/building.md](docs/building.md) covers releases, packages and the Windows installer,
which is built on Linux. [docs/design.md](docs/design.md) explains how Solene should look
and why.

## License

[Mozilla Public License 2.0](LICENSE). Ladybird and the other parts have their own
licenses, see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
