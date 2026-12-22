#!/usr/bin/env python3
"""VirtIO devices in QEMU: virtio-blk, virtio-scsi, virtio-net, virtio-rng.

usage: tests/qemu/virtio_test.py [--iso FILE] SUITE...

Suites (default: all but the install ones and timeout; most take a minute or
two under emulation). Those with a variant run it for every transport unless
one is named: devices:legacy
  devices[:modern|legacy|transitional|noindirect|platform|packed]
              every device at once on 4 CPUs: names, sizes, serial numbers,
              read-only and 4Kn disks, reads and writes checked in the guest
              and against the image on the host. platform = the device wants
              VIRTIO_F_ACCESS_PLATFORM, packed = it offers packed queues too
  chains      the same with virtio-blk requests split into 4 KiB buffers
              (vtblk_seg=4096, a rebuilt ISO): 66 descriptors a request, with
              and without the indirect table
  integrity[:modern|legacy]
              200 MiB written with dd to a virtio-blk and a virtio-scsi disk,
              SHA-256 in the guest and of the image
  net[:modern|legacy|split|nomrg|mtu]
              DHCP, ping, TCP in both directions (hostfwd), link down and up;
              split = legacy without ANY_LAYOUT, nomrg = no mergeable buffers,
              mtu = the host dictates 1400
  merge       mergeable receive buffers really merged: 256-byte buffers
              (vtnet_rxbuf=256 on the kernel command line, a rebuilt ISO)
  errors      host I/O errors (blkdebug) reach the program as EIO, the disk
              stays usable
  timeout     a request the host never completes: the driver resets the
              device and carries on (about 2 minutes)
  big         3 TiB disks (sparse images): 64-bit sectors, READ/WRITE(16)
  rng         no entropy from the host: the boot does not wait for it
  regress     the older devices still work: e1000e, AHCI, NVMe
  install:blk-bios, install:blk-uefi, install:scsi-bios, install:scsi-uefi
              sysinstall --auto onto a blank disk, then boot it without the
              ISO, log in, write, reboot, read (several minutes each)

Run it from the repository root after `make iso EDITION=minimal`. Needs zig
(tests/virtio/vtest.c) and mke2fs. Each invocation uses the ports QS_PORT to
QS_PORT+3 (default 4810): run several at once on ports 4 apart. Transcripts:
build/test/virtio/net-*.log.
"""
import hashlib, json, os, re, shutil, socket, subprocess, sys, threading, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import net_test as nt
from net_test import VM, check

PORT = int(os.environ.get("QS_PORT", "4810"))
OUT = "build/test/virtio"
OVMF = "/opt/homebrew/share/qemu/edk2-x86_64-code.fd"
MODES = {"modern": ",disable-legacy=on", "legacy": ",disable-modern=on", "transitional": "", "noindirect": ",disable-legacy=on,indirect_desc=off",
         "platform": ",disable-legacy=on,iommu_platform=on", "packed": ",disable-legacy=on,packed=on"}

def image(name, size):
    p = f"{OUT}/{name}.img"
    if os.path.exists(p): os.remove(p)
    subprocess.run(["qemu-img", "create", "-q", "-f", "raw", p, size], check=True)
    return p

def tools():
    """vtest on a small ext2 image (one per invocation: several may run at once)."""
    global TOOLS
    d = f"{OUT}/tools-{PORT}"; TOOLS = d + ".img"
    os.makedirs(d, exist_ok=True)
    subprocess.run(["zig", "cc", "-target", "x86_64-linux-musl", "-static", "-O2", "-w", "-o", f"{d}/vtest", "tests/virtio/vtest.c"], check=True)
    if os.path.exists(TOOLS): os.remove(TOOLS)
    subprocess.run([nt.MKE2FS, "-q", "-t", "ext2", "-d", d, TOOLS, "16M"], check=True)

def mon(cmd):
    """One QEMU monitor command (the VM was started with monitor())."""
    with socket.create_connection(("127.0.0.1", PORT + 1), 5) as m:
        m.settimeout(1); time.sleep(0.2); m.sendall((cmd + "\n").encode()); time.sleep(0.5)
        try: return m.recv(65536).decode(errors="replace")
        except OSError: return ""

def monitor(): return ["-monitor", f"tcp:127.0.0.1:{PORT + 1},server=on,wait=off"]

