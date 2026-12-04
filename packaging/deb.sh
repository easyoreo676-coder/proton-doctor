#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml | head -n1)
arch=$(dpkg --print-architecture)
root=target/deb/proton-doctor_${version}_$arch
rm -rf "$root"
cargo build --release --locked
DESTDIR="$root" PREFIX=/usr sh packaging/install.sh
size=$(du -sk "$root/usr" | cut -f1)
mkdir -p "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<CONTROL
Package: proton-doctor
Version: $version
Architecture: $arch
Maintainer: Proton Doctor contributors
Installed-Size: $size
Depends: libwebkit2gtk-4.1-0, libgtk-3-0t64 | libgtk-3-0, libc6 (>= 2.35)
Recommends: mangohud, mesa-utils
Section: games
Priority: optional
Description: Find out why a Steam or Proton game won't run
 Reads your drivers, Vulkan setup, Steam libraries and Proton logs, explains
 what is wrong with evidence, and offers reversible fixes. Runs without root
 and never uploads anything.
CONTROL
dpkg-deb --root-owner-group --build "$root" target/deb/
echo "Install with: sudo apt install ./target/deb/proton-doctor_${version}_$arch.deb"
