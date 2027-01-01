#!/usr/bin/env python3
"""sysinstall in QEMU: installations from a configuration file and with the text
menus, booted afterwards from the disk under UEFI and BIOS.

usage: tests/qemu/install-server.py [--iso FILE] [--minimal-iso FILE] SUITE...

Suites (default: all, about 15 minutes one after the other):
  options   the command line: what is unknown gives the usage and status 2
  refuse    what must be refused leaves the disk as it was, bit for bit
  server[:sata|virtio|scsi|nvme|usb|mmc]
            unattended server installation; UEFI and BIOS boot; accounts, ssh
            from this machine with a throwaway key, nginx, firewall, fsck
  powercut  QEMU killed at several moments: the disk never looks installed
  menus[:sata|virtio|scsi|nvme|usb|mmc]
            the text menus from the first to the last page on an 80x25 serial
            terminal, with wrong answers, back and Ctrl-C; then as `server`
  screen    the menus on the framebuffer console, typed on the PC keyboard;
            pictures in the directory of the transcripts
  minimal   the minimal ISO without a network: server and desktop are chosen,
            the installed system knows what its first boot has to complete
  complete  every file of the live system arrives on the disk with its content,
            also those a program has mapped shared (needs tests/progs/build.sh)

Run it from the repository root after `make iso EDITION=server` and `make iso
EDITION=minimal`. Needs mke2fs and e2fsck (--e2fs DIR), OpenSSH's client and OVMF
(--ovmf FILE). Uses the ports QS_PORT..QS_PORT+4 on 127.0.0.1 (default 4760);
several can run at once on ports 5 apart. Transcripts and disks:
build/test/install-QS_PORT/.
"""
import glob, hashlib, os, re, shutil, socket, struct, subprocess, sys, time, urllib.request
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import net_test
from net_test import VM, check, fails

PORT = int(os.environ.get("QS_PORT", "4760"))
OUT = f"build/test/install-{PORT}"
def newest(edition): return max(glob.glob(f"build/FreeTNU-*-{edition}.iso"), key=os.path.getmtime, default="")
ISO, MINIMAL_ISO = newest("server"), newest("minimal")
E2FS = "/opt/homebrew/opt/e2fsprogs/sbin"
OVMF = "/opt/homebrew/share/qemu/edk2-x86_64-code.fd"
KEY = f"{OUT}/install-key"
USER, PW = "anna", "Quiet-River_42 #x"   # a password with a space, a quote-like and a comment sign

def disk(name, size):
    p = f"{OUT}/{name}.img"
    if os.path.exists(p): os.unlink(p)
    subprocess.run(["qemu-img", "create", "-q", "-f", "raw", p, size], check=True)
    return p

def sha(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        while b := f.read(1 << 22): h.update(b)
    return h.hexdigest()

def fnv(p):
    h = 0xcbf29ce484222325
    with open(p, "rb") as f:
        for b in f.read(): h = (h ^ b) * 0x100000001b3 & 0xffffffffffffffff
    return h

def files(confs):
    """An ext2 image with the configuration files."""
    d = f"{OUT}/install-files"
    shutil.rmtree(d, ignore_errors=True); os.makedirs(d)
    for n, t in confs.items(): open(f"{d}/{n}", "w").write(t)
    img = f"{OUT}/install-files.img"
    subprocess.run([f"{E2FS}/mke2fs", "-q", "-F", "-t", "ext2", "-d", d, img, "16M"], check=True)
    return img

def key():
    for f in (KEY, KEY + ".pub"):
        if os.path.exists(f): os.unlink(f)
    subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "install-test", "-f", KEY], check=True)
    return open(KEY + ".pub").read().strip()

def conf(pub, **kw):
    c = dict(disk="/dev/sda", boot="both", keymap="it", lang="it_IT.UTF-8", timezone="Europe/Rome", hostname="box.example.org", user=USER, fullname="Anna Rossi",
             user_password=PW, admin="yes", root_password="", profile="server", roles="ssh,web", net="static", net_dev="em0", net_addr="10.0.2.77/24", net_gw="10.0.2.2",
             net_dns="10.0.2.3", ssh_key=pub, ssh_password="yes", firewall="yes", updates="off")
    c.update(kw)
    return "# test\n" + "".join(f"{k}={v}\n" for k, v in c.items() if v is not None)

BUS = {"sata": ["ide-hd,bus=ide.0"], "virtio": ["virtio-blk-pci"], "scsi": ["virtio-scsi-pci,id=s", "scsi-hd,bus=s.0"], "nvme": ["nvme,serial=N1"], "usb": ["qemu-xhci", "usb-storage"], "mmc": ["sdhci-pci,sd-spec-version=3", "emmc"]}
# the disk to install on, and the one with the files
DEV = {"sata": ("/dev/sda", "/dev/sdb"), "virtio": ("/dev/vda", "/dev/sda"), "scsi": ("/dev/sdb", "/dev/sda"), "nvme": ("/dev/nvme0n1", "/dev/sda"), "usb": ("/dev/sdb", "/dev/sda"), "mmc": ("/dev/mmcblk0", "/dev/sda")}
def drives(hd, extra=None, bus="sata"):
    *ctl, dev = BUS[bus]
    a = ["-drive", f"file={hd},format=raw,if=none,id=hd"] + [x for c in ctl for x in ("-device", c)] + ["-device", f"{dev},drive=hd" + (",bootindex=1" if bus != "mmc" else "")]
    return a + (["-drive", f"file={extra},format=raw,if=ide,index=1"] if extra else [])

