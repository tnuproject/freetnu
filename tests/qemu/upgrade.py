#!/usr/bin/env python3
"""An installed system of an older FreeTNU is updated with a local bundle, then
its packages change to those of the new base; nothing of the user's is lost.

usage: tests/qemu/upgrade.py --iso OLD-SERVER.iso --bundle NEW.tnuup [--keep]

The packages come from universev2/out-glibc of this computer (REPO_DIR). The
transcripts and the disk: build/test/upgrade-QS_PORT/.
"""
import functools, http.server, importlib.util, os, re, subprocess, sys, threading, time
here = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, here)
import net_test
from net_test import VM, check, fails
s = importlib.util.spec_from_file_location("ins", here + "/install-server.py"); ins = importlib.util.module_from_spec(s); s.loader.exec_module(ins)

a = sys.argv[1:]
opt = lambda n: a[a.index(n) + 1]
PORT = ins.PORT; OUT = ins.OUT = net_test.OUT = f"build/test/upgrade-{PORT}"; ins.KEY = f"{OUT}/key"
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

def start(name):
    vm = VM(name, PORT, ins.drives(hd, bus="virtio") + ["-nic", "user,model=virtio-net-pci", "-smp", "4"], iso=False, mem="3G")
    ins.login(vm, ins.USER, ins.PW)
    vm.type("sudo id; echo SU\"DO\""); vm.wait("assword", 40); vm.type(ins.PW); vm.wait("SUDO", 40)
    vm.type("sudo tsh"); vm.wait("$ ", 30); vm.run("stty -echo 2>/dev/null; true")
    return vm

def mine(vm, what):
    """What belongs to the user, and what the administrator has set."""
    check(vm.run("cd /home/anna && sha256sum -c /root/sums | grep -vc OK$; cd /")[1].strip() == "0", f"{what}: 300 files of the user are the same")
    o = vm.run("ls -l /home/anna/link /home/anna/run.sh; cat /etc/nginx/nginx.conf | grep -c MINE; grep -c MINE /etc/ssh/sshd_config; cat /etc/motd.mine; stat -c %U:%a /home/anna/secret; hostname; id anna; crontab -l 2>/dev/null | tail -1")[1]
    check("link -> file1" in o and "-rwxr-x---" in o, f"{what}: links and modes", o); check("anna:600" in o, f"{what}: owner", o)
    check("\n1\n1\nmy own file" in o, f"{what}: the settings that were changed", o); check("wheel" in o, f"{what}: groups", o)
    print(vm.run("bootctl list | head -40 | cut -c1-110; cat /etc/os-release | head -3; uname -r; df -h / | tail -1")[1])

hd = ins.disk("system", "12G")
pub = ins.key()
img = ins.files({"c": ins.conf(pub, disk=ins.DEV["virtio"][0], net="dhcp", net_addr=None, net_gw=None, net_dns=None)})
vm = ins.live("1-install", hd, img, bus="virtio")
try:
    rc, out = ins.install(vm, "c"); check(rc == 0, "the old version is installed", out[-600:])
    vm.off("poweroff", 60)
finally: vm.kill()

