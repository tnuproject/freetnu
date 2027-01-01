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
vm = start("2-old")
try:
    vm.ok(f"mkdir -p /var/tnu-update/incoming; curl -sSf -o /var/tnu-update/incoming/{b} http://10.0.2.2:{PORT + 5}/{b}", "the bundle is there", 300)
    print(vm.run(f"(tnu-update apply -y /var/tnu-update/incoming/{b} > /root/out 2>&1 & echo $! > /root/pid); for i in $(seq 1 3000); do grep -q '3/5' /root/out && break; sleep 0.1; done; kill -9 $(cat /root/pid); sleep 1; cat /root/out", 900)[1][-500:])
    vm.off("sync; poweroff", 120)
finally: vm.kill()
ins.fsck(hd, "after it was stopped", lost=True)
vm = start("3-half")
try:
    o = vm.run("uname -r; grep VERSION_ID /etc/os-release; ls -ld /bin /lib64")[1]; print(o); check(f'"{NEW}"' in o or f"={NEW}" in o, "the files are the new ones", o)
    if f"freetnu-{NEW}" in o: print("  (the kernel was there already)")
    else:
        check(o.count(" -> ") == 2, "one directory for programs", o)
        o = vm.run("tnu-update check")[1]; check("available" in o, "it knows that it is not finished", o)
        rc, o = vm.run("tnu-update apply -y", 900); check(rc == 0, "it is finished", o[-900:]); print(o[-500:])
    vm.off("sync; poweroff", 120)
finally: vm.kill()
ins.fsck(hd, "after it was finished", lost=True)
vm = start("4-whole")
try:
    o = vm.run("uname -r; tnu-update check; ls -ld /bin /lib64; bootctl list | grep -c failed")[1]; check(f"freetnu-{NEW}" in o and "available" not in o and o.count(" -> ") == 2, "the new kernel and the new system", o)
    vm.off("sync; poweroff", 120)
finally: vm.kill()
os.unlink(hd)
print(f"\n{len(fails)} failed" if fails else "\nall passed")
for f in fails: print("  " + f)
sys.exit(bool(fails))
