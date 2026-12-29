#!/usr/bin/env python3
"""A QEMU guest to drive by hand or from a script, over its serial console.

  vm.py start ISO [--disk FILE] [--cpu IvyBridge] [--mem 8G] [--boot d|c] [--uefi] [--no-tablet] [-- QEMU ARGS]
  vm.py wait TEXT [SECONDS]        until TEXT appears on the console
  vm.py login [USER PASSWORD]      root / freetnu by default
  vm.py run COMMAND [SECONDS]      print its output, exit with its status
  vm.py key KEY...                 press keys on the guest's keyboard (alt-n, ret, ...)
  vm.py type TEXT                  type text on the guest's keyboard
  vm.py click X Y                  move the pointer (needs a tablet) and click
  vm.py shot FILE.png              screenshot
  vm.py mon COMMAND                QEMU monitor command
  vm.py stop

The guest listens on ports P (serial) and P+1 (monitor), P from --port or
VM_PORT (4660). Its log and pid are in build/test/vm-P.*
"""
import json, os, re, random, shutil, signal, socket, struct, subprocess, sys, time, zlib
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
args = sys.argv[1:]
PORT = int(os.environ.get("VM_PORT", "4660"))
if args[:1] == ["--port"]: PORT = int(args[1]); args = args[2:]
BASE = os.path.join(ROOT, "build", "test", f"vm-{PORT}")
CLEAN = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]|\x1b[()][A-Z0-9]|\r")

def connect(port, wait=5):
    end = time.time() + wait
    while True:
        try: return socket.create_connection(("127.0.0.1", port), 2)
        except OSError:
            if time.time() > end: raise
            time.sleep(.2)

def read_until(s, done, secs):
    buf, end = "", time.time() + secs
    s.settimeout(.3)
    while time.time() < end:
        try: d = s.recv(65536)
        except socket.timeout: continue
        if not d: return buf, False
        buf += d.decode("utf-8", "replace")
        if done(CLEAN.sub("", buf)): return CLEAN.sub("", buf), True
    return CLEAN.sub("", buf), False

def mon(cmd):
    s = connect(PORT + 1)
    read_until(s, lambda t: "(qemu)" in t, 3)
    s.sendall(cmd.encode() + b"\n")
    out, _ = read_until(s, lambda t: "(qemu)" in t, 10)
    s.close()
    return "\n".join(out.split("\n")[1:-1])

def start(a):
    extra = []
    if "--" in a: i = a.index("--"); extra = a[i + 1:]; a = a[:i]
    o = {"--disk": None, "--cpu": "IvyBridge", "--mem": "8G", "--boot": "d", "--smp": "6"}
    uefi = "--uefi" in a
    tablet = [] if "--no-tablet" in a else ["-device", "usb-tablet"]
    a = [x for x in a if x not in ("--uefi", "--no-tablet")]
    iso, a = a[0], a[1:]
    while a: assert a[0] in o, a[0]; o[a[0]] = a[1]; a = a[2:]
    q = [os.environ.get("QEMU", "qemu-system-x86_64"), "-machine", "q35", "-cpu", o["--cpu"], "-m", o["--mem"], "-smp", o["--smp"], "-display", "none", "-vga", "std",
         "-no-reboot", "-boot", o["--boot"], "-serial", f"tcp:127.0.0.1:{PORT},server=on,wait=off,logfile={BASE}.log",
         "-monitor", f"tcp:127.0.0.1:{PORT+1},server=on,wait=off", "-qmp", f"unix:{BASE}.qmp,server=on,wait=off", "-device", "qemu-xhci", *tablet,
         "-netdev", "user,id=n0", "-device", "e1000e,netdev=n0"]
    # a real drive (/dev/sr0): as "-cdrom" QEMU asks it for its state at every read, which takes longer than the reading
    if iso.startswith("/dev/"): q += ["-blockdev", f"driver=raw,node-name=cd,read-only=on,cache.direct=on,file.driver=host_device,file.filename={iso},file.cache.direct=on", "-device", "ide-cd,drive=cd,bus=ide.2"]
    elif iso != "none": q += ["-cdrom", iso]
    if o["--disk"]: q += ["-drive", f"file={o['--disk']},if=none,id=d0", "-device", "ide-hd,drive=d0,bus=ide.0,serial=TESTDISK1"]
    if uefi:
        code = os.path.join(os.path.dirname(os.path.dirname(os.path.realpath(shutil.which("qemu-system-x86_64")))), "share/qemu/edk2-x86_64-code.fd")
        q += ["-drive", f"if=pflash,format=raw,readonly=on,file={code}"]
    p = subprocess.Popen(q + extra, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=open(BASE + ".err", "w"), start_new_session=True)
    open(BASE + ".pid", "w").write(str(p.pid))
    time.sleep(1)
    if p.poll() is not None: sys.exit(open(BASE + ".err").read())

