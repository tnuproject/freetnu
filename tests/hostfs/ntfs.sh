#!/bin/sh
# ntfs.sh IMAGE... : many changes on copies of empty NTFS volumes (mkntfs; one per
# cluster size), checked by ntfsck.py; then with the power failing in between (N times)
[ $# -gt 0 ] || { echo "usage: ntfs.sh IMAGE..."; exit 2; }
D=$(mktemp -d "${TMPDIR:-/tmp}/ntfs.XXXXXX"); N=${N:-12}
IM=$(for i in "$@"; do echo "$(cd "$(dirname "$i")" && pwd)/$(basename "$i")"; done)
cd "$(dirname "$0")" || exit 1
cargo build --offline -q || exit 1 # (never the program of an older state)
H=./target/debug/hostfs
one() {
    img=$1; n=$(basename "$img" .img); a=$D/$n.a; bad=0; cut=0
    cp -c "$img" "$a" 2>/dev/null || cp "$img" "$a"
    if $H ntfs "$a" work 1 30 > "$D/$n.log" 2>&1 && python3 ntfsck.py "$a" > "$D/$n.ck" 2>&1; then echo "ok   $n: $(tail -1 "$D/$n.ck")"
    else echo "FAIL $n: $(tail -2 "$D/$n.log" | cut -c1-200) $(head -3 "$D/$n.ck")"; return; fi
    i=0
    while [ $i -lt "$N" ]; do
        i=$((i + 1)); cp -c "$img" "$a" 2>/dev/null || cp "$img" "$a"
        $H ntfs "$a" work $i 3 > "$D/$n.log" 2>&1 || { echo "FAIL $n: $(tail -2 "$D/$n.log")"; return; }
        CUT=$((i * i * 1571 % 300007 + 400)) SEED=$((i * 7919)) $H ntfs "$a" work $((i + 50)) 12 > "$D/$n.log" 2>&1
        [ $? = 9 ] && cut=$((cut + 1))
        $H ntfs "$a" sum > "$D/$n.sum" 2>> "$D/$n.log" || { bad=$((bad + 1)); echo "  $n $i: $(tail -2 "$D/$n.log" | cut -c1-200)"; }
        python3 ntfsck.py "$a" > "$D/$n.ck" 2>&1 || { bad=$((bad + 1)); echo "  $n $i after the recovery: $(head -4 "$D/$n.ck" | tr '\n' '|' | cut -c1-300)"; cp "$a" "$D/$n.$i.bad"; }
    done
    [ $bad = 0 ] && echo "ok   $n: the power failed $cut times of $N, the volume was whole each time" || echo "FAIL $n: $bad"
    rm "$a"
}
for i in $IM; do one "$i" & (ATOM=1; export ATOM; cp -c "$i" "$D/torn-$(basename "$i")" 2>/dev/null || cp "$i" "$D/torn-$(basename "$i")"; one "$D/torn-$(basename "$i")") & done; wait
rm "$D"/torn-*.img; echo "logs: $D"
