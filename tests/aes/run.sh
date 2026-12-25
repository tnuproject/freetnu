#!/bin/sh
# run.sh: the kernel's AES (kernel/src/drivers/block/aes.rs) against openssl
cd "$(dirname "$0")" || exit 1
O=$(mktemp -d); rustc -O -o "$O/aes" src/main.rs --edition 2021 -A dead_code || exit 1
bad=0
r() { openssl rand -hex "$1"; }
for t in "xts aes-128-xts 32" "xts aes-256-xts 64" "cbc aes-128-cbc 16" "cbc aes-192-cbc 24" "cbc aes-256-cbc 32"; do
    set -- $t
    for len in 16 48 512 4096; do
        k=$(r $3); iv=$(r 16); p=$(r $len)
        if [ $1 = xts ]; then w=$(python3 xts.py "$k" "$iv" "$p"); else
        w=$(printf %s "$p" | xxd -r -p | openssl enc -$2 -K "$k" -iv "$iv" -nopad | xxd -p | tr -d '\n'); fi
        [ ${#w} = $((len * 2)) ] || { echo "openssl does not know $2"; bad=1; continue; }
        "$O/aes" $1 "$k" "$iv" "$p" "$w" && echo "ok   $2, $len bytes" || { echo "FAIL $2, $len bytes"; bad=1; }
    done
done
for len in 1 32 55 56 64 200; do
    p=$(r $len); w=$(printf %s "$p" | xxd -r -p | openssl dgst -sha256 -r | cut -c1-64)
    "$O/aes" sha "$p" "$w" && echo "ok   sha256, $len bytes" || { echo "FAIL sha256, $len bytes"; bad=1; }
done
rm -r "$O"; exit $bad