def boot(name, args, opt="", **kw):
    """A live system with the tools on a read-only virtio-blk disk: /dev/vda, /t."""
    args = ["-cpu", "max", "-drive", f"file={TOOLS},format=raw,if=none,id=tools,readonly=on",
            "-device", f"virtio-blk-pci,drive=tools,serial=TOOLS{opt}"] + args
    vm = VM(name, PORT, args, **kw).login()
    vm.ok("mkdir -p /t && mount -o ro /dev/vda /t && test -x /t/vtest", f"{name}: up, tools mounted from a read-only virtio-blk disk")
    return vm

def sha_file(path, length):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while length > 0:
            b = f.read(min(length, 1 << 20))
            if not b: break
            h.update(b); length -= len(b)
    return h.hexdigest()

def rows(vm):
    """The kernel's disk list: name -> (bytes, sector size, kind, model, serial)."""
    out = vm.ok("/t/vtest list", "the kernel's disk list")
    r = {}
    for l in out.splitlines():
        f = l.split("\t") + [""] * 4  # (the console's last line comes without its trailing tabs)
        if len(f) >= 9 and f[1].isdigit(): r[f[0]] = (int(f[1]), int(f[2]), f[3], f[4], f[7])
    return r

def exercise(vm, dev, img, what):
    """Edges, random I/O against a copy in memory, then the host's view."""
    out = vm.ok(f"/t/vtest edges /dev/{dev}", f"{what}: reads and writes at the end of the disk")
    out = vm.ok(f"/t/vtest stress /dev/{dev} 8 7", f"{what}: 400 random reads and writes verified in the guest", limit=240)
    g = vm.ok(f"sync; dd if=/dev/{dev} bs=1M count=8 2>/dev/null | sha256sum", limit=120).split()[0]
    check(g == sha_file(img, 8 << 20), f"{what}: the image on the host holds the same 8 MiB", (g, out))