def live(name, hd, extra, nic=("-nic", "user,model=e1000e"), mem="2G", bus="sata", more=()):
    # the ISO is started by -boot d, unless a disk has a boot index
    a = [x.replace(",bootindex=1", "") for x in drives(hd, extra, bus)]
    vm = VM(name, PORT, a + list(nic) + ["-smp", "2", *more], mem=mem).login()
    if extra:
        vm.ok(f"mkdir -p /mnt/d && mount {DEV[bus][1]} /mnt/d", f"{name}: up, files mounted")
    return vm

def boot(name, hd, uefi, fwd=True, bus="sata"):
    ports = f",hostfwd=tcp:127.0.0.1:{PORT + 2}-10.0.2.77:22,hostfwd=tcp:127.0.0.1:{PORT + 3}-10.0.2.77:80,hostfwd=tcp:127.0.0.1:{PORT + 4}-10.0.2.77:3306" if fwd else ""
    fw = ["-drive", f"if=pflash,format=raw,readonly=on,file={OVMF}"] if uefi else []
    return VM(name, PORT, fw + drives(hd, bus=bus) + ["-nic", "user,model=e1000e" + ports, "-smp", "2"], iso=False, mem="1G")

def login(vm, user, pw):
    vm.wait("login:", 240); vm.type(user); vm.wait("assword", 30); vm.type(pw); vm.wait("$ " if user != "root" else "# ", 60)
    vm.run("stty -echo 2>/dev/null; true")

def ssh(cmd, *opts, pw=None, user=USER):
    a = ["ssh", "-F", "/dev/null", "-p", str(PORT + 2), "-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null", "-o", "IdentitiesOnly=yes", "-o", "ConnectTimeout=20", "-o", "LogLevel=ERROR", *opts]
    env = dict(os.environ); env.pop("SSH_AUTH_SOCK", None)
    if pw is None: a += ["-i", KEY, "-o", "BatchMode=yes"]
    else:
        ask = os.path.abspath(f"{OUT}/askpass.sh")
        open(ask, "w").write('#!/bin/sh\nprintf "%s\\n" "$TEST_PW"\n'); os.chmod(ask, 0o700)
        a += ["-o", "PubkeyAuthentication=no", "-o", "NumberOfPasswordPrompts=1"]; env.update(SSH_ASKPASS=ask, SSH_ASKPASS_REQUIRE="force", TEST_PW=pw)
    r = subprocess.run(a + [f"{user}@127.0.0.1", cmd], capture_output=True, text=True, env=env, timeout=120)
    return r.returncode, r.stdout.strip(), r.stderr.strip()

def partitions(hd):
    """(name, offset, length) of the GPT."""
    with open(hd, "rb") as f:
        f.seek(512); h = f.read(512)
        if h[:8] != b"EFI PART": return []
        f.seek(struct.unpack_from("<Q", h, 72)[0] * 512); e = f.read(128 * 128)
    r = []
    for i in range(128):
        x = e[i * 128:i * 128 + 128]
        if any(x[:16]): a, b = struct.unpack_from("<QQ", x, 32); r.append((x[56:].decode("utf-16-le").rstrip("\0"), a * 512, (b + 1 - a) * 512))
    return r

def fsck(hd, what, lost=False):
    """`lost`: files that were deleted while a program had them open may lie there (FreeTNU 0.7 left them when the power went)"""
    p = [x for x in partitions(hd) if x[0] == "FreeTNU"]
    if not p: check(False, f"{what}: root partition"); return
    # (no copy: it is as large as the disk)
    part = f"{hd}?offset={p[0][1]}"
    r = subprocess.run([f"{E2FS}/e2fsck", "-fn", part], capture_output=True, text=True)
    left = re.sub(r"Unattached inode \d+\nConnect to /lost\+found\? no\n", "", r.stdout) if lost else r.stdout
    check(r.returncode == 0 or lost and "? no" not in left, f"{what}: e2fsck -fn is clean", r.stdout[-600:] + r.stderr[-300:])

def bootable(hd):
    """Would a firmware find something to start?"""
    p = {n: (o, l) for n, o, l in partitions(hd)}
    with open(hd, "rb") as f:
        code = any(f.read(440)); esp = False
        if "ESP" in p: f.seek(p["ESP"][0]); s = f.read(512); esp = s[510:512] == b"\x55\xaa"
    return esp or code

def install(vm, file, limit=600):
    vm.ok(f"cp /mnt/d/{file} /run/install.conf && chown 0:0 /run/install.conf && chmod 600 /run/install.conf")
    return vm.run("sysinstall --config /run/install.conf --progress", limit)

# ------------------------------------------------------------ suites

