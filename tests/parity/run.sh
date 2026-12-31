#!/bin/bash
# In the guest: run the tests FIRST..LAST of the list and say on the serial line how each went.
#   @R number name result seconds pass fail broken skipped
export LTPROOT=/opt/ltp PATH=/opt/ltp/testcases/bin:/opt/ltp/bin:/usr/sbin:/usr/bin:/sbin:/bin KCONFIG_SKIP_CHECK=1 LTP_COLORIZE_OUTPUT=n LTP_SINGLE_FS_TYPE=ext4 HOME=/root TERM=dumb
export TMPDIR=/tmp/ltp LTP_TIMEOUT_MUL=${MUL:-1}; mkdir -p $TMPDIR; chmod 1777 $TMPDIR; cd $TMPDIR
[ -s /tmp/list ] || for s in ${SUITES:-syscalls syscalls-ipc mm ipc sched pty containers nptl math fcntl-locktests}; do [ -f /opt/ltp/runtest/$s ] && grep -v '^#' /opt/ltp/runtest/$s | awk 'NF>1'; done | awk '!seen[$1]++' > /tmp/list
if [ "$1" = count ]; then echo "@COUNT $(wc -l < /tmp/list)"; exit; fi
i=$1; while [ $i -le $2 ]; do
  l=$(sed -n "${i}p" /tmp/list); [ -n "$l" ] || break; n=${l%%[[:space:]]*}; c=${l#*[[:space:]]}
  if [ -n "$ONLY" ] && ! [[ $n =~ $ONLY ]]; then i=$((i + ${STEP:-1})); continue; fi
  echo "@S $i $n"; t=$SECONDS
  timeout -k 5 ${LIMIT:-60} bash -c "$c" > /tmp/out 2>&1 < /dev/null; r=$?
  p=$(grep -c 'TPASS\|PASS  *:' /tmp/out); f=$(grep -c 'TFAIL\|FAIL  *:' /tmp/out); b=$(grep -c TBROK /tmp/out); s=$(grep -c TCONF /tmp/out)
  case $r in 0) o=pass;; 32) o=skip;; 124|137) o=timeout;; *) o=fail;; esac
  [ $o = pass ] || [ $o = skip ] || grep -a 'TFAIL\|TBROK\|TWARN\|rror\|ault' /tmp/out | head -${LINES_:-6} | cut -c1-240 | sed "s/^/@L $n /"
  [ -n "$V" ] && tail -40 /tmp/out | cut -c1-240 | sed "s/^/@V $n /"
  echo "@R $i $n $o $((SECONDS - t)) $p $f $b $s"
  pkill -9 -s 0 -x "$n" 2>/dev/null; find $TMPDIR -mindepth 1 -maxdepth 1 -exec rm -rf {} + 2>/dev/null
  i=$((i + ${STEP:-1}))
done; echo "@END"