def devices(mode="modern", seg=0):
    opt = MODES[mode]
    b = image(f"dev-{mode}-b", "64M"); k = image(f"dev-{mode}-4k", "64M"); s1 = image(f"dev-{mode}-s1", "64M"); s2 = image(f"dev-{mode}-s2", "96M")
    s4k = image(f"dev-{mode}-s4k", "64M")
    args = ["-smp", "4",
        "-netdev", "user,id=n0", "-device", f"virtio-net-pci,netdev=n0{opt}",
        "-drive", f"file={b},format=raw,if=none,id=b", "-device", f"virtio-blk-pci,drive=b,serial=VBLK-0001{opt}",
        "-drive", f"file={k},format=raw,if=none,id=k", "-device", f"virtio-blk-pci,drive=k,logical_block_size=4096,physical_block_size=4096{opt}",
        "-device", f"virtio-scsi-pci,id=s0{opt}",
        "-drive", f"file={s1},format=raw,if=none,id=s1", "-device", "scsi-hd,drive=s1,bus=s0.0,serial=SCSI-0002",
        "-drive", f"file={s2},format=raw,if=none,id=s2", "-device", "scsi-hd,drive=s2,bus=s0.0,scsi-id=3,lun=2",
        "-drive", f"file={s4k},format=raw,if=none,id=s4k", "-device", "scsi-hd,drive=s4k,bus=s0.0,scsi-id=5,logical_block_size=4096,physical_block_size=4096",
        "-drive", f"file={TOOLS},format=raw,if=none,id=s3,readonly=on", "-device", "scsi-hd,drive=s3,bus=s0.0,scsi-id=9,serial=SCSI-RO",
        "-device", f"virtio-rng-pci{opt}"]
    vm = boot(f"devices-{mode}", args, opt, mem="2G")
    try:
        log = vm.ok("dmesg | grep -E 'vt(net|blk|scsi|rng)|virtio|block:'"); print(log)
        how = "legacy VirtIO" if mode == "legacy" else "VirtIO 1.x"
        for drv, n in (("vtnet", 1), ("vtblk", 3), ("vtscsi", 1), ("vtrng", 1)):
            check(len(re.findall(rf"{drv} \S+: {how}", log)) == n, f"{drv}: {n} device(s) on the {how} transport", log)
        check(("indirect descriptors" in log) == (mode != "noindirect"), "indirect descriptors used only when negotiated", log)
        check("seeded the random generator with 64 bytes" in log, "virtio-rng seeded the generator at boot", log)
        check("stopped" not in log and "failed" not in log, "no driver complaints", log)
        if seg: check(log.count(f"requests of 256 KiB in buffers of {seg} bytes") == 3, f"virtio-blk requests are chains of {seg}-byte buffers", log)
        r = rows(vm); print("        " + repr(r))
        want = {"vda": (16 << 20, 512, "VirtIO", "TOOLS"), "vdb": (64 << 20, 512, "VirtIO", "VBLK-0001"), "vdc": (64 << 20, 4096, "VirtIO", ""),
                "sda": (64 << 20, 512, "SCSI", "SCSI-0002"), "sdb": (96 << 20, 512, "SCSI", ""), "sdc": (64 << 20, 4096, "SCSI", ""), "sdd": (16 << 20, 512, "SCSI", "SCSI-RO")}
        for d, (size, ss, kind, serial) in want.items():
            got = r.get(d)
            check(got is not None and got[:3] == (size, ss, kind) and got[4] == serial, f"{d}: {size >> 20} MiB, {ss}-byte sectors, {kind}, serial {serial!r}", got)
        check(len(r) == len(want), "no other disks", sorted(r))
        check(r.get("sda", ("",) * 5)[3] == "QEMU QEMU HARDDISK", "the SCSI model comes from INQUIRY", r.get("sda"))
        parts = vm.ok("cat /proc/partitions")
        for d, mm in (("vda", "254 0"), ("vdb", "254 16"), ("vdc", "254 32"), ("sda", "8 0"), ("sdb", "8 16")):
            check(re.search(rf"^\s*{mm.split()[0]}\s+{mm.split()[1]}\s+\d+ {d}$", parts, re.M) is not None, f"{d} is device {mm.replace(' ', ':')}", parts)
        check(vm.ok("/t/vtest dev /dev/vdc") == "block 254:32" and vm.ok("/t/vtest dev /dev/sdb") == "block 8:16", "stat() on the nodes gives the same numbers")
        # read-only disks
        for d in ("vda", "sdd"):
            check(vm.ok(f"/t/vtest ro /dev/{d}") == "ro=1", f"{d}: BLKROGET says read-only")
            vm.fails(f"dd if=/dev/zero of=/dev/{d} bs=512 count=1", f"{d}: dd cannot write")
            check(vm.ok(f"/t/vtest wr /dev/{d}") == "write=-1 errno=1", f"{d}: write() fails with EPERM")
        check(vm.ok("/t/vtest ro /dev/vdb") == "ro=0", "vdb: BLKROGET says writable")
        out = vm.run("mkdir -p /m; mount /dev/sdd /m; grep sdd /proc/mounts; touch /m/x")
        check(out[0] != 0 and " ro" in out[1] and "read-only" in out[1], "mount without -o ro: mounted read-only with a warning, no writes", out); vm.run("umount /m")
        check("device asks" not in vm.run("dmesg | grep vt")[1] and "failed" not in vm.run("dmesg | grep -E 'vtblk|vtscsi'")[1], "the refused writes never reached the devices")
        # reads and writes, 512-byte and 4Kn, both drivers
        check(vm.ok("/t/vtest geom /dev/vdc") == f"size={64 << 20} ss=4096", "vdc: 4096-byte logical blocks (BLKSSZGET)")
        exercise(vm, "vdb", b, "virtio-blk"); exercise(vm, "vdc", k, "virtio-blk 4Kn"); exercise(vm, "sda", s1, "virtio-scsi"); exercise(vm, "sdb", s2, "virtio-scsi lun 2")
        exercise(vm, "sdc", s4k, "virtio-scsi 4Kn")
        # two at once, on different CPUs
        # (tsh has no `wait`: the first one's line is awaited instead)
        vm.start("/t/vtest stress /dev/vdb 8 11 > /tmp/a & /t/vtest stress /dev/sda 8 12 > /tmp/b; for i in $(seq 200); do if grep -q . /tmp/a; then break; fi; sleep 1; done; cat /tmp/a /tmp/b"); rc, out = vm.done(300)
        check(out.count("ok stress") == 2, "two disks stressed at the same time", out)
        # the network card next to all this
        for _ in range(30):
            if "10.0.2.15" in vm.run("ifconfig vtnet0")[1]: break
            time.sleep(1)
        vm.ok("ping -c 2 10.0.2.2", "ping through virtio-net")
        check(vm.ok("nproc") == "4", "4 CPUs")
        log = vm.run("dmesg | grep -E 'vtblk|vtscsi|virtio:'")[1]
        check("failed" not in log and "reset" not in log and "queue" not in log.replace("queue of", ""), "no I/O errors in the kernel log", log)
    finally: vm.kill()