def refuse():
    pub = key(); hd = disk("ins-refuse", "4G")
    # something to lose
    with open(hd, "r+b") as f: f.write(os.urandom(1 << 20))
    small = disk("ins-small", "1G")
    bad = {
        "badkey": conf(pub) + "colour=blue\n", "badhost": conf(pub, hostname="-box"), "baduser": conf(pub, user="root"), "noname": conf(pub, user="wheel"),
        "nopw": conf(pub, user_password=""), "badzone": conf(pub, timezone="Europe/Nowhere"), "badmap": conf(pub, keymap="xx"), "badrole": conf(pub, roles="ssh,teapot"),
        "clash": conf(pub, roles="web,web-apache"), "locked": conf(None, ssh_key=None, ssh_password="no"), "noadmin": conf(pub, admin="no"), "badgw": conf(pub, net_gw="192.168.9.1"),
        "badip": conf(pub, net_addr="10.0.2.255/24"), "baddev": conf(pub, net_dev="em9"), "cutkey": conf(pub[:50]), "private": conf("-----BEGIN OPENSSH PRIVATE KEY-----"),
        "twice": conf(pub) + "hostname=other\n", "nodisk": conf(pub, disk="/dev/sdz"), "small": conf(pub, disk="/dev/sdc"), "auto": conf(pub, autologin="yes"), "desk": conf(pub, profile="desktop", disk="/dev/sda"),
        "busy": conf(pub, disk="/dev/sdb"), "good": conf(pub), "preview": conf(pub, disk="preview")}
    img = files(bad)
    before = sha(hd), sha(small)
    vm = VM("refuse", PORT, drives(hd, img) + ["-drive", f"file={small},format=raw,if=ide,index=3", "-nic", "user,model=e1000e", "-smp", "2"], mem="2G").login()
    try:
        vm.ok("mkdir -p /mnt/d && mount /dev/sdb /mnt/d", "files mounted")
        print(vm.run("sysinstall --list --tsv")[1])
        rows = [l.split("\t") for l in vm.run("sysinstall --list --tsv")[1].splitlines()]
        check(all(len(r) == 9 for r in rows) and len(rows) == 3, "--list --tsv: nine columns, three disks", rows)
        r = {x[0]: x for x in rows}
        check(r["/dev/sda"][5] == "yes" and r["/dev/sdb"][5:7] == ["no", "This disk is in use: it is mounted on /mnt/d"] and r["/dev/sdc"][5] == "no" and "2 GiB" in r["/dev/sdc"][6], "usable, mounted and small disks", r)
        check(vm.run("sysinstall --list --tsv")[1] == vm.run("sysinstall --list --tsv")[1], "the same disks give the same lines")
        for n in bad:
            if n in ("good", "preview"): continue
            rc, out = install(vm, n, 60)
            err = [l for l in out.splitlines() if l.startswith("@error ")]
            check(rc == 1 and len(err) == 1 and "partition table" not in out, f"refused: {n}: {err[0][7:] if err else out[-200:]}", (rc, out))
            check(PW not in out, f"{n}: no password in the messages")
        vm.fails("test -e /run/install.conf", "the file below /run was deleted")
        vm.ok("cp /mnt/d/good /root/c; chown 0:0 /root/c; chmod 644 /root/c"); out = vm.fails("sysinstall --config /root/c", "a file that others can read"); check("chmod 600" in out, "... says what to do", out)
        vm.ok("chmod 600 /root/c; chown 1000 /root/c"); vm.fails("sysinstall --config /root/c", "a file of another user")
        vm.ok("chown 0 /root/c; sysinstall --config /root/c --check", "--check accepts a good file"); vm.ok("test -f /root/c", "... and keeps it")
        vm.ok("cp /mnt/d/preview /run/c2 && chown 0:0 /run/c2 && chmod 600 /run/c2 && sysinstall --config /run/c2 && test -s /mnt/target/etc/shadow", "disk=preview", 120)
        vm.run("sync")
    finally: vm.kill()
    check((sha(hd), sha(small)) == before, "both disks are unchanged, bit for bit")

def installed(vm, what, first):
    """Checks in a running installation, logged in as the user."""
    login(vm, USER, PW)
    out = vm.ok("hostname; hostname -f; hostname -s; date +%Z; cat /etc/timezone; echo $LANG; id", f"{what}: logged in as {USER}")
    check("box.example.org\nbox.example.org\nbox\n" in out, "host name", out); check(re.search(r"\nCES?T\nEurope/Rome\nit_IT.UTF-8\n", out) is not None, "time zone and language", out); check("wheel" in out, "administrator", out)
    # sudo asks for the password
    vm.type("sudo id; echo SU\"DO\""); vm.wait("assword", 20); vm.type(PW); out = vm.wait("SUDO", 30); check("uid=0(root)" in out, "sudo works with the password", out)
    # the password was just given: a root shell for the rest
    vm.type("sudo tsh"); vm.wait("$ ", 30); vm.run("stty -echo 2>/dev/null; true"); check("uid=0(" in vm.run("id")[1], "root shell")
    out = vm.ok("grep ^root: /etc/shadow; grep -c '' /etc/shadow; ls -la /etc/shadow; grep Rossi /etc/passwd"); check(out.startswith("root:!:"), "root is locked", out)
    check(":$6$" in vm.ok("grep ^anna: /etc/shadow"), "SHA-512 password hash")
    out = vm.ok("ifconfig em0; cat /etc/resolv.conf /etc/hosts; ping -c 1 10.0.2.2; ping -c 1 box"); check("10.0.2.77" in out and out.count("nameserver") == 1, "static network, one name server line", out)
    out = vm.ok("cat /etc/freetnu/profile; ls /etc/freetnu; cat /etc/tnufw.conf /etc/network.conf /etc/tnu-update.conf /etc/locale.conf /etc/xdg/kxkbrc"); check("PROFILE=server" in out and "AutoCheck=no" in out and "LayoutList=it" in out, "settings", out)
    vm.fails("test -e /etc/freetnu/live", "not a live system"); vm.fails("test -e /usr/bin/sysinstall", "no installer")
    vm.ok("test ! -e /home/liveuser && ! grep -q liveuser /etc/passwd /etc/group /etc/shadow", "no live user")
    return vm.ok("cat /etc/machine-id; cat /etc/ssh/ssh_host_ed25519_key.pub")

