#!/bin/sh
# Draws ../banner.png from banner.html with an installed Chrome (macOS). It uses a profile of its own.
set -eu
cd "$(dirname "$0")"
profile=$(mktemp -d)
trap 'rm -rf "$profile"' EXIT
"${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}" --headless=new --user-data-dir="$profile" \
  --allow-file-access-from-files --hide-scrollbars --force-device-scale-factor=1.5 \
  --default-background-color=00000000 --window-size=1280,480 \
  --screenshot="$PWD/../banner.png" "file://$PWD/banner.html"