def integrity(mode="modern"):
    opt = MODES[mode]
    b = image(f"int-{mode}-b", "256M"); s = image(f"int-{mode}-s", "256M")
    args = ["-nic", "none", "-drive", f"file={b},format=raw,if=none,id=b", "-device", f"virtio-blk-pci,drive=b{opt}",
        "-device", f"virtio-scsi-pci,id=s0{opt}", "-drive", f"file={s},format=raw,if=none,id=s", "-device", "scsi-hd,drive=s,bus=s0.0"]
    vm = boot(f"integrity-{mode}", args, opt, mem="2G")
    try:
        want = vm.ok("dd if=/dev/urandom of=/root/r bs=1M count=200 2>/dev/null; sha256sum /root/r", "200 MiB of random data", limit=300).split()[0]
        for dev, img in (("vdb", b), ("sda", s)):
            vm.ok(f"dd if=/root/r of=/dev/{dev} bs=1M 2>/dev/null && sync", f"{dev}: written with dd", limit=300)
            got = vm.ok(f"dd if=/dev/{dev} bs=1M count=200 2>/dev/null | sha256sum", f"{dev}: read back", limit=300).split()[0]
            check(got == want, f"{dev}: SHA-256 read back in the guest matches", (got, want))
            check(sha_file(img, 200 << 20) == want, f"{dev}: SHA-256 of the image on the host matches")
            # another block size, not a multiple of the sector
            got = vm.ok(f"dd if=/dev/{dev} bs=1000003 2>/dev/null | head -c 209715200 | sha256sum", f"{dev}: read back in odd pieces", limit=300).split()[0]
            check(got == want, f"{dev}: and matches again", (got, want))
        log = vm.run("dmesg | grep -E 'vtblk|vtscsi|virtio:'")[1]
        check("failed" not in log and "reset" not in log, "no I/O errors in the kernel log", log)
    finally: vm.kill()

def big():
    # 3 TiB (sparse): READ CAPACITY(16) and the 16-byte READ and WRITE, 64-bit sectors
    b = image("big-b", "3T"); s = image("big-s", "3T")
    args = ["-nic", "none", "-drive", f"file={b},format=raw,if=none,id=b", "-device", "virtio-blk-pci,drive=b",
        "-device", "virtio-scsi-pci,id=s0", "-drive", f"file={s},format=raw,if=none,id=s", "-device", "scsi-hd,drive=s,bus=s0.0"]
    vm = boot("big", args, mem="1G")
    try:
        r = rows(vm)
        for dev, img in (("vdb", b), ("sda", s)):
            check(r.get(dev, (0,))[0] == 3 << 40, f"{dev}: 3 TiB", r.get(dev))
            out = vm.ok(f"/t/vtest edges /dev/{dev}", f"{dev}: reads and writes at the end of the disk")
            check(f"size={3 << 40}" in out, f"{dev}: BLKGETSIZE64", out)
            # the last sector as the guest wrote it (vtest's pattern), seen from the host
            vm.run("sync")
            with open(img, "rb") as f: f.seek((3 << 40) - 512); last = f.read(512)
            check(last == bytes((i * 7 + 3) & 0xFF for i in range(512)), f"{dev}: the host finds the last sector written at 3 TiB - 512")
        log = vm.run("dmesg | grep -E 'vtblk|vtscsi|virtio:'")[1]; check("failed" not in log and "reset" not in log, "no I/O errors in the kernel log", log)
    finally:
        vm.kill(); os.remove(b); os.remove(s)

def pattern(n, start=0):
    return bytes((i * 2654435761) >> 11 & 0xFF for i in range(start, start + n))

