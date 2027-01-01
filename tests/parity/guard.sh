#!/bin/sh
# guard.sh ISO: start FreeTNU with each protection of the kernel (arch/x86_64/spec.rs)
# whether this processor needs it or not, and run some of the test programs
set -u; iso=$1; bad=0; dir=$(dirname "$0")/../..; mkdir -p guard/bin
for p in newer uring notify limits ways paths regress swift; do ${CC:-zig cc} -target x86_64-linux-musl -static -O2 -fno-sanitize=all -pthread "$dir/tests/progs/$p.c" -o guard/bin/$p || exit 1; done
${CC:-zig cc} -target x86_64-linux-musl -static -O2 -fno-sanitize=all -pthread "$dir/tests/progs/posix.c" -o guard/bin/posix64 || exit 1
mke2fs -q -t ext2 -d guard/bin guard/progs.img 64M
for words in "" "mitigations=off" "pti=on" "pti=on nopcid" "pti=on mds=full spectre_v2=ibrs spectre_bhi=on" "nopcid" "returns=alias" "returns=inside" "returns=upper"; do
  echo "=== $words"; cp "$iso" guard/t.iso
  [ -z "$words" ] || python3 -c 'import sys; sys.path.insert(0, sys.argv[1]); import net_test; net_test.with_cmdline(sys.argv[2], sys.argv[2], sys.argv[3])' "$dir/tests/qemu" guard/t.iso "$words"
  QS_WAIT=240 "$dir/tests/qemu/run.sh" guard/t.iso "$dir/tests/qemu/spec.txt" -enable-kvm -cpu host -smp 4 -m 3G -drive file=guard/progs.img,format=raw,if=ide,index=1,snapshot=on > guard/out.txt 2>&1
  log=$(ls -t "$dir"/build/test/spec.log.txt); sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g' "$log" > guard/log.txt
  grep -a -E "kernel pages|spectre_v2: |meltdown: |[1-9][0-9]* wrong|WRONG|PANIC|panic" guard/log.txt | sort -u | head -40
  n=$(grep -a -c -E "AONE [a-z0-9]+ 0" guard/log.txt); ! grep -a -q -E "[1-9][0-9]* wrong" guard/log.txt || n="$n, with faults,"; echo "$n of 9 ended well"; [ "$n" = 9 ] || { bad=1; tail -c 3000 guard/log.txt; }
done
exit $bad
