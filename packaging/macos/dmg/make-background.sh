#!/bin/sh
# Draws background.tiff (660x400, and twice that for Retina screens) from background.html with an installed Chrome
# (macOS). It uses a profile of its own.
set -eu
cd "$(dirname "$0")"
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
for scale in 1 2; do
  "${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}" --headless=new --user-data-dir="$folder/profile$scale" \
    --allow-file-access-from-files --hide-scrollbars --force-device-scale-factor=$scale --window-size=660,400 \
    --screenshot="$folder/$scale.png" "file://$PWD/background.html"
  # Finder takes the size in points from the resolution.
  sips -s format tiff -s formatOptions lzw -s dpiWidth $((72 * scale)) -s dpiHeight $((72 * scale)) "$folder/$scale.png" \
    --out "$folder/$scale.tiff" >/dev/null
done
# -cathidpicheck would set both to 72 dpi, and Finder tells them apart by that.
tiffutil -cat "$folder/1.tiff" "$folder/2.tiff" -out background.tiff
