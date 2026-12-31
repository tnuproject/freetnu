#!/usr/bin/env python3
"""Firewall, TCP and kernel profile tests in QEMU.

usage: tests/qemu/net_test.py [--iso FILE] [--mke2fs FILE] SUITE...

Suites (default: all but server):
  tcp       TCP on loopback, leaks, many connections, SYN flood (tests/net/nettest.c)
  groups    multicast on two interfaces
  firewall  tnufw and /proc/net/filter against connections from the host
  lan       two machines on one cable: IPv6, interfaces, spoofed packets, fragments
  sysctl    sysctl, profiles, scheduler latency, write-back on a disk root
  disk      profile= at boot and an installed system: configuration, write-back
  server    sshd and nginx (needs the server ISO)

Run it from the repository root after `make iso EDITION=minimal` (or server).
Uses the ports QS_PORT..QS_PORT+19 on 127.0.0.1 (default 4780). Transcripts:
build/test/net-*.log.
"""
import os, re, socket, subprocess, sys, threading, time, urllib.request

PORT = int(os.environ.get("QS_PORT", "4780"))
OUT = "build/test"
MKE2FS = "/opt/homebrew/opt/e2fsprogs/sbin/mke2fs"
ISO = "build/freetnu.iso"
fails = []

def check(ok, what, detail=""):
    print(("  ok    " if ok else "  FAIL  ") + what + ("" if ok or detail == "" else f"\n        {detail!r}"), flush=True)
    if not ok: fails.append(what)

class VM:
    """A live system on a serial console, logged in as root."""
    def __init__(self, name, port, args, iso=True, mem="1G"):
        self.name, self.buf = name, bytearray()
        self.log = open(f"{OUT}/net-{name}.log", "wb")
        cmd = ["qemu-system-x86_64", "-M", "q35", "-m", mem, "-display", "none", "-no-reboot", "-serial", f"tcp:127.0.0.1:{port},server=on,wait=on"]
        if iso: cmd += ["-cdrom", ISO, "-boot", "d"]
        self.q = subprocess.Popen(cmd + args)
        for _ in range(100):
            try: self.s = socket.create_connection(("127.0.0.1", port)); break
            except OSError: time.sleep(0.1)
            if self.q.poll() is not None: break
        if self.q.poll() is not None: raise RuntimeError("QEMU did not start, see above (a port in use? set QS_PORT)")
        self.s.settimeout(0.2)
        self.n = 0
    def login(self):
        self.wait("login:", 240); self.type("root"); self.wait("assword", 30); self.type("freetnu"); self.wait("# ", 60)
        self.run("stty -echo 2>/dev/null; dmesg -n 1 2>/dev/null; true")
        return self
    def type(self, line):
        for i in range(0, len(line), 16): self.s.sendall(line[i:i + 16].encode()); time.sleep(0.02)
        self.s.sendall(b"\r")
    def pump(self):
        try:
            d = self.s.recv(65536)
            self.buf += d; self.log.write(d); self.log.flush()
            return bool(d)
        except socket.timeout: return True
    def wait(self, text, limit=60):
        """Text of the console up to `text`, which is consumed."""
        t = time.time()
        while time.time() - t < limit:
            i = self.buf.find(text.encode())
            if i >= 0: r = bytes(self.buf[:i]).decode(errors="replace"); del self.buf[:i + len(text)]; return r
            if self.q.poll() is not None or not self.pump(): break
        raise RuntimeError(f"{self.name}: no {text!r} within {limit} s; last: {bytes(self.buf[-400:]).decode(errors='replace')}")
    def start(self, cmd):
        """Run a command; its end is awaited with done()."""
        self.n += 1
        self.type(f"{cmd}{' ' if cmd.rstrip().endswith('&') else '; '}echo RC{self.n}\"=\"$?\";\"")
    def done(self, limit=60):
        out = self.wait(f"RC{self.n}=", limit); rc = int(self.wait(";", 10))
        i = out.rfind('=\"$?\";\"')
        out = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", out[i + 7:] if i >= 0 else out)
        return rc, out.replace("\r", "").strip()
    def run(self, cmd, limit=60): self.start(cmd); return self.done(limit)
    def ok(self, cmd, what=None, limit=60):
        rc, out = self.run(cmd, limit); check(rc == 0, what or cmd, (rc, out)); return out
    def fails(self, cmd, what=None, limit=60):
        rc, out = self.run(cmd, limit); check(rc != 0, what or f"{cmd} (must fail)", (rc, out)); return out
    def nettest(self, args, limit=120):
        """Run nettest and report its own lines."""
        rc, out = self.run(f"/mnt/d/nettest {args}", limit)
        for l in out.splitlines():
            if l.startswith("ok  "): check(True, l[5:])
            elif l.startswith("FAIL"): check(False, l[5:])
            else: print("        " + l)
        if rc and "FAIL" not in out: check(False, f"nettest {args}", (rc, out))
        return out
    def off(self, line="poweroff", limit=120):
        """Turned off by the system itself: it has some to write after the last message."""
        self.type(line); self.wait("Power-Off", limit)
        try: self.q.wait(60)
        except subprocess.TimeoutExpired: check(False, "the computer goes off")
    def kill(self):
        self.log.close(); self.q.terminate()
        try: self.q.wait(5)
        except subprocess.TimeoutExpired: self.q.kill(); self.q.wait()
        self.s.close()

