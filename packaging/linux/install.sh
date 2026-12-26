#!/bin/sh
# Puts CleanCraft into the menu of the desktop, only for this person. With --remove it goes away again.
set -eu
cd "$(dirname "$0")"
name=io.github.byezel93.cleancraft
data="${XDG_DATA_HOME:-$HOME/.local/share}"
programs="$HOME/.local/bin"
if [ "${1:-}" = --remove ]; then
  rm -f "$programs/cleancraft" "$programs/cleancraft-cli" "$data/applications/$name.desktop" "$data/icons/hicolor/256x256/apps/$name.png"
  echo "CleanCraft is out of the menu. Its settings are still there."
  exit
fi
mkdir -p "$programs" "$data/applications" "$data/icons/hicolor/256x256/apps"
install -m 755 cleancraft cleancraft-cli "$programs/"
install -m 644 "$name.png" "$data/icons/hicolor/256x256/apps/"
# The menu doesn't always look into ~/.local/bin.
sed "s|^Exec=.*|Exec=\"$programs/cleancraft\"|" "$name.desktop" >"$data/applications/$name.desktop"
echo "CleanCraft is in the menu now."
