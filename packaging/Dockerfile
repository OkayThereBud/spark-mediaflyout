# Everything needed to build the Linux program and to pack for every system.
FROM rust:1-trixie

RUN apt-get update && apt-get install -y --no-install-recommends \
        appstream desktop-file-utils file flatpak msitools nsis nsis-common python3 python3-pip snapd \
        squashfs-tools wixl zip zstd \
    && rm -rf /var/lib/apt/lists/*

# Links against an old glibc, or musl, for either processor.
RUN pip install --break-system-packages --no-cache-dir ziglang==0.17.1 cargo-zigbuild==0.25.0 \
    && rustup target add x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu \
        x86_64-unknown-linux-musl aarch64-unknown-linux-musl

# Writes deb, rpm, apk and Arch packages.
ADD --checksum=sha256:2afaa5ffb5e3493402e31e7c67a5a1fb42133e3f66fc315ca0051934125561c7 \
    https://github.com/goreleaser/nfpm/releases/download/v2.49.0/nfpm_2.49.0_Linux_x86_64.tar.gz /tmp/nfpm.tgz
RUN tar -xzf /tmp/nfpm.tgz -C /usr/local/bin nfpm && rm /tmp/nfpm.tgz

# The part of an AppImage that mounts and starts it. Needs no FUSE library.
ADD --checksum=sha256:2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d \
    https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 /opt/appimage/runtime-x86_64
ADD --checksum=sha256:00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 \
    https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-aarch64 /opt/appimage/runtime-aarch64

ENV CARGO_TARGET_DIR=/cache/target CARGO_HOME=/cache/cargo
WORKDIR /src
