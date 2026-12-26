#!/usr/bin/env bash
# Builds CleanCraft for Linux into target/dist/<version>: an AppImage, a deb and a tar.gz, for the processor it runs on.
# It publishes nothing. The programs run with the C library of this system or a newer one, so use an old one.
#
# Needs: dpkg-deb, mksquashfs, desktop-file-validate, curl.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
id=io.github.byezel93.cleancraft
case $(uname -m) in
x86_64) processor=x64 debian=amd64 image=x86_64 sum=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
aarch64) processor=arm64 debian=arm64 image=aarch64 sum=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
*) echo "package-linux.sh: no package for $(uname -m)" >&2; exit 1 ;;
esac
# Messages of a crash name source files. They don't have to tell where those lie on the machine that built it.
export RUSTFLAGS="--remap-path-prefix=$PWD=cleancraft --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=rustup"
export CARGO_TARGET_DIR="$PWD/target/release-build"
cargo build --release --locked -p cleancraft -p cleancraft-cli
built="$CARGO_TARGET_DIR/release"
out="$PWD/target/dist/$version"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"
desktop-file-validate "packaging/linux/$id.desktop"

folder="$work/CleanCraft-$version"
mkdir "$folder"
install -m 755 "$built/cleancraft" "$built/cleancraft-cli" packaging/linux/install.sh "$folder/"
install -m 644 packaging/linux/{READ-ME.txt,"$id.desktop","$id.png"} LICENSE-MIT LICENSE-APACHE ATTRIBUTION.md "$folder/"
tar -C "$work" --owner=0 --group=0 -czf "$out/CleanCraft-$version-linux-$processor.tar.gz" "$(basename "$folder")"

# The same places in the deb and in the AppImage.
fill() {
  install -Dm 755 -t "$1/usr/bin" "$built/cleancraft" "$built/cleancraft-cli"
  install -Dm 644 -t "$1/usr/share/applications" "packaging/linux/$id.desktop"
  install -Dm 644 -t "$1/usr/share/icons/hicolor/256x256/apps" "packaging/linux/$id.png"
  install -Dm 644 -t "$1/usr/share/doc/cleancraft" LICENSE-MIT LICENSE-APACHE ATTRIBUTION.md
}

deb="$work/deb"
fill "$deb"
mkdir "$deb/DEBIAN"
# The oldest C library that has everything the programs ask for.
libc=$(objdump -T "$built/cleancraft" "$built/cleancraft-cli" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1 | cut -d_ -f2)
cat >"$deb/DEBIAN/control" <<CONTROL
Package: cleancraft
Version: ${version//-/\~}
Architecture: $debian
Maintainer: The CleanCraft contributors <ByEzel93@users.noreply.github.com>
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: libc6 (>= $libc), libgcc-s1, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6
Recommends: mesa-vulkan-drivers, xdg-desktop-portal
Section: utils
Priority: optional
Homepage: https://github.com/ByEzel93/CleanCraft
Description: See what takes up space and clear it safely
 CleanCraft finds caches, logs, double and forgotten files, shows the disk as
 a map and lists what starts at login. What you clean goes to the trash.
CONTROL
dpkg-deb --root-owner-group --build "$deb" "$out/cleancraft_${version//-/\~}_$debian.deb" >/dev/null

app="$work/app"
fill "$app"
cp "$app/usr/share/applications/$id.desktop" "$app/usr/share/icons/hicolor/256x256/apps/$id.png" "$app/"
ln -s "$id.png" "$app/.DirIcon"
ln -s usr/bin/cleancraft "$app/AppRun"
# An AppImage is this small program with the packed folder behind it.
start="$work/runtime"
curl -fsSL -o "$start" "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$image"
echo "$sum  $start" | sha256sum --check --quiet
mksquashfs "$app" "$work/app.squashfs" -root-owned -noappend -quiet -no-progress -comp zstd
target="$out/CleanCraft-$version-linux-$processor.AppImage"
cat "$start" "$work/app.squashfs" >"$target"
chmod +x "$target"
ls -l "$out"
