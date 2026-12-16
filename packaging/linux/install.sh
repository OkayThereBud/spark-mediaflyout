#!/bin/sh
# Installs for the current user only. Needs no root.
#   sh install.sh [path to the built program]
#   sh install.sh --uninstall     settings stay in ~/.config/spark-mediaflyout
set -e
here=$(cd "$(dirname "$0")" && pwd)
id=app.spark.MediaFlyout
data=${XDG_DATA_HOME:-$HOME/.local/share}
bin=$HOME/.local/bin
icon=$data/icons/hicolor/256x256/apps/$id.png

if [ "$1" = --uninstall ]; then
    [ ! -x "$bin/spark-mediaflyout" ] || "$bin/spark-mediaflyout" quit || true
    rm -f "$bin/spark-mediaflyout" "$icon" "$data/applications/$id.desktop" \
        "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/$id.desktop"
    echo "Removed"
    exit 0
fi

if [ -x "$here/bin/spark-mediaflyout" ]; then # unpacked from the tar file
    program=$here/bin/spark-mediaflyout
    menu=$here/share/applications/$id.desktop
    image=$here/share/icons/hicolor/256x256/apps/$id.png
else
    program=$here/../../target/release/spark-mediaflyout
    menu=$here/$id.desktop
    image=$here/$id.png
fi
program=${1:-$program}
[ -x "$program" ] || { echo "No program at $program. Run: cargo build --release" >&2; exit 1; }
install -Dm755 "$program" "$bin/spark-mediaflyout"
install -Dm644 "$image" "$icon"
mkdir -p "$data/applications"
# The menu does not always have ~/.local/bin in its PATH, so write it out.
sed "s|^Exec=spark-mediaflyout|Exec=\"$bin/spark-mediaflyout\"|" "$menu" > "$data/applications/$id.desktop"
echo "Installed $bin/spark-mediaflyout"
