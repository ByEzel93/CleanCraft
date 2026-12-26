#!/bin/bash
# Makes the pictures and the icons for every system from cleancraft.svg with VectorCraft's command-line tool (macOS only).
set -eu
cd "$(dirname "$0")"
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
draw() { "${VECTORCRAFT_CLI:-/Applications/VectorCraft.app/Contents/MacOS/vectorcraft-cli}" convert cleancraft.svg "$2" --width "$1" >/dev/null; }

mkdir -p macos "$folder/cleancraft.iconset"
draw 1024 "$PWD/cleancraft-1024.png"
# On Apple's grid an icon fills 824 of 1024 points.
draw 824 "$folder/tile.png"
sips --padToHeightWidth 1024 1024 "$folder/tile.png" --out macos/cleancraft-mac-1024.png >/dev/null
sips --resampleHeightWidth 512 512 macos/cleancraft-mac-1024.png --out macos/cleancraft-mac-512.png >/dev/null
# The About window shows the tile itself, at most twice as large as the 112 points it takes there.
sips --resampleHeightWidth 224 224 cleancraft-1024.png --out ../../crates/ui-egui/assets/icon.png >/dev/null
for size in 16 32 128 256 512; do
  sips --resampleHeightWidth $size $size macos/cleancraft-mac-1024.png --out "$folder/cleancraft.iconset/icon_${size}x$size.png" >/dev/null
  sips --resampleHeightWidth $((size * 2)) $((size * 2)) macos/cleancraft-mac-1024.png --out "$folder/cleancraft.iconset/icon_${size}x$size@2x.png" >/dev/null
done
iconutil --convert icns --output cleancraft.icns "$folder/cleancraft.iconset"

# Windows and Linux show the tile itself.
for size in 16 24 32 48 64 128 256; do
  sips --resampleHeightWidth $size $size cleancraft-1024.png --out "$folder/$size.png" >/dev/null
done
python3 ico.py ../../packaging/windows/cleancraft.ico "$folder"/{16,24,32,48,64,128,256}.png
cp "$folder/256.png" ../../packaging/linux/io.github.byezel93.cleancraft.png
