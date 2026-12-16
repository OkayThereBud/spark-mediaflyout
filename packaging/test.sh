#!/bin/sh
# Tries the x86_64 Linux packages in dist on clean systems: installs each with
# the system's own tool, opens the flyout on a virtual screen, quits it and
# removes the package again. Pictures go to dist/test. Needs Docker.
#   sh packaging/test.sh [deb rpm arch apk tar appimage flatpak]
cd "$(dirname "$0")/.." || exit 1
docker=${DOCKER:-docker}
# Git Bash would turn the paths of the container into Windows ones.
export MSYS_NO_PATHCONV=1
here=$(pwd -W 2>/dev/null || pwd)
mkdir -p dist/test
failed=

try() { # format, image, options
    name=$(echo "$1-$2" | tr '/:' '--')
    # shellcheck disable=SC2086 # options are separate words
    if $docker run --rm $3 -v "$here:/src:ro" -v "$here/dist/test:/out" -e FORMAT="$1" -e NAME="$name" "$2" \
        sh /src/packaging/test-inside.sh > "dist/test/$name.log" 2>&1
    then echo "ok      $1 on $2"
    else echo "FAILED  $1 on $2, see dist/test/$name.log"; failed=1
    fi
}

for f in ${*:-deb rpm arch apk tar appimage flatpak}; do
    case $f in
    deb) try deb debian:12; try deb debian:13; try deb ubuntu:22.04; try deb ubuntu:24.04 ;;
    rpm) try rpm fedora:latest; try rpm opensuse/tumbleweed ;;
    arch) try arch archlinux:latest ;;
    apk) try apk alpine:latest ;;
    tar) try tar debian:13 ;;
    # It mounts itself, which a container may not do by default.
    appimage) try appimage debian:13 "--device /dev/fuse --cap-add SYS_ADMIN --security-opt apparmor=unconfined" ;;
    flatpak) try flatpak debian:13 "--privileged -v spark-mediaflyout-flatpak:/var/lib/flatpak" ;;
    *) echo "unknown format $f"; exit 2 ;;
    esac
done
[ -z "$failed" ]