vm = start("2-old")
try:
    for _ in range(60):
        if vm.run("test -e /etc/freetnu/firstboot")[0]: break
        time.sleep(4)
    print(vm.run("tpkg update | tail -2; tpkg install -y mariadb mariadb-client redis postgresql17 bash python3 htop git 2>&1 | tail -3", 900)[1][-500:])
    # (0.7 let MariaDB take its log for permanent memory, so its first start never
    # ends, and forgot the names of PostgreSQL's programs: who used that one made them)
    vm.run("ln -s /usr/libexec/postgresql17/* /usr/bin/ 2>/dev/null; bootctl enable --now mariadb; bootctl enable --now redis; bootctl enable --now postgresql; sleep 45", 120)
    vm.ok("for i in $(seq 1 60); do su postgres -c \"psql -c 'select 1'\" >/dev/null 2>&1 && break; sleep 2; done; su postgres -c \"psql -c 'create table fruit(id int primary key, n text)'\"; su postgres -c \"psql -c \\\"insert into fruit values (1, 'mela'), (2, 'pera')\\\"\"; echo 'host all all 10.9.0.0/16 md5 # MINE' >> $(ls /var/lib/postgresql/17/data/pg_hba.conf /var/lib/postgres/data/pg_hba.conf 2>/dev/null | head -1)", "PostgreSQL with rows", 200)
    vm.ok("echo 'requirepass geheim' >> $(ls /etc/valkey/valkey.conf /etc/redis.conf 2>/dev/null | head -1); bootctl restart redis; sleep 2; redis-cli -a geheim ping", "a password for redis")
    vm.ok("redis-cli -a geheim set k42 answer; redis-cli -a geheim save", "a key in redis")
    vm.run("cd /home/anna; for i in $(seq 1 300); do head -c $((i * 97)) /dev/urandom > file$i; done; ln -s file1 link; echo '#!/bin/sh' > run.sh; chmod 750 run.sh; echo x > secret; chmod 600 secret; chown -R anna:anna /home/anna; sha256sum file* > /root/sums; cd /; mkdir -p /root/away/unread/deep /root/away/long; cd /root/away/long; for i in $(seq 1 400); do : > a-rather-long-name-for-a-file-$i; done; cd /", 300)
    vm.ok("echo '# MINE' >> /etc/nginx/nginx.conf; echo '# MINE' >> /etc/ssh/sshd_config; echo my own file > /etc/motd.mine; sync", "settings changed")
    mine(vm, "before")
    was = vm.run("sed -n s/^VERSION_ID=//p /etc/os-release")[1].strip().strip('"'); musl = vm.run("grep -l '^Origin: alpine/' /var/tpkg/installed/*/manifest | wc -l")[1].strip() != "0"; print("updating from", was)
    print(vm.run("tpkg list --installed | wc -l")[1])
    b = os.path.basename(BUNDLE)
    vm.ok(f"curl -sSf -o /root/{b} http://10.0.2.2:{PORT + 5}/{b}", "the bundle is there", 300)
    rc, out = vm.run(f"tnu-update apply -y /root/{b}", 900); check(rc == 0, "the update is applied by the old program", out[-900:]); print(out[-700:])
    vm.off("sync; poweroff", 120)
finally: vm.kill()
ins.fsck(hd, "after the update", lost=True)

vm = start("3-new")
try:
    o = vm.ok("ls -ld /bin /sbin /lib /lib64 /usr/sbin /usr/lib64; test ! -e /var/tpkg/merging", "started"); check(o.count(" -> ") == 6, "one directory for programs, one for libraries", o)
    mine(vm, "new system, old packages")
    # (folders that nobody has listed since the start, one of them with a hashed tree: fsck looks at their ".." afterwards)
    vm.ok("mv /root/away/unread /root/here; mv /root/away/long /var/tmp/long; sync", "folders move")
    # (only where the packages change their base: until 0.7)
    if musl: vm.run("bootctl stop mariadb; sleep 2", 120); rc, o = vm.run("sh /usr/libexec/freetnu/rebase-data before mariadb; ls -d /var/lib/mysql*", 300); check(rc == 0 and "begins afresh" in o and "mysql.unfinished" in o, "a MariaDB that never came up is put aside", o[-900:])
    # (its own first start does not find its files once /bin is /usr/bin)
    vm.ok("mariadb-install-db --user=mysql --basedir=/usr --datadir=/var/lib/mysql --skip-test-db > /dev/null 2>&1; bootctl start mariadb; for i in $(seq 1 120); do mariadb -e \"select 1\" >/dev/null 2>&1 && break; sleep 2; done; mariadb -e \"create database shop; create table shop.t(id int, n text); insert into shop.t values (1,'uno'),(2,'due')\"", "a database with rows, by the old package", 300)
    vm.run("rm -f /tmp/x; mariadb-admin status"); check("mela" in vm.run("su postgres -c \"psql -c 'select * from fruit'\"", 60)[1], "PostgreSQL's rows, still by the old package"); check("answer" in vm.run("redis-cli -a geheim get k42")[1], "the key, still by the old package")
    vm.ok("grep '^repo universe https://github.com/tnuproject/universev2 glibc$' /etc/tpkg/sources.list", "the packages come from the new part of the repository")
    vm.run(f"echo 'repo universe http://10.0.2.2:{PORT + 6} glibc [trusted]' > /etc/tpkg/sources.list")
    print(vm.run("tpkg update 2>&1 | tail -3", 120)[1][-400:])
    rc, out = vm.run("tpkg upgrade -y 2>&1", 1800); check(rc == 0, "the packages change to the new base", out[-1500:]); print(out[:900], "\n...\n", out[-1200:])
    vm.off("sync; poweroff", 120)
finally: vm.kill()
ins.fsck(hd, "after the packages")

