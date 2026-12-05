#!/bin/sh
# Builds target/dist/Proton_Doctor-x86_64.AppImage with the Tauri bundler.
# Needs Node.js (for the Tauri CLI) on top of the usual build dependencies.
# Build it on the oldest distribution you want it to run on.
set -eu
cd "$(dirname "$0")/.."
cd app
npx --yes @tauri-apps/cli@2 build --bundles appimage --config '{"bundle":{"active":true,"targets":["appimage"]}}'
cd ..
mkdir -p target/dist
cp "$(ls target/release/bundle/appimage/*.AppImage | head -n1)" target/dist/Proton_Doctor-x86_64.AppImage
echo "Built target/dist/Proton_Doctor-x86_64.AppImage"
