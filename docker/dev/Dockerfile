# Dev and build image for the plugin: Ubuntu + Mosquitto headers + Rust.
ARG UBUNTU=24.04
FROM ubuntu:${UBUNTU}

ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update \
  && apt-get install -y --no-install-recommends \
    mosquitto mosquitto-clients mosquitto-dev libmosquitto-dev \
    build-essential clang libclang-dev pkg-config \
    curl ca-certificates binutils gdb file less procps \
  && rm -rf /var/lib/apt/lists/*

RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --component clippy,rustfmt
ENV PATH=/root/.cargo/bin:$PATH

# Keep Linux build output apart from the host's target/.
ENV CARGO_TARGET_DIR=/work/target/linux
WORKDIR /work
