#!/bin/sh
set -eu
# Opt-in, temporary access to a single validated LED HID node. Never chmod all devices.
[ "$(id -u)" != 0 ] || { echo 'Run as your desktop user, not root.' >&2; exit 1; }
case "${1:-}" in grant|revoke|sleep-grant|sleep-revoke) ;; *) echo "Usage: $0 grant|revoke|sleep-grant|sleep-revoke"; exit 1;; esac
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
[ -x "$here/allyrgb" ] || { echo 'Missing allyrgb executable.' >&2; exit 1; }
case "$1" in
sleep-grant|sleep-revoke)
    attr=$("$here/allyrgb" sleep-node)
    case "$attr" in /sys/class/leds/ally:rgb:joystick_rings/sleep_animation|/sys/class/leds/go_s:rgb:joystick_rings/sleep_animation) ;; *) exit 1;; esac
    [ -f "$attr" ] || exit 1
    owner=$(stat -c %u "$attr")
    if [ "$1" = sleep-grant ]; then
        [ "$owner" = 0 ] || { echo 'Attribute is not root-owned; no ownership change.' >&2; exit 1; }
        echo "Temporarily change ownership of this single runtime sleep LED attribute to $(id -un). No root filesystem changes. The setting itself is untouched."
        sudo chown "$(id -u)" "$attr"
    else
        [ "$owner" = "$(id -u)" ] || { echo 'No user-owned sleep attribute to restore.'; exit 0; }
        sudo chown 0 "$attr"
    fi
    echo 'Refresh status. Reboot/device reconnect normally restores default ownership.'
    exit 0
    ;;
esac
node=$("$here/allyrgb" hid-node)
case "$node" in /dev/hidraw[0-9]*) ;; *) echo 'No validated Aura node.' >&2; exit 1;; esac
[ -c "$node" ] || { echo 'Aura node disappeared. Refresh status.' >&2; exit 1; }
number=${node#/dev/hidraw}
case "$number" in *[!0-9]*|'') exit 1;; esac
command -v setfacl >/dev/null || { echo 'setfacl is not available. See README for individual sudo CLI commands.' >&2; exit 1; }
if [ "$1" = grant ]; then
    echo "Temporarily allow $(id -un) read/write access to $node (ASUS controller LED interface). Other local apps under this user can also access it until revoked or the device reconnects."
    sudo setfacl -m "u:$(id -un):rw" "$node"
    echo 'Refresh Ally RGB Control. No persistent access rule was installed.'
else
    sudo setfacl -x "u:$(id -un)" "$node"
    echo 'Temporary user ACL removed.'
fi
