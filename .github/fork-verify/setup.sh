#!/usr/bin/env bash
# Prepares a GitHub-hosted Ubuntu runner for a PhotoCraft build: disk space, the system libraries
# upstream's gate installs, and the Rust release pinned in rust-toolchain.toml.
set -euo pipefail

# A debug build of the engine and its tests needs more room than the image leaves free.
sudo rm -rf /usr/local/lib/android /usr/share/dotnet /opt/ghc /usr/local/.ghcup /opt/hostedtoolcache/CodeQL
df -h / | tail -1

sudo apt-get update -q
sudo apt-get install -y -q --no-install-recommends \
  libxkbcommon-dev libwayland-dev libx11-dev libxrandr-dev libxi-dev libgl1-mesa-dev \
  libgtk-3-dev mesa-vulkan-drivers libvulkan1

channel=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)
rustup toolchain install "$channel" --profile minimal --component clippy --component rustfmt --target wasm32-unknown-unknown
rustc -vV
cargo -V
