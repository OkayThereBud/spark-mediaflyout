#!/bin/sh
# Makes the packages on Linux. Needs Docker (or Podman with DOCKER=podman).
# See packaging/README.md for the settings.
set -e
cd "$(dirname "$0")/.."
docker=${DOCKER:-docker}
$docker build -t spark-mediaflyout-packaging - < packaging/Dockerfile
mkdir -p dist
$docker run --rm -v "$PWD:/src" -v spark-mediaflyout-cache:/cache \
    -e ARCHES -e FORMATS -e MAINTAINER -e URL spark-mediaflyout-packaging bash packaging/pack.sh
