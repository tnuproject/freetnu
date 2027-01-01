#!/usr/bin/env python3
"""USB, input, cameras and sound: every script of tests/qemu for them with the
devices it needs, and what has to come out.

usage: tests/qemu/usb_test.py ISO [CASE...]      (no CASE: all; -l: list them)
Needs build/test/progs/progs.img (tests/progs/build.sh) and, for most cases, a
QEMU with the devices of tests/qemu/devices (QEMU=, docs/testing.md).
Environment: QS_PORT (first port, 4900), JOBS (machines at a time, 2), KEEP (directory for the logs)."""
import http.server, hashlib, os, re, shutil, subprocess, sys, tempfile, threading
from concurrent.futures import ThreadPoolExecutor
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(os.path.dirname(HERE))
PROGS = f"-drive file={ROOT}/build/test/progs/progs.img,format=raw,if=ide,index=1,snapshot=on "
X = "-device qemu-xhci,id=x "

def after(log, mark):  # what a program printed after the line that has `mark`
    return log[log.rfind(mark):] if mark in log else ""
def drive(t, name, mb):
    p = f"{t}/{name}.img"
    with open(p, "wb") as f: f.truncate(mb << 20)
    return f"-drive if=none,id={name},format=raw,file={p} "

def usb(t):
    return X.replace("id=x", "id=x0") + "-device nec-usb-xhci,id=x1 -device usb-testkbd,id=k1,bus=x0.0,port=1,fail=2 -device usb-hub,id=hub,bus=x0.0,port=2 " \
        "-device usb-testkbd,id=k2,bus=x0.0,port=2.1,ioerr=3 -device usb-testkbd,id=k3,bus=x0.0,port=2.2,fail=1,stall=4 -device usb-mouse,id=m,bus=x1.0,port=1 "
def usb_ok(log):
    first = after(log.split("AA2")[0], "/proc/driver/usb"); third = log.split("AA2")[-1].split("AA3")[0]; last = log.split("AA4")[-1]
    keys = lambda s: len(re.findall(r"(?i)keyboard", s))
    return [("three keyboards and a mouse", keys(first) >= 3), ("one came, one went", keys(third) >= 3), ("without the hub", 0 < keys(last.split("AA5")[0])), ("keys arrived", bool(re.search(r"\s[1-9]\d* .*/tmp/ev", log)))]

def disks(t): return X + drive(t, "d1", 32) + drive(t, "d2", 32) + drive(t, "d3", 40).replace("raw,", "raw,throttling.bps-total=3000000,") + "-device usb-storage,id=u1,bus=x.0,drive=d1,port=1 -device usb-hub,bus=x.0,port=2 -device usb-storage,id=u2,bus=x.0,drive=d2,port=2.1 "
def disks_ok(log): return [("both keep what is written", "sda SAME" in log and "sdb SAME" in log), ("a new one is there", "40M" in after(log, "AA1")), ("and goes while it is written", "WRITTEN 1" in after(log, "AA3") and "40M" not in after(log, "AA3"))]

def uas(t):
    a = drive(t, "d1", 128) + drive(t, "d2", 128); m = shutil.which("mke2fs") or "/opt/homebrew/opt/e2fsprogs/sbin/mke2fs"
    for d in ("d1", "d2"): subprocess.run([m, "-q", "-t", "ext4", "-b", "4096", f"{t}/{d}.img"], check=True)
    return X + a + "-device usb-uas,id=u,bus=x.0 -device scsi-hd,bus=u.0,drive=d1,logical_block_size=4096,physical_block_size=4096 " + drive(t, "d3", 128).replace("raw,", "raw,throttling.bps-total=20000000,") + "-device usb-uas,id=w,bus=x.0 -device scsi-hd,bus=w.0,drive=d3 -device qemu-xhci,id=y,p3=0 -device usb-uas,id=v,bus=y.0 -device scsi-hd,bus=v.0,drive=d2 "
def uas_ok(log):
    b, c = after(log.split("ATHREE")[0], "ATWO"), after(log, "AFIVE")
    return [("several commands at a time", "with several commands at a time" in log), ("both keep what is written", "a SAME" in log and "c SAME" in log), ("reading and writing side by side", len(set(re.findall(r"^([0-9a-f]{32})  -", b, re.M))) == 1 and re.search(r"^300$", b, re.M) is not None),
            ("nothing had to be done again", "begins anew" not in log and "failed" not in log.split("AFIVE")[0].split("AONE")[-1]), ("one is gone, the other stays", "WRITTEN 1" in c and "sdc" in c.split("NAME")[-1] and "sdb" not in c.split("NAME")[-1].split("AFIVE")[0].split("[ ")[0])]

