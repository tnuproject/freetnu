#!/bin/tsh
t() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: got [$2] want [$3]"; fi; }
rm -rf /tmp/fx; mkdir -p /tmp/fx/in /tmp/fx/out; cd /tmp/fx
# a link out of the directory, then a file through it
ln -s /tmp/fx/out in/bad; tar -cf a.tar -C in bad; rm in/bad; mkdir in/bad; echo x > in/bad/f; echo y > in/good; tar -rf a.tar -C in bad/f good
mkdir ex; tar -xf a.tar -C ex; t tar-status $? 2; t tar-escape "$(ls out)" ""; t tar-good "$(cat ex/good)" y
rm -rf ex; mkdir ex; mkdir real; ln -s ../real ex/bad; tar -xf a.tar -C ex good; t tar-old-link "$(cat ex/good)" y
# links inside stay usable
rm -rf in; mkdir -p in/d; ln -s d in/l; tar -cf b.tar -C in d l; mkdir j; mkdir j/l; echo z > j/l/f; tar -rf b.tar -C j l/f
rm -rf ex; mkdir ex; tar -xf b.tar -C ex; t tar-inner "$(cat ex/d/f)" z
echo 1 > u1; touch -d 2020-01-01 u1; echo 1 > u2; tar -cf u.tar u1; tar -uf u.tar u1 u2; t tar-update "$(tar -tf u.tar | tr '\n' ' ')" "u1 u2 "
echo 2 > u1; tar -uf u.tar u1; t tar-update2 "$(tar -tf u.tar | tr '\n' ' ')" "u1 u2 u1 "
tar -I "gzip -9" -cf c.tgz u1; t tar-filter "$(tar -tf c.tgz)" u1
t date-short "$(date 123.5678 2>&1)" "date: '123.5678' is not a time"
t df-inodes "$(df -i --total / | tail -1 | grep -c K)" 0
mkdir -p g/s; echo a > g/a; echo b > g/s/b; gzip -r g; t gzip-r "$(find g -type f | sort | tr '\n' ' ')" "g/a.gz g/s/b.gz "; gunzip -r g; t gunzip-r "$(cat g/s/b)" b
printf 'b\n' > ex.txt; t du-X "$(du -aX ex.txt g | grep -c '/b')" 0
ln -s g gl; chown -RH 5 gl; t chown-H "$(stat -c %u g/a)" 5; chown -RP 6 gl; t chown-P "$(stat -c %u g/a)" 5
t head-long "$(seq 9 | head --lines=2 | tr '\n' ' ')" "1 2 "; t head-bad "$(head -Z g/a 2>&1 | head -1)" "head: unknown option -Z"
t tail-long "$(seq 9 | tail --lines=2 | tr '\n' ' ')" "8 9 "; t tail-plus "$(seq 4 | tail -n +3 | tr '\n' ' ')" "3 4 "; t tail-old "$(seq 9 | tail -1)" 9
t wc "$(seq 9 | wc -l)" 9; wc -Z g/a 2>/dev/null; t wc-bad $? 1
echo hello > h; gzip -k h; t file-z "$(file -bz h.gz | cut -c1-10)" "ASCII text"
t nl "$(printf '\\:\\:\\:\nH\n\\:\\:\nb\n\\:\nF\n' | nl -h a | tr '\n' '|')" "|     1	H||     2	b||       F|"
printf 'a\tb\n' > t1; printf 'a\tc\n' > t2; t diff-t "$(diff -t t1 t2 | sed -n 2p)" "< a       b"; t diff-T "$(diff -uT t1 t2 | tail -1)" "+	a	c"
mkdir m; mount --source tmpfs --target m -t tmpfs; t mount-src "$(grep -c /tmp/fx/m /proc/mounts)" 1
echo > m/o; sleep 9 < m/o & sleep 1; umount -r m 2>/dev/null; t umount-r "$(grep -c '/tmp/fx/m tmpfs ro' /proc/mounts)" 1; kill %1; sleep 1; umount m
useradd -m zoe; echo zoe:secret12 | chpasswd; t su-cluster "$(su -lc 'echo $HOME' zoe)" /home/zoe; t passwd-two "$(passwd -l -u zoe 2>&1)" "passwd: one option at a time"
passwd -e zoe; useradd -m bob; t su-expired "$(printf 'secret12\nnew45678\nnew45678\n' | su bob -c "su zoe -c 'echo in'" 2>&1 | grep -c '^in$')" 1; t su-changed "$(printf 'new45678\n' | su bob -c "su zoe -c 'echo in'" 2>&1 | grep -c 'in$')" 1
sudo -b sh -c 'sleep 1; echo b > /tmp/fx/bg'; t sudo-b "$(ls bg 2>&1 | grep -c 'bg$')" 0; sleep 2; t sudo-b2 "$(cat bg)" b
t tmp-clean "$(ls -A /tmp | grep -c tpkg)" 0
echo DONE
