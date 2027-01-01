<p align="center">
  <img src="docs/art/banner.png" alt="Solene" width="100%">
</p>

<p align="center">
  A web browser for Linux and Windows, written in Rust.<br>
  Uses the <a href="https://ladybird.org">Ladybird</a> engine.
</p>

<p align="center">
  <a href="#install"><b>Install</b></a> &nbsp;·&nbsp;
  <a href="#features">Features</a> &nbsp;·&nbsp;
  <a href="#build">Build</a> &nbsp;·&nbsp;
  <a href="https://github.com/WavestormSoftware/Solene/releases">Releases</a>
</p>

<br>

<p align="center">
  <img src="docs/art/start.webp" alt="The start page: a clock, a search field and favorites above a sea at sunset" width="100%">
</p>

> [!NOTE]
> Solene is at version 0.1. Many websites work, some don't yet. Keep another browser
> installed.

<img src="docs/art/strip.png" alt="" width="100%">

## Features

### Start page

The sky follows your local time, with the real sunrise, sunset and moon phase. All of
it is computed on your computer. You can also use your own picture or a plain
background.

<p align="center">
  <img src="docs/art/day.webp" alt="The same sea in the morning, by day, at sunset and at night" width="100%">
</p>

### Colors from websites

The window can take on the colors of the page you're on. It's off by default. You set
how strong it is, and can turn it off for single websites.

<p align="center">
  <img src="docs/art/light.webp" alt="A white window around the Rust website" width="49%">
  <img src="docs/art/dark.webp" alt="A dark window around MDN" width="49%">
</p>

### More

| | |
|---|---|
| **Tabs** | Sidebar or top bar, groups, split view, search, and sleeping tabs |
| **Blocking** | Ads and trackers are blocked, with uBlock Origin included |
| **Passwords** | Bitwarden is included, or use the keyring of your desktop |
| **Extensions** | From the Firefox and Chrome stores. Not every Chrome extension works |
| **Privacy** | HTTPS first, optional encrypted DNS, private windows, no telemetry |
| **Themes** | Change colors, corners, spacing and fonts in the theme creator |
| **Keyboard** | Change any shortcut, or press `Ctrl+Shift+P` to find a command |
| **Pages** | Reader view, screenshots, save as PDF, picture in picture, developer tools |

[docs/features.md](docs/features.md) lists everything, with what was tested and what
doesn't work yet.

<img src="docs/art/strip.png" alt="" width="100%">

## Install

### Linux

```sh
curl -fsSL https://github.com/WavestormSoftware/Solene/releases/latest/download/install.sh | sh
```

Installs Solene for your user, without root. To remove it again, add `-s -- --uninstall`
after `sh`.

Or use a package:

| System | File | Install with |
|---|---|---|
| Ubuntu 24.04, Debian 13 and newer | [solene_amd64.deb][deb] | `sudo apt install ./solene_amd64.deb` |
| Fedora | [solene_x86_64.rpm][rpm] | `sudo dnf install ./solene_x86_64.rpm` |
| openSUSE Tumbleweed | [solene_x86_64.rpm][rpm] | `sudo zypper install --allow-unsigned-rpm ./solene_x86_64.rpm` |
| Arch | [PKGBUILD][pkgbuild] | `makepkg -si` in its folder |
| Others with glibc 2.39 or newer | [solene-linux-x86_64.tar.zst][tar] | unpack it and run `solene/bin/solene` |

### Windows

Download and open [solene-windows-x86_64-setup.exe][exe]. It needs 64-bit Windows 10 or
11, and works offline and without an administrator.

The installer isn't signed with a paid certificate, so Windows shows a warning. Choose
*More info*, then *Run anyway*.

### Updates

Solene checks for updates twice a day and installs them at the next start. You can
change that in *Settings, General, Updates*. If you installed a package, Solene only
tells you about a new version.

[deb]: https://github.com/WavestormSoftware/Solene/releases/latest/download/solene_amd64.deb
[rpm]: https://github.com/WavestormSoftware/Solene/releases/latest/download/solene_x86_64.rpm
[tar]: https://github.com/WavestormSoftware/Solene/releases/latest/download/solene-linux-x86_64.tar.zst
[pkgbuild]: https://github.com/WavestormSoftware/Solene/releases/latest/download/PKGBUILD
[exe]: https://github.com/WavestormSoftware/Solene/releases/latest/download/solene-windows-x86_64-setup.exe

<img src="docs/art/strip.png" alt="" width="100%">

## Build

```sh
cargo xtask dev --mock     # only the interface, with fake pages
cargo xtask engine fetch   # download the engine, built by CI
cargo xtask dev            # the full browser
```

- [docs/building.md](docs/building.md): releases, packages and the Windows installer
- [docs/design.md](docs/design.md): how the interface should look
- [engine/patches](engine/patches): our changes to Ladybird

The interface is made with [Rune](https://github.com/anomalyco/rune).

## License

[Mozilla Public License 2.0](LICENSE). Other parts have their own licenses, see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
