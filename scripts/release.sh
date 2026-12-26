#!/bin/sh
# Builds the files of a release into target/dist/<version>: a disk image with the app and a zip with the command-line
# tool, both for Apple silicon and Intel, and SHA256SUMS.txt. The version is the one in Cargo.toml.
#
# It publishes nothing. When the files are fine:
#   gh release create v<version> target/dist/<version>/* --title "CleanCraft <version>" --notes-file notes.md
#
# Needs: rustup target add aarch64-apple-darwin x86_64-apple-darwin, and dmgbuild 2.0.0 (pip install dmgbuild==2.0.0),
# whose path DMGBUILD can give.
set -eu
cd "$(dirname "$0")/.."
root=$PWD
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
plist=$(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" apps/cleancraft/macos/Info.plist)
[ "$version" = "$plist" ] || { echo "release.sh: Cargo.toml says $version, Info.plist $plist" >&2; exit 1; }

# As old as LSMinimumSystemVersion.
MACOSX_DEPLOYMENT_TARGET=$(/usr/libexec/PlistBuddy -c "Print :LSMinimumSystemVersion" apps/cleancraft/macos/Info.plist)
export MACOSX_DEPLOYMENT_TARGET
# Messages of a crash name source files. They don't have to tell where those lie on the machine that built it.
RUSTFLAGS="--remap-path-prefix=$root=cleancraft --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=rustup"
export RUSTFLAGS
# A folder of its own: other flags would make the everyday builds start over.
export CARGO_TARGET_DIR="$root/target/release-build"
cargo build --release --locked --target aarch64-apple-darwin --target x86_64-apple-darwin -p cleancraft -p cleancraft-cli

out="$root/target/dist/$version"
work="$CARGO_TARGET_DIR/universal"
rm -rf "$out" "$work"
mkdir -p "$out" "$work"
for binary in cleancraft cleancraft-cli; do
  lipo -create -output "$work/$binary" "$CARGO_TARGET_DIR/aarch64-apple-darwin/release/$binary" \
    "$CARGO_TARGET_DIR/x86_64-apple-darwin/release/$binary"
done

# Always the ad-hoc signature here: a free certificate has the address of its owner's Apple ID in its name.
app=$(CLEANCRAFT_SIGN=- scripts/macos-bundle.sh release "$work/cleancraft" "$version")
codesign --verify --deep --strict "$app"
"${DMGBUILD:-dmgbuild}" -s packaging/macos/dmg/settings.py -D app="$app" "CleanCraft $version" \
  "$out/CleanCraft-$version-macos-universal.dmg" >/dev/null

codesign --force --sign - "$work/cleancraft-cli"
tool="$work/cleancraft-cli-$version-macos-universal"
mkdir "$tool"
cp "$work/cleancraft-cli" README.md ATTRIBUTION.md LICENSE-MIT LICENSE-APACHE "$tool/"
ditto -c -k --keepParent "$tool" "$out/$(basename "$tool").zip"

cd "$out"
shasum -a 256 ./*.dmg ./*.zip | sed 's| \./| |' >SHA256SUMS.txt
cat SHA256SUMS.txt