def server(bus="sata", menus=False):
    hd = f"{OUT}/ins-server.img"
    if not menus:
        pub = key(); hd = disk("ins-server", "4G"); img = files({"server": conf(pub, disk=DEV[bus][0])})
        vm = live("server-install", hd, img, bus=bus)
        try:
            liveid = vm.run("cat /etc/ssh/ssh_host_ed25519_key.pub")[1]
            t = time.time(); rc, out = install(vm, "server"); print(out)
            check(rc == 0 and "@progress 100 Installation complete" in out, f"installed in {time.time() - t:.0f} s", out[-800:])
            if rc: raise RuntimeError("not installed")
            vm.fails("test -e /run/install.conf", "the file with the passwords is gone"); vm.fails("test -e /run/sysinstall", "nothing left in /run")
            check(PW not in vm.run("cat /var/log/sysinstall.log")[1], "no password in the log")
            check(vm.run(f"sysinstall --list --tsv | grep '^{DEV[bus][0]}'")[1] == vm.run(f"sysinstall --list --tsv | grep '^{DEV[bus][0]}'")[1], "--list is stable after an installation")
            print(vm.run("sysinstall --list --tsv")[1])
            vm.off("poweroff", 60)
        finally: vm.kill()
    else: liveid = ""
    fsck(hd, "after the installation")
    ids = []
    # (the UEFI firmware of QEMU has no driver for eMMC: BIOS twice)
    for uefi in (True, False) if bus != "mmc" else (False, False):
        what = "UEFI" if uefi else "BIOS"
        print(f"-- {what}", flush=True)
        vm = boot(f"server-{what.lower()}", hd, uefi, bus=bus)
        try:
            ids.append(installed(vm, what, uefi)); check(liveid == "" or liveid.split()[1] not in ids[-1], "its own SSH host key")
            end = time.time() + 180
            while time.time() < end:
                rc, out, e = ssh("whoami; cat /etc/hostname")
                if rc == 0: break
                time.sleep(5)
            check(rc == 0 and out.startswith(USER), "ssh with the key", (rc, out, e))
            rc, out, e = ssh("whoami", pw=PW); check(rc == 0 and out == USER, "ssh with the password", (rc, out, e))
            rc, out, e = ssh("whoami", pw=PW + "x"); check(rc != 0, "... not with a wrong one", (rc, out, e))
            rc, out, e = ssh("whoami", user="root"); check(rc != 0 and "denied" in e, "no root over ssh", (rc, out, e))
            # nginx is a role of the medium's packages: set up by the first boot
            code = None; end = time.time() + 240
            while time.time() < end and code is None:
                try: code = urllib.request.urlopen(f"http://127.0.0.1:{PORT + 3}/", timeout=8).status
                except urllib.error.HTTPError as x: code = x.code
                except OSError: time.sleep(4)
            check(code == 200, "nginx answers", code)
            if not menus or code != 200: print(vm.run("cat /var/log/firstboot.log; cat /etc/freetnu/profile; tnufw status")[1][-1500:])
            for _ in range(30):
                if vm.run("test -e /etc/freetnu/firstboot")[0]: break
                time.sleep(3)
            out = vm.run("cat /etc/freetnu/profile; tnufw status; ls /etc/freetnu")[1]; check("ROLES=ssh web" in out or "web" in out.split("ROLES=")[1].split("\n")[0], "role recorded", out); check("firstboot" not in out.split("\n")[-1], "nothing left to do", out)
            vm.off("poweroff", 90)
        finally: vm.kill()
        fsck(hd, f"after the {what} boot")
    check(ids[0] == ids[1], "machine-id and host key stay the same", ids)

def powercut():
    pub = key(); img = files({"server": conf(pub)})
    marks = ["Creating GPT", "Creating the root", ("Creating the root", 2), ("Creating the root", 5), "Formatting the EFI", "Installing the Limine", "Finishing the installation"]
    for n, m in enumerate(marks):
        text, wait = m if isinstance(m, tuple) else (m, 0)
        hd = disk("ins-cut", "4G")
        vm = live(f"cut{n}", hd, img)
        try:
            vm.ok("cp /mnt/d/server /run/install.conf && chown 0:0 /run/install.conf && chmod 600 /run/install.conf")
            vm.start("sysinstall --config /run/install.conf --progress"); vm.wait(text, 300); time.sleep(wait)
            seen = bytes(vm.buf)
            vm.q.kill(); vm.q.wait()          # the plug
            check(b"Installation complete" not in seen, f"cut at '{text}' + {wait} s: success was not claimed")
        finally: vm.kill()
        b = bootable(hd); print(f"        partitions {[p[0] for p in partitions(hd)]}, boot files {'complete' if b else 'missing'}")
        # boot files are only there once the root file system is complete
        if b: fsck(hd, "bootable disk")
        else: check(True, "the disk does not start")
    hd = f"{OUT}/ins-cut.img"
    vm = live("cut-again", hd, img)
    try: rc, out = install(vm, "server"); check(rc == 0, "the same disk can be installed afterwards", out[-500:])
    finally: vm.kill()
    fsck(hd, "after the second attempt")

