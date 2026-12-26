#!/usr/bin/env bash
# Pictures of the window with a demo home: window-pictures.sh <home> <folder for the pictures>
set -euo pipefail
home=$1
out=$2
mkdir -p "$out"
cargo build --locked -p cleancraft
app=target/debug/cleancraft

picture() {
  local name=$1
  shift
  "$app" --home "$home" --screenshot "$out/$name.png" "$@"
  test -s "$out/$name.png"
}

picture start --start-page --lang en
picture start-tr --start-page --lang tr
picture clutter --part 6
picture clutter-list --part 6 --list-page
picture map --part 7
# Not there yet on Linux.
if [ "${OS:-}" = Windows_NT ]; then
  picture cleanup --part 2
  picture cleanup-list --part 2 --list-page
fi
picture settings --settings 1
picture scans --settings 2
