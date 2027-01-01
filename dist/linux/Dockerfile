# The tools for a release build. Pinned like the engine, see engine/pin.toml.
FROM docker.io/library/fedora:43@sha256:f01112b9a1f1d0504ad962d9adfa401425033f8ab067e0a821904ebdde5b8ca5
RUN dnf install -y --setopt=install_weak_deps=False \
        appstream binutils ca-certificates clang cmake curl desktop-file-utils dpkg \
        findutils gcc-c++ git jq libdrm-devel libstdc++-devel lld ninja-build openssl openssl-devel \
        patchelf rpm-build tar vulkan-headers vulkan-loader-devel zstd \
    && dnf clean all
ARG RUST
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/cargo PATH=/opt/rust/bin:/usr/bin
RUN curl --proto '=https' -sSf https://sh.rustup.rs \
        | CARGO_HOME=/opt/rust sh -s -- -y --profile minimal --default-toolchain "$RUST" \
    && chmod -R a+rX /opt/rust /opt/rustup
