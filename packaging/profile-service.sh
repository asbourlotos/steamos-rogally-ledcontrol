#!/bin/sh
set -eu
[ "${1:-status}" = check ] || [ "$(id -u)" != 0 ] || { echo 'Run as the desktop user; sudo is requested only for system installation/removal.' >&2; exit 1; }
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
bin="$here/allyrgb"
units="$here/systemd"
[ -d "$units" ] || units="${XDG_DATA_HOME:-$HOME/.local/share}/allyrgb/systemd"
action=${1:-status}
case "$action" in
status)
  systemctl is-enabled allyrgb-profile.service allyrgb-resume.service || true
  systemctl --no-pager status allyrgb-profile.service allyrgb-resume.service || true
  exit 0;;
stop)
  sudo systemctl disable --now allyrgb-resume.service allyrgb-profile.service
  # The resume unit's ExecStop may queue a restart; ensure the profile is stopped.
  sudo systemctl stop allyrgb-profile.service
  echo 'Restoration stopped and disabled. Saved profiles retained.'
  exit 0;;
remove)
  sudo systemctl disable --now allyrgb-resume.service allyrgb-profile.service || true
  sudo systemctl stop allyrgb-profile.service || true
  sudo rm -f /etc/systemd/system/allyrgb-profile.service /etc/systemd/system/allyrgb-resume.service
  sudo rm -f /etc/allyrgb/allyrgb /etc/allyrgb/profile
  sudo rmdir /etc/allyrgb 2>/dev/null || true
  sudo systemctl daemon-reload
  echo 'Removed boot and resume restoration. Current lighting and user draft are unchanged.'
  exit 0;;
install|sync|check) ;;
*) echo "Usage: $0 install|sync|stop|remove|status|check"; exit 1;;
esac
[ -x "$bin" ] || { echo 'Extract or install the Ally RGB package.' >&2; exit 1; }
# Profile format and service interface are stable across 0.3 and 0.4 patch releases.
version=$("$bin" --version)
case "$version" in
  'allyrgb 0.3.'*) patch=${version#allyrgb 0.3.};;
  'allyrgb 0.4.'*) patch=${version#allyrgb 0.4.};;
  *) echo "Use an Ally RGB 0.3.x or 0.4.x executable (found: $version)." >&2; exit 1;;
esac
case "$patch" in
  ''|*[!0-9]*) echo "Invalid Ally RGB patch version (found: $version)." >&2; exit 1;;
esac
[ -f "$units/allyrgb-profile.service" ] && [ -f "$units/allyrgb-resume.service" ] || { echo 'Missing service templates; extract full archive.' >&2; exit 1; }
if [ "$action" = check ]; then
  echo "Profile service compatibility check passed: $version"
  exit 0
fi
# profile-export strictly validates the user's saved draft. Only data is copied.
draft=$(mktemp)
trap 'rm -f "$draft"' EXIT HUP INT TERM
"$bin" profile-export > "$draft"
echo "Activating profile: $(cat "$draft")"
echo "This installs an opt-in root-owned CLI and systemd services under /etc. No kernel module, sudoers rule or permanent HID permission changes."
[ ! -L /etc/allyrgb ] || { echo '/etc/allyrgb is a symlink. Refusing.' >&2; exit 1; }
sudo install -d -m 0755 -o root -g root /etc/allyrgb
# Stop existing worker before changing root-owned files.
if [ -f /etc/systemd/system/allyrgb-profile.service ]; then sudo systemctl stop allyrgb-profile.service; fi
sudo install -m 0755 -o root -g root "$bin" /etc/allyrgb/allyrgb
sudo install -m 0644 -o root -g root "$draft" /etc/allyrgb/profile
sudo install -m 0644 -o root -g root "$units/allyrgb-profile.service" /etc/systemd/system/allyrgb-profile.service
sudo install -m 0644 -o root -g root "$units/allyrgb-resume.service" /etc/systemd/system/allyrgb-resume.service
sudo systemctl daemon-reload
sudo systemctl enable allyrgb-profile.service allyrgb-resume.service
sudo systemctl restart allyrgb-profile.service
echo 'Profile activated. Native effects restore and exit; custom effects run only while selected.'
echo 'Inspect results with journalctl -u allyrgb-profile.service -n 30 --no-pager'
