#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^Version: *//p' packaging/proton-doctor.spec)
top="$PWD/target/rpm"
mkdir -p "$top/SOURCES"
tar --exclude=./target --exclude=./.git --transform "s,^\.,proton-doctor-$version," -czf "$top/SOURCES/proton-doctor-$version.tar.gz" .
rpmbuild -bb --define "_topdir $top" packaging/proton-doctor.spec
echo "Install with: sudo dnf install $(ls "$top"/RPMS/*/proton-doctor-"$version"-*.rpm | tail -n1)"
