# Spark Media Flyout

[![Latest release](https://img.shields.io/github/v/release/OkayThereBud/spark-mediaflyout)](https://github.com/OkayThereBud/spark-mediaflyout/releases/latest)
[![Licence: GPL-3.0](https://img.shields.io/badge/licence-GPL--3.0-blue)](LICENSE)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-support-FFDD00?logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/okaytherebud)

A native flyout for whatever is playing on your computer, for **Windows and
Linux**. It pops up when the track changes or you press a media key, and shows
the cover, a timeline, playback controls and volume. Written in Rust and drawn on
the graphics card, with no web view.

![The six designs](docs/images/designs.png)

**[Download](https://github.com/OkayThereBud/spark-mediaflyout/releases/latest)** ·
[Install](#install) · [Use](#use) · [Settings](#settings) ·
[Build](#build-it-yourself) · [Documentation](#documentation)

## Features

- **Works with your players.** On Windows everything that uses the system's media
  sessions, such as Spotify and most browsers. On Linux everything that speaks
  MPRIS, such as Spotify, browsers, VLC, and mpv with its MPRIS plugin.
- **Opens by itself** for a few seconds when the track changes or you press play,
  pause or stop, without taking the keyboard focus. Or open it with a hotkey or
  the tray icon.
- **Full control:** play, pause, skip, seek, shuffle, repeat and volume: the
  player's own volume on Linux, the Windows volume on Windows.
- **Six designs**, each light and dark, with a compact version.
- **Seven icon sets:** Bootstrap (the default), Phosphor, Fluent, Lucide,
  Material Outlined, Material Rounded and Tabler, in up to five weights from
  thin to filled.
- **Made to be changed:** colours, blur, size, fonts, animations, button order,
  position, hotkeys and more. In a wide settings window a live preview sits
  beside the settings.
- **Light on resources:** nothing is drawn while it is still or hidden, and it
  gives its graphics memory back a minute after it closes.
- **No account, no telemetry.** See [Privacy](#privacy).

## Designs

| | |
|---|---|
| **Poster** | The default: a cover as wide as the panel with the controls below. Click the speaker for the volume slider |
| **Fluent** | At home on the Windows desktop: blurred glass and quiet controls |
| **Sliver** | A slim strip whose progress bar is a barcode made from the cover |
| **Strata** | Separate floating sheets of glass over a large cover |
| **Gatefold** | An opened record sleeve with big type; it unfolds when it opens |
| **Field Unit** | A pocket device with a pixel display, keys that travel and a volume knob |

Poster in dark, light, with the volume open, and compact:

![Poster in four versions](docs/images/poster.png)

Try them all in **Settings → Designs**. Each one there is the real flyout, running
on a demo player or your own music, so every button works before you pick.

![Choosing a design in the settings window](docs/images/settings-designs.png)

## Install

Get the file for your system from the
[latest release](https://github.com/OkayThereBud/spark-mediaflyout/releases/latest).
Replace `FILE` below with its name.

### Windows

Windows 10 or 11, 64-bit.

| File | |
|---|---|
| `…-windows-x64-setup.exe` | **Recommended.** Run it. It installs for your user and needs no administrator |
| `…-windows-x64.zip` | Unpack anywhere and run `spark-mediaflyout.exe` |
| `…-windows-x64.msi` | For administrators: installs for everybody on the computer |

The files are not code-signed, so Windows may warn about an unknown publisher.
Choose **More info → Run anyway** to continue.

### Linux

For x86_64 (also called amd64) and aarch64 (arm64). Needs a Vulkan or OpenGL driver.

| System | File | Install |
|---|---|---|
| Debian, Ubuntu, Mint | `.deb` | `sudo apt install ./FILE` |
| Fedora | `.rpm` | `sudo dnf install ./FILE` |
| openSUSE | `.rpm` | `sudo zypper install --allow-unsigned-rpm ./FILE` |
| Arch, Manjaro | `.pkg.tar.zst` | `sudo pacman -U FILE` |
| Alpine, postmarketOS | `.apk` | `sudo apk add --allow-untrusted ./FILE` |
| Any | `.AppImage` | `chmod +x FILE`, then run it |
| Any, with Flatpak | `.flatpak` | `flatpak install ./FILE` |
| Any, with snapd | `.snap` | `sudo snap install --dangerous --classic ./FILE` |
| Any | `.tar.gz` | unpack, then `sh install.sh` in its folder |
| NixOS, Nix | no download, built from this repository | `nix run github:OkayThereBud/spark-mediaflyout` |

[Packages](packaging/README.md#what-has-been-tried) says which of these have been
tried and on what. `SHA256SUMS` in the release has the checksums.

## Use

Start it and the flyout opens. After you close it, it waits in the tray: press
**Ctrl+Alt+M** or click the tray icon to bring it back. With nothing playing it
shows a demo player, so there is something to try; turn that off under Settings → Media.

To have it there every day, switch on **Settings → General → Start with the system**.

| With the flyout open | |
|---|---|
| Open or close, from anywhere | Ctrl+Alt+M, or the tray icon |
| Close | Escape, or the X |
| Play / pause | Space, or click the cover |
| Next, previous, shuffle, repeat, mute | N, P, S, R, M |
| Seek | left and right arrows, or drag the progress bar |
| Volume | up and down arrows, or scroll anywhere on the flyout |
| Switch design | Ctrl+1 to Ctrl+6 |
| Settings | the gear, or Ctrl+, |
| Move it | drag an empty spot |
| Keep it open | the pin |

When you open it yourself it stays until you close it. When it opens by itself it
leaves a few seconds after you last touch it, even if you used it in between.
Both can be changed under Settings → Window, as can "Open when the track changes"
and "Stay quiet in full screen", which keeps it away from games and videos.

### Command line

Commands go to the copy already running, so they can be bound to keys or used in
scripts:

```
spark-mediaflyout toggle | show | hide | settings | studio | quit
spark-mediaflyout play-pause | next | previous | volume-up | volume-down
spark-mediaflyout --background        start without showing anything
spark-mediaflyout --config FILE       use another settings file
```

## Settings

![The appearance page with its live preview](docs/images/settings-appearance.png)

| Page | What is there |
|---|---|
| Designs | The six designs, live |
| Appearance | Theme, accent, background, opacity, blur, corners, border, shadow, icon set and weight, size, compact version |
| Typography | Typeface or your own font file, text size, weight, alignment, scrolling of long titles |
| Motion | Open and close animation, duration, easing, reduced motion |
| Artwork | Size, position, corners, blur, saturation, colours taken from the cover, what a click does |
| General | Start with the system, tray icon, running in the background |
| Window | Position, monitor, margins, staying on top, when it opens and closes by itself |
| Controls | Which buttons and in what order, their style, progress bar, time, volume |
| Hotkeys | System-wide keys for the flyout, playback and volume |
| Media | Which player to follow, priorities, ignored players, demo player |
| Windows / Linux | Options that only one system has |
| Advanced | Frame rate, graphics API, log, import, export and reset |

Everything is kept in one commented text file, which you can also edit by hand:
[how it works](docs/configuration.md), [every setting](docs/config.example.toml).

| | |
|---|---|
| Windows | `%APPDATA%\SparkMediaflyout\config.toml` |
| Linux | `~/.config/spark-mediaflyout/config.toml` |

## Good to know

- **The hotkey does nothing?** Another program may have taken it; the settings
  window says so. On Wayland it works if the desktop offers the shortcuts portal.
  Otherwise bind `spark-mediaflyout toggle` in your desktop's keyboard settings.
- **No tray icon on GNOME?** GNOME needs the AppIndicator extension for those.
- **A button is dimmed?** The player does not offer that function.
- **On Wayland** programs may not place their own windows, so the flyout uses
  XWayland by default.

[What differs between systems](docs/platforms.md) has the rest, including what has
not been tested yet.

## Privacy

The program has no account, telemetry or update check. The one thing it fetches:
on Linux, players may publish a cover as a web link, which is then downloaded
from that address. Settings → Linux → Download artwork turns that off.

## Build it yourself

Needs [Rust](https://rustup.rs) 1.92 or newer, plus the Visual Studio C++ build
tools on Windows or a C compiler on Linux.

```
git clone https://github.com/OkayThereBud/spark-mediaflyout
cd spark-mediaflyout
cargo build --release
```

The program is then `target/release/spark-mediaflyout`. On Linux,
`sh packaging/linux/install.sh` installs it for your user, with a menu entry.
`cargo test` runs the tests, which need no desktop. [Packages](packaging/README.md)
explains how to make all the release files.

## Documentation

- [Settings file](docs/configuration.md) and [every setting](docs/config.example.toml)
- [What differs between systems](docs/platforms.md), known limits, and what has been tried
- [How it is built](docs/architecture.md): the parts, threads and drawing
- [Packages](packaging/README.md): every format, and how to make them

## Support

Found a problem? [Open an issue](https://github.com/OkayThereBud/spark-mediaflyout/issues)
with your system, the player, and the log (Settings → Advanced → Write a log file).

If you like it, you can buy me a coffee:

[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-okaytherebud-FFDD00?style=for-the-badge&logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/okaytherebud)

## Licence

[GNU General Public License, version 3](LICENSE) only.

The bundled fonts are under the SIL Open Font License. The icons are Phosphor,
Fluent, Tabler and Bootstrap under MIT, Lucide under ISC and Material Symbols
under Apache 2.0. Their texts are in [assets/fonts/licenses](assets/fonts/licenses).
The packages include the licences of all libraries that are built in.

This is an independent project, not connected with Microsoft, Spotify or any other
player named here.
