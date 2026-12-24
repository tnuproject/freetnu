"""firefox.py ISO MINUTES OUT: the desktop with Firefox at work on a real processor (KVM), and which processes die.

Emulated processors never look ahead into page tables, have no AVX-512 and
are slow; what goes wrong only on real ones shows here. .github/workflows/kvm.yml
runs it on GitHub's machines. Extra pages come from the web if there is one.
Environment: MEM, SMP, CPU, PAGES, OPTIONS (for the kernel, such as tsc.skew=420)."""
import os, re, subprocess, sys, time
iso, minutes, out = sys.argv[1], float(sys.argv[2]), sys.argv[3]
os.environ.setdefault("VM_PORT", "4660")
here = os.path.dirname(os.path.abspath(__file__)); tool = os.path.join(here, "..", "..", "tools", "vm.py")
os.makedirs(out, exist_ok=True); os.makedirs(os.path.join(here, "..", "..", "build", "test"), exist_ok=True)
def v(*a, t=700, show=False):
    r = subprocess.run([sys.executable, tool, *a], capture_output=True, text=True, timeout=t)
    if show: print(r.stdout, r.stderr, flush=True)
    return r.stdout
def run(c, s=30): return v("run", c, str(s))
def stop(why): print(why, flush=True); v("shot", out + "/end.png"); v("stop"); sys.exit(1)
opt = os.path.abspath(os.path.join(out, "options.txt")); open(opt, "w").write(os.environ.get("OPTIONS", ""))
web = subprocess.Popen([sys.executable, "-m", "http.server", "8099", "--bind", "127.0.0.1", "-d", here], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
kvm = os.path.exists("/dev/kvm")
t0 = time.time()
v("start", iso, "--mem", os.environ.get("MEM", "10G"), "--smp", os.environ.get("SMP", "4"), "--cpu", os.environ.get("CPU", "host" if kvm else "max"), "--", *(["-accel", "kvm"] if kvm else []), "-fw_cfg", "name=opt/freetnu.cmdline,file=" + opt, show=True)
v("wait", "login:", "400"); print(f"login after {time.time() - t0:.0f} s", flush=True); v("login", show=True)
for _ in range(100):
    if "yes" in run("pgrep plasmashell >/dev/null && echo yes", 20): break
    time.sleep(3)
else: stop("no desktop")
print(f"desktop after {time.time() - t0:.0f} s", flush=True); time.sleep(15); v("shot", out + "/desktop.png")
print(run("grep -E 'model name|flags' /proc/cpuinfo | sort -u | cut -c1-900; dmesg | grep -E 'cpu:|XSAVE|smp:|tsc:|initramfs'; free -m; echo 1 > /proc/sys/debug/exception-trace"), flush=True)
pages = [f"http://10.0.2.2:8099/stress.html?n={i}" for i in range(4)] + os.environ.get("PAGES", "https://en.wikipedia.org/wiki/Linux https://github.com/torvalds/linux https://www.youtube.com https://www.reddit.com https://www.repubblica.it").split()
run("tr '\\0' '\\n' < /proc/$(pgrep plasmashell | head -1)/environ | grep -E 'DISPLAY|XDG_|DBUS|XAUTH|KWIN|QT_|LIBGL' > /tmp/env; printf 'set -a; . /tmp/env; set +a\\ncd; exec \"$@\"\\n' > /tmp/s.sh; su liveuser -c \"sh /tmp/s.sh firefox " + " ".join("'%s'" % p for p in pages) + "\" > /tmp/fx.log 2>&1 &", 8)
def procs():
    o = run("ps aux | grep -E ' (Isolated|Web Co|WebExt|Privileged|RDD|Socket|Utility|firefox|GPU)'")
    return {m[1]: m[2] for m in re.finditer(r"^\s*(\d+)\s+\d+\s+liveuser.*?K (.*)$", o, re.M)}
FAULT = re.compile(r"\(signal|killed|panic|did not answer|Out of memory|WARN")
seen, bad, old, r = 0, 0, {}, 0
end = time.time() + minutes * 60
while time.time() < end:
    for k in ("ctrl-tab", "pgdn", "pgdn", "pgup"): v("key", k); time.sleep(1.2)
    if r % 3 == 1: v("key", "f5")
    if r % 6 == 5:
        new = procs(); gone = {p: n for p, n in old.items() if p not in new}; old = new
        log = run("dmesg | grep -vE 'ps\\[|grep\\['", 40).split("\n"); fresh = [l for l in log[seen:] if FAULT.search(l) or "stack:" in l or "mappings" in l or "rax=" in l]; seen = len(log)
        print(f"{time.time() - t0:.0f} s: {len(new)} processes, gone {gone or 'none'}; " + run("free -m | sed -n 2p").strip(), flush=True)
        for l in fresh[:60]: print("   ", l[:700], flush=True)
        if any("killed" in l or "panic" in l for l in fresh): bad += 1; v("shot", f"{out}/bad{bad}.png")
        if not new: v("shot", out + "/gone.png"); print(run("tail -20 /tmp/fx.log"), flush=True); break
    if r % 12 == 0: v("shot", f"{out}/{r:03}.png")
    r += 1
open(out + "/dmesg.txt", "w").write(run("dmesg", 60)); open(out + "/fx.txt", "w").write(run("cat /tmp/fx.log", 60)); open(out + "/ps.txt", "w").write(run("ps aux; free -m; cat /proc/meminfo", 60))
v("shot", out + "/end.png"); v("stop"); web.terminate()
print("programs that were ended:", bad); sys.exit(bad != 0)
