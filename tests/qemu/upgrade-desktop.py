#!/usr/bin/env python3
"""An installed desktop of an older FreeTNU is updated with a local bundle, and
its packages change to those of the new base during the next start. Plasma has to
come up before, in between and afterwards, with the files of the user.

usage: tests/qemu/upgrade-desktop.py --iso OLD-KDE-DESKTOP.iso --bundle NEW-kde-desktop.tnuup [--keep]
                                     [--save DISK | --from DISK]

--save keeps the disk with the old version as it was installed, --from starts with it.

The packages come from universev2/out-glibc of this computer (REPO_DIR).
Transcripts, pictures and the disk: build/test/updesk-QS_PORT/. About an hour
without KVM.
"""
import functools, http.server, importlib.util, os, socket, subprocess, sys, threading, time
here = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, here)
import net_test
from net_test import VM, check, fails
s = importlib.util.spec_from_file_location("ins", here + "/install-server.py"); ins = importlib.util.module_from_spec(s); s.loader.exec_module(ins)

a = sys.argv[1:]
opt = lambda n: a[a.index(n) + 1]
PORT = ins.PORT; OUT = ins.OUT = net_test.OUT = f"build/test/updesk-{PORT}"; ins.KEY = f"{OUT}/key"
net_test.ISO = ins.ISO = opt("--iso"); BUNDLE = os.path.abspath(opt("--bundle"))
os.makedirs(OUT, exist_ok=True)
REPO = os.environ.get("REPO_DIR", "universev2/out-glibc")

class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *x): pass
    def do_GET(self):
        # (what is not here is in the releases)
        f = self.translate_path(self.path)
        if f.endswith(".tpkg") and not os.path.exists(f):
            os.makedirs(os.path.dirname(f), exist_ok=True); t = f"{f}.{threading.get_ident()}"
            if subprocess.run(["curl", "-fsSL", "--retry", "4", "-o", t, "https://github.com/tnuproject/universev2/releases/download" + self.path]).returncode == 0: os.replace(t, f)
        super().do_GET()
def serve(d, port):
    h = http.server.ThreadingHTTPServer(("127.0.0.1", port), functools.partial(Quiet, directory=d)); threading.Thread(target=h.serve_forever, daemon=True).start()
serve(os.path.dirname(BUNDLE), PORT + 5); serve(REPO, PORT + 6)

MON = f"/tmp/updesk-{PORT}.mon"
def picture(name):
    m = socket.socket(socket.AF_UNIX); m.connect(MON); m.settimeout(5)
    try:
        m.recv(4096); m.sendall(f"screendump {os.path.abspath(OUT)}/{name}.ppm\n".encode()); time.sleep(3); m.recv(65536)
    except OSError: pass
    m.close()

def start(name):
    if os.path.exists(MON): os.unlink(MON)
    vm = VM(name, PORT, ins.drives(hd, bus="virtio") + ["-nic", "user,model=virtio-net-pci", "-smp", "6", "-monitor", f"unix:{MON},server=on,wait=off"], iso=False, mem="4G")
    vm.wait("login:", 3600); vm.type("root"); vm.wait("assword", 60); vm.type(ins.PW); vm.wait("# ", 120)
    vm.run("stty -echo 2>/dev/null; dmesg -n 1; true")
    return vm

def plasma(vm, what):
    o = vm.run("for i in $(seq 1 120); do pidof plasmashell > /dev/null && break; sleep 5; done; sleep 90; pidof plasmashell kwin_wayland | wc -w; ps aux | grep -c '[p]lasmashell'", 1200)[1]
    picture(what.replace(" ", "-")); check("\n1" in "\n" + o and not o.startswith("0"), f"{what}: Plasma is there", o + vm.run("bootctl logs sddm -n 15; ls /home/anna/.local/share/sddm; tail -20 /home/anna/.local/share/sddm/wayland-session.log")[1][-2000:])

def mine(vm, what):
    check(vm.run("cd /home/anna && sha256sum -c /root/sums | grep -vc OK$; cd /")[1].strip() == "0", f"{what}: the files of the user are the same")
    o = vm.run("grep -c MINE /etc/hosts; grep MINE /home/anna/.config/mine.conf; stat -c %U:%a /home/anna/secret; id anna")[1]
    check("1\nMINE" in o and "anna:600" in o and "wheel" in o, f"{what}: settings, owner, groups", o)