class Screen:
    """What a terminal shows: enough of a VT100 for the dialogs of tnu::tui."""
    def __init__(self, vm, cols, rows): self.vm, self.w, self.h, self.answers = vm, cols, rows, True; self.g = [[" "] * cols for _ in range(rows)]; self.x = self.y = 0
    def feed(self):
        raw = bytes(self.vm.buf)
        # keep an unfinished character or sequence for the next round
        cut = re.search(rb"(\x1b(\[[0-9;?]*)?|[\xc0-\xff][\x80-\xbf]?)$", raw)
        if cut and not (cut.group(0)[0] >= 0xc0 and len(cut.group(0)) == 2 and cut.group(0)[0] < 0xe0): self.vm.buf[:] = cut.group(0); raw = raw[:cut.start()]
        else: self.vm.buf[:] = b""
        text = raw.decode("utf-8", "replace")
        for m in re.finditer(r"\x1b\[([0-9;?]*)([A-Za-z])|([^\x1b])", text):
            a, k, ch = m.groups()
            if ch == "\n": self.y = min(self.y + 1, self.h - 1)
            elif ch == "\r": self.x = 0
            elif ch:
                if ch >= " ":
                    if self.x < self.w and self.y < self.h: self.g[self.y][self.x] = ch
                    self.x += 1
            elif k == "H": n = [int(v or 1) for v in a.split(";")] if a else [1, 1]; self.y, self.x = n[0] - 1, (n + [1])[1] - 1
            # what a real terminal answers: the cursor stays inside
            elif k == "n" and a == "6" and self.answers: self.vm.s.sendall(f"\x1b[{min(self.y + 1, self.h)};{min(self.x + 1, self.w)}R".encode())
            elif k == "J" and a == "2": self.g = [[" "] * self.w for _ in range(self.h)]
    def text(self): return "\n".join("".join(r).rstrip() for r in self.g)
    def flat(self): return re.sub(r"[\s\u2500-\u257f]+", " ", self.text())
    def wait(self, text, limit=30):
        end = time.time() + limit
        while time.time() < end:
            self.vm.pump(); self.feed()
            if text in self.flat():
                quiet = time.time()             # the whole page
                while time.time() - quiet < 0.5:
                    n = len(self.vm.buf); self.vm.pump()
                    if len(self.vm.buf) != n: quiet = time.time(); self.feed()
                return self.flat()
        raise RuntimeError(f"no {text!r} within {limit} s; the screen:\n{self.text()}")

CR, ESC, CLEAR, TAB, CTRL_C = "\r", "\x1b", "\x15", "\t", "\x03"

def pages(vm, s, send=None):
    """page(TEXT, KEY...) waits for a page and sends its keys, each on its own."""
    send = send or (lambda k: vm.s.sendall(k.encode()))
    def page(text, *keys, limit=30):
        shown = s.wait(text, limit)
        # the whole frame, with the buttons above its last line: nothing is cut off
        rows = s.text().split("\n"); last = [n for n, r in enumerate(rows) if "\u2518" in r]
        if not last or "<" not in rows[last[-1] - 1] or not any("\u2510" in r for r in rows): check(False, f"page '{text}' fits on {s.w}x{s.h}", s.text())
        wide = [r for r in rows if r.count("\u2502") % 2]
        if wide: check(False, f"page '{text}' keeps its lines inside the frame", s.text())
        for k in keys: send(k); time.sleep(0.25)
        return shown
    return page

