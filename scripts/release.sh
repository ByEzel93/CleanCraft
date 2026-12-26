#!/bin/sh
# Builds the files of a release into target/dist/<version>: a disk image with the app and a zip with the command-line
# tool, both for Apple silicon and Intel, and SHA256SUMS.txt. The version is the one in Cargo.toml.
#
# It publishes nothing. When the files are fine:
#   gh release create v<version> target/dist/<version>/* --title "CleanCraft <version>" --notes-file notes.md
#
# Needs: rustup target add aarch64-apple-darwin x86_64-apple-darwin, and dmgbuild 2.0.0 (pip install dmgbuild==2.0.0),
# whose path DMGBUILD can give. And the key of scripts/signing-key.sh: installed copies of CleanCraft take no other version.
set -eu
cd "$(dirname "$0")/.."
root=$PWD
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
plist=$(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" apps/cleancraft/macos/Info.plist)
[ "$version" = "$plist" ] || { echo "release.sh: Cargo.toml says $version, Info.plist $plist" >&2; exit 1; }

# The key, in a keychain that is only there while this runs.
key="${CLEANCRAFT_KEY:-$HOME/.cleancraft-release}"
[ -f "$key/signing.p12" ] || { echo "release.sh: there is no key in $key (see scripts/signing-key.sh)" >&2; exit 1; }
signer=$(cat crates/engine/assets/signer.txt)
vault=$(mktemp -d)
CLEANCRAFT_KEYCHAIN="$vault/release.keychain-db"
trap 'security delete-keychain "$CLEANCRAFT_KEYCHAIN" 2>/dev/null; rm -rf "$vault"' EXIT
secret=$(cat "$key/password")
security create-keychain -p "$secret" "$CLEANCRAFT_KEYCHAIN"
# It stays open, however long the build takes.
security set-keychain-settings "$CLEANCRAFT_KEYCHAIN"
security import "$key/signing.p12" -k "$CLEANCRAFT_KEYCHAIN" -P "$secret" -T /usr/bin/codesign >/dev/null
security set-key-partition-list -S apple-tool:,apple: -s -k "$secret" "$CLEANCRAFT_KEYCHAIN" >/dev/null
security find-certificate -Z -c CleanCraft "$CLEANCRAFT_KEYCHAIN" | grep -qi "SHA-1 hash: $signer" || {
  echo "release.sh: the key in $key isn't the one in crates/engine/assets/signer.txt" >&2; exit 1; }
export CLEANCRAFT_KEYCHAIN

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

# Never with a free certificate of Apple: it has the address of its owner's Apple ID in its name.
app=$(CLEANCRAFT_SIGN=$signer scripts/macos-bundle.sh release "$work/cleancraft" "$version")
# What an installed CleanCraft asks for too.
codesign --verify --deep --strict -R "=identifier \"io.github.byezel93.cleancraft\" and certificate leaf = H\"$signer\"" "$app"
"${DMGBUILD:-dmgbuild}" -s packaging/macos/dmg/settings.py -D app="$app" "CleanCraft $version" \
  "$out/CleanCraft-$version-macos-universal.dmg" >/dev/null

codesign --force --sign "$signer" --keychain "$CLEANCRAFT_KEYCHAIN" "$work/cleancraft-cli"
tool="$work/cleancraft-cli-$version-macos-universal"
mkdir "$tool"
cp "$work/cleancraft-cli" README.md ATTRIBUTION.md LICENSE-MIT LICENSE-APACHE "$tool/"
ditto -c -k --keepParent "$tool" "$out/$(basename "$tool").zip"

cd "$out"
shasum -a 256 ./*.dmg ./*.zip | sed 's| \./| |' >SHA256SUMS.txt
cat SHA256SUMS.txt
