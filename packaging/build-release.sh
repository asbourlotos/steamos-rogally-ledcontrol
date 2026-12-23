#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo test --locked
cargo build --release --locked --target x86_64-unknown-linux-musl
mkdir -p dist/allyrgb-0.4.0-linux-x86_64
d=dist/allyrgb-0.4.0-linux-x86_64
install -m 755 target/x86_64-unknown-linux-musl/release/allyrgb "$d/allyrgb"
cp packaging/install.sh packaging/uninstall.sh packaging/permission.sh packaging/profile-service.sh packaging/allyrgb.svg README.md LICENSE "$d/"
mkdir -p "$d/systemd"
cp packaging/systemd/*.service "$d/systemd/"
sh tests/profile_service_check.sh "$d"
(cd dist && tar czf allyrgb-0.4.0-linux-x86_64.tar.gz allyrgb-0.4.0-linux-x86_64 && sha256sum allyrgb-0.4.0-linux-x86_64.tar.gz > SHA256SUMS)
