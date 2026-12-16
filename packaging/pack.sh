#!/bin/bash
# Builds the Linux program and writes every package to /src/dist. Runs inside
# the container; start it with packaging/build.sh or packaging/build.ps1.
#
# Settings, all optional:
#   ARCHES      processors to build for, "x86_64 aarch64"
#   FORMATS     formats to make, see the list below
#   MAINTAINER  "Name <address>", shown in the packages
#   URL         where the files will be downloadable; makes winget and Scoop files
set -euo pipefail

ARCHES=${ARCHES:-x86_64 aarch64}
FORMATS=${FORMATS:-tar deb rpm arch apk appimage flatpak snap setup msi zip}
MAINTAINER=${MAINTAINER:-OkayThereBud <5069549+OkayThereBud@users.noreply.github.com>}
URL=${URL:-}

NAME=spark-mediaflyout
ID=app.spark.MediaFlyout
field() { sed -n "s/^$1 = \"\(.*\)\"/\1/p" Cargo.toml | head -1; }
VERSION=$(field version)
LICENSE=$(field license)
HOMEPAGE=$(field repository)
# The same input gives the same files.
SOURCE_DATE_EPOCH=$(git -c safe.directory=/src log -1 --format=%ct 2>/dev/null || date +%s)
export SOURCE_DATE_EPOCH
DATE=$(date -u -d "@$SOURCE_DATE_EPOCH" +%F)

OUT=/src/dist
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT"

has() { [[ " $FORMATS " == *" $1 "* ]]; }
say() { printf '\n== %s\n' "$*"; }