def run(cmd, secs):
    s = connect(PORT)
    m = f"ZZ{random.randrange(10**6)}Q"
    s.sendall((cmd + (" " if cmd.rstrip().endswith("&") else "; ") + f'echo {m}""=$?\n').encode())
    out, ok = read_until(s, lambda t: re.search(m + r"=\d+", t), secs)
    s.close()
    out = re.sub(r"^.*?" + m + r'""=\$\?\n', "", out, count=1, flags=re.S)
    r = re.search(m + r"=(\d+)", out)
    print(out[:r.start()] if r else out, end="")
    if not ok: print(f"\n[vm.py: no answer after {secs:g} s]"); return 124
    return int(r.group(1))

def shot(png):
    ppm = BASE + ".ppm"
    if os.path.exists(ppm): os.unlink(ppm)
    mon("screendump " + ppm)
    for _ in range(50):
        if os.path.exists(ppm): break
        time.sleep(.1)
    time.sleep(.3)
    b = open(ppm, "rb").read()
    _, wh, _, px = b.split(b"\n", 3)
    w, h = map(int, wh.split())
    raw = b"".join(b"\0" + px[y * w * 3:(y + 1) * w * 3] for y in range(h))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    open(png, "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b""))

KEYS = {" ": "spc", "\n": "ret", "-": "minus", ".": "dot", "/": "slash", ",": "comma", "=": "equal", "_": "shift-minus", ":": "shift-semicolon", ";": "semicolon", ">": "shift-dot", "<": "shift-comma", "|": "shift-backslash", "\\": "backslash", "&": "shift-7", "*": "shift-8", "(": "shift-9", ")": "shift-0", "!": "shift-1", "@": "shift-2", "#": "shift-3", "$": "shift-4", "%": "shift-5", "+": "shift-equal", "'": "apostrophe", '"': "shift-apostrophe", "?": "shift-slash", "~": "shift-grave_accent", "`": "grave_accent", "[": "bracket_left", "]": "bracket_right", "{": "shift-bracket_left", "}": "shift-bracket_right"}
def main():
    if not args: sys.exit(__doc__)
    c, a = args[0], args[1:]
    if c == "start": start(a)
    elif c == "wait":
        s = connect(PORT)
        _, ok = read_until(s, lambda t: a[0] in t, float(a[1]) if len(a) > 1 else 120)
        sys.exit(0 if ok else f"vm.py: '{a[0]}' did not appear")
    elif c == "login":
        u, p = a or ("root", "freetnu")
        s = connect(PORT)
        s.sendall(u.encode() + b"\n"); read_until(s, lambda t: "assword" in t, 10)
        s.sendall(p.encode() + b"\n"); _, ok = read_until(s, lambda t: re.search(r"[#$] *$", t), 15)
        sys.exit(0 if ok else "vm.py: no prompt after the login")
    elif c == "run": sys.exit(run(a[0], float(a[1]) if len(a) > 1 else 30))
    elif c == "key":
        for k in a: mon("sendkey " + k); time.sleep(.15)
    elif c == "type":
        for ch in a[0]: mon("sendkey " + KEYS.get(ch, "shift-" + ch.lower() if ch.isupper() else ch)); time.sleep(.05)
    elif c == "click":
        r = re.search(rb"^(\d+) (\d+)$", open(BASE + ".ppm", "rb").read(40), re.M) if os.path.exists(BASE + ".ppm") else None
        w, h = (int(r[1]), int(r[2])) if r else (1280, 800)
        # the monitor's mouse_move is relative: absolute positions go through QMP
        q = socket.socket(socket.AF_UNIX); q.connect(BASE + ".qmp"); f = q.makefile("rw")
        def ask(cmd, **args):
            f.write(json.dumps({"execute": cmd, "arguments": args}) + "\n"); f.flush()
            while True:
                r = json.loads(f.readline())
                if "return" in r or "error" in r: return r
        f.readline(); ask("qmp_capabilities")
        ev = lambda *e: ask("input-send-event", events=list(e))
        ev(*({"type": "abs", "data": {"axis": n, "value": int(v) * 32767 // m}} for n, v, m in (("x", a[0], w), ("y", a[1], h)))); time.sleep(.2)
        for _ in range(int(a[2]) if len(a) > 2 else 1):
            for down in (True, False): ev({"type": "btn", "data": {"button": "left", "down": down}}); time.sleep(.08)
    elif c == "shot": shot(a[0])
    elif c == "mon": print(mon(" ".join(a)))
    elif c == "stop":
        try: os.kill(int(open(BASE + ".pid").read()), signal.SIGTERM)
        except (OSError, ValueError): pass
    else: sys.exit(__doc__)
try: main()
except OSError as e: sys.exit(f"vm.py: no machine answers on port {PORT}: {e}")