def bridges(plain, *hows, bus="qemu-xhci,id=x,p2=10,p3=10", more=""):  # (how, at which transfer): some while they are written, some while they are read
    return lambda t: f"-device {bus} " + "".join(f"-device usb-testuas,bus=x.0,port={i + 1},how={h},fail={n},plain={plain}{more} " for i, (h, n) in enumerate(hows))
def bridges_ok(n, words):
    def f(log):
        d = after(log, "ATHREE")
        return [("nothing is lost", len(set(re.findall(r"/dev/sd(.) SAME", log))) == n), ("nor a second time", len(set(re.findall(r"/dev/sd(.) AGAIN", log))) == n),
                ("it is said what went wrong", all(w in d for w in words)), ("no command was wrong", not re.search("BAD C|TWO PACKETS", log)), ("no fault", not re.search(r"^\[.*(guard:|panic)", d, re.M))]
    return f

def slept(t, many=False):
    a = drive(t, "d1", 64) + drive(t, "d2", 64); m = shutil.which("mke2fs") or "/opt/homebrew/opt/e2fsprogs/sbin/mke2fs"
    for d in ("d1", "d2"): subprocess.run([m, "-q", "-t", "ext4", f"{t}/{d}.img"], check=True)
    if many: return X + a + "-device usb-uas,id=u,bus=x.0,port=1 -device scsi-hd,bus=u.0,drive=d1,serial=ONE -device usb-uas,id=v,bus=x.0,port=2 -device scsi-hd,bus=v.0,drive=d2,serial=TWO -device usb-kbd,bus=x.0,port=3 "
    return X + a + "-device usb-hub,bus=x.0,port=1 -device usb-storage,bus=x.0,port=1.1,drive=d1,serial=ONE -device usb-storage,bus=x.0,port=2,drive=d2,serial=TWO -device usb-kbd,bus=x.0,port=3 "
def slept_ok(log):
    sums = re.findall(r"^([0-9a-f]{32})  -", log, re.M)
    return [("what was written is there after both", len(sums) == 3 and len(set(sums)) == 1), ("it slept twice", len(re.findall(r"PM: suspend exit$", log, re.M)) == 2), ("the disks can be written", bool(re.search("^new$", log, re.M)))]

def events(log, n):
    import base64
    m = re.search(rf"BEGIN{n}\s+([A-Za-z0-9+/=\s]*?)END{n}", log); b = base64.b64decode(re.sub(r"\s", "", m[1])) if m else b""
    import struct
    return [struct.unpack("<qqHHi", b[i:i + 24])[2:] for i in range(0, len(b) - 23, 24)]