vm = start("4-after")
try:
    time.sleep(15)
    mine(vm, "new packages")
    check(vm.run("grep -l '^Origin: alpine/' /var/tpkg/installed/*/manifest | wc -l")[1].strip() == "0", "no package of the old base is left", vm.run("grep -l '^Origin: alpine/' /var/tpkg/installed/*/manifest")[1][:500])
    check("uno" in vm.run("mariadb -e 'select * from shop.t'", 90)[1], "the database", vm.run("bootctl status mariadb; bootctl logs mariadb -n 12")[1][-1500:])
    check("mela" in vm.run("su postgres -c \"psql -c 'select * from fruit'\"", 60)[1], "PostgreSQL's rows", vm.run("bootctl status postgresql; tail -5 /var/lib/tnu-rebase/postgresql.log")[1][-1500:])
    vm.ok("grep MINE /var/lib/postgres/data/pg_hba.conf", "who may come in there")
    check("NOAUTH" in vm.run("valkey-cli get k42")[1], "the password still counts")
    check("answer" in vm.run("valkey-cli -a geheim get k42")[1], "the key", vm.run("bootctl status valkey; ls -la /var/lib/redis /var/lib/valkey")[1][-900:])
    check("200" in vm.run("curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1/")[1], "nginx answers", vm.run("bootctl status nginx; nginx -t")[1][-900:])
    vm.ok("python3 -c 'import ssl, sqlite3; print(ssl.OPENSSL_VERSION)'; git --version; bash -c 'echo $BASH_VERSION'", "programs run")
    print(vm.run("tnu-update list 2>/dev/null | tail -5; snapshots list 2>/dev/null | tail -4")[1])
    # the power goes while the database writes: what it has confirmed stays
    vm.run("(i=0; while true; do i=$((i+1)); mariadb -e \"insert into shop.t values ($((i+100)),'x')\" && echo $i > /tmp/n && echo COUNT $i > /dev/ttyS0; done) > /dev/null 2>&1 &")
    time.sleep(25); n = int(vm.run("cat /tmp/n")[1].split()[-1])
finally: vm.kill()
ins.fsck(hd, "after the power cut")
vm = start("5-cut")
try:
    vm.run("for i in $(seq 90); do mariadb -e 'select 1' > /dev/null 2>&1 && break; sleep 2; done", 240); o = vm.run("mariadb -N -e 'select count(*) from shop.t where id > 100' | cat", 90)[1]; got = int((re.findall(r"^(\d+)\r?$", o, re.M) or [0])[-1])
    check(n > 3 and got >= n, f"{n} rows were confirmed before the power cut, {got} are there", vm.run("bootctl logs mariadb -n 12")[1][-1500:])
    # and somebody wants the old system again
    rc, o = vm.run("tnu-update rollback 2>&1", 900); check(rc == 0 and "Rollback complete" in o, "back to the system before the update", o[-1500:]); print(o[-700:])
    vm.off("sync; poweroff", 120)
finally: vm.kill()
ins.fsck(hd, "after going back")
vm = start("6-back")
try:
    o = vm.run("uname -r; grep VERSION_ID /etc/os-release; ls -ld /bin /lib /usr/sbin; grep -l '^Origin: alpine/' /var/tpkg/installed/*/manifest | wc -l")[1]
    check(was in o and (" -> " not in o) == musl, "the old system with its own directories and packages", o[-900:])
    mine(vm, "the old system")
    vm.ok("python3 -c 'import ssl, sqlite3; print(ssl.OPENSSL_VERSION)'; git --version; bash -c 'echo $BASH_VERSION'; tpkg verify 2>&1 | tail -3", "its programs run", 120)
    check("200" in vm.run("curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1/")[1], "its nginx answers", vm.run("bootctl status nginx; nginx -t")[1][-900:])
    check("mela" in vm.run("su postgres -c \"PATH=$PATH:/usr/libexec/postgresql17 psql -c 'select * from fruit'\"", 60)[1], "its PostgreSQL has the rows", vm.run("bootctl status postgresql; ls -la /var/lib/postgresql/17 /var/lib/postgresql/17/data | head -40")[1][-1500:])
    vm.off("sync; poweroff", 120)
finally: vm.kill()
if "--keep" not in a: os.unlink(hd)
print(f"\n{len(fails)} failed" if fails else "\nall passed")
for f in fails: print("  " + f)
sys.exit(bool(fails))