def menus(bus="sata"):
    pub = key(); hd = disk("ins-server", "4G")
    # a used stick or external disk: mounted as soon as the system sees it
    if bus == "usb": subprocess.run([f"{E2FS}/mke2fs", "-q", "-F", "-t", "ext2", "-L", "STICK", hd], check=True)
    blank = sha(hd)
    vm = live("menus-install", hd, None, bus=bus)
    try:
        print(vm.run("stty size; sysinstall --list; mount")[1])
        vm.start("sysinstall"); s = Screen(vm, 80, 25); page = pages(vm, s)
        page("before you confirm the summary", CTRL_C)
        page("Leave the installer?", CR)                     # no: go on
        page("before you confirm the summary", CR)
        page("What to install", CR)                          # the server of this medium
        page("Language of the programs", "i", "i", "i", "i", CR)
        page("Keyboard layout, used", CR)
        page("Disk to install on", CR)
        if bus == "usb":
            page("mounted on /media/STICK", CR)
            page("Disk to install on", CR)
        shown = page("Use this disk?", CR)
        check(("ext2" in shown) == (bus == "usb"), "what is on the disk now", shown)
        page("new GPT partition table", CR)
        page("all your files be encrypted?", CR)             # no
        page("Network of the installed system", "j", CR)
        page("Address and prefix", CLEAR, "10.0.2.255/24", CR)
        page("broadcast address", CR)                        # refused, with the reason
        page("Address and prefix", CLEAR, "10.0.2.77/24", CR)
        page("Router (gateway)", CR)
        page("Name servers (DNS)", CR)
        page("Name of this computer", CLEAR, "bad_name", CR)
        page("not a valid host name", CR)
        page("Name of this computer", CLEAR, "box.example.org", CR)
        page("Select a region", ESC)
        check("box.example.org" in page("Name of this computer", CR), "going back keeps the value")
        page("Select a region", CR)
        page("Select a zone in Europe", CR)                  # Rome comes with the language
        page("User name (lowercase", USER, CR)
        page("Full name of anna", "Anna Rossi", CR)
        page("Password for anna", "abc", CR)
        page("easy to guess", ESC)                           # Esc is not "use it anyway"
        page("Password for anna", CR)
        page("Really without a password?", ESC)              # nor "no password"
        page("Password for anna", PW, CR)
        page("The same password", "something else", CR)
        page("passwords are different", CR)
        page("Password for anna", PW, CR)
        page("The same password", PW, CR)
        page("may do everything", CTRL_C)
        page("Leave the installer?", CR)
        page("may do everything", CR)                        # root locked
        page("log in from other computers", CR)
        page("Public keys that may", "j", CR)
        page("line of the .pub", "ssh-ed25519 AAAA", CR)
        page("damaged or incomplete", CR)
        page("Public keys that may", "j", CR)
        page("line of the .pub", pub, CR)
        page("install-test", CR)
        page("What should this server do", " ", CR)          # the web server
        page("Only what the chosen services", CR)
        page("Look for updates", " ", CR)
        out = page("select another line to change it", limit=60)
        print(s.text())
        # an arrow key whose bytes come one by one is not Esc
        for b in b"\x1b[B": vm.s.sendall(bytes([b])); time.sleep(0.02)
        time.sleep(0.3)
        for k in ("j", CR): vm.s.sendall(k.encode()); time.sleep(0.25)
        check(all(x in out for x in ["WILL BE ERASED", "box.example.org", "Europe/Rome", "locked", "10.0.2.77/24", "anna, administrator"]), "summary", s.text())
        page("new GPT partition table", CR)                  # one line changed: straight back
        page("select another line to change it", CR, limit=60)
        page("This cannot be undone", CR)                    # the first button is "Back"
        page("select another line to change it", CR, limit=60)
        page("This cannot be undone"); check(sha(hd) == blank, "the disk is untouched until the last question")
        for k in (TAB, CR): vm.s.sendall(k.encode()); time.sleep(0.25)
        s.wait("Creating the root filesystem", 60); vm.s.sendall(b"\r\r\r")      # impatience does not reboot
        out = page("Remove the installation medium", limit=400); print(s.text())
        check("ssh anna@10.0.2.77" in out and "SHA256:" in out and "http://10.0.2.77/" in out, "result page: address, ssh, host key, web", s.text())
        for k in (TAB, TAB, CR): vm.s.sendall(k.encode()); time.sleep(0.4)
        rc, _ = vm.done(30); check(rc == 0, "exit status")
        vm.off("poweroff", 60)
    finally: vm.kill()
    server(bus, menus=True)

def options():
    hd = disk("ins-opt", "4G"); before = sha(hd)
    vm = live("options", hd, None)
    try:
        for a in ("--list-disks", "--lsit", "-x", "/dev/sda", "--config", "--config /run/x --chekc", "--check", "--progress", "--tsv", "--list --check", "--auto", "--auto /dev/sda --usr anna", "--auto /dev/sda --user"):
            rc, out = vm.run(f"sysinstall {a}", 20)
            check(rc == 2 and "Usage: sysinstall" in out and out.startswith("sysinstall: "), f"sysinstall {a}: {out.splitlines()[0] if out else ''}", (rc, out))
        rc, out = vm.run("sysinstall < /dev/null", 20); check(rc == 2, "no terminal: no menus", (rc, out))
        rc, out = vm.run("sysinstall --help", 20); check(rc == 0 and out.startswith("Usage:"), "--help", (rc, out))
        rc, out = vm.run("sudo -u liveuser sysinstall --list-disks", 20); check(rc == 2, "the same without root", (rc, out))
        rc, out = vm.run("sudo -u liveuser sysinstall --list", 20); check(rc == 1 and "root" in out, "--list needs root", (rc, out))
        # Ctrl-C and Exit leave the terminal usable
        vm.start("sysinstall"); s = Screen(vm, 80, 25); page = pages(vm, s)
        page("before you confirm", CR); page("What to install", CTRL_C); page("Leave the installer?", TAB, CR)
        rc, _ = vm.done(20); check(rc == 1, "Ctrl-C and Quit: status 1", rc)
        vm.start("sysinstall"); s = Screen(vm, 80, 25); page = pages(vm, s)
        page("before you confirm", TAB, TAB, CR)
        rc, _ = vm.done(20); check(rc == 0, "Exit: status 0", rc)
        out = vm.run("stty -a")[1]; check({"icanon", "isig", "echo"} <= set(out.split()), "the terminal is as before", out)
        vm.run("sync")
    finally: vm.kill()
    check(sha(hd) == before, "the disk is unchanged, bit for bit")

