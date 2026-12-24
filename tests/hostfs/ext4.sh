#!/bin/sh
# ext4.sh [ROUNDS]: the kernel's ext4 code on images of mke2fs, with the features
# people meet. e2fsck has the last word on every one. Needs e2fsprogs.
cd "$(dirname "$0")" || exit 1
cargo build --offline -q || exit 1 # (never the program of an older state)
R=${1:-40}
P=${E2FSPROGS:-/opt/homebrew/opt/e2fsprogs/sbin}
D=$(mktemp -d "${TMPDIR:-/tmp}/hostfs.XXXXXX")
mkdir -p "$D/tree/sub/deep"
i=0; while [ $i -lt 300 ]; do echo "file $i" > "$D/tree/sub/small-$i"; i=$((i + 1)); done
head -c 3000000 /dev/urandom > "$D/tree/big"; head -c 100 /dev/urandom > "$D/tree/sub/deep/tiny"; ln -s sub/deep "$D/tree/short"
ln -s "$(printf 'x%.0s' $(seq 1 90))" "$D/tree/long"
one() {
    n=$1; size=$2; shift 2; img=$D/$n.img
    "$P/mke2fs" -q -F -d "$D/tree" "$@" "$img" "$size" > "$D/$n.log" 2>&1 || { echo "FAIL $n: mke2fs"; tail -3 "$D/$n.log"; return; }
    before=$(./target/debug/hostfs ext "$img" sum 2>> "$D/$n.log" | grep -v 'lost+found' | grep -c .)
    ./target/debug/hostfs ext "$img" work 7 "$R" >> "$D/$n.log" 2>&1 || { echo "FAIL $n: $(grep -aE 'panicked|assert|thread' -A2 "$D/$n.log" | head -3 | tr '\n' ' ')"; return; }
    if "$P/e2fsck" -fn "$img" > "$D/$n.fsck" 2>&1; then echo "ok   $n ($before entries at first; $(grep '^work' "$D/$n.log"))"; else echo "FAIL $n: e2fsck: $(sed -n '2,7p' "$D/$n.fsck" | tr '\n' '|' | cut -c1-500)"; fi
}
one default 300M -b 4096 -t ext4 &
one old 300M -b 4096 -t ext4 -O ^metadata_csum,uninit_bg,^64bit &
one plain 200M -b 4096 -t ext4 -O ^metadata_csum,^64bit,^flex_bg,^has_journal &
one ext3 400M -b 4096 -t ext3 &
one ext2 200M -b 4096 -t ext2 &
one k1 200M -t ext4 -b 1024 &
one k2 260M -t ext4 -b 2048 &
wait
one inline 300M -b 4096 -t ext4 -O inline_data -I 256 &
one inline1k 200M -t ext4 -O inline_data -b 1024 -I 512 &
one metabg 300M -b 4096 -t ext4 -O meta_bg,^resize_inode &
one metabg1k 300M -t ext4 -b 1024 -O meta_bg,^resize_inode &
one sparse2 300M -b 4096 -t ext4 -O sparse_super2,^resize_inode &
one orphan 300M -b 4096 -t ext4 -O orphan_file &
one seed 300M -b 4096 -t ext4 -O metadata_csum_seed &
one inode128 200M -b 4096 -t ext4 -I 128 &
wait
rm -r "$D"/*.img "$D/tree"
echo "logs: $D"
