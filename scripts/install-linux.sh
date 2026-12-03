#!/bin/sh
# Installs (or updates) Marge for the current user on Linux, in one command:
#
#   curl -fsSL https://raw.githubusercontent.com/florent-haffner/Relief/master/scripts/install-linux.sh | sh
#
# - takes the most recent release that already has the file for this
#   processor (x86_64 or aarch64): a release just published is still being
#   built for a few minutes, the previous one is installed meanwhile (Marge
#   then offers the newer one itself);
# - downloads the .tar.gz and its .sha256, and stops unless they match;
# - puts the binary in ~/.local/bin/Marge, with a menu entry
#   (~/.local/share/applications/marge.desktop) and its icon: Marge then
#   shows in the applications menu and can be pinned. Run again to update; the
#   in-app updater replaces the same binary.
#
# Nothing needs root. GTK 3 must be present (it is on GNOME, KDE, Xfce…).
# MARGE_VERSION=0.2.1 installs that version instead of the latest.
set -eu

REPO=florent-haffner/Relief
BIN_DIR=$HOME/.local/bin
SHARE=${XDG_DATA_HOME:-$HOME/.local/share}

say() { printf '%s\n' "$*"; }
fail() {
  printf 'Marge : %s\n' "$*" >&2
  exit 1
}
need() { command -v "$1" >/dev/null 2>&1 || fail "la commande « $1 » est nécessaire"; }

[ "$(uname -s)" = Linux ] || fail "ce script est pour Linux (macOS : le .dmg, Windows : le .zip)"
need curl
need tar
need sha256sum

case $(uname -m) in
  x86_64 | amd64) arch=x86_64 ;;
  aarch64 | arm64) arch=aarch64 ;;
  *) fail "processeur $(uname -m) non pris en charge (x86_64 ou aarch64)" ;;
esac

# Is the archive for this processor published (built) for `$1`?
published() {
  curl -fsIL -o /dev/null \
    "https://github.com/$REPO/releases/download/v$1/Marge-$1-$arch-unknown-linux-gnu.tar.gz.sha256"
}

# Final releases, newest first (the API lists them by date; pre-releases and
# tags that are not x.y.z are skipped).
versions() {
  curl -fsSL "https://api.github.com/repos/$REPO/releases?per_page=10" 2>/dev/null |
    tr ',' '\n' | sed -n 's/^ *"tag_name": *"v\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)"$/\1/p'
}

version=${MARGE_VERSION:-}
if [ -z "$version" ]; then
  candidates=$(versions)
  if [ -z "$candidates" ]; then
    # API quota exhausted or unreachable: where …/releases/latest redirects.
    url=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$REPO/releases/latest") ||
      fail "GitHub injoignable"
    candidates=${url##*/v}
  fi
  latest=$(printf '%s\n' "$candidates" | head -n 1)
  for v in $candidates; do
    if published "$v"; then
      version=$v
      break
    fi
  done
  [ -n "$version" ] || fail "aucune version publiée pour $arch"
  [ "$version" = "$latest" ] ||
    say "Marge $latest est encore en préparation : installation de $version (Marge proposera $latest ensuite)."
fi
case $version in
  [0-9]*.[0-9]*.[0-9]*) ;;
  *) fail "version introuvable ($version)" ;;
esac

name=Marge-$version-$arch-unknown-linux-gnu
base=https://github.com/$REPO/releases/download/v$version
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

say "Marge $version ($arch) : téléchargement…"
curl -fsSL -o "$tmp/$name.tar.gz" "$base/$name.tar.gz" || fail "téléchargement impossible : $base/$name.tar.gz"
curl -fsSL -o "$tmp/$name.tar.gz.sha256" "$base/$name.tar.gz.sha256" || fail "empreinte introuvable"
expected=$(cut -d' ' -f1 <"$tmp/$name.tar.gz.sha256")
actual=$(sha256sum "$tmp/$name.tar.gz" | cut -d' ' -f1)
[ -n "$expected" ] && [ "$expected" = "$actual" ] || fail "le fichier ne correspond pas à son empreinte SHA-256"
say "Empreinte SHA-256 vérifiée."

tar -xzf "$tmp/$name.tar.gz" -C "$tmp"
[ -f "$tmp/$name/Marge" ] || fail "binaire absent de l'archive"

# A running Marge keeps its old file; ask it to quit so the menu opens the new one.
if command -v pkill >/dev/null 2>&1 && pkill -x Marge 2>/dev/null; then
  say "Marge ouverte : fermée pour la mise à jour."
  sleep 1
fi

mkdir -p "$BIN_DIR" "$SHARE/applications" "$SHARE/icons/hicolor/256x256/apps"
# Next to the old one, then renamed over it: never a half-written binary.
install -m 755 "$tmp/$name/Marge" "$BIN_DIR/Marge.new"
mv -f "$BIN_DIR/Marge.new" "$BIN_DIR/Marge"

curl -fsSL -o "$SHARE/icons/hicolor/256x256/apps/marge.png" \
  "https://raw.githubusercontent.com/$REPO/v$version/packaging/linux/marge.png" ||
  say "(icône non téléchargée : le menu affichera une icône générique)"
cat >"$SHARE/applications/marge.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Marge
GenericName=Disk Usage Analyzer
GenericName[fr]=Analyseur d'espace disque
Comment=See where your disk space goes and free it safely
Comment[fr]=Voir où passe l'espace disque et le libérer sans risque
Exec=$BIN_DIR/Marge %f
Icon=marge
Terminal=false
Categories=Utility;System;Filesystem;
Keywords=disk;space;usage;cleanup;storage;
StartupWMClass=marge
EOF
# Leftovers of the former names.
for old in Strata Relief; do
  low=$(printf %s "$old" | tr '[:upper:]' '[:lower:]')
  rm -f "$BIN_DIR/$old" "$SHARE/applications/$low.desktop" "$SHARE/icons/hicolor/256x256/apps/$low.png"
done
update-desktop-database "$SHARE/applications" >/dev/null 2>&1 || true
gtk-update-icon-cache -q "$SHARE/icons/hicolor" >/dev/null 2>&1 || true

say "Marge $version installée : $BIN_DIR/Marge"
if ! ldconfig -p 2>/dev/null | grep -q 'libgtk-3\.so'; then
  say "Attention : GTK 3 semble absent (Debian/Ubuntu : sudo apt install libgtk-3-0)."
fi
case ":$PATH:" in
  *":$BIN_DIR:"*) say "Lancez-le depuis le menu des applications, ou avec : Marge" ;;
  *) say "Lancez-le depuis le menu des applications ($BIN_DIR n'est pas dans le PATH)." ;;
esac