def tcp_both(vm, mib=6):
    """6 MiB each way; the pattern is checked byte by byte on both sides."""
    total = mib << 20
    # host -> guest through hostfwd
    vm.start(f"/t/vtest recv 7000"); vm.wait("listening", 30)
    try:
        with socket.create_connection(("127.0.0.1", PORT + 2), 10) as c:
            c.settimeout(120)
            for m in range(mib): c.sendall(pattern(1 << 20, m << 20))
            c.shutdown(socket.SHUT_WR)
            ans = c.recv(64).decode()
    except OSError as e: ans = repr(e)
    rc, out = vm.done(180)
    check(rc == 0 and f"ok recv {total}" in out and ans == str(total), f"TCP host to guest: {mib} MiB arrive intact", (ans, out))
    # guest -> host: the guest connects to the host's address in the user network
    srv = socket.socket(); srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1); srv.bind(("127.0.0.1", PORT + 3)); srv.listen(1); srv.settimeout(120)
    res = {}
    def serve():
        try:
            c, _ = srv.accept(); c.settimeout(120); n = 0; bad = 0
            while True:
                d = c.recv(1 << 16)
                if not d: break
                if d != pattern(len(d), n): bad += 1
                n += len(d)
            c.sendall(str(n).encode()); c.close(); res["n"], res["bad"] = n, bad
        except OSError as e: res["err"] = repr(e)
    t = threading.Thread(target=serve); t.start()
    rc, out = vm.run(f"/t/vtest send 10.0.2.2 {PORT + 3} {mib}", 180)
    t.join(130); srv.close()
    check(rc == 0 and res.get("n") == total and res.get("bad") == 0 and f"peer={total}" in out, f"TCP guest to host: {mib} MiB arrive intact", (res, out))

NET = {"modern": ",disable-legacy=on", "legacy": ",disable-modern=on", "split": ",disable-modern=on,any_layout=off", "nomrg": ",disable-legacy=on,mrg_rxbuf=off",
       "mtu": ",disable-legacy=on,host_mtu=1400"}

def net(mode="modern", iso=None, name=None, rxbuf=0):
    opt = NET[mode]
    if iso: nt.ISO = iso
    args = monitor() + ["-smp", "2", "-netdev", f"user,id=n0,hostfwd=tcp:127.0.0.1:{PORT + 2}-:7000", "-device", f"virtio-net-pci,netdev=n0,id=nic0,mac=52:54:00:aa:bb:cc{opt}"]
    vm = boot(name or f"net-{mode}", args, mem="1G")
    try:
        log = vm.ok("dmesg | grep vtnet"); print(log)
        check(("legacy VirtIO" in log) == (mode in ("legacy", "split")), "the transport asked for", log)
        check(("mergeable" in log) == (mode != "nomrg"), "mergeable receive buffers negotiated unless the device has none", log)
        check(("header in its own descriptor" in log) == (mode == "split"), "header and frame share a descriptor unless the device forbids it", log)
        if rxbuf: check(f"receive buffers of {rxbuf} bytes" in log, f"receive buffers of {rxbuf} bytes", log)
        check("ether 52:54:00:aa:bb:cc" in log, "the MAC address comes from the device", log)
        for _ in range(40):
            if "10.0.2.15" in vm.run("ifconfig vtnet0")[1]: break
            time.sleep(1)
        out = vm.ok("ifconfig vtnet0"); check("inet 10.0.2.15" in out and "RUNNING" in out, "DHCP lease, interface running", out)
        check(f"mtu {1400 if mode == 'mtu' else 1500}" in out, "MTU " + ("taken from the host (1400)" if mode == "mtu" else "1500"), out)
        vm.ok("ping -c 3 10.0.2.2", "ping the gateway")
        vm.ok("ping -c 2 -s 1400 10.0.2.2", "ping with 1400 bytes of data")
        vm.ok("ping -c 2 -s 3000 10.0.2.2", "ping with 3000 bytes (fragments)")
        tcp_both(vm)
        # link state follows the device's status field
        mon("set_link nic0 off"); time.sleep(2)
        out = vm.run("ifconfig vtnet0")[1]; check("RUNNING" not in out, "link down: the interface is no longer running", out)
        mon("set_link nic0 on"); time.sleep(2)
        out = vm.run("ifconfig vtnet0")[1]; check("RUNNING" in out, "link up again", out)
        log = vm.run("dmesg | grep vtnet")[1]; check("link down" in log and "link up" in log, "both changes are in the kernel log", log)
        vm.ok("ping -c 2 10.0.2.2", "ping after the link came back")
        out = vm.ok("ifconfig vtnet0"); check("RX errors 0" in out and "TX errors 0" in out, "no interface errors", out)
        check("not a frame" not in vm.run("dmesg")[1], "no malformed frames")
    finally: vm.kill()