def boot(name, port, args, tools=True, **kw):
    if tools: args = args + ["-drive", f"file={OUT}/nettools.img,format=raw,if=ide,index=0,snapshot=on"]
    vm = VM(name, port, args, **kw).login()
    if tools: vm.ok("mkdir -p /mnt/d && mount /dev/sda /mnt/d && test -x /mnt/d/nettest", f"{name}: up, tools mounted")
    return vm

def tools():
    os.makedirs(f"{OUT}/nettools", exist_ok=True)
    subprocess.run(["zig", "cc", "-target", "x86_64-linux-musl", "-static", "-O2", "-w", "-o", f"{OUT}/nettools/nettest", "tests/net/nettest.c"], check=True)
    subprocess.run([MKE2FS, "-q", "-F", "-t", "ext2", "-d", f"{OUT}/nettools", f"{OUT}/nettools.img", "32M"], check=True)

def reach(port, limit=4.0):
    """Does the greeting of `nettest serve` come through this forwarded port?
    (QEMU itself always accepts, so a connect alone says nothing.)"""
    try:
        with socket.create_connection(("127.0.0.1", port), limit) as s: s.settimeout(limit); return s.recv(6) == b"hello\n"
    except OSError: return False

def mem(vm):
    out = vm.run("grep -E 'KernelHeapUsed|MemFree' /proc/meminfo")[1]
    return dict((k, int(v)) for k, v in re.findall(r"(\w+):\s+(\d+)", out))

