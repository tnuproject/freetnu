#!/bin/sh
# ext4.sh ISO: ext4 disks made by mke2fs are changed by FreeTNU and checked by
# e2fsck, and their contents by debugfs. Needs e2fsprogs. QS_PORT, QEMU as in qemu_script.py
cd "$(dirname "$0")/../.." || exit 1
P=${E2FSPROGS:-/opt/homebrew/opt/e2fsprogs/sbin}
D=$(mktemp -d "${TMPDIR:-/tmp}/ext4.XXXXXX")
T=$D/tree; mkdir -p "$T/small"
echo "hello from mke2fs" > "$T/hello.txt"; ln -s small/s7 "$T/link"
i=0; while [ $i -lt 60 ]; do echo "file $i" > "$T/small/s$i"; i=$((i + 1)); done
head -c 9000000 /dev/urandom > "$T/big.bin"; shasum -a 256 "$T/big.bin" | cut -d' ' -f1 > "$T/big.sum"
cp tests/qemu/ext4-guest.sh "$T/test.sh"
mk() { n=$1; shift; "$P/mke2fs" -q -F -E root_owner=0:0 -d "$T" "$@" "$D/$n.img" 400M || exit 1; }
mk default -t ext4
mk inline -t ext4 -b 4096 -O inline_data
mk small -t ext4 -b 1024 -O meta_bg,^resize_inode
mk ext3 -t ext3
{
    printf 'WAIT login:\nSEND root\\n\nWAIT assword\nSEND freetnu\\n\nWAIT #\n'
    printf 'SEND for x in a:default b:inline c:small d:ext3; do d=/dev/vd${x%%:*}; n=${x#*:}; mkdir -p /mnt/$n; mount $d /mnt/$n; cp /mnt/$n/test.sh /tmp/t.sh; sh /tmp/t.sh /mnt/$n $n $d; done; dmesg | grep -aE "ext4|vd[a-d]" | tail; echo ALL"DONE"\\n\nWAIT ALLDONE\nSEND poweroff\\n\nSLEEP 4\n'
} > "$D/script.txt"
A=""; for n in default inline small ext3; do A="$A -drive file=$D/$n.img,format=raw,if=virtio"; done
QS_PORT=${QS_PORT:-4640} QS_WAIT=${QS_WAIT:-200} python3 tools/qemu_script.py "$1" "$D/script.txt" --out "$D/serial.log" --qemu-args "-m 2G -smp 4 -cpu max $A" > "$D/out" 2>&1 || { echo "FAIL: the machine did not finish"; tail -30 "$D/serial.log"; }
grep -aE "^BAD|^files on|/mnt/|ext4:|commit failed|incomplete" "$D/serial.log" | cut -c1-200
for n in default inline small ext3; do
    "$P/e2fsck" -fn "$D/$n.img" > "$D/$n.fsck" 2>&1 && r=ok || r="FAIL $(sed -n 2,6p "$D/$n.fsck" | tr '\n' '|' | cut -c1-400)"
    mkdir "$D/$n"; "$P/debugfs" -R "rdump / $D/$n" "$D/$n.img" > /dev/null 2>&1
    # (debugfs copies data kept in inodes as a whole block: cut what it added)
    [ $n = inline ] && find "$D/$n" -type f -size 4096c -exec perl -0777 -pi -e 's/\0+\z//' {} +
    bad=$(cd "$D/$n" && grep -v ' ./sums.txt$' sums.txt | shasum -a 256 -c 2>/dev/null | grep -vc ': OK$')
    echo "$n: e2fsck $r, $(wc -l < "$D/$n/sums.txt" | tr -d ' ') files read by debugfs, $bad wrong"
done
echo "logs: $D"
