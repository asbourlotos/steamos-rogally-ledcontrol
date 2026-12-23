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
cat > "$tmp/allyrgb" <<'MOCK'
#!/bin/sh
case "$1" in
  --version) printf '%s\n' "$TEST_VERSION";;
  profile-export) printf '%s\n' 'starlight random medium right 33';;
  *) exit 1;;
esac
MOCK
printf '#!/bin/sh\ntouch "$TEST_SUDO_MARKER"\nexit 1\n' > "$tmp/bin/sudo"
chmod +x "$tmp/allyrgb" "$tmp/bin/sudo"
export TEST_SUDO_MARKER="$tmp/sudo-called" PATH="$tmp/bin:$PATH"
for version in 'allyrgb 0.3.0' 'allyrgb 0.3.1' 'allyrgb 0.3.2' 'allyrgb 0.3.9' 'allyrgb 0.3.123' 'allyrgb 0.4.0' 'allyrgb 0.4.12'; do
  TEST_VERSION="$version" "$tmp/profile-service.sh" check >/dev/null
done
for version in 'allyrgb 0.2.0' 'allyrgb 0.5.0' 'allyrgb 0.4.1extra' 'allyrgb 0.3.' 'allyrgb 0.3.1extra' 'bogus 0.3.1'; do
  if TEST_VERSION="$version" "$tmp/profile-service.sh" check >/dev/null 2>&1; then
    echo "Unexpected compatible version: $version" >&2; exit 1
  fi
done
[ ! -e "$TEST_SUDO_MARKER" ]
# Mock privileged operations to test the exact install/sync entry points.
# No sudo command or systemd operation reaches the host.
if [ "$(id -u)" != 0 ]; then
  cat > "$tmp/bin/sudo" <<'MOCK'
#!/bin/sh
printf '%s\n' "$*" >> "$TEST_SUDO_MARKER"
MOCK
  for action in install sync; do
    : > "$TEST_SUDO_MARKER"
    TEST_VERSION='allyrgb 0.4.0' "$tmp/profile-service.sh" "$action" >/dev/null
    grep -q 'systemctl enable allyrgb-profile.service allyrgb-resume.service' "$TEST_SUDO_MARKER"
    grep -q 'systemctl restart allyrgb-profile.service' "$TEST_SUDO_MARKER"
  done
fi
echo "Profile-service compatibility and mocked install/sync regressions passed."