def tcp():
    vm = boot("tcp", PORT, ["-nic", "none", "-smp", "2"])
    try:
        vm.ok("sysctl -w net.ipv4.tcp_fin_timeout=3")
        vm.nettest("states", 240)
        vm.ok("sysctl -w 'net.ipv4.ip_local_port_range=40000 40009'")
        vm.nettest("ports")
        vm.ok("sysctl -w 'net.ipv4.ip_local_port_range=32768 60999'")
        vm.nettest("udpfill")
        vm.run("/mnt/d/nettest serve :: 7100 1024 &")
        time.sleep(1)
        vm.nettest("churn 127.0.0.1 7100 200"); vm.nettest("churn ::1 7100 200")
        # (services that start late put files into memory: let them finish)
        while float(vm.run("cat /proc/uptime")[1].split()[0]) < 90: time.sleep(5)
        # the tables keep the size of the first burst: only growth after that
        # is a leak
        vm.nettest("churn 127.0.0.1 7100 6000", 400); vm.nettest("hold 127.0.0.1 7100 4 240", 200); time.sleep(36)
        before = mem(vm)
        vm.nettest("churn 127.0.0.1 7100 6000", 400)
        vm.nettest("hold 127.0.0.1 7100 4 240", 200)
        time.sleep(4)
        check(vm.run("/mnt/d/nettest rows 7100 1")[1] == "0", "no established connection is left")
        time.sleep(32); after = mem(vm)
        rows = vm.run("/mnt/d/nettest rows 7100")[1]
        check(rows == "1", "TIME_WAIT is over, only the listener is left", rows)
        check(after.get("KernelHeapUsed", 0) - before.get("KernelHeapUsed", 0) < 64, "7000 connections leave nothing on the kernel heap (kB)", (before, after))
        # a flood that nobody answers: no network card, so SYN-ACKs go nowhere
        vm.run("/mnt/d/nettest serve 127.0.0.1 7101 64 &")
        time.sleep(1)
        vm.nettest("flood 127.0.0.1 7101 3000")
        half = int(vm.run("/mnt/d/nettest rows 7101 3")[1])
        check(0 < half <= 64, f"half-open connections are bounded ({half})")
        vm.run("/mnt/d/nettest flood 127.0.0.1 7101 20000 2000 > /tmp/flood &")
        vm.nettest("churn 127.0.0.1 7101 300")
        rc, out = vm.run("dmesg | grep -c 'possible SYN flood'")
        check(out == "1", "the flood is in the kernel log, once", out)
        time.sleep(45)
        check(vm.run("/mnt/d/nettest rows 7101 3")[1] == "0", "half-open connections are given up")
        check("panic" not in vm.run("dmesg")[1].lower(), "no kernel trouble")
    finally: vm.kill()

def groups():
    vm = boot("groups", PORT, ["-nic", "user,model=e1000", "-nic", "user,model=e1000,net=10.0.3.0/24"])
    try:
        for _ in range(30):
            if vm.run("ifconfig")[1].count("inet 10.0.") == 2: break
            time.sleep(1)
        vm.nettest("groups em0 em1")
        check("panic" not in vm.run("dmesg")[1].lower(), "no kernel trouble")
    finally: vm.kill()

