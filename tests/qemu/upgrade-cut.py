#!/usr/bin/env python3
"""The program of an older FreeTNU is stopped in the middle of an update (no
memory, no current): the system starts, says that the update is not finished, and
finishes it.

usage: tests/qemu/upgrade-cut.py --iso OLD-SERVER.iso --bundle NEW.tnuup
"""
import importlib.util, os, sys, time
here = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, here)
import net_test
from net_test import VM, check, fails
s = importlib.util.spec_from_file_location("ins", here + "/install-server.py"); ins = importlib.util.module_from_spec(s); s.loader.exec_module(ins)
import functools, http.server, threading
a = sys.argv[1:]; opt = lambda n: a[a.index(n) + 1]
PORT = ins.PORT; OUT = ins.OUT = net_test.OUT = f"build/test/upcut-{PORT}"; ins.KEY = f"{OUT}/key"
net_test.ISO = ins.ISO = opt("--iso"); BUNDLE = os.path.abspath(opt("--bundle")); b = os.path.basename(BUNDLE); NEW = b.split("-")[1]
os.makedirs(OUT, exist_ok=True)
class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *x): pass
threading.Thread(target=http.server.ThreadingHTTPServer(("127.0.0.1", PORT + 5), functools.partial(Quiet, directory=os.path.dirname(BUNDLE))).serve_forever, daemon=True).start()

def start(name):
    # (no way out of this computer: what was brought is what there is)
    vm = VM(name, PORT, ins.drives(hd, bus="virtio") + ["-nic", "user,model=virtio-net-pci", "-smp", "4"], iso=False, mem="2G")
    ins.login(vm, ins.USER, ins.PW)
    vm.type("sudo id; echo SU\"DO\""); vm.wait("assword", 40); vm.type(ins.PW); vm.wait("SUDO", 40)
    vm.type("sudo tsh"); vm.wait("$ ", 30); vm.run("stty -echo 2>/dev/null; true")
    return vm

hd = ins.disk("system", "12G")
img = ins.files({"c": ins.conf(ins.key(), disk=ins.DEV["virtio"][0], net="dhcp", net_addr=None, net_gw=None, net_dns=None)})
vm = ins.live("1-install", hd, img, bus="virtio")
try: rc, out = ins.install(vm, "c"); check(rc == 0, "the old version is installed", out[-600:]); vm.off("poweroff", 60)
finally: vm.kill()
def cut(vm, when, what):
    """Stops the program when `when` is true, and starts the computer again."""
    print(vm.run(f"cp /usr/bin/tpkg /root/tpkg.old; (tnu-update apply -y /var/tnu-update/incoming/{b} > /root/out 2>&1 & echo $! > /root/pid); while ! {when}; do :; done; kill -9 $(cat /root/pid); sleep 1; echo; tail -3 /root/out", 900)[1][-300:])
    vm.off("sync; poweroff", 120)
state = lambda vm: vm.run("uname -r; grep VERSION_ID /etc/os-release; ls -ld /bin /lib64 2>&1; tnu-update check")[1]

vm = start("2-old")
try:
    vm.ok(f"mkdir -p /var/tnu-update/incoming; curl -sSf -o /var/tnu-update/incoming/{b} http://10.0.2.2:{PORT + 5}/{b}", "the bundle is there", 300)
    cut(vm, "{ sleep 0.2; ! cmp -s /usr/bin/tpkg /root/tpkg.old; }", "among the files")
finally: vm.kill()
ins.fsck(hd, "stopped among the files", lost=True)
vm = start("3-among")
try:
    o = state(vm); print(o); check("freetnu-0.7" in o and f"VERSION_ID={NEW}" not in o, "stopped among the files: it is still the old version", o); check("available" in o, "the update is offered again", o)
    # (the startup partition is mounted for reading only: the kernel cannot be written)
    o = vm.run("mkdir -p /mnt/e; mount -t vfat -o ro $(ls /dev/[vs]da2 /dev/nvme0n1p2 2>/dev/null | head -1) /mnt/e && tnu-update apply -y", 900)[1]
    check("could not write the kernel" in o, "it says that the kernel could not be written", o[-900:])
    vm.off("umount /mnt/e; sync; poweroff", 120)
finally: vm.kill()
ins.fsck(hd, "without its kernel", lost=True)
vm = start("4-before")
try:
    o = state(vm); print(o); check(f"VERSION_ID={NEW}" in o, "the files are the new ones", o)
    check(f"freetnu-{NEW}" not in o, "the old kernel runs", o)
    check(o.count(" -> ") == 0, "the directories wait for the new kernel", o); check("available" in o, "it knows that it is not finished", o)
    rc, o = vm.run("tpkg update >/dev/null 2>&1; tpkg upgrade -y", 300); print(o[-300:]); check("has not come to its end" in o or "0 upgraded" in o, "the packages are not exchanged on half a system", o[-600:])
    rc, o = vm.run("tnu-update apply -y", 900); check(rc == 0 and "4/5" in o, "it is finished", o[-900:]); print(o[-500:])
    vm.off("sync; poweroff", 120)
finally: vm.kill()
ins.fsck(hd, "after it was finished", lost=True)
vm = start("5-whole")
try:
    vm.ok("grep 'universev2 glibc$' /etc/tpkg/sources.list", "the packages come from the new part of the repository")
    o = state(vm); check(f"freetnu-{NEW}" in o and "available" not in o and o.count(" -> ") == 2, "the new kernel and the new system", o)
    vm.off("sync; poweroff", 120)
finally: vm.kill()
os.unlink(hd)
print(f"\n{len(fails)} failed" if fails else "\nall passed")
for f in fails: print("  " + f)
sys.exit(bool(fails))
