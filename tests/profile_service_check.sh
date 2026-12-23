#!/bin/sh
# Verify compatibility gates without sudo, hardware or service mutation.
set -eu
package=${1:?Pass the extracted package directory}
"$package/profile-service.sh" check
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
cp "$package/profile-service.sh" "$tmp/"
mkdir "$tmp/systemd" "$tmp/bin"
cp "$package/systemd/"*.service "$tmp/systemd/"
printf '#!/bin/sh\nprintf "%%s\\n" "$TEST_VERSION"\n' > "$tmp/allyrgb"
printf '#!/bin/sh\ntouch "$TEST_SUDO_MARKER"\nexit 1\n' > "$tmp/bin/sudo"
chmod +x "$tmp/allyrgb" "$tmp/bin/sudo"
export TEST_SUDO_MARKER="$tmp/sudo-called" PATH="$tmp/bin:$PATH"
for version in 'allyrgb 0.3.0' 'allyrgb 0.3.1' 'allyrgb 0.3.9' 'allyrgb 0.3.123'; do
  TEST_VERSION="$version" "$tmp/profile-service.sh" check >/dev/null
done
for version in 'allyrgb 0.2.0' 'allyrgb 0.4.0' 'allyrgb 0.3.' 'allyrgb 0.3.1extra' 'bogus 0.3.1'; do
  if TEST_VERSION="$version" "$tmp/profile-service.sh" check >/dev/null 2>&1; then
    echo "Unexpected compatible version: $version" >&2; exit 1
  fi
done
[ ! -e "$TEST_SUDO_MARKER" ]
echo "Profile-service compatibility regressions passed."
