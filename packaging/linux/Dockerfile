# Build environment for the Linux AppDir (see scripts/package-linux.sh). Debian bookworm
# keeps the glibc floor of the binaries at 2.36 or lower.
FROM rust:1-bookworm
ARG TARGET_ARCH=aarch64
RUN set -eux; \
    libs="libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev libx11-dev"; \
    if [ "$TARGET_ARCH" = "x86_64" ] && [ "$(uname -m)" != "x86_64" ]; then \
        dpkg --add-architecture amd64; \
        apt-get update; \
        apt-get install -y --no-install-recommends pkg-config file crossbuild-essential-amd64 \
            $(for l in $libs; do echo "$l:amd64"; done); \
        rustup target add x86_64-unknown-linux-gnu; \
    else \
        apt-get update; \
        apt-get install -y --no-install-recommends pkg-config file $libs; \
    fi; \
    rm -rf /var/lib/apt/lists/*