def firewall():
    fw = [(PORT + 10, 7200), (PORT + 11, 7201), (PORT + 12, 7202)]
    vm = boot("firewall", PORT, ["-nic", "user,model=e1000," + ",".join(f"hostfwd=tcp:127.0.0.1:{a}-:{b}" for a, b in fw) + f",hostfwd=udp:127.0.0.1:{PORT + 13}-:7203"])
    a, b, c = (p for p, _ in fw)
    def ask():
        # a new socket each time: an exchange the server answered goes on
        udp = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); udp.settimeout(2); udp.connect(("127.0.0.1", PORT + 13))
        try: udp.send(b"ping"); return udp.recv(100) == b"ping"
        except OSError: return False
    try:
        for _ in range(30):
            if "10.0.2.15" in vm.run("ifconfig")[1]: break
            time.sleep(1)
        out = vm.ok("tnufw status"); check("inactive" in out, "off by default", out)
        check(not vm.run("test -e /etc/tnufw.conf")[0] == 0, "no configuration to begin with")
        check("firewall" in vm.run("bootctl status firewall")[1], "boot unit exists")
        for p in (7200, 7201): vm.run(f"/mnt/d/nettest serve :: {p} &")
        vm.run("/mnt/d/nettest udpserve 0.0.0.0 7203 &"); time.sleep(1)
        check(reach(a) and reach(b) and ask(), "without a firewall the services answer")
        old = socket.create_connection(("127.0.0.1", b)); old.settimeout(5); old.recv(6)

        vm.ok("tnufw allow 7200/tcp"); check(reach(b), "a rule alone changes nothing while disabled")
        out = vm.ok("tnufw enable")
        check(vm.run("ls -l /etc/tnufw.conf")[1].startswith("-rw-------"), "configuration is private")
        check("default in drop" in vm.ok("cat /proc/net/filter"), "default drop is active")
        check(reach(a), "allowed port works"); check(not reach(b), "open port without a rule is blocked"); check(not reach(c), "closed port is silent"); check(not ask(), "UDP without a rule is blocked")
        old.sendall(b"still"); check(old.recv(5) == b"still", "a connection from before keeps working")
        check(re.search(r"default in drop # packets=[1-9]", vm.ok("cat /proc/net/filter")), "dropped packets are counted")
        # what this host starts itself
        vm.ok("ping -c 2 10.0.2.2", "ping out works")
        host = socket.create_server(("127.0.0.1", PORT + 14))
        threading.Thread(target=lambda: [s.sendall(b"hello\n") or s.close() for s in [host.accept()[0]]], daemon=True).start()
        vm.ok(f"/mnt/d/nettest get 10.0.2.2 {PORT + 14}", "TCP out works")
        us = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); us.bind(("127.0.0.1", PORT + 15))
        def echo():
            while True:
                try: d, f = us.recvfrom(9000); us.sendto(d, f)
                except OSError: return
        threading.Thread(target=echo, daemon=True).start()
        vm.ok(f"/mnt/d/nettest ask 10.0.2.2 {PORT + 15} 100", "UDP out and its answer work")
        rc, out = vm.run("host example.com"); check("example.com" in out and "tim" not in out, "the DNS server answers", out)
        vm.ok("dhclient -1 em0", "DHCP works behind the firewall")
        vm.ok("/mnt/d/nettest get 127.0.0.1 7201 && /mnt/d/nettest get ::1 7201", "loopback is not filtered")
        vm.ok("/mnt/d/nettest get 10.0.2.15 7201", "nor is this host talking to itself")

        # sources
        vm.ok("tnufw allow 7201/tcp from 192.168.0.0/16"); check(not reach(b), "another network's rule does not match")
        vm.ok("tnufw allow 7201/tcp from 10.0.2.0/24"); check(reach(b), "rule with the right network does")
        vm.ok("tnufw deny from 10.0.2.2"); check(not reach(a) and not reach(b), "a ban goes before the wider rules")
        vm.ok("tnufw delete deny from 10.0.2.2"); check(reach(a) and reach(b), "and can be taken back")
        vm.ok("tnufw allow 7203/udp on em0"); check(ask(), "UDP rule with an interface")
        vm.ok("tnufw deny 7203/udp on em0"); check(not ask(), "the opposite rule replaces it")
        check(vm.run("grep -c 7203 /etc/tnufw.conf")[1] == "1", "one line in the file")

        # bad rule sets change nothing
        good = [l.split(" #")[0] for l in vm.ok("cat /proc/net/filter").splitlines()]
        for bad in ("default in accept\\nallow in tcp 99999\\n", "nonsense\\n", "allow in tcp 1\\ndefault in drop\\ndefault in accept\\n"):
            vm.fails(f"printf '{bad}' > /proc/net/filter")
        vm.fails("echo nonsense > /proc/net/filter")
        vm.fails("head -c 300000 /dev/zero > /proc/net/filter")
        now = [l.split(" #")[0] for l in vm.ok("cat /proc/net/filter").splitlines()]
        check(good[:-1] == now[:-1], "a refused rule set leaves the old one", (good, now))
        check("line 2" in vm.run("dmesg | tail -12")[1], "the kernel log names the line")
        vm.fails("tnufw allow 70000"); vm.fails("tnufw allow nosuchname"); vm.fails("tnufw deny 22 from 10.0.0.0/99"); vm.fails("tnufw delete 4711"); vm.fails("tnufw frobnicate")
        vm.ok("echo 'allow in tcp oops' >> /etc/tnufw.conf"); out = vm.fails("tnufw reload"); check("line" in out, "reload names the bad line", out)
        check(not reach(c) and reach(a), "and the active rules stay")
        out = vm.fails("tnufw boot", "a broken file at boot is an error"); check(not reach(a) and "allow in tcp 22" in vm.run("cat /proc/net/filter")[1], "then only SSH stays open", out)
        vm.ok("grep -v oops /etc/tnufw.conf > /tmp/c; cat /tmp/c > /etc/tnufw.conf; tnufw reload"); check(reach(a), "repaired")
        vm.ok("cat /proc/net/filter > /tmp/f; cat /tmp/f > /proc/net/filter", "what is read can be written back")
        vm.ok("tnufw allow ssh; tnufw allow 8000-8010; tnufw allow domain; tnufw allow icmp; tnufw default accept; tnufw default drop")
        print(vm.ok("cat /etc/tnufw.conf; tnufw status"))
        check(vm.run("ls -l /proc/net/filter")[1].startswith("-rw-------"), "only root reads the active rules")

        # a vanished peer (keepalive), with the filter as the wire cutter
        vm.ok("tnufw disable"); check(reach(b), "disabled again")
        vm.kill()
    finally:
        if vm.q.poll() is None: vm.kill()

