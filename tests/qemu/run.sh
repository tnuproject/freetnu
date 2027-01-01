#!/bin/sh
# Run one of these scripts and print the console without colours and redraws.
#   usage: QS_PORT=4740 tests/qemu/run.sh ISO SCRIPT [QEMU ARGUMENTS]
# REPO=N serves universev2/out-glibc on 127.0.0.1:4758 meanwhile and lets the
# downloads fail after N packages (REPO=all: never).
set -u
top="$(cd "$(dirname "$0")/../.." && pwd)"
iso="$1"; script="$2"; shift 2
log="$top/build/test/$(basename "$script" .txt).log"
mkdir -p "$top/build/test"
pid=""
if [ -n "${REPO:-}" ]; then
    fail=""; [ "$REPO" = all ] || fail="--fail-after $REPO"
    python3 "$top/tests/qemu/repo_server.py" "${REPO_PORT:-4758}" "${REPO_DIR:-$top/universev2/out-glibc}" $fail 2> "$log.repo" & pid=$!
fi
python3 "$top/tools/qemu_script.py" "$iso" "$script" --out "$log" --qemu-args "-cpu max $*" 2>/dev/null
st=$?
[ -z "$pid" ] || kill "$pid"
python3 - "$log" <<'P'
import re, sys
t = open(sys.argv[1], "rb").read().decode(errors="replace")
# the shell redraws its line at every key: keep the last drawing
t = re.sub(r"\x1b\[\?25l.*?\x1b\[\?25h", "", t, flags=re.S)
t = re.sub(r"\x1b\[[0-9;?]*[a-zA-Z]", "", t)
open(sys.argv[1] + ".txt", "w").write(t)
P
echo "exit $st, console: $log.txt"
exit $st