def screen():
    """The same program on the framebuffer, with QEMU's keyboard."""
    pub = key(); hd = disk("ins-screen", "4G")
    vm = live("screen", hd, None, more=("-vga", "std", "-monitor", f"tcp:127.0.0.1:{PORT + 1},server=on,wait=off"))
    NAMES = {"\r": "ret", "\x1b": "esc", "\t": "tab", " ": "spc", "\x15": "ctrl-u", "\x03": "ctrl-c", "UP": "up", "DOWN": "down", "PGDN": "pgdn", "END": "end", "-": "minus", ".": "dot", "/": "slash"}
    mon = socket.create_connection(("127.0.0.1", PORT + 1)); mon.settimeout(0.3)
    def cmd(c):
        mon.sendall((c + "\n").encode()); time.sleep(0.08)
        try: mon.recv(65536)
        except OSError: pass
    def send(k):
        for c in ([k] if k in NAMES else k): cmd("sendkey " + (NAMES.get(c) or (f"shift-{c.lower()}" if c.isupper() else c)))
    n = [0]
    def shot(name): n[0] += 1; f = f"{OUT}/screen-{n[0]:02}-{name}.ppm"; cmd(f"screendump {f}"); time.sleep(0.3); print(f"        {f}")
    try:
        r, c = map(int, vm.run("stty size")[1].split()); check(c > 80, f"framebuffer console of {c}x{r}")
        # the serial line shows the same; nobody answers there, so the size is the framebuffer's
        vm.start("sysinstall"); s = Screen(vm, c, r); s.answers = False; page = pages(vm, s, send)
        page("before you confirm"); shot("welcome"); send(CR)
        page("What to install"); shot("profile"); send(CR)
        page("Language of the programs", "END", "UP"); shot("language"); send("e"); send(CR)
        page("Keyboard layout, used", CR)
        page("Disk to install on"); shot("disk"); send(CR); page("Use this disk?"); shot("disk2"); send(CR); page("new GPT partition table", CR)
        page("Network of the installed system"); shot("network"); send(CR)
        page("Name of this computer", CLEAR, "box", CR)
        page("Select a region", CR); page("Select a zone in", CR)
        page("User name (lowercase", "anna", CR); page("Full name of anna", "Anna", CR)
        page("Password for anna", "quiet-river.42", CR); page("The same password", "quiet-river.42"); shot("password"); send(CR)
        page("may do everything", CR); page("log in from other computers", CR); page("Public keys that may", CR)
        page("What should this server do", "DOWN"); shot("roles"); send(CR)
        page("Only what the chosen services", CR); page("Look for updates", CR)
        page("select another line to change it", limit=60); shot("summary"); send(CR); page("This cannot be undone"); shot("last"); send(TAB); send(CR)
        s.wait("Creating the root filesystem", 60); shot("progress")
        page("Remove the installation medium", limit=400); shot("result"); send(TAB); send(TAB); send(CR)
        rc, _ = vm.done(30); check(rc == 0, "installed from the framebuffer console")
        shot("after")
        vm.off("poweroff", 60)
    finally: mon.close(); vm.kill()
    fsck(hd, "after the installation")

def minimal():
    net_test.ISO = MINIMAL_ISO
    # DHCP answers, but there is no way out: nothing can be downloaded
    nic = ("-nic", "user,model=e1000e,restrict=on")
    try:
        for what, size in (("server", "4G"), ("desktop", "9G"), ("minimal", "4G")):
            print(f"-- {what}", flush=True)
            hd = disk("ins-minimal", size); vm = live(f"minimal-{what}", hd, None, nic)
            try:
                vm.start("sysinstall"); s = Screen(vm, 80, 25); page = pages(vm, s)
                page("before you confirm the summary", CR)
                page("What to install", *{"minimal": [], "server": ["s"], "desktop": ["j", "j"]}[what], CR)
                page("Language of the programs", CR); page("Keyboard layout, used", CR)
                page("Disk to install on", CR); page("Use this disk?", CR); page("new GPT partition table", CR); page("Should the system and all your files be encrypted", CR)
                page("Network of the installed system", CR); page("Name of this computer", CLEAR, "box", CR)
                page("Select a region", CR); page("Select a zone in", CR)
                page("User name (lowercase", USER, CR); page("Full name of anna", CR); page("Password for anna", PW, CR); page("The same password", PW, CR)
                if what == "desktop": page("Log in automatically", CR)
                page("may do everything", CR)
                if what != "desktop":
                    page("log in from other computers", CR)
                    if what == "server": page("Public keys that may", CR); page("What should this server do", " ", CR)
                else: page("in addition to those of the desktop", CR)
                page("Only what the chosen services", CR); page("Look for updates", CR)
                out = page("select another line to change it", CR, limit=60); print(s.text()); check(f"System {what}" in out, "summary", out)
                page("This cannot be undone", TAB, CR)
                out = page("Remove the installation medium", limit=400); print(s.text())
                check(("first boot" in out) == (what != "minimal"), "the result says what is left to the first boot", out)
                for k in (TAB, TAB, CR): vm.s.sendall(k.encode()); time.sleep(0.4)
                check(vm.done(30)[0] == 0, "exit status"); vm.off("poweroff", 60)
            finally: vm.kill()
            fsck(hd, what)
            vm = VM(f"minimal-{what}-boot", PORT, drives(hd) + [*nic, "-smp", "2"], iso=False, mem="1G")
            try:
                login(vm, USER, PW); out = vm.ok("cat /etc/freetnu/profile; cat /etc/freetnu/firstboot 2>/dev/null; true", f"{what}: boots, logged in"); print(out)
                want = {"server": ["profile server", "role ssh", "role web"], "desktop": ["profile desktop"], "minimal": ["PROFILE=minimal"]}[what]
                check(all(w in out for w in want) and (what != "minimal" or "\nprofile" not in out), "the first boot knows what to complete", out)
                vm.type("sudo poweroff"); vm.wait("assword", 20); vm.off(PW, 90)
            finally: vm.kill()
            fsck(hd, f"{what}, after the first boot")
    finally: net_test.ISO = ISO