hd = ins.disk("system", "24G")
img = ins.files({"c": ins.conf(ins.key(), disk=ins.DEV["virtio"][0], net="dhcp", net_addr=None, net_gw=None, net_dns=None, net_dev=None, profile="desktop", roles=None, root_password=ins.PW, ssh_key=None, ssh_password=None, firewall=None)})
if "--from" in a: subprocess.run(["cp", "-c" if sys.platform == "darwin" else "--sparse=always", opt("--from"), hd], check=True)
else:
    vm = ins.live("1-install", hd, img, bus="virtio", mem="4G", more=("-smp", "6"))
    try:
        rc, out = ins.install(vm, "c", 3000); check(rc == 0, "the old version is installed", out[-900:])
        vm.off("poweroff", 300)
    finally: vm.kill()
if fails: sys.exit(1)
if "--save" in a: subprocess.run(["cp", "-c" if sys.platform == "darwin" else "--sparse=always", hd, opt("--save")], check=True)

vm = start("2-old")
try:
    vm.run("mkdir -p /etc/sddm.conf.d; printf '[Autologin]\\nUser=anna\\nSession=plasma\\n' > /etc/sddm.conf.d/zz-trial.conf; bootctl restart sddm", 120)
    vm.run("cd /home/anna; mkdir -p .config Documents; for i in $(seq 1 100); do head -c $((i * 997)) /dev/urandom > Documents/file$i; done; echo MINE > .config/mine.conf; echo x > secret; chmod 600 secret; chown -R anna:anna /home/anna; sha256sum Documents/* .config/mine.conf secret > /root/sums; echo '# MINE' >> /etc/hosts; cd /", 120)
    plasma(vm, "before"); mine(vm, "before")
    b = os.path.basename(BUNDLE)
    vm.ok(f"curl -sSf -o /root/{b} http://10.0.2.2:{PORT + 5}/{b}", "the bundle is there", 600)
    rc, out = vm.run(f"tnu-update apply -y /root/{b}", 2400); check(rc == 0 and "new kernel written" in out, "the update is applied by the old program", out[-900:]); print(out[-500:])
    vm.off("sync; poweroff", 300)
finally: vm.kill()
ins.fsck(hd, "after the update", lost=True)
if fails: sys.exit(1)

vm = start("3-new")
try:
    v = vm.run("grep VERSION_ID /etc/os-release; cat /proc/sys/kernel/osrelease")[1]; check("freetnu-0.7" not in v and "0.7." not in v, "the new system and the new kernel", v)
    mine(vm, "new system, old packages"); plasma(vm, "new system, old packages")
    vm.ok("grep '^repo universe https://github.com/tnuproject/universev2 glibc$' /etc/tpkg/sources.list", "the packages come from the new part of the repository")
    vm.run(f"echo 'repo universe http://10.0.2.2:{PORT + 6} glibc [trusted]' > /etc/tpkg/sources.list")
    vm.run("tpkg update 2>&1 | tail -3", 120)
    rc, out = vm.run("tpkg upgrade -y 2>&1", 3600); check(rc == 0 and "next start" in out, "the packages are fetched, and wait for the next start", out[-1500:]); print(out[:900])
    vm.off("sync; poweroff", 300)
finally: vm.kill()

vm = start("4-after")
try:
    check(vm.run("grep -l '^Origin: alpine/' /var/tpkg/installed/*/manifest | wc -l")[1].strip() == "0", "no package of the old base is left", vm.run("grep -l '^Origin: alpine/' /var/tpkg/installed/*/manifest")[1][:500])
    mine(vm, "new packages"); plasma(vm, "new packages")
    vm.ok("firefox --version; export QT_QPA_PLATFORM=offscreen; su anna -c 'dolphin --version && konsole --version'", "programs of the desktop run", 300)
    print(vm.run("tpkg verify 2>&1 | tail -5; bootctl list | grep -i 'fail' | head; df -h / | tail -1", 600)[1])
    vm.off("sync; poweroff", 300)
finally: vm.kill()
ins.fsck(hd, "after the packages")
if "--keep" not in a: os.unlink(hd)
print(f"\n{len(fails)} failed" if fails else "\nall passed")
for f in fails: print("  " + f)
sys.exit(bool(fails))
