#!/bin/sh
# Builds target/dist/proton-doctor-x86_64-linux.tar.gz: a prebuilt binary with
# its desktop entry and icon, laid out under usr/. The AUR proton-doctor-bin
# package installs from it.
set -eu
cd "$(dirname "$0")/.."
stage=target/dist/stage
rm -rf "$stage"
cargo build --release --locked
DESTDIR="$stage" PREFIX=/usr sh packaging/install.sh
install -Dm644 LICENSE "$stage/usr/share/licenses/proton-doctor/LICENSE"
tar -C "$stage" --owner=0 --group=0 -czf target/dist/proton-doctor-x86_64-linux.tar.gz usr
echo "Built target/dist/proton-doctor-x86_64-linux.tar.gz"