def lan():
    args = lambda kind, mac: ["-netdev", f"socket,id=n,{kind}=127.0.0.1:{PORT + 16}", "-device", f"e1000,netdev=n,mac=52:54:00:00:00:{mac}"]
    v = boot("lan-a", PORT, args("listen", "0a")); w = boot("lan-b", PORT + 2, args("connect", "0b"))
    try:
        for m, n in ((v, 1), (w, 2)): m.ok(f"ifconfig em0 10.7.7.{n} netmask 255.255.255.0 up")
        time.sleep(3)
        ll = lambda m: re.search(r"(fe80::[0-9a-f:]+)", m.run("ifconfig em0")[1]).group(1)
        va, wa = ll(v), ll(w)
        for p in (7300, 7301): v.run(f"/mnt/d/nettest serve :: {p} &")
        v.run("/mnt/d/nettest udpserve :: 7302 &"); time.sleep(1)
        w.ok("/mnt/d/nettest get 10.7.7.1 7300", "IPv4 between the machines"); w.ok(f"/mnt/d/nettest get {va}%em0 7300", "IPv6 between the machines")
        w.ok(f"/mnt/d/nettest ask {va}%em0 7302 5000", "fragmented IPv6 datagram"); w.ok("/mnt/d/nettest ask 10.7.7.1 7302 5000", "fragmented IPv4 datagram")
        v.ok("tnufw allow 7300/tcp; tnufw enable")
        w.ok("/mnt/d/nettest get 10.7.7.1 7300", "allowed port, IPv4"); w.ok(f"/mnt/d/nettest get {va}%em0 7300", "allowed port, IPv6")
        w.fails("/mnt/d/nettest get 10.7.7.1 7301 2000", "blocked port, IPv4"); w.fails(f"/mnt/d/nettest get {va}%em0 7301 2000", "blocked port, IPv6")
        w.fails("/mnt/d/nettest ask 10.7.7.1 7302 5000", "blocked UDP, fragments"); w.fails(f"/mnt/d/nettest ask {va}%em0 7302 5000", "blocked UDP, IPv6 fragments")
        w.fails("ping -c 2 10.7.7.1", "ping is blocked"); v.ok("ping -c 2 10.7.7.2", "but not outwards")
        v.ok("tnufw allow icmp"); w.ok("ping -c 2 10.7.7.1", "until icmp is allowed")
        v.ok(f"tnufw allow 7301/tcp from {wa}"); w.ok(f"/mnt/d/nettest get {va}%em0 7301", "IPv6 source rule"); w.fails("/mnt/d/nettest get 10.7.7.1 7301 2000", "does not open IPv4")
        v.ok("tnufw allow 7301/tcp from 10.7.7.0/24 on em1"); w.fails("/mnt/d/nettest get 10.7.7.1 7301 2000", "rule for another interface")
        v.ok("tnufw allow 7302/udp"); w.ok("/mnt/d/nettest ask 10.7.7.1 7302 5000", "allowed UDP, fragments"); w.ok(f"/mnt/d/nettest ask {va}%em0 7302 5000", "allowed UDP, IPv6 fragments")
        v.ok(f"/mnt/d/nettest get {wa}%em0 9 500 | grep -v timed", "neighbour discovery works behind the filter (refused, not timed out)")
        # keepalive: cut the peer off without a word
        w.start("/mnt/d/nettest keep 10.7.7.1 7300"); w.wait("CUT", 30); v.run("ifconfig em0 down"); rc, out = w.done(60)
        check(rc == 0 and "given up" in out, "a dead peer is noticed by keepalive", out); v.run("ifconfig em0 10.7.7.1 netmask 255.255.255.0 up"); time.sleep(2)
        # attacks
        v.ok("tnufw disable")
        v.start("/mnt/d/nettest count 7030 9000"); v.wait("READY", 20); w.nettest("martian 10.7.7.1"); rc, out = v.done(30); check(out.endswith("counted 0"), "packets from 127.0.0.1, our own address and a group are dropped", out)
        w.nettest("evil4 10.7.7.2 10.7.7.1 em0"); w.nettest(f"evil6 {va}%em0"); time.sleep(2)
        v.ok("true", "the machine survives hostile fragments"); w.ok("/mnt/d/nettest ask 10.7.7.1 7302 5000", "and still reassembles")
        w.nettest("flood 10.7.7.1 7300 5000"); w.nettest("churn 10.7.7.1 7300 100")
        half = int(v.run("/mnt/d/nettest rows 7300 3")[1]); check(half <= 128, f"half-open connections are bounded ({half})")
    finally: v.kill(); w.kill()