def mouse_ok(log):  # (the clicks begin when the mouse is set up: the first and last one may be cut)
    import base64, struct
    m = re.search(r"BEGIN1\s+([A-Za-z0-9+/=\s]*?)END1", log); b = base64.b64decode(re.sub(r"\s", "", m[1])) if m else b""
    e = events(log, 0) + events(log, 1); left = [v for t, c, v in e if t == 1 and c == 0x110]
    at = [s + u / 1e6 for s, u, t, c, v in struct.iter_unpack("<qqHHi", b[:len(b) // 24 * 24]) if t == 1 and c == 0x110]
    return [("a click and its end by turns", len(left) >= 3 and all(x != y for x, y in zip(left, left[1:]))), ("each of two seconds", all(1.7 < y - x < 2.6 for x, y in zip(at, at[1:]))),
            ("no key", not [c for t, c, v in e if t == 1 and c < 0x100])]

def phone_ok(log):
    a = after(log.split("AA2")[0], "AA1"); b = after(log.split("AA3")[0], "AA2")
    return [("the first one stays", a.count(": new high-speed USB device 46f4:0cb6: for the drivers") == 1 and "disconnected" not in a), ("the second one is left alone", "has left 3 times in a row" in b and "46f4:0cb6: left alone" in b)]

def jpeg(t):
    p = f"{t}/p.jpg"; import struct
    ppm = b"P6 640 480 255\n" + bytes((x * 255 // 640, y * 255 // 480, 128)[c] for y in range(480) for x in range(640) for c in range(3))
    subprocess.run([shutil.which("cjpeg") or "/opt/homebrew/bin/cjpeg", "-outfile", p], input=ppm, check=True); return p
def camera(t): return PROGS + X + f"-device usb-testcam,bus=x.0,jpeg={jpeg(t)} "

def pad(*a, dev=""):
    def f(t):
        subprocess.run([sys.executable, f"{HERE}/ssdt.py", f"{t}/ssdt.bin", *a], check=True)
        return PROGS + f"-acpitable sig=SSDT,rev=2,data={t}/ssdt.bin -device testpad,addr=0x15{dev} "
    return f
def pad_ok(log): return [("fingers move", len(re.findall(r"^\s*\d+ ", after(log, "AA2"), re.M)) > 6), ("touchpad", bool(re.search("(?i)touchpad", log)))]
def screen_ok(log): return [("a finger moves, also after sleep", len(re.findall(r"^3:53=\d+ 3:54=\d+ ", log, re.M)) >= 12), ("it slept", "suspend exit" in log), ("no fault", "guard:" not in log)]

def mics(t):
    subprocess.run([sys.executable, f"{HERE}/nhlt.py", f"{t}/nhlt.bin"], check=True)
    return PROGS + f"-acpitable sig=NHLT,data={t}/nhlt.bin -device intel-hda-dsp,id=h -device hda-output,bus=h.0 "

def card(t):
    a = drive(t, "card", 64); m = shutil.which("mke2fs") or "/opt/homebrew/opt/e2fsprogs/sbin/mke2fs"
    subprocess.run([m, "-q", "-t", "ext4", f"{t}/card.img"], check=True)
    return "-device sdhci-pci " + a + "-device sd-card,drive=card -fw_cfg name=opt/freetnu.cmdline,string=bsdmmc "

def iphone(t):
    f = os.urandom(1) * (3 << 20) + os.urandom(3 << 20); s = hashlib.sha256(f).hexdigest()
    class H(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            b = f if self.path == "/f" else (s + "  /tmp/f\n").encode()
            self.send_response(200); self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b)
        def do_PUT(self):
            n = int(self.headers["Content-Length"]); b = b""
            while len(b) < n:
                d = self.rfile.read(min(65536, n - len(b)))
                if not d: break
                b += d
            r = b"SENT-WELL\n" if hashlib.sha256(b).hexdigest() == s else b"SENT-BROKEN\n"
            self.send_response(200); self.send_header("Content-Length", str(len(r))); self.end_headers(); self.wfile.write(r)
        def log_message(self, *a): pass
    h = http.server.ThreadingHTTPServer(("127.0.0.1", 18477), H); threading.Thread(target=h.serve_forever, daemon=True).start()
    iphone.server = h
    return X + "-netdev user,id=n9 "
def iphone_ok(log):
    iphone.server.shutdown(); iphone.server.server_close()
    sums = re.findall(r"^([0-9a-f]{64})  /tmp/f", log, re.M)
    return [("files arrive", len(sums) >= 4 and len(set(sums)) == 1), ("and are sent", log.count("SENT-WELL") == 2)]

def usbfs_ok(log):
    g = re.search(r"^longest pause: ([\d.]+) ms", log, re.M); a, b = after(log.split("AFIVE")[0], "AFOUR"), log.split("AFIVE")[-1]
    return [("programs with 64 and with 32 bits", len(re.findall("^DEVCHECK-OK usbfs", log, re.M)) == 2),
            ("nobody waits while something is plugged in" + (f" ({g[1]} ms)" if g else ""), bool(g) and float(g[1]) < 100), ("the hub and what is on it came", "of the hub in slot" in a), ("and went", "disconnected after" in b)]

def fail_ok(w):
    def f(log):
        b = log.split("ATWO")[-1].split("ATHREE")[0]
        return [("the first is ended", "the program is ended" in b), ("the next one works", "DEVCHECK-OK usbfs" in b and "DEVCHECK-OK sound" in b)]
    return f

ok = lambda *words: lambda log: [(w, bool(re.search(w, log, re.M))) for w in words]
# name: (script, arguments, verdict)
# what the three kinds of Microsoft's controllers have to hear: both motors, none, the weak one
SHAKEN = [["00 08 00 ff 80 00 00 00", "00 08 00 00 00 00 00 00", "00 08 00 00 40 00 00 00"],
          ["00 01 0f c0 00 ff 80 00 00 00 00 00", "00 01 0f c0 00 00 00 00 00 00 00 00", "00 01 0f c0 00 00 40 00 00 00 00 00"],
          ["09 00 .. 09 00 0f 00 00 64 33 ff 00 ff", "09 00 .. 09 00 0f 00 00 00 00 ff 00 ff", "09 00 .. 09 00 0f 00 00 00 1a ff 00 ff"]]
CASES = {
    "devcheck": ("devcheck", lambda t: PROGS + "-audiodev none,id=a -device intel-hda -device hda-duplex,audiodev=a ", ok("DEVCHECK-OK sound", "DEVCHECK-OK hid", "\nanna hears", "\neva stays out", "\neva audio video", "\neva video")),
    "usbfs": ("usbfs", lambda t: PROGS + X + "-device usb-ccid,bus=x.0,port=1 -device usb-mouse,bus=x.0,port=2 ", usbfs_ok),
    **{f"fail-{w}": ("usbfs-fail", lambda t, w=w: PROGS + X + "-device usb-ccid,bus=x.0,port=1 -device usb-mouse,bus=x.0,port=2 -audiodev none,id=a -device intel-hda -device hda-duplex,audiodev=a "
        f"-fw_cfg name=opt/freetnu.cmdline,string=fail={w} ", fail_ok(w)) for w in ("usbfs", "snd")},
    "usb": ("usb", usb, usb_ok),
    "usb-disk": ("usb-disk", disks, disks_ok),
    # (a controller that goes by "TD Size"; one, and many transfers that never end)
    "usb-tdsize": ("usb-disk", disks, disks_ok, {"XHCI_TDSIZE": "1"}),
    **{f"usb-lost-{n}": ("usb-lost", lambda t: X + drive(t, "d1", 32) + "-device usb-storage,bus=x.0,drive=d1 ", ok("sda SAME", "AGAIN 0", "a command with .* does not end", *w), {"XHCI_LOSE": v}) for n, v, w in (("write", "300:1", ["WRITTEN 0"]), ("read", "1400:1", ["WRITTEN 0"]), ("all", "300:99999", ["does not answer any more", "the disk is back"]))},
    "uas": ("uas", uas, uas_ok),
    "uas-fail": ("uas-fail", bridges("on", (0, 0), (1, 150), (2, 170), (3, 190), (4, 210), (5, 900), (6, 0), (7, 200), (0, "0,luns=2")), bridges_ok(9, ("statuses has failed", "takes too long", "refuses a command", "data that comes has failed", "one command at a time"))),
    "uas-again": ("uas-fail", bridges("off", (0, 0), (1, 150), (2, 900), (3, 190), (4, 210), (5, 170)), bridges_ok(6, ("statuses has failed", "takes too long", "refuses a command", "data that goes has failed", "begins anew"))),
    "uas-slow": ("uas-fail", bridges("off", (0, 0), (1, 150), (2, 170), (3, 190), (4, 210), (5, 900), bus="qemu-xhci,id=x,p2=8,p3=0"), bridges_ok(6, ("statuses has failed", "takes too long", "refuses a command", "data that comes has failed", "begins anew"))),
    "uas-often": ("uas-fail", bridges("off", (4, 17), (4, 40), (1, 60), (3, 70), (5, 50), more=",often=on"), bridges_ok(5, ("statuses has failed", "refuses a command", "data that ", "begins anew"))),
    "uas-ehci": ("uas-fail", bridges("off", (0, 0), (1, 150), (4, 210), bus="usb-ehci,id=x"), bridges_ok(3, ("statuses has failed", "begins anew"))),
    "hidraw": ("hidraw", lambda t: PROGS + X + "-device usb-testhid,bus=x.0,port=1,id=key -device usb-kbd,bus=x.0,port=2 ", ok("HIDRAW-OK", "report 00 00 04 00", "ended: I/O error")),
    "usb-sleep": ("usb-sleep", slept, slept_ok),
    "uas-sleep": ("usb-sleep", lambda t: slept(t, True), slept_ok),
    "mouse": ("mouse", lambda t: X + "-device usb-testmouse,bus=x.0 ", mouse_ok),
    **{f"mousedown{i}": ("mousedown", lambda t, a=a: X + f"-device usb-testmouse,bus=x.0,down=1{a} ", ok("PASS")) for i, a in enumerate(("", ",boot=1", ",boot=2", ",full=1"))},
    "phone": ("phone", lambda t: X, phone_ok),
    "iphone": ("iphone", iphone, iphone_ok),
    "stick": ("stick", lambda t: X, ok(r"(?i)rtw")),
    "camera": ("camera", camera, ok("CAMERA-OK")),
    "twokeys": ("twokeys", lambda t: PROGS, ok("BOTH-OK")),
    "twokeys-usb": ("twokeys", lambda t: PROGS + X + "-device usb-kbd,bus=x.0 ", ok("BOTH-OK")),
    "inputdev": ("inputdev", lambda t: PROGS, ok("inputdev: all ok", "all ok\n[^F]*inputdev: all ok")),
    **{f"xpad{k}": ("xpad", lambda t, k=k: PROGS + X + f"-device usb-testxpad,kind={k} ", ok(r"FreeTNU Test Controller", "has shaken", *[f"xpad: told {m}" for m in SHAKEN[k]])) for k in range(3)},
    "touchpad": ("touchpad", pad(), pad_ok),
    "touchpad-irq": ("touchpad", pad("22", dev=",gsi=22"), pad_ok),
    "touchscreen": ("touchscreen", pad("40", "screen", dev=",screen=1"), screen_ok),
    "microphones": ("microphones", mics, ok("(?i)all ok|MIC-OK")),
    "sdcard": ("sdcard", card, ok("AONE")),
}

def run(iso, name, port, keep):
    script, args, verdict, more = (*CASES[name], {})[:4]; t = tempfile.mkdtemp(prefix="usb-test-")
    try:
        log = f"{keep or t}/{name}.log"
        a = args(t); a = ("" if "-smp" in a else "-smp 2 ") + "-cpu max " + a
        r = subprocess.run(["nice", sys.executable, f"{ROOT}/tools/qemu_script.py", iso, f"{HERE}/{script}.txt", "--out", log, "--qemu-args", a],
                           env={**os.environ, "QS_PORT": str(port), "QS_WAIT": os.environ.get("QS_WAIT", "100"), **more}, capture_output=True, text=True, errors="replace")
        if keep: open(f"{keep}/{name}.out", "w").write(r.stdout + r.stderr)
        text = open(log, "rb").read().decode(errors="replace").replace("\r", "") if os.path.exists(log) else ""
        text = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", text)
        bad = [w for w, good in verdict(text + "\n" + r.stderr) if not good]
        # (while a disk does not answer to a read, everything waits, up to ten seconds)
        bad += re.findall(r"KERNEL PANIC.*|SELF-TEST FAILED.*" + ("" if name in ("uas-again", "uas-slow", "usb-lost-all") else "|lockup:.*") + ("" if name.startswith("fail-") else r"|guard: .*"), text)[:3]
        if "TIMEOUT" in r.stdout: bad.append(re.search(".*TIMEOUT.*", r.stdout)[0])
        # what a simulated device says that a real one would not accept
        bad += re.findall(r".*\bERROR\b.*", r.stderr)[:3]
        return name, bad
    except Exception as e: return name, [repr(e)]
    finally: shutil.rmtree(t, ignore_errors=True)

def main():
    a = sys.argv[1:]
    if not a or a[0] == "-l": print(__doc__ if not a else "\n".join(CASES)); return 2 if not a else 0
    names = a[1:] or list(CASES); keep = os.environ.get("KEEP"); port = int(os.environ.get("QS_PORT", "4900")); failed = 0
    if keep: os.makedirs(keep, exist_ok=True)
    with ThreadPoolExecutor(int(os.environ.get("JOBS", "2"))) as ex:
        for f in [ex.submit(run, a[0], n, port + 2 * i, keep) for i, n in enumerate(names)]:
            n, bad = f.result(); failed += bool(bad); print(f"{n}: {'FAILED: ' + '; '.join(bad) if bad else 'ok'}", flush=True)
    return 1 if failed else 0
sys.exit(main())
