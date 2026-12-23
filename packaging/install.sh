#!/bin/sh
set -eu
# No network access or privileged changes. Run as the desktop user.
if [ "$(id -u)" = 0 ]; then echo "Run this installer without sudo." >&2; exit 1; fi
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
[ "$(uname -m)" = x86_64 ] && [ "$(uname -s)" = Linux ] || { echo "Requires x86-64 Linux." >&2; exit 1; }
[ -f "$here/allyrgb" ] || { echo "Extract the complete release archive first." >&2; exit 1; }
bin="$HOME/.local/bin/allyrgb"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps"
# Desktop Entry escapes are difficult for unusual paths. Refuse such paths rather than generating an invalid launcher.
case "$bin" in *[!a-zA-Z0-9_./\ -]*) echo "Unsupported characters in install path; install manually." >&2; exit 1;; esac
mkdir -p "$(dirname "$bin")" "$apps" "$icons"
install -m 755 "$here/allyrgb" "$bin"
install -m 755 "$here/uninstall.sh" "$HOME/.local/bin/allyrgb-uninstall"
install -m 755 "$here/permission.sh" "$HOME/.local/bin/allyrgb-permission"
install -m 755 "$here/profile-service.sh" "$HOME/.local/bin/allyrgb-profile-service"
mkdir -p "${XDG_DATA_HOME:-$HOME/.local/share}/allyrgb/systemd"
install -m 644 "$here/systemd/"*.service "${XDG_DATA_HOME:-$HOME/.local/share}/allyrgb/systemd/"
install -m 644 "$here/allyrgb.svg" "$icons/allyrgb.svg"
cat > "$apps/allyrgb.desktop" <<DESKTOP
[Desktop Entry]
Version=1.0
Type=Application
Name=Ally RGB Control
Comment=Local ROG Ally LED settings
Exec="$bin" ui
Icon=allyrgb
Terminal=true
Categories=Settings;Utility;
DESKTOP
echo "Installed: $bin"
echo "Open Ally RGB Control from the desktop application launcher."
echo "CLI: $bin status --json"
echo "Uninstall: $HOME/.local/bin/allyrgb-uninstall"