def sysctl():
    vm = boot("sysctl", PORT, ["-nic", "none"])
    try:
        check(vm.ok("sysctl kernel.profile") == "kernel.profile = balanced", "balanced is the default")
        print(vm.ok("sysctl -a"))
        slices = {}
        for p in ("balanced", "desktop", "server"):
            vm.ok(f"sysctl -w kernel.profile={p}"); slices[p] = vm.ok("sysctl -n kernel.sched_timeslice_ms kernel.sched_wakeup_granularity_ms vm.dirty_background_bytes").split()
            print(f"  {p}: {slices[p]}"); vm.nettest("latency 1"); vm.nettest("latency 3"); vm.nettest("storm")
        check(len({tuple(s) for s in slices.values()}) == 3, "the profiles differ")
        vm.ok("sysctl -w kernel.sched_wakeup_granularity_ms=0"); print("  no wake-up preemption:"); vm.nettest("latency 3")
        for bad in ("kernel.profile=fast", "kernel.sched_timeslice_ms=0", "kernel.sched_timeslice_ms=abc", "net.core.somaxconn=70000", "vm.dirty_background_bytes=1", "net.ipv4.ip_local_port_range=5000", "kernel.osrelease=1", "no.such.key=1", "../../etc/hostname=x"):
            vm.fails(f"sysctl -w {bad}")
        vm.ok("mkdir -p /etc/sysctl.d; printf 'net.core.somaxconn = 100\\nkernel.profile=server\\n' > /etc/sysctl.d/50-a.conf; printf 'net/core/somaxconn=200\\n' > /etc/sysctl.d/60-b.conf; printf '# last\\nkernel.sched_timeslice_ms = 7\\n-no.such = 1\\n' > /etc/sysctl.conf")
        vm.ok("sysctl --system"); check(vm.ok("sysctl -n net.core.somaxconn kernel.profile kernel.sched_timeslice_ms").split() == ["200", "server", "7"], "order: sysctl.d by name, then sysctl.conf")
        vm.ok("sysctl -n kernel.sched_timeslice_ms=9; sysctl -p"); check(vm.ok("cat /proc/sys/kernel/sched_timeslice_ms") == "7", "-p reads /etc/sysctl.conf")
        check(vm.ok("cat /proc/sys/kernel/osrelease") == vm.run("uname -r")[1], "fixed values stay")
    finally: vm.kill()

def with_cmdline(iso, out, cmdline):
    """A copy of the ISO that boots with this kernel command line at once: the
    boot menu lies in it as plain text (and once more in the root image, for
    sysinstall), replaced by one of the same length."""
    menu = f"timeout: 0\n\n/Test\n    protocol: limine\n    path: boot():/boot/freetnu\n    module_path: boot():/boot/initrd.tar\n    cmdline: {cmdline}\n".encode()
    d, i = open(iso, "rb").read(), 0
    while (i := d.find(b"timeout: 3\ninterface_branding", i)) >= 0:
        j = d.index(b"\0", i); d = d[:i] + menu + b"\n" * (j - i - len(menu)) + d[j:]; i = j
    open(out, "wb").write(d)
    return out

