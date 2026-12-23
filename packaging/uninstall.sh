#!/bin/sh
set -eu
if [ "$(id -u)" = 0 ]; then echo "Run without sudo." >&2; exit 1; fi
if [ -f /etc/systemd/system/allyrgb-profile.service ] || [ -f /etc/systemd/system/allyrgb-resume.service ]; then
  here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
  helper="$here/profile-service.sh"
  [ -x "$helper" ] || helper="$HOME/.local/bin/allyrgb-profile-service"
  [ -x "$helper" ] || { echo 'Remove system restoration first using the extracted profile-service.sh remove.' >&2; exit 1; }
  "$helper" remove
fi
rm -f "$HOME/.local/bin/allyrgb-profile-service" "${XDG_DATA_HOME:-$HOME/.local/share}/allyrgb/systemd/allyrgb-profile.service" "${XDG_DATA_HOME:-$HOME/.local/share}/allyrgb/systemd/allyrgb-resume.service"
rm -f "$HOME/.local/bin/allyrgb" "$HOME/.local/bin/allyrgb-uninstall" "$HOME/.local/bin/allyrgb-permission" "${XDG_DATA_HOME:-$HOME/.local/share}/applications/allyrgb.desktop" "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps/allyrgb.svg"
echo "Removed application. Saved requests (if any) and hardware preferences were left alone. Temporary device access (if explicitly granted) expires on reboot/reconnect; revoke with permission.sh revoke before uninstall."
