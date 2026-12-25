#!/bin/sh
# dm.sh D1 D2 D3 (empty disks of 400 MB or more; their contents are lost):
# cryptsetup, dmsetup and LVM's tools on FreeTNU.
D1=$1; D2=$2; D3=$3; bad=0
t() { n=$1; shift; if "$@" > /tmp/dm.out 2>&1; then echo "ok   $n"; else echo "FAIL $n: $(tail -3 /tmp/dm.out | tr '\n' '|')"; bad=1; fi; }
f() { n=$1; shift; if "$@" > /tmp/dm.out 2>&1; then echo "FAIL $n: it worked"; bad=1; else echo "ok   $n"; fi; }
echo -n "correct horse" > /tmp/key; echo -n "wrong" > /tmp/no; mkdir -p /mnt/x
fill() { cp -r /etc /mnt/x/ && echo "SECRET-MARK-$1" > /mnt/x/mark && dd if=/dev/urandom of=/mnt/x/big bs=1M count=40 2>/dev/null && (cd /mnt/x; md5sum big mark etc/passwd > sums) && sync; }
same() { (cd /mnt/x && md5sum -c sums); }

for v in luks2 luks1; do
    t "$v: format" cryptsetup -q luksFormat --type $v --pbkdf pbkdf2 --pbkdf-force-iterations 1000 -d /tmp/key $D1
    f "$v: a wrong password" cryptsetup open -d /tmp/no $D1 safe
    t "$v: open" cryptsetup open -d /tmp/key $D1 safe
    t "$v: mke2fs" mke2fs -q -F -t ext4 /dev/mapper/safe
    t "$v: mount" mount /dev/mapper/safe /mnt/x
    t "$v: write" fill $v
    f "$v: closing it while mounted" cryptsetup close safe
    f "$v: mounting the disk below" mount $D1 /mnt
    t "$v: umount" umount /mnt/x
    t "$v: close" cryptsetup close safe
    t "$v: open again" cryptsetup open -d /tmp/key $D1 safe
    t "$v: e2fsck" e2fsck -fn /dev/mapper/safe
    t "$v: mount again" mount /dev/mapper/safe /mnt/x
    t "$v: what was written" same
    t "$v: status" cryptsetup status safe
    umount /mnt/x; t "$v: close again" cryptsetup close safe
    f "$v: the mark is not readable on the disk" grep -aq "SECRET-MARK" $D1
done
seq 1 100000 > /tmp/seq
for c in aes-cbc-essiv:sha256 aes-cbc-plain64 aes-xts-plain64; do
    t "plain $c: open" sh -c "cryptsetup -q open --type plain -c $c -s 256 -h sha256 $D1 p < /tmp/key"
    t "plain $c: write" sh -c 'seq 1 100000 | dd of=/dev/mapper/p bs=1000 seek=3 conv=notrunc 2>/dev/null; sync'
    t "plain $c: read" sh -c "dd if=/dev/mapper/p bs=1000 skip=3 count=589 2>/dev/null | head -c 588895 | cmp - /tmp/seq"
    t "plain $c: close" cryptsetup close p
done
t "swap on it" sh -c "cryptsetup -q open --type plain -c aes-xts-plain64 -s 512 -d /dev/urandom $D1 sw && mkswap /dev/mapper/sw && swapon /dev/mapper/sw && grep -q mapper/sw /proc/swaps && ! cryptsetup close sw && swapoff /dev/mapper/sw && cryptsetup close sw"

t "pvcreate" pvcreate -ff -y $D1 $D2 $D3
t "vgcreate" vgcreate box $D1 $D2
t "lvcreate, striped" lvcreate -y -W n -i 2 -L 64M -n fast box
t "lvcreate" lvcreate -y -W n -L 500M -n data box
t "mke2fs" mke2fs -q -F -t ext4 /dev/box/data
t "mount" mount /dev/box/data /mnt/x
t "write" fill lvm
t "vgextend" vgextend box $D3
umount /mnt/x
t "lvextend" lvextend -L +300M /dev/box/data
t "e2fsck" e2fsck -fy /dev/box/data
t "resize2fs" resize2fs /dev/box/data
t "mount it larger" mount /dev/box/data /mnt/x
t "what was written" same
df /mnt/x | tail -1
umount /mnt/x
t "striped: write and read" sh -c 'dd if=/dev/urandom of=/tmp/r bs=1M count=20 2>/dev/null; dd if=/tmp/r of=/dev/box/fast bs=77777 2>/dev/null; dd if=/dev/box/fast bs=1M count=20 2>/dev/null | cmp - /tmp/r'
t "LUKS on LVM" sh -c 'cryptsetup -q luksFormat --pbkdf pbkdf2 --pbkdf-force-iterations 1000 -d /tmp/key /dev/box/fast && cryptsetup open -d /tmp/key /dev/box/fast deep && mke2fs -q -F /dev/mapper/deep && mount /dev/mapper/deep /mnt/x && cp /bin/sh /mnt/x/ && umount /mnt/x && cryptsetup close deep'
t "vgchange -an" vgchange -an box
t "vgchange -ay" vgchange -ay box
t "e2fsck after that" e2fsck -fn /dev/box/data
lvs 2>/dev/null | cat
t "lvremove" lvremove -y box
t "vgremove" vgremove -y box
[ "$(dmsetup ls 2>/dev/null | grep -vc 'No devices')" = 0 ] && echo "ok   nothing is left" || { echo "FAIL left: $(dmsetup ls)"; bad=1; }
echo "dm.sh exit $bad"
