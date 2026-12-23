# Builds Southstar for the OSS Scanner: the debug build, which has debug info, integer overflow checks and debug assertions.
FROM ubuntu:26.04
ENV DEBIAN_FRONTEND=noninteractive \
    LANG=C.UTF-8 \
    CARGO_INCREMENTAL=0 \
    PATH=/root/.cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
RUN apt-get update && apt-get install -y --no-install-recommends \
      ca-certificates curl git python3 file gdb ripgrep \
      build-essential pkg-config \
      libgtk-4-dev libepoxy-dev libssl-dev zlib1g-dev libbrotli-dev libzstd-dev \
      libuchardet-dev libsqlite3-dev \
      libharfbuzz-dev libfontconfig-dev libfreetype-dev \
      libwebp-dev libavif-dev libsdl3-dev libseccomp-dev \
      libavformat-dev libavcodec-dev libavutil-dev libswscale-dev libswresample-dev \
      fonts-dejavu-core fontconfig \
    && rm -rf /var/lib/apt/lists/*

COPY . /src
WORKDIR /src
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
      | sh -s -- -y --profile minimal --default-toolchain none \
    && rustup toolchain install

RUN cargo fetch --locked && cargo xtask build --debug

ENV NS_ALLOW_ROOT=1 \
    NS_BIN=/src/target/debug/southstar
RUN ./target/debug/southstar --headless --dump=text about:start | head -5; \
    bash scripts/dev.sh smoke || echo "WARNING: the smoke run reported failures"