def disk():
    """profile= on the command line, and an installed system: configuration
    applied at boot, firewall up before the services, write-back threshold."""
    global ISO
    live = ISO
    try:
        ISO = with_cmdline(live, f"{OUT}/cmdline.iso", "init=/sbin/bootd profile=server")
        vm = boot("cmdline", PORT, ["-nic", "none"], tools=False)
        check(vm.ok("cat /proc/sys/kernel/profile") == "server" and vm.ok("cat /proc/sys/kernel/sched_timeslice_ms") == "20", "profile=server on the command line"); vm.kill()
        ISO = with_cmdline(live, f"{OUT}/cmdline.iso", "init=/sbin/bootd profile=turbo")
        vm = boot("cmdline2", PORT, ["-nic", "none"], tools=False)
        check(vm.ok("cat /proc/sys/kernel/profile") == "balanced" and "unknown profile" in vm.run("dmesg | grep sysctl")[1], "an unknown profile is reported and ignored"); vm.kill()
    finally: ISO = live
    img = f"{OUT}/net-disk.img"
    with open(img, "wb") as f: f.truncate(2 << 30)
    drive = ["-drive", f"file={img},format=raw,if=ide,index=0"]
    vm = boot("install", PORT, ["-nic", "none"] + drive, tools=False, mem="2G")
    vm.ok("sysinstall --auto /dev/sda --user test --password freetnu --root-password freetnu", "installed on a disk", 300)
    vm.run("sync"); vm.kill()
    drive += ["-drive", f"file={OUT}/nettools.img,format=raw,if=ide,index=1,snapshot=on"]
    vm = VM("disk", PORT, ["-nic", "user,model=e1000", ] + drive, iso=False).login()
    try:
        check(re.search("ext[34]", vm.run("mount; dmesg | grep 'mounted root'")[1]), "runs from the disk")
        vm.ok("mkdir -p /mnt/d && mount /dev/sdb /mnt/d")
        # autosync writes every few seconds too: stop it, the threshold is what counts here
        vm.run("bootctl stop autosync"); vm.run("sync")
        for mib in (4, 64):
            vm.ok(f"sysctl -w vm.dirty_background_bytes={mib << 20}")
            print("        " + vm.ok("/mnt/d/nettest dirty /root/big 40", limit=200))
            left = int(re.search(r"Dirty:\s+(\d+)", vm.run("cat /proc/meminfo")[1]).group(1)) >> 10
            check(left <= 4 if mib == 4 else left > 20, f"threshold {mib} MiB: {left} MiB unwritten after 40 MiB"); vm.run("sync; rm /root/big; sync")
        vm.ok("printf 'kernel.profile = desktop\\n' > /etc/sysctl.d/50-x.conf || (mkdir -p /etc/sysctl.d; printf 'kernel.profile = desktop\\n' > /etc/sysctl.d/50-x.conf)")
        vm.ok("printf 'net.core.somaxconn = 777\\n' > /etc/sysctl.conf; tnufw allow 80/tcp; tnufw enable; sync")
    finally: vm.kill()
    vm = VM("disk2", PORT, ["-nic", "user,model=e1000"] + drive, iso=False).login()
    try:
        check(vm.ok("sysctl -n kernel.profile net.core.somaxconn").split() == ["desktop", "777"], "sysctl files are applied at boot")
        out = vm.ok("tnufw status"); check("Firewall: active" in out and "allow in tcp 80" in out, "the firewall is up after a reboot", out)
        log = vm.ok("bootctl status"); print(log)
        check(bool(re.search(r"06-sysctl\s+\S*exited", log)) and bool(re.search(r"07-firewall\s+\S*exited", log)), "both units ran", log)
        for _ in range(20):
            if "10.0.2.15" in vm.run("ifconfig")[1]: break
            time.sleep(1)
        check("10.0.2.15" in vm.run("ifconfig")[1], "DHCP at boot works with the firewall on"); vm.ok("ping -c 1 10.0.2.2")
        # a broken file: only SSH, and the unit says failed
        vm.ok("echo garbage >> /etc/tnufw.conf; sync")
    finally: vm.kill()
    vm = VM("disk3", PORT, ["-nic", "none"] + drive, iso=False).login()
    try:
        out = vm.ok("cat /proc/net/filter"); check("default in drop" in out and "tcp 22" in out and "tcp 80" not in out, "a broken file at boot leaves SSH only", out)
        check("garbage" not in vm.run("tnufw reload")[1] and "failed" in vm.run("bootctl status firewall")[1], "and the unit has failed", vm.run("bootctl status firewall")[1])
    finally: vm.kill()

