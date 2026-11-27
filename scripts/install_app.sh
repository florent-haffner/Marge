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
set -eu

src=$1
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

if [ "$(uname)" = Darwin ]; then
  dest=${RELIEF_APP:-/Applications/Relief.app}
  quit_running
  mkdir -p "$dest"
  # In place: the bundle folder is kept, its content replaced.
  rsync -a --delete "$src/" "$dest/"
  # Tell Launch Services the icon may have changed.
  touch "$dest"
  echo "→ $dest"
  if [ $foreground -eq 1 ]; then
    exec "$dest/Contents/MacOS/Relief" "$@"
  else
    open "$dest" --args "$@"
  fi
else
  bin_dir=$HOME/.local/bin
  share=${XDG_DATA_HOME:-$HOME/.local/share}
  quit_running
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
