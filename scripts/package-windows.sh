#!/usr/bin/env bash
# Builds CleanCraft for Windows into target/dist/<version>: a zip to unpack anywhere. Run it on Windows, in Git's bash.
# It publishes nothing.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
root=$(cygpath -w "$PWD")
# With the C library inside, nobody has to install Microsoft's. And messages of a crash don't have to tell where the
# source files lie on the machine that built it.
export RUSTFLAGS="-C target-feature=+crt-static --remap-path-prefix=$root=cleancraft --remap-path-prefix=$(cygpath -w "${CARGO_HOME:-$USERPROFILE/.cargo}")=cargo --remap-path-prefix=$(cygpath -w "${RUSTUP_HOME:-$USERPROFILE/.rustup}")=rustup"
export CARGO_TARGET_DIR="$root\\target\\release-build"
cargo build --release --locked -p cleancraft -p cleancraft-cli
built=target/release-build/release
name="CleanCraft-$version-windows-x64"
out="target/dist/$version"
rm -rf "target/$name"
mkdir -p "$out" "target/$name"
cp "$built/cleancraft.exe" "target/$name/CleanCraft.exe"
cp "$built/cleancraft-cli.exe" packaging/windows/READ-ME.txt LICENSE-MIT LICENSE-APACHE ATTRIBUTION.md "target/$name/"
rm -f "$out/$name.zip"
# The older PowerShell writes paths into the zip that only Windows understands.
pwsh -NoProfile -Command "Compress-Archive -Path 'target/$name' -DestinationPath '$out/$name.zip'"
rm -rf "target/$name"
ls -l "$out"
