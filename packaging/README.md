# Packages

| System | File | Install |
|---|---|---|
| Windows | `-windows-x64-setup.exe` | run it; `/S` for silent. For the current user, no administrator needed |
| Windows | `-windows-x64.msi` | for administrators: everybody on the computer, `msiexec /i … /qn` |
| Windows | `-windows-x64.zip` | unpack anywhere and run |
| Debian, Ubuntu, Mint | `.deb` | `sudo apt install ./….deb` |
| Fedora, openSUSE | `.rpm` | `sudo dnf install ./….rpm`, `sudo zypper install --allow-unsigned-rpm ./….rpm` |
| Arch, Manjaro | `.pkg.tar.zst` | `sudo pacman -U ….pkg.tar.zst` |
| Alpine, postmarketOS | `.apk` | `sudo apk add --allow-untrusted ./….apk` |
| Most Linux systems | `.AppImage` | `chmod +x` it and run |
| Most Linux systems | `.flatpak` | `flatpak install ./….flatpak` |
| Systems with snapd | `.snap` | `sudo snap install --dangerous --classic ./….snap` |
| Other Linux systems | `-linux-….tar.gz` | unpack, `sh install.sh`; `sh install.sh --uninstall` removes it |
| NixOS, Nix | `flake.nix` | `nix run .` or `nix profile install .` |
| Arch, from source | `linux/arch/PKGBUILD` | `makepkg -si` in its folder |

The Linux files come for x86_64 and aarch64. They need glibc 2.28 (2018) or, for
Alpine, a current musl, and a Vulkan or OpenGL driver. The Windows program is
for x64; Windows 11 on ARM runs it through its emulation.

## Making them

On Windows, with Rust and Docker Desktop, this makes everything:

```
pwsh packaging/build.ps1
```

On Linux, `sh packaging/build.sh` does the same except for the Windows files,
which need `dist/windows/spark-mediaflyout.exe` from a Windows computer.

The files land in `dist`, with their `SHA256SUMS`. The version comes from
`Cargo.toml`. Both scripts take options, `build.sh` as environment variables:

| `build.ps1` | `build.sh` | |
|---|---|---|
| `-Formats deb,rpm` | `FORMATS="deb rpm"` | of `tar deb rpm arch apk appimage flatpak snap setup msi zip` |
| `-Arches x86_64` | `ARCHES=x86_64` | or `aarch64` |
| `-Maintainer 'Name <address>'` | `MAINTAINER=…` | shown in the Linux packages |
| `-Url https://…` | `URL=…` | the folder the files will be downloaded from; also writes winget and Scoop files |

`sh packaging/test.sh` then installs each x86_64 Linux package on clean systems,
opens the flyout, quits it and removes the package.

## Limits

- **Nothing is signed.** Windows SmartScreen warns about the installer until it
  is signed with a certificate, and apk and snap need the options shown above.
- **The snap is "classic"**, as a confined one may not control players outside
  of snaps. The Snap Store only accepts those after a review.
- **The Flatpak** reads covers only where the common players keep them, see
  `linux/flatpak/permissions`. "Start with the system" goes through the
  desktop's background portal, which may ask first.

## What has been tried

| | |
|---|---|
| deb | Installed, opened, quit, removed: Debian 12 and 13, Ubuntu 22.04 and 24.04 |
| rpm | The same on Fedora and openSUSE Tumbleweed |
| pkg.tar.zst, apk, tar.gz, AppImage | The same: pkg.tar.zst on Arch, apk on Alpine, tar.gz and AppImage on Debian 13 |
| Flatpak | The same on Debian 13, also with a simulated player, tray and background portal |
| `flake.nix`, PKGBUILD | `flake.nix` builds and opens; the PKGBUILD builds, installs and prints its version |
| setup.exe | Install, start with the system, upgrade while running, uninstall, on Windows 11 |
| msi | Installed and used on Windows, with an earlier build |
| aarch64 | The flyout tried and working on an aarch64 machine, with an earlier build |

All of that on a virtual screen, except for Windows.

Not tried: installing the **snap** (only packed and accepted by `snap pack`),
and installing from the **Scoop** file (the winget files passed `winget validate`).
