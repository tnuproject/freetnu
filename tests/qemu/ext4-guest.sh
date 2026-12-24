# On the machine under test: change the file system mounted on $1 in every way,
# write what it should hold to $1/../NAME.sums, mount it again and compare.
D=$1; N=$2; DEV=$3
cd "$D" || exit 1
fail() { echo "BAD $N: $*"; }
[ "$(cat hello.txt)" = "hello from mke2fs" ] || fail "reading"
[ "$(cat small/s7)" = "file 7" ] || fail "small files"
[ "$(sha256sum big.bin | cut -d' ' -f1)" = "$(cat big.sum)" ] || fail "large file"
[ "$(readlink link)" = "small/s7" ] && [ "$(cat link)" = "file 7" ] || fail "symlink"
cp -a /usr/share/man copy || cp -a /etc copy || fail "cp"
mkdir -p a/b/c && echo deep > a/b/c/deep.txt
i=0; while [ $i -lt 400 ]; do echo "line $i" > a/many-files-with-long-names-$i; i=$((i + 1)); done
ln a/b/c/deep.txt hard; [ "$(cat hard)" = deep ] || fail "hard link"
[ "$(stat -c %h hard)" = 2 ] || fail "links $(stat -c %h hard)"
rm small/s1 small/s2 small/s3; mv small/s4 a/moved; mv a/b a/bb
echo more >> small/s7
dd if=/dev/zero of=big.bin bs=4096 seek=100 count=3 conv=notrunc 2>/dev/null
dd if=/dev/urandom of=new.bin bs=65536 count=300 2>/dev/null
truncate -s 12345678 new.bin; truncate -s 40000000 sparse; echo end >> sparse
chmod 640 hello.txt; chown 1000:1000 hello.txt; touch -d "2040-05-06 07:08:09" future
echo "changed" > hello.txt
sync
i=0; while [ $i -lt 400 ]; do rm a/many-files-with-long-names-$i; i=$((i + 3)); done
rm -r copy/man1 2>/dev/null
find . -type f ! -path "./lost+found/*" | sort | while read -r f; do sha256sum "$f"; done > /tmp/$N.a
cd /; umount "$D" || fail "umount"
mount $DEV "$D" || fail "mount again"
cd "$D"; find . -type f ! -path "./lost+found/*" | sort | while read -r f; do sha256sum "$f"; done > /tmp/$N.b
cmp /tmp/$N.a /tmp/$N.b || fail "not the same after mounting again"
[ "$(stat -c '%a %u %g' hello.txt)" = "640 1000 1000" ] || fail "mode and owner: $(stat -c '%a %u %g' hello.txt)"
[ "$(stat -c %Y future)" = "$(date -d '2040-05-06 07:08:09' +%s)" ] || fail "time: $(stat -c %Y future)"
[ "$(stat -c %h hard)" = 2 ] || fail "links after mounting"
df "$D" | tail -1
grep " $D " /proc/mounts
echo "files on $N: $(wc -l < /tmp/$N.b)"
cp /tmp/$N.b sums.txt
cd /; umount "$D" || fail "umount 2"
