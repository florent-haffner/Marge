#!/bin/sh
# Put a fresh build in place of the installed Relief, so there is only ever one
# application: same place, same identifier, same Dock / launcher entry.
#
#   scripts/install_app.sh BUNDLE_OR_BINARY [--foreground] [FOLDER]
#
# macOS: BUNDLE is a built Relief.app. A running Relief is asked to quit (it
#   stops a video batch cleanly; the batch resumes at next launch), then the
#   bundle replaces the *content* of /Applications/Relief.app (the folder
#   itself stays, so the Dock keeps its icon where it is).
# Linux: BINARY goes to ~/.local/bin/Relief, with relief.desktop and its icon
#   in ~/.local/share, the entry a pinned launcher points to.
#
# --foreground runs the installed copy in this terminal (logs visible);
# otherwise it is opened like any application.
#
# Then every other copy goes, so that only the installed one can be opened:
# macOS: the build's own bundle, copies left in this repository (dist/, target/)
#   or in the trash are deleted; every Launch Services record of Relief (or of
#   Strata, its former name) pointing elsewhere is forgotten when the bundle no
#   longer exists, and only reported when it does (a copy you put there).
# Linux: the former Strata entry and binary in ~/.local are removed.
set -eu

repo=$(cd "$(dirname "$0")/.." && pwd)

# Absolute, to recognise it among the copies.
src=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
shift
foreground=0
if [ "${1-}" = "--foreground" ]; then
  foreground=1
  shift
fi

quit_running() {
  if [ "$(uname)" = Darwin ]; then
    # `tell application id` would launch Relief if it were not running.
    osascript -e 'if application id "io.github.florent-haffner.relief" is running then tell application id "io.github.florent-haffner.relief" to quit' \
      >/dev/null 2>&1 || true
  else
    pkill -x Relief 2>/dev/null || true
  fi
  # A build started with `cargo run` (no bundle) is a plain process.
  i=0
  while pgrep -x Relief >/dev/null 2>&1 && [ $i -lt 50 ]; do
    sleep 0.2
    i=$((i + 1))
  done
  if pgrep -x Relief >/dev/null 2>&1; then
    pkill -x Relief || true
    sleep 0.5
  fi
}

LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

# Bundles Launch Services knows under Relief's identifiers, current or former.
known_bundles() {
  "$LSREGISTER" -dump 2>/dev/null | awk '
    /^path:/ { sub(/^path: +/, ""); sub(/ \(0x[0-9a-f]+\)$/, ""); path = $0 }
    /^identifier: +io\.github\.florent-haffner\.(relief|strata)$/ { print path }
  ' | sort -u
}

# Keep `dest` only: delete our own leftovers, forget vanished ones.
forget_others() {
  dest=$1
  known_bundles | while IFS= read -r app; do
    [ "$app" = "$dest" ] && continue
    case $app in
      "$repo"/dist/*.app | "$repo"/target/*.app | "$HOME"/.Trash/*.app)
        rm -rf "$app"
        "$LSREGISTER" -u "$app" 2>/dev/null || true
        echo "  supprimé : $app"
        ;;
      *)
        if [ -e "$app" ]; then
          echo "  autre copie laissée en place : $app"
        else
          # A disk image opened several times is recorded once per mount.
          for _ in 1 2 3; do "$LSREGISTER" -u "$app" 2>/dev/null || true; done
          echo "  oublié : $app"
        fi
        ;;
    esac
  done
  "$LSREGISTER" -gc 2>/dev/null || true
  "$LSREGISTER" -f "$dest" 2>/dev/null || true
}

if [ "$(uname)" = Darwin ]; then
  dest=${RELIEF_APP:-/Applications/Relief.app}
  quit_running
  mkdir -p "$dest"
  icon=Contents/Resources/Relief.icns
  new_icon=0
  cmp -s "$src/$icon" "$dest/$icon" || new_icon=1
  # In place: the bundle folder is kept, its content replaced.
  rsync -a --delete "$src/" "$dest/"
  # Tell Launch Services the icon may have changed.
  touch "$dest"
  echo "→ $dest"
  # The build's bundle has done its job.
  case $src in
    "$repo"/*) rm -rf "$src" ;;
  esac
  forget_others "$dest"
  # The Dock keeps a pinned icon's image in memory and only reads it again when
  # it starts. Only when the icon changed, as it blinks for a moment.
  if [ $new_icon -eq 1 ]; then
    killall Dock 2>/dev/null || true
    echo "  nouvelle icône : Dock relancé"
  fi
  if [ $foreground -eq 1 ]; then
    exec "$dest/Contents/MacOS/Relief" "$@"
  else
    open "$dest" --args "$@"
  fi
else
  bin_dir=$HOME/.local/bin
  share=${XDG_DATA_HOME:-$HOME/.local/share}
  quit_running
  # Leftovers of the former name.
  rm -f "$bin_dir/Strata" "$share/applications/strata.desktop" \
    "$share/icons/hicolor/256x256/apps/strata.png"
  mkdir -p "$bin_dir" "$share/applications" "$share/icons/hicolor/256x256/apps"
  install -m 755 "$src" "$bin_dir/Relief"
  sed "s|^Exec=Relief|Exec=$bin_dir/Relief|" packaging/linux/relief.desktop \
    >"$share/applications/relief.desktop"
  cp packaging/linux/relief.png "$share/icons/hicolor/256x256/apps/relief.png"
  update-desktop-database "$share/applications" >/dev/null 2>&1 || true
  gtk-update-icon-cache "$share/icons/hicolor" >/dev/null 2>&1 || true
  echo "→ $bin_dir/Relief"
  if [ $foreground -eq 1 ]; then
    exec "$bin_dir/Relief" "$@"
  else
    nohup "$bin_dir/Relief" "$@" >/dev/null 2>&1 &
  fi
fi