def variant_iso(extra):
    """build/freetnu.iso with `extra` added to every kernel command line."""
    root, out = f"{OUT}/iso_root-{PORT}", f"{OUT}/variant-{PORT}.iso"
    shutil.rmtree(root, ignore_errors=True); shutil.copytree("build/iso_root", root)
    conf = f"{root}/boot/limine/limine.conf"
    t = re.sub(r"^(\s*cmdline: .*)$", rf"\1 {extra}", open(conf).read(), flags=re.M); open(conf, "w").write(t)
    subprocess.run(["xorriso", "-as", "mkisofs", "-R", "-r", "-J", "-V", "FREETNU_LIVE", "-b", "boot/limine/limine-bios-cd.bin", "-no-emul-boot", "-boot-load-size", "4",
        "-boot-info-table", "-hfsplus", "-apm-block-size", "2048", "--efi-boot", "boot/limine/limine-uefi-cd.bin", "-efi-boot-part", "--efi-boot-image",
        "--protective-msdos-label", root, "-o", out], check=True, stderr=subprocess.DEVNULL)
    subprocess.run(["third_party/limine/limine", "bios-install", out], check=True, capture_output=True)
    return out

def merge():
    old = nt.ISO
    try:
        net("modern", iso=variant_iso("vtnet_rxbuf=256"), name="net-merge", rxbuf=256)
    finally: nt.ISO = old

def chains():
    old = nt.ISO
    try:
        nt.ISO = variant_iso("vtblk_seg=4096")
        devices("modern", seg=4096); devices("noindirect", seg=4096)
    finally: nt.ISO = old

def errors():
    # reads of the 512 bytes at 2 MiB fail in the host, as often as they are
    # tried. blkdebug rules name an offset in the image file and fire below a
    # format driver, hence qcow2, fully allocated so that the place is known
    def bad(n):
        p = f"{OUT}/err-{n}.qcow2"
        if os.path.exists(p): os.remove(p)
        subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", "-o", "preallocation=full", p, "16M"], check=True)
        m = json.loads(subprocess.check_output(["qemu-img", "map", "--output=json", p]))
        e = next(x for x in m if x["start"] <= 2 << 20 < x["start"] + x["length"])
        sector = (e["offset"] + (2 << 20) - e["start"]) // 512
        return (f"driver=qcow2,file.driver=blkdebug,file.image.driver=file,file.image.filename={p},file.inject-error.0.event=read_aio,file.inject-error.0.iotype=read,"
                f"file.inject-error.0.sector={sector},file.inject-error.0.errno=5,file.inject-error.0.once=off,if=none,id={n}")
    args = ["-nic", "none", "-drive", bad("b"), "-device", "virtio-blk-pci,drive=b",
        "-device", "virtio-scsi-pci,id=s0", "-drive", bad("s"), "-device", "scsi-hd,drive=s,bus=s0.0"]
    vm = boot("errors", args, mem="1G")
    try:
        for dev in ("vdb", "sda"):
            out = vm.fails(f"dd if=/dev/{dev} of=/dev/null bs=512 skip=4096 count=1", f"{dev}: a read the host fails is an error")
            check("I/O error" in out or "Input/output" in out, f"{dev}: EIO", out)
            out = vm.fails(f"dd if=/dev/{dev} of=/dev/null bs=1M skip=1 count=2", f"{dev}: also in the middle of a large read")
            vm.ok(f"dd if=/dev/{dev} of=/dev/null bs=512 skip=4097 count=2048", f"{dev}: the next megabyte still reads")
            vm.ok(f"dd if=/dev/zero of=/dev/{dev} bs=512 seek=4096 count=1", f"{dev}: writing there works")
            vm.ok(f"/t/vtest stress /dev/{dev} 1 3", f"{dev}: and the disk still works below the bad sector", limit=120)
        log = vm.ok("dmesg | grep -E 'vtblk|vtscsi'"); print(log)
        check(re.search(r"vtblk \S+: read of \d+ blocks at 4096 failed \(I/O error\)", log) is not None, "virtio-blk logs the status", log)
        check(re.search(r"vtscsi \S+ target 0 lun 0: read of \d+ blocks at 4096 failed: .*sense", log) is not None, "virtio-scsi logs the sense data", log)
        check("resetting" not in log, "an I/O error does not reset the device", log)
    finally: vm.kill()

