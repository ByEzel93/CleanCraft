#!/bin/sh
# Makes the certificate that releases are signed with. Run it once.
#
# It is one of our own, so macOS still asks before opening CleanCraft for the first time. But it stays the same from
# version to version: CleanCraft only lets an app signed with it take its place (crates/engine/src/renewal.rs), and macOS
# knows the new version again, so Full Disk Access stays.
#
# The key and its password lie in ~/.cleancraft-release, which only you can open. Keep a copy of that folder in a safe
# place and never put it on GitHub. Without it, CleanCraft can't update itself any more on the Macs where it is installed.
#
# Needs OpenSSL 3 or later (brew install openssl); OPENSSL can give its path.
set -eu
cd "$(dirname "$0")/.."
folder="${CLEANCRAFT_KEY:-$HOME/.cleancraft-release}"
openssl="${OPENSSL:-/opt/homebrew/bin/openssl}"
[ ! -e "$folder/signing.p12" ] || { echo "signing-key.sh: there is a key in $folder already. It is left as it is." >&2; exit 1; }

umask 077
mkdir -p "$folder"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cat >"$work/about" <<'ABOUT'
[req]
distinguished_name = name
x509_extensions = use
prompt = no
[name]
CN = CleanCraft
[use]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
ABOUT
"$openssl" req -x509 -newkey rsa:3072 -sha256 -days 9125 -nodes -config "$work/about" -keyout "$work/key" -out "$work/certificate" 2>/dev/null
"$openssl" rand -hex 24 >"$folder/password"
# The keychain only reads the old kind of this file.
"$openssl" pkcs12 -export -legacy -inkey "$work/key" -in "$work/certificate" -name CleanCraft -passout "file:$folder/password" -out "$folder/signing.p12"
"$openssl" x509 -in "$work/certificate" -outform DER | shasum -a 1 | cut -d' ' -f1 >crates/engine/assets/signer.txt
echo "The key is in $folder. Keep a copy of that folder in a safe place."
echo "crates/engine/assets/signer.txt names its certificate: commit that file."