fill() { # template -> standard output
    local text name
    text=$(< "$1")
    for name in VERSION LICENSE HOMEPAGE MAINTAINER DATE ARCH ROOT; do
        text=${text//"@$name@"/"${!name:-}"}
    done
    printf '%s\n' "$text"
}

nfpm_package() { # format, architecture, folder
    ARCH=$2 ROOT=$3 fill packaging/linux/nfpm.yaml | sed "s|@MUSL_ARCH@|$ARCH|" > "$WORK/nfpm.yaml"
    nfpm package -f "$WORK/nfpm.yaml" -p "$1" -t "$OUT/"
}

build() { # target, glibc version -> path of the program
    # A static program, the default for musl, could not open the graphics libraries.
    local flags= program=$CARGO_TARGET_DIR/$1/release/$NAME
    [[ $1 == *musl ]] && flags="-C target-feature=-crt-static -C link-arg=-dynamic"
    RUSTFLAGS=$flags cargo zigbuild --release --locked --target "$1${2:+.$2}" >&2
    file "$program" | grep -q "dynamically linked" || { echo "$program is static" >&2; return 1; }
    echo "$program"
}

tree() { # program, prefix folder
    install -Dm755 "$1" "$2/bin/$NAME"
    install -Dm644 packaging/linux/$ID.desktop "$2/share/applications/$ID.desktop"
    install -Dm644 packaging/linux/$ID.png "$2/share/icons/hicolor/256x256/apps/$ID.png"
    mkdir -p "$2/share/metainfo"
    fill packaging/linux/$ID.metainfo.xml > "$2/share/metainfo/$ID.metainfo.xml"
    install -Dm644 "$WORK/notices.txt" "$2/share/licenses/$NAME/THIRD-PARTY.txt"
    install -Dm644 LICENSE "$2/share/licenses/$NAME/LICENSE"
}

linux() { # architecture: x86_64 or aarch64
    ARCH=$1
    local deb=amd64
    [[ $ARCH == aarch64 ]] && deb=arm64
    local root=$WORK/$ARCH program
    say "Linux $ARCH: program"
    program=$(build "$ARCH-unknown-linux-gnu" 2.28)
    tree "$program" "$root/usr"

    if has tar; then
        say "$ARCH: tar"
        local dir=$NAME-$VERSION-linux-$ARCH
        mkdir "$WORK/$dir"
        cp -r "$root/usr/." "$WORK/$dir"
        install -m755 packaging/linux/install.sh "$WORK/$dir/install.sh"
        tar -C "$WORK" --owner=0 --group=0 --sort=name --mtime="@$SOURCE_DATE_EPOCH" -czf "$OUT/$dir.tar.gz" "$dir"
    fi

    local f
    for f in deb rpm arch; do
        has $f || continue
        say "$ARCH: $f"
        nfpm_package "${f/%arch/archlinux}" $deb "$root"
    done
    if has apk; then
        say "$ARCH: apk"
        program=$(build "$ARCH-unknown-linux-musl")
        tree "$program" "$WORK/$ARCH-musl/usr"
        nfpm_package apk $deb "$WORK/$ARCH-musl"
    fi

    if has appimage; then
        say "$ARCH: AppImage"
        local app=$WORK/$ARCH.AppDir image=$OUT/$NAME-$VERSION-$ARCH.AppImage
        mkdir "$app"
        cp -r "$root/usr" "$app/usr"
        cp packaging/linux/$ID.desktop packaging/linux/$ID.png "$app/"
        ln -s $ID.png "$app/.DirIcon"
        ln -s usr/bin/$NAME "$app/AppRun"
        mksquashfs "$app" "$WORK/$ARCH.squashfs" -root-owned -noappend -no-xattrs -comp zstd -quiet -no-progress
        cat "/opt/appimage/runtime-$ARCH" "$WORK/$ARCH.squashfs" > "$image"
        chmod 755 "$image"
    fi

    if has flatpak; then
        say "$ARCH: Flatpak"
        local fp=$WORK/$ARCH.flatpak
        # What "flatpak build-init" makes, which would need the whole SDK.
        mkdir -p "$fp/files" "$fp/var"
        printf '[Application]\nname=%s\nruntime=org.freedesktop.Platform/%s/25.08\nsdk=org.freedesktop.Sdk/%s/25.08\n' \
            $ID "$ARCH" "$ARCH" > "$fp/metadata"
        cp -r "$root/usr/." "$fp/files/"
        # shellcheck disable=SC2046 # one option per line
        flatpak build-finish "$fp" --command=$NAME $(grep -v '^#' packaging/linux/flatpak/permissions)
        flatpak build-export --disable-sandbox --arch="$ARCH" "$WORK/repo" "$fp" stable
        flatpak build-bundle --arch="$ARCH" "$WORK/repo" "$OUT/$NAME-$VERSION-$ARCH.flatpak" $ID stable \
            --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo
    fi

    if has snap; then
        say "$ARCH: Snap"
        local snap=$WORK/$ARCH.snap
        mkdir -p "$snap/meta/gui"
        cp -r "$root/usr/." "$snap/"
        ARCH=$deb fill packaging/linux/snap/snap.yaml > "$snap/meta/snap.yaml"
        cp packaging/linux/$ID.png "$snap/meta/gui/icon.png"
        sed "s|^Icon=.*|Icon=\${SNAP}/meta/gui/icon.png|" packaging/linux/$ID.desktop > "$snap/meta/gui/$NAME.desktop"
        chmod -R go=rX "$snap"
        snap pack "$snap" "$OUT" --filename="$NAME-$VERSION-$ARCH.snap"
    fi
}

windows() {
    local exe=$OUT/windows/$NAME.exe base=$NAME-$VERSION-windows-x64
    if [[ ! -f $exe ]]; then
        say "Windows: skipped, there is no $NAME.exe in dist/windows (packaging/build.ps1 builds it)"
        return
    fi
    if has zip; then
        say "Windows: zip"
        mkdir "$WORK/$base"
        cp "$exe" "$WORK/notices.txt" LICENSE "$WORK/$base/"
        mv "$WORK/$base/LICENSE" "$WORK/$base/LICENSE.txt"
        rm -f "$OUT/$base.zip"
        (cd "$WORK" && mv "$base/notices.txt" "$base/THIRD-PARTY.txt" && zip -qr "$OUT/$base.zip" "$base")
    fi
    if has setup; then
        say "Windows: installer"
        makensis -V2 -NOCD -DVERSION="$VERSION" -DEXE="$exe" -DNOTICES="$WORK/notices.txt" \
            -DOUT="$OUT/$base-setup.exe" packaging/windows/setup.nsi
    fi
    if has msi; then
        say "Windows: MSI"
        wixl -a x64 -D Version="$VERSION" -D Exe="$exe" -D Notices="$WORK/notices.txt" \
            -o "$OUT/$base.msi" packaging/windows/package.wxs
    fi
    if [[ -n $URL ]]; then
        say "Windows: winget and Scoop files"
        python3 packaging/windows/manifests.py "$VERSION" "$LICENSE" "$HOMEPAGE" "${URL%/}" "$OUT"
    fi
}

say "Licences of what is built in"
python3 packaging/notices.py > "$WORK/notices.txt"

if [[ " $FORMATS " =~ \ (tar|deb|rpm|arch|apk|appimage|flatpak|snap)\  ]]; then
    for a in $ARCHES; do linux "$a"; done
fi
if [[ " $FORMATS " =~ \ (setup|msi|zip)\  ]]; then windows; fi

(cd "$OUT" && find . -maxdepth 1 -type f ! -name SHA256SUMS -printf '%f\0' | sort -z | xargs -0 sha256sum > SHA256SUMS)
say "Done"
ls -l "$OUT"
