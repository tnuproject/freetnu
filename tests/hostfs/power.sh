#!/bin/sh
# power.sh [TIMES]: the power fails in the middle of the work; then FreeTNU's own
# recovery, or e2fsck's, has to find a whole file system. And journals that
# another system left behind (debugfs writes them) are replayed.
cd "$(dirname "$0")" || exit 1
cargo build --offline -q || exit 1 # (never the program of an older state)
N=${1:-12}
P=${E2FSPROGS:-/opt/homebrew/opt/e2fsprogs/sbin}
D=$(mktemp -d "${TMPDIR:-/tmp}/hostfs.XXXXXX")
H=./target/debug/hostfs
cuts() {
    n=$1; shift; bad=0; i=0; cut=0
    while [ $i -lt "$N" ]; do
        i=$((i + 1)); a=$D/$n.a; b=$D/$n.b
        "$P/mke2fs" -q -F "$@" "$a" 200M || return
        $H ext "$a" work $i 3 > "$D/$n.log" 2>&1 || { echo "FAIL $n: $(tail -2 "$D/$n.log")"; return; }
        CUT=$((i * i * 1571 % 300007 + 400)) SEED=$((i * 7919)) $H ext "$a" work $((i + 50)) 12 > "$D/$n.log" 2>&1
        [ $? = 9 ] && cut=$((cut + 1))
        cp -c "$a" "$b" 2>/dev/null || cp "$a" "$b"
        $H ext "$a" sum > "$D/$n.sum" 2>> "$D/$n.log" || { bad=$((bad + 1)); echo "  $n $i: $(tail -2 "$D/$n.log" | cut -c1-200)"; }
        "$P/e2fsck" -fn "$a" > "$D/$n.fsck" 2>&1 || { bad=$((bad + 1)); echo "  $n $i after FreeTNU's recovery: $(sed -n 2,5p "$D/$n.fsck" | tr '\n' '|' | cut -c1-300)"; }
        [ "${ATOM:-8}" = 8 ] || continue # (e2fsck gives up on half a superblock)
        "$P/e2fsck" -fp "$b" > "$D/$n.fsck" 2>&1; [ $? -le 1 ] || { bad=$((bad + 1)); echo "  $n $i with e2fsck's recovery: $(head -4 "$D/$n.fsck" | tr '\n' '|' | cut -c1-300)"; }
        # both must have come to the same files
        $H ext "$b" sum 2>/dev/null | cmp -s - "$D/$n.sum" || { bad=$((bad + 1)); echo "  $n $i: the two recoveries differ"; }
    done
    [ $bad = 0 ] && echo "ok   $n: the power failed $cut times of $N, the file system was whole each time" || echo "FAIL $n: $bad"
    rm "$D/$n.a" "$D/$n.b"
}
left() {
    # a journal of another system, not replayed: block 100 of a file becomes "new"
    n=$1; jo=$2; shift 2; a=$D/$n.j; ok=1
    "$P/mke2fs" -q -F "$@" "$a" 200M; head -c 8192 /dev/zero | tr '\0' 'o' > "$D/$n.old"; head -c 8192 /dev/zero | tr '\0' 'N' > "$D/$n.new"
    "$P/debugfs" -w -R "write $D/$n.old f" "$a" > /dev/null 2>&1
    bl=$("$P/debugfs" -R "blocks f" "$a" 2>/dev/null | tr ' ' '\n' | grep . | tr '\n' ',' | sed 's/,$//')
    printf 'jo %s\njw -b %s %s\njc\n' "$jo" "$bl" "$D/$n.new" > "$D/$n.cmd"
    "$P/debugfs" -w -f "$D/$n.cmd" "$a" > "$D/$n.log" 2>&1
    "$P/dumpe2fs" -h "$a" 2>/dev/null | grep -q needs_recovery || { ok=0; echo "  $n: nothing to recover? $(tail -2 "$D/$n.log")"; }
    $H ext "$a" cat f 2>> "$D/$n.log" | cmp -s - "$D/$n.new" || { ok=0; echo "  $n: the journal was not replayed: $(tail -2 "$D/$n.log")"; }
    $H ext "$a" work 3 5 >> "$D/$n.log" 2>&1 || { ok=0; echo "  $n: $(tail -3 "$D/$n.log")"; }
    "$P/e2fsck" -fn "$a" > "$D/$n.fsck" 2>&1 || { ok=0; echo "  $n: $(sed -n 2,5p "$D/$n.fsck" | tr '\n' '|')"; }
    [ $ok = 1 ] && echo "ok   $n: a journal left by another system" || echo "FAIL $n"
    rm "$a"
}
cuts default -t ext4 -b 4096 &
(ATOM=1; export ATOM; cuts torn -t ext4 -b 4096) &
(ATOM=1; export ATOM; cuts torn3 -t ext3 -b 1024) &
cuts k1 -t ext4 -b 1024 -O inline_data &
cuts ext3 -t ext3 -b 4096 &
cuts orphan -t ext4 -b 4096 -O orphan_file,metadata_csum_seed &
left j64 -c -t ext4 -b 4096 &
left j32 "" -t ext4 -b 4096 -O ^metadata_csum,^64bit &
left jv2 "-v 2" -t ext4 -b 1024 &
wait
rm -r "$D"/*.old "$D"/*.new; echo "logs: $D"
