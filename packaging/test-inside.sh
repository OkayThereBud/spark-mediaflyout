#!/bin/sh
# One test of packaging/test.sh, inside the container.
set -ex
D=/src/dist
run=spark-mediaflyout
remove=

# Only what the test itself needs, and a software graphics driver. The libraries
# of the program have to come from the package's own list.
case $NAME in
*debian*|*ubuntu*)
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    if [ "$FORMAT" = deb ]; then
        apt-get install -y -qq --no-install-recommends "$D"/*_amd64.deb
        remove="apt-get remove -y spark-mediaflyout"
    elif [ "$FORMAT" = flatpak ]; then
        apt-get install -y -qq --no-install-recommends flatpak ca-certificates
    else # these two bring no list, so take what a desktop has
        apt-get install -y -qq --no-install-recommends libxkbcommon-x11-0 libx11-xcb1 libxcursor1 libxi6 libegl1 fuse3
    fi
    apt-get install -y -qq --no-install-recommends xvfb dbus xdotool imagemagick mesa-vulkan-drivers libvulkan1 xkb-data ;;
*fedora*)
    dnf install -y -q --setopt=install_weak_deps=False "$D"/*.x86_64.rpm
    dnf install -y -q xorg-x11-server-Xvfb dbus-daemon xdotool ImageMagick mesa-vulkan-drivers vulkan-loader
    remove="dnf remove -y -q spark-mediaflyout" ;;
*opensuse*)
    zypper -n -q install --no-recommends --allow-unsigned-rpm "$D"/*.x86_64.rpm
    zypper -n -q install --no-recommends xorg-x11-server-Xvfb dbus-1-daemon xdotool ImageMagick Mesa-vulkan-device-select libvulkan_lvp libvulkan1
    remove="zypper -n -q remove spark-mediaflyout" ;;
*arch*)
    pacman -Syu --noconfirm --noprogressbar >/dev/null
    pacman -U --noconfirm --noprogressbar "$D"/*-x86_64.pkg.tar.zst
    pacman -S --noconfirm --noprogressbar xorg-server-xvfb dbus xdotool imagemagick vulkan-swrast
    remove="pacman -R --noconfirm spark-mediaflyout" ;;
*alpine*)
    apk add -q --allow-untrusted "$D"/*_x86_64.apk
    apk add -q xvfb dbus xdotool imagemagick mesa-vulkan-swrast xkeyboard-config
    remove="apk del -q spark-mediaflyout" ;;
esac

case $FORMAT in
tar)
    tar -xzf "$D"/*-linux-x86_64.tar.gz -C /opt
    sh /opt/spark-mediaflyout-*/install.sh
    run=$HOME/.local/bin/spark-mediaflyout
    remove="sh $(echo /opt/spark-mediaflyout-*/install.sh) --uninstall" ;;
appimage)
    cp "$D"/*-x86_64.AppImage /opt/flyout.AppImage
    run=/opt/flyout.AppImage ;;
flatpak)
    mkdir -p /run/dbus && dbus-daemon --system --fork
    flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
    flatpak install -y --noninteractive --reinstall "$D"/*-x86_64.flatpak
    run="flatpak run app.spark.MediaFlyout"
    remove="flatpak uninstall -y --noninteractive app.spark.MediaFlyout" ;;
esac

export XDG_RUNTIME_DIR=/tmp/run DISPLAY=:7
mkdir -p -m 700 $XDG_RUNTIME_DIR
Xvfb :7 -screen 0 1000x800x24 -nolisten tcp >/dev/null 2>&1 &
DBUS_SESSION_BUS_ADDRESS=$(dbus-daemon --session --fork --print-address)
export DBUS_SESSION_BUS_ADDRESS
sleep 2

$run --version
$run >/tmp/app.log 2>&1 &
app=$!
shown=
for _ in $(seq 60); do
    sleep 1
    if xdotool search --onlyvisible --class app.spark.MediaFlyout; then shown=1; break; fi
    kill -0 $app 2>/dev/null || break
done
sleep 4
cat /tmp/app.log
import -window root "/out/$NAME.png" || magick import -window root "/out/$NAME.png"
[ -n "$shown" ]

# Turning it on in the settings file is the same as in the window.
conf=$HOME/.config/spark-mediaflyout
[ "$FORMAT" = flatpak ] && conf=$HOME/.var/app/app.spark.MediaFlyout/config/spark-mediaflyout
mkdir -p "$conf"
printf '[general]\nstart_with_system = true\n' > "$conf/config.toml"
sleep 3
cat "$HOME/.config/autostart/app.spark.MediaFlyout.desktop" || true

# A second start has to find the first one.
$run quit
for _ in $(seq 20); do kill -0 $app 2>/dev/null || break; sleep 0.5; done
if kill -0 $app 2>/dev/null; then echo "it did not quit"; exit 1; fi

if [ -n "$remove" ]; then
    $remove
    if [ "$FORMAT" != flatpak ]; then
        if [ -n "$(find / -xdev -path /proc -prune -o \( -iname '*spark-mediaflyout*' -o -iname 'app.spark.MediaFlyout*' \) -print 2>/dev/null \
            | grep -vE '^/(src|out|opt|tmp|var/(log|cache))|/\.config/')" ]; then
            echo "files were left behind"; exit 1
        fi
    fi
fi
echo PASSED
