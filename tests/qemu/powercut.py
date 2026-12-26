#!/usr/bin/env python3
"""powercut.py ISO [KIND...]: a program writes files to an ext4 disk that was
made slow and says which are safe; the machine is killed in the middle; then
the disk is checked: once the journal is replayed e2fsck finds nothing wrong,
and every file that was said to be safe holds what it should.
KIND: ide-hd, nvme, virtio-blk-pci, scsi-hd (virtio-scsi), usb-storage (all: the default). Needs e2fsprogs, zig and
tests/progs/build.sh. QEMU: the emulator; BPS: bytes a second the disk writes."""
import os, random, subprocess, sys, tempfile, threading, time
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
P = os.environ.get("E2FSPROGS", "/opt/homebrew/opt/e2fsprogs/sbin")
HERE = {}

def machine(iso, img, kind, secs):
    """Boots, writes, and is killed `secs` after the first file was safe. Returns what was said."""
    dev = {"nvme": ["-device", "nvme,serial=x,drive=e"], "usb-storage": ["-device", "qemu-xhci", "-device", "usb-storage,drive=e"], "scsi-hd": ["-device", "virtio-scsi-pci", "-device", "scsi-hd,drive=e"]}.get(kind, ["-device", kind + ",drive=e"])
    node = {"nvme": "nvme0n1", "virtio-blk-pci": "vda"}.get(kind, "sda")
    q = subprocess.Popen([os.environ.get("QEMU", "qemu-system-x86_64"), "-M", "q35", "-m", "1G", "-smp", "4", "-cpu", "max", "-display", "none", "-monitor", "none", "-serial", "stdio", "-nic", "none", "-cdrom", iso, "-boot", "d",
        "-drive", f"file={img},format=raw,if=none,id=e,throttling.bps-write={os.environ.get('BPS', '20000000')}", *dev], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    text = bytearray(); alive = [True]
    def read():
        while b := q.stdout.read1(65536): text.extend(b)
        alive[0] = False
    threading.Thread(target=read, daemon=True).start()
    def wait(what, t):
        end = time.time() + t
        while time.time() < end and alive[0]:
            if what in text: return True
            time.sleep(.05)
        return False
    def say(s): q.stdin.write(s.encode() + b"\n"); q.stdin.flush()
    try:
        if not wait(b"login:", 90): return None, text
        say("root"); wait(b"assword", 10); say("freetnu"); wait(b"# ", 15)
        say(f"while [ ! -b /dev/{node} ]; do sleep 1; done; umount /dev/{node} 2>/dev/null; mount /dev/{node} /mnt && /mnt/powercut /mnt")
        if not wait(b"SAFE 1 ", 30): return None, text
        time.sleep(secs)
        return bytes(text), text
    finally: q.kill(); q.wait()

def one(iso, kind, out):
    d = tempfile.mkdtemp(prefix="powercut."); t = d + "/tree"; os.makedirs(t); img = d + "/disk.img"; secs = random.uniform(3, 9)
    subprocess.run(["cp", ROOT + "/build/test/progs/bin/powercut", t], check=True)
    subprocess.run([P + "/mke2fs", "-q", "-F", "-t", "ext4", "-E", "root_owner=0:0", "-d", t, img, "600M"], check=True)
    said, raw = machine(iso, img, kind, secs)
    if said is None: out[kind] = (False, "the machine did not get so far", bytes(raw[-300:]).decode("latin1")); return
    # (what was printed when it was killed may be cut in the middle)
    lines = said.decode("latin1").replace("\r", "").split("\n")[:-1]
    open(d + "/said.txt", "w").write("\n".join(lines) + "\n")
    subprocess.run([P + "/e2fsck", "-y", "-E", "journal_only", img], capture_output=True)
    f = subprocess.run([P + "/e2fsck", "-fn", img], capture_output=True, text=True); os.makedirs(d + "/root")
    subprocess.run([P + "/debugfs", "-R", f"rdump / {d}/root", img], capture_output=True)
    c = subprocess.run([HERE["check"], "check", d + "/root"], stdin=open(d + "/said.txt"), capture_output=True, text=True)
    ok = f.returncode == 0 and c.returncode == 0
    out[kind] = (ok, f"cut after {secs:.1f} s; e2fsck: {'ok' if f.returncode == 0 else f.stdout[:600]}; {c.stdout.strip()}", "" if ok else d)
    if ok: subprocess.run(["rm", "-rf", d])

def main():
    if len(sys.argv) < 2: sys.exit(__doc__)
    kinds = sys.argv[2:] or ["ide-hd", "nvme", "virtio-blk-pci", "scsi-hd", "usb-storage"]; out = {}
    HERE["check"] = tempfile.mkdtemp(prefix="powercut.") + "/check"; subprocess.run(["zig", "cc", "-O2", ROOT + "/tests/progs/powercut.c", "-o", HERE["check"]], check=True)
    l = [threading.Thread(target=one, args=(sys.argv[1], k, out)) for k in kinds]
    for t in l: t.start()
    for t in l: t.join()
    for k in kinds: r = out.get(k, (False, "no result", "")); print("ok  " if r[0] else "FAIL", k + ":", *r[1:])
    sys.exit(0 if all(out.get(k, (False,))[0] for k in kinds) else 1)
main()
