#!/bin/sh
# invidio in QEMU: its own test suite (invidio/tests/run.sh), then the real
# QEMU VGA adapter: setup, a driver that is not usable, the fallback at boot.
#   make iso EDITION=minimal && tests/qemu/invidio.sh [ISO]
# Needs mke2fs (Homebrew: e2fsprogs). Transcript: build/test/invidio.log
set -eu
cd "$(dirname "$0")/../.."
iso="${1:-build/freetnu.iso}"
export PATH="$PATH:/opt/homebrew/opt/e2fsprogs/sbin:/usr/local/opt/e2fsprogs/sbin"
mkdir -p build/test
rm -rf build/test/invidio.d build/test/invidio.img
cp -R invidio/tests build/test/invidio.d
cp invidio/data/drivers.d/software.conf build/test/invidio.d/
# (the minimal edition does not have it)
cp userland/target/x86_64-unknown-none/release/invidio build/test/invidio.d/
mke2fs -q -t ext2 -d build/test/invidio.d build/test/invidio.img 8M
python3 tools/qemu_script.py "$iso" tests/qemu/invidio.txt --out build/test/invidio.log \
    --qemu-args "-drive file=build/test/invidio.img,format=raw,if=ide,index=1"
