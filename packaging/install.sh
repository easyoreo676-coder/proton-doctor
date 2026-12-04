#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
prefix="${PREFIX:-$HOME/.local}"
dest="${DESTDIR:-}"
[ -x target/release/proton-doctor ] || cargo build --release --locked
install -Dm755 target/release/proton-doctor "$dest$prefix/bin/proton-doctor"
install -Dm644 packaging/io.github.protondoctor.desktop "$dest$prefix/share/applications/io.github.protondoctor.desktop"
install -Dm644 app/icons/icon.png "$dest$prefix/share/icons/hicolor/128x128/apps/io.github.protondoctor.png"
install -Dm644 README.md "$dest$prefix/share/doc/proton-doctor/README.md"
[ -n "$dest" ] || echo "Installed to $prefix. Run proton-doctor, or find it in your app menu."
