#!/usr/bin/env python3
"""Drive a FreeTNU VM over its serial console from a small script.

usage: tools/qemu_script.py <iso|none> <script> [--out FILE] [--qemu-args "..."]

Script lines:
  WAIT <text>      wait (QS_WAIT seconds, default 300) until <text> appears on the serial console
  SEND <text>      type <text>; a trailing \\n becomes Enter; ^X is a control key
  SLEEP <seconds>  pause
  MON <command>    send a QEMU monitor command (sendkey, mouse_move, screendump ...)

Environment: QS_WAIT (seconds), QS_PORT (serial port, monitor = +1), QS_MONOUT.
  # comment

The whole serial transcript is written to --out (default: serial_out.txt).
Exit status 1 if a WAIT timed out.
"""
import os, shlex, socket, subprocess, sys, time

def main():
    a = sys.argv[1:]
    if len(a) < 2:
        print(__doc__); return 2
    iso, script = a[0], a[1]
    out, extra = "serial_out.txt", []
    if "--out" in a: out = a[a.index("--out") + 1]
    if "--qemu-args" in a: extra = shlex.split(a[a.index("--qemu-args") + 1])
    sport = int(os.environ.get("QS_PORT", "4555")); mport = sport + 1
    cmd = [os.environ.get("QEMU", "qemu-system-x86_64"), "-M", "q35", "-m", "2G", "-display", "none", "-no-reboot",
           "-serial", f"tcp:127.0.0.1:{sport},server=on,wait=on",
           "-monitor", f"tcp:127.0.0.1:{mport},server=on,wait=off"]
    if iso != "none": cmd += ["-cdrom", iso]
    cmd += extra
    q = subprocess.Popen(cmd)
    s = None
    for _ in range(100):
        try: s = socket.create_connection(("127.0.0.1", sport)); break
        except OSError: time.sleep(0.1)
    if s is None: q.kill(); print("cannot connect to serial"); return 1
    s.settimeout(0.2)
    buf = bytearray()
    live = open(out, "wb")  # written as it arrives: the transcript survives an interrupted run
    def pump():
        try:
            d = s.recv(65536)
            if d: buf.extend(d); live.write(d); live.flush()
        except socket.timeout: pass
        except OSError: pass
    def monitor(c):
        try:
            m = socket.create_connection(("127.0.0.1", mport)); m.settimeout(1)
            time.sleep(0.2); m.sendall((c + "\n").encode()); time.sleep(0.5)
            try:
                r = m.recv(65536)
                if os.environ.get("QS_MONOUT"): sys.stdout.write(r.decode(errors="replace")); sys.stdout.flush()
            except OSError: pass
            m.close()
        except OSError as e: print("MON error", e)
    seen = 0
    failed = False
    try:
        for line in open(script, encoding="utf-8"):
            line = line.rstrip("\n")
            if not line or line.startswith("#"): continue
            op, _, arg = line.partition(" ")
            if op == "WAIT":
                t0 = time.time(); ok = False
                while time.time() - t0 < float(os.environ.get("QS_WAIT", "300")):
                    pump()
                    i = buf.find(arg.encode(), seen)
                    if i >= 0: seen = i + len(arg); ok = True; break
                    if q.poll() is not None: break
                print(f"WAIT {arg}: {'ok' if ok else 'TIMEOUT'}")
                if not ok: failed = True; break
            elif op == "SEND":
                t = arg[:-2] + "\r" if arg.endswith("\\n") else arg
                if t.startswith("^") and len(t) == 2: t = chr(ord(t[1]) & 31)  # ^Z
                for ch in t:
                    s.sendall(ch.encode()); time.sleep(0.004)
                pump()
            elif op == "SLEEP":
                t0 = time.time()
                while time.time() - t0 < float(arg): pump()
            elif op == "MON":
                monitor(arg)
        t0 = time.time()
        while time.time() - t0 < 1: pump()
    finally:
        live.close()
        q.terminate()
        try: q.wait(5)
        except subprocess.TimeoutExpired: q.kill()
    return 1 if failed else 0

if __name__ == "__main__":
    sys.exit(main())
