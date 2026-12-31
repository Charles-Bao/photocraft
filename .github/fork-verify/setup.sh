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

# The optional build inputs upstream's gate builds its tests with, at the same pins
# (.github/workflows/ci.yml craft-fonts-ref, craft-i18n.rev): without craft-fonts the Japanese
# font tests skip themselves, and a few engine tests that name those fonts fail.
fetch_pinned() { # <repository> <commit> <directory>
  git init -q "$3"
  git -C "$3" fetch -q --depth 1 "https://github.com/$1" "$2"
  git -C "$3" checkout -q FETCH_HEAD
  echo "$1 at $(git -C "$3" rev-parse HEAD)"
}
fetch_pinned storytold/craft-fonts "$(tr -d '[:space:]' < .github/fork-verify/craft-fonts.rev)" "$RUNNER_TEMP/craft-fonts"
fetch_pinned storytold/craft-i18n "$(tr -d '[:space:]' < craft-i18n.rev)" "$RUNNER_TEMP/craft-i18n"
{
  echo "CRAFT_FONTS_DIR=$RUNNER_TEMP/craft-fonts"
  echo "CRAFT_FONTS_REQUIRED=1"
  echo "CRAFT_I18N_DIR=$RUNNER_TEMP/craft-i18n"
  echo "CRAFT_I18N_REQUIRED=1"
} >> "$GITHUB_ENV"
