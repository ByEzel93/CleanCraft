#!/bin/sh
# Wraps a built desktop binary in CleanCraft.app. Only an app may show notifications, ask to talk to a browser, and
# start in the menu bar at login.
#
# Usage: scripts/macos-bundle.sh [debug|release] [binary] [version]
#   With only a profile, wraps target/<profile>/cleancraft into target/<profile>/CleanCraft.app.
#   With a binary (for example a universal one made with lipo), the bundle goes beside it.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
profile=${1:-debug}
bin=${2:-"$root/target/$profile/cleancraft"}
version=${3:-}
app="$(dirname "$bin")/CleanCraft.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$root/apps/cleancraft/macos/Info.plist" "$app/Contents/Info.plist"
cp -R "$root/apps/cleancraft/macos/tr.lproj" "$app/Contents/Resources/"
cp "$root/assets/app-icon/cleancraft.icns" "$app/Contents/Resources/cleancraft.icns"
cp "$root/ATTRIBUTION.md" "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$app/Contents/Resources/"
cp "$bin" "$app/Contents/MacOS/cleancraft"
if [ -n "$version" ]; then
  /usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $version" -c "Set :CFBundleVersion $version" "$app/Contents/Info.plist"
fi
# Apple silicon runs only signed code, and the bundle's resources join the signature. With a certificate macOS knows the
# app again after each build, and rights like Full Disk Access stay. The free one that Xcode makes for any Apple ID will
# do, so it is taken from the keychain when there is one. Its name says the address of that Apple ID, so a build for
# others needs another one: scripts/release.sh takes our own. Else the signature is an ad-hoc one: it works, but macOS takes
# each build for another app. CLEANCRAFT_SIGN names another certificate, or "-" for the ad-hoc signature, and
# CLEANCRAFT_KEYCHAIN the keychain it is in.
sign=${CLEANCRAFT_SIGN:-$(security find-identity -v -p codesigning | awk '/"Apple Development: /{print $2; exit}')}
codesign --force --sign "${sign:--}" ${CLEANCRAFT_KEYCHAIN:+--keychain "$CLEANCRAFT_KEYCHAIN"} "$app" >/dev/null || { echo "macos-bundle.sh: codesign failed for $app" >&2; exit 1; }
echo "$app"