def timeout():
    b = image("to-b", "64M"); s = image("to-s", "64M")
    # 4 KiB/s: the first 256 KiB request passes (the bucket was empty), the
    # second would take a minute, longer than the driver waits
    thr = "throttling.bps-total=4096"
    args = monitor() + ["-nic", "none", "-drive", f"file={b},format=raw,if=none,id=b,{thr}", "-device", "virtio-blk-pci,drive=b,id=vb",
        "-device", "virtio-scsi-pci,id=s0", "-drive", f"file={s},format=raw,if=none,id=s,{thr}", "-device", "scsi-hd,drive=s,bus=s0.0,id=sd"]
    vm = boot("timeout", args, mem="1G")
    try:
        for dev, node in (("vdb", "b"), ("sda", "s")):
            vm.ok(f"dd if=/dev/{dev} of=/dev/null bs=256k count=1", f"{dev}: first read")
            t = time.time()
            vm.fails(f"dd if=/dev/{dev} of=/dev/null bs=256k skip=1 count=1", f"{dev}: a read the host sits on fails", limit=120)
            check(25 < time.time() - t < 80, f"{dev}: after the driver's 30 s", time.time() - t)
            print(mon(f"block_set_io_throttle {node} 0 0 0 0 0 0"))
            vm.ok(f"/t/vtest stress /dev/{dev} 4 5", f"{dev}: the device works again after the reset", limit=240)
        log = vm.ok("dmesg | grep -E 'vtblk|vtscsi|virtio:'"); print(log)
        check("vtblk" in log and "request timed out; resetting the device" in log, "virtio-blk: timeout and reset logged", log)
        check("command timed out; resetting the adapter" in log, "virtio-scsi: timeout and reset logged", log)
        check("I/O is stopped" not in log, "both came back", log)
    finally: vm.kill()

def rng():
    for mode in ("modern", "legacy"):
        # an entropy source that does not deliver: a FIFO nobody writes to (a
        # writer that stays silent keeps the read end from seeing end-of-file)
        fifo = f"{OUT}/rng-{mode}.fifo"
        if os.path.exists(fifo): os.remove(fifo)
        os.mkfifo(fifo)
        keep = os.open(fifo, os.O_RDWR)
        vm = boot(f"rng-{mode}", ["-nic", "none", "-object", f"rng-random,id=r0,filename={fifo}", "-device", f"virtio-rng-pci,rng=r0{MODES[mode]}"], mem="1G")
        try:
            log = vm.ok("dmesg | grep vtrng"); print(log)
            check("the host has no entropy yet" in log, f"{mode}: the boot went on without entropy from the host", log)
            a = vm.ok("head -c 32 /dev/urandom | sha256sum"); b = vm.ok("head -c 32 /dev/urandom | sha256sum")
            check(len(a.split()[0]) == 64 and a != b, f"{mode}: /dev/urandom works meanwhile", (a, b))
            # now the host delivers: the pending request is collected from the timer tick
            os.write(keep, os.urandom(64)); time.sleep(3)
            c = vm.ok("head -c 32 /dev/urandom | sha256sum"); check(c not in (a, b), f"{mode}: and after the host delivered", c)
            # (64 bytes were asked for, 64 written: the FIFO is empty again if the device took them)
            os.set_blocking(keep, False)
            try: left = len(os.read(keep, 4096))
            except BlockingIOError: left = 0
            check(left == 0, f"{mode}: the device took the 64 bytes the host offered later", left)
        finally:
            vm.kill(); os.close(keep); os.remove(fifo)

def regress():
    a = image("reg-a", "64M"); n = image("reg-n", "64M")
    args = ["-smp", "2", "-nic", "user,model=e1000e", "-drive", f"file={a},format=raw,if=none,id=a", "-device", "ide-hd,drive=a,bus=ide.0,serial=SATA-0001",
        "-drive", f"file={n},format=raw,if=none,id=n", "-device", "nvme,drive=n,serial=NVME-0002"]
    vm = boot("regress", args, mem="2G")
    try:
        r = rows(vm); print("        " + repr(r))
        check(r.get("sda", ("",) * 5)[2:] == ("ATA", "QEMU HARDDISK", "SATA-0001") and r.get("nvme0n1", ("",) * 5)[2] == "NVMe" and r["nvme0n1"][4] == "NVME-0002", "AHCI and NVMe disks as before", r)
        parts = vm.ok("cat /proc/partitions"); check(re.search(r"^\s*8\s+0\s+65536 sda$", parts, re.M) and re.search(r"^\s*259\s+0\s+65536 nvme0n1$", parts, re.M), "8:0 and 259:0", parts)
        exercise(vm, "sda", a, "AHCI"); exercise(vm, "nvme0n1", n, "NVMe")
        check(vm.ok("/t/vtest ro /dev/sda") == "ro=0", "BLKROGET on a writable disk")
        for _ in range(40):
            if "10.0.2.15" in vm.run("ifconfig em0")[1]: break
            time.sleep(1)
        vm.ok("ping -c 2 10.0.2.2", "e1000e: DHCP and ping")
        vm.ok("mkdir -p /m && mount /dev/sda /m 2>&1 | grep -q . ; true")
    finally: vm.kill()