def complete():
    pub = key(); hd = disk("ins-complete", "4G"); img = files({"server": conf(pub, roles="ssh", updates="off")})
    progs = f"build/test/progs/progs.img"
    vm = VM("complete", PORT, drives(hd, img) + ["-drive", f"file={progs},format=raw,if=ide,index=3,snapshot=on", "-nic", "user,model=e1000e", "-smp", "2"], mem="2G").login()
    try:
        vm.ok("mkdir -p /mnt/d /mnt/p && mount /dev/sdb /mnt/d && mount /dev/sdc /mnt/p", "up, files mounted")
        rc, out = vm.run("/mnt/p/mapshared /usr /lib /bin /sbin > /run/sums && cp /run/sums /usr/share/test-sums", 120); check(rc == 0, f"every file mapped shared: {out.strip()[-60:]}", out[-300:])
        rc, out = install(vm, "server"); check(rc == 0, "installed", out[-500:])
    finally: vm.kill()
    p = [x for x in partitions(hd) if x[0] == "FreeTNU"][0]
    sums = subprocess.run([f"{E2FS}/debugfs", "-R", "cat /usr/share/test-sums", f"{hd}?offset={p[1]}"], capture_output=True, text=True).stdout.splitlines()
    out = f"{OUT}/install-tree"; shutil.rmtree(out, ignore_errors=True); os.makedirs(out)
    subprocess.run([f"{E2FS}/debugfs", "-f", "-", f"{hd}?offset={p[1]}"], input="".join(f"rdump /{d} {out}\n" for d in ("usr", "lib", "bin", "sbin")), capture_output=True, text=True)
    # (a host that takes Pod and pod for the same directory cannot hold both)
    names = [l.split(" ", 2)[2] for l in sums]; many = {}
    for n in {d for n in names for d in (os.path.dirname(n), n)}: many[n.lower()] = many.get(n.lower(), 0) + 1
    os.makedirs(out + "/Aa"); one = os.path.exists(out + "/aA"); os.rmdir(out + "/Aa")
    both = lambda n: one and (many[n.lower()] > 1 or many[os.path.dirname(n).lower()] > 1)
    sums = [l for l in sums if not both(l.split(" ", 2)[2])]
    lost, bad = [], []
    for l in sums:
        want, size, name = l.split(" ", 2); f = out + name
        if not os.path.isfile(f): lost.append(name)
        elif os.path.getsize(f) != int(size) or f"{fnv(f):016x}" != want: bad.append(name)
    allowed = {"/usr/bin/sysinstall"}      # stays behind on purpose
    # written anew by the installer; a package of the server's puts GNU gzip in the place of ours
    bad = [b for b in bad if b not in ("/usr/share/freetnu/etc.sums", "/usr/bin/gzip", "/usr/bin/gunzip")]
    check(len(sums) > 100 and set(lost) <= allowed, f"{len(sums)} files looked for, {len(lost)} left behind", sorted({os.path.dirname(l) for l in lost})[:20] + lost[:6])
    check(not bad, "the same content", bad[:20])
    shutil.rmtree(out)
    fsck(hd, "complete")

if __name__ == "__main__":
    a = sys.argv[1:]
    if "-h" in a or "--help" in a: print(__doc__); sys.exit(0)
    for o in ("--iso", "--minimal-iso", "--e2fs", "--ovmf"):
        if o in a: i = a.index(o); globals()[o[2:].upper().replace("-", "_")] = a[i + 1]; del a[i:i + 2]
    net_test.ISO, net_test.OUT = ISO, OUT; os.makedirs(OUT, exist_ok=True)
    for name in a or ["options", "refuse", "server", "server:virtio", "server:usb", "powercut", "menus", "menus:usb", "screen", "minimal", "complete"]:
        print(f"== {name}", flush=True)
        try: f, _, v = name.partition(":"); globals()[f](*[v] if v else [])
        except Exception as e: check(False, f"{name} stopped: {e!r}")
    print(f"\n{len(fails)} failed" if fails else "\nall passed")
    for f in fails: print("  " + f)
    sys.exit(bool(fails))
