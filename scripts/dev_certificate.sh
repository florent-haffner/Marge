#!/bin/sh
# Create the self-signed certificate `make install` and `make run` sign Relief
# with on macOS. An ad hoc signature changes with every build, and macOS then
# forgets the permissions granted (Full Disk Access, Automation); with this
# one they stay. It is only good for this computer: never for a release.
#
#   scripts/dev_certificate.sh NAME
#
# The key goes to the login keychain, not extractable, usable by codesign.
# Nothing is marked as trusted. If macOS asks for the keychain password at the
# first signature, choose « Toujours autoriser ».
set -eu
umask 077

name=$1
keychain=$(security login-keychain | sed 's/^ *"//; s/"$//')

if security find-certificate -c "$name" "$keychain" >/dev/null 2>&1; then
  echo "« $name » existe déjà dans le trousseau"
  exit 0
fi

dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT INT TERM
cat >"$dir/cert.cnf" <<CNF
[req]
distinguished_name = dn
x509_extensions = ext
prompt = no
[dn]
CN = $name
[ext]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
CNF
# The system's own openssl: its PKCS#12 format is the one the keychain reads.
/usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -sha256 -days 3650 \
  -config "$dir/cert.cnf" -keyout "$dir/key.pem" -out "$dir/cert.pem" 2>/dev/null
# Only protects the file until it is imported, right below.
/usr/bin/openssl rand -hex 20 >"$dir/pass"
/usr/bin/openssl pkcs12 -export -inkey "$dir/key.pem" -in "$dir/cert.pem" \
  -name "$name" -out "$dir/id.p12" -passout "file:$dir/pass"
security import "$dir/id.p12" -k "$keychain" -f pkcs12 -P "$(cat "$dir/pass")" \
  -x -T /usr/bin/codesign >/dev/null
echo "« $name » créé dans le trousseau : réaccordez une dernière fois les autorisations de Relief"