def install(kind="blk-bios"):
    bus, fw = kind.split("-")
    disk = image(f"install-{kind}", "4G")
    dev = "vda" if bus == "blk" else "sda"
    drive = (["-drive", f"file={disk},format=raw,if=none,id=d", "-device", "virtio-blk-pci,drive=d,serial=ROOTDISK"] if bus == "blk" else
             ["-device", "virtio-scsi-pci,id=s0", "-drive", f"file={disk},format=raw,if=none,id=d", "-device", "scsi-hd,drive=d,bus=s0.0,serial=ROOTDISK"])
    firm = ["-drive", f"if=pflash,format=raw,readonly=on,file={OVMF}"] if fw == "uefi" else []
    common = ["-cpu", "max", "-smp", "2", "-netdev", "user,id=n0", "-device", "virtio-net-pci,netdev=n0", "-device", "virtio-rng-pci"]
    # the live system: only VirtIO devices besides the CD
    vm = VM(f"install-{kind}", PORT, common + drive + firm, mem="2G").login()
    try:
        out = vm.ok(f"sysinstall --auto /dev/{dev} --user test --password test --root-password freetnu", f"sysinstall --auto /dev/{dev} from the live ISO ({fw.upper()})", limit=900)
        check("installation complete" in out, "installation complete", out[-400:])
        parts = vm.ok("cat /proc/partitions"); print(parts)
        check(all(f"{dev}{i}" in parts for i in (1, 2, 3)), f"partitions {dev}1 to {dev}3", parts)
        vm.run("sync"); vm.type("poweroff"); time.sleep(8)
    finally: vm.kill()
    for round in (1, 2):
        vm = VM(f"install-{kind}-boot{round}", PORT, common + drive + firm, iso=False, mem="2G")
        try:
            vm.wait("login:", 300); vm.type("test"); vm.wait("assword", 30); vm.type("test"); vm.wait("$ ", 60)
            vm.run("stty -echo 2>/dev/null; true")
            check(True, f"boot {round} from the disk without the ISO ({fw.upper()}): logged in as test")
            root = vm.ok("cat /proc/rootimage; grep ' / ' /proc/mounts; lsblk"); print(root)
            check(f"/dev/{dev}3" in root, f"the root filesystem is /dev/{dev}3", root)
            if round == 1:
                vm.ok("echo persistent-$(whoami) > ~/proof && sync", "write a file")
                log = vm.run("dmesg | grep -E 'vt(net|blk|scsi|rng)|VFS'")[1]; print(log)
                for _ in range(40):
                    if "10.0.2.15" in vm.run("ifconfig vtnet0")[1]: break
                    time.sleep(1)
                vm.ok("ping -c 2 10.0.2.2", "network on the installed system")
                vm.type("su -c poweroff"); vm.wait("assword", 20); vm.type("freetnu"); time.sleep(10)
            else:
                check(vm.ok("cat ~/proof") == "persistent-test", "the file written before the reboot is there")
        finally: vm.kill()

if __name__ == "__main__":
    a = sys.argv[1:]
    if "-h" in a or "--help" in a: print(__doc__); sys.exit(0)
    if "--iso" in a: i = a.index("--iso"); nt.ISO = a[i + 1]; del a[i:i + 2]
    os.makedirs(OUT, exist_ok=True)
    nt.OUT = OUT
    tools()
    default = ["devices:modern", "devices:legacy", "devices:transitional", "devices:noindirect", "integrity:modern", "integrity:legacy",
               "devices:platform", "devices:packed", "chains", "net:modern", "net:legacy", "net:split", "net:nomrg", "net:mtu", "merge", "errors", "big", "rng", "regress"]
    for name in a or default:
        print(f"== {name}", flush=True)
        f, _, arg = name.partition(":")
        try: globals()[f](*([arg] if arg else []))
        except Exception as e: check(False, f"{name} stopped: {e!r}")
    print(f"\n{len(nt.fails)} failed" if nt.fails else "\nall passed")
    for f in nt.fails: print("  " + f)
    sys.exit(bool(nt.fails))