def server():
    vm = boot("server", PORT, ["-smp", "2", "-nic", f"user,model=e1000,hostfwd=tcp:127.0.0.1:{PORT + 10}-:22,hostfwd=tcp:127.0.0.1:{PORT + 11}-:80"], mem="2G")
    def banner():
        try:
            with socket.create_connection(("127.0.0.1", PORT + 10), 5) as s: s.settimeout(8); return s.recv(4) == b"SSH-"
        except OSError: return False
    def http(n=1):
        try: return all(urllib.request.urlopen(f"http://127.0.0.1:{PORT + 11}/", timeout=8).status == 200 for _ in range(n))
        except OSError: return False
    try:
        # sshd makes its host keys at the first boot; nginx comes without a site
        end = time.time() + 120
        while not banner() and time.time() < end: time.sleep(2)
        vm.ok("mkdir -p /var/www/localhost/htdocs; echo hello > /var/www/localhost/htdocs/index.html")
        vm.ok("printf 'server {\\n listen 80 default_server;\\n root /var/www/localhost/htdocs;\\n}\\n' > /etc/nginx/http.d/test.conf")
        vm.ok("bootctl start nginx"); time.sleep(6)
        check(banner(), "sshd answers"); check(http(), "nginx answers")
        out = vm.ok("tnufw enable"); check("port 22 is closed" in out, "enabling on the console warns about sshd", out)
        check(not banner() and not http(), "both blocked"); vm.ok("tnufw disable")
        # with a session: ssh keeps its port
        s = socket.create_connection(("127.0.0.1", PORT + 10)); s.settimeout(8); s.recv(100)
        out = vm.ok("tnufw enable"); check("SSH session from 10.0.2.2" in out, "enabling keeps the port of a live SSH connection", out); check(banner(), "ssh still reachable"); check(not http(), "http is not")
        out = vm.fails("tnufw deny ssh"); check("not done" in out, "locking oneself out needs --force", out); vm.fails("tnufw delete 22"); check(banner(), "ssh still reachable")
        vm.ok("tnufw allow http"); check(http(), "http allowed"); vm.ok("tnufw deny ssh --force"); check(not banner(), "--force does it"); vm.ok("tnufw allow ssh"); s.close()
        vm.ok("bootctl restart sshd"); time.sleep(6); check(banner(), "sshd restarts while connections linger")
        while float(vm.run("cat /proc/uptime")[1].split()[0]) < 90: time.sleep(5)
        before = mem(vm); check(http(1500), "1500 HTTP requests"); time.sleep(35); after = mem(vm)
        check(after["KernelHeapUsed"] - before["KernelHeapUsed"] < 500, "leave nothing on the kernel heap (kB)", (before, after)); print("       ", before, after)
        print(vm.ok("tnufw status; netstat -an | head -20"))
    finally: vm.kill()

if __name__ == "__main__":
    a = sys.argv[1:]
    if "-h" in a or "--help" in a: print(__doc__); sys.exit(0)
    if "--iso" in a: i = a.index("--iso"); ISO = a[i + 1]; del a[i:i + 2]
    if "--mke2fs" in a: i = a.index("--mke2fs"); MKE2FS = a[i + 1]; del a[i:i + 2]
    tools()
    for name in a or ["tcp", "groups", "firewall", "lan", "sysctl", "disk"]:
        print(f"== {name}", flush=True)
        try: globals()[name]()
        except Exception as e: check(False, f"{name} stopped: {e!r}")
    print(f"\n{len(fails)} failed" if fails else "\nall passed")
    for f in fails: print("  " + f)
    sys.exit(bool(fails))
