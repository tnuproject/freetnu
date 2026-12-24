"""Process, host name and IPC namespaces (kernel/src/proc/ns.rs). As root."""
import ctypes, os, select, signal, socket, struct, sys, time
libc = ctypes.CDLL(None, use_errno=True)
NEWNS, NEWUTS, NEWIPC, NEWUSER, NEWPID = 0x20000, 0x4000000, 0x8000000, 0x10000000, 0x20000000
bad = 0
def check(what, ok, more=""):
    global bad
    print(("ok   " if ok else "FAIL ") + what, "" if ok else more, flush=True)
    bad += not ok

def child(f):
    """f() in a child; what it says and how it ended"""
    r, w = os.pipe()
    pid = os.fork()
    if pid == 0:
        os.close(r)
        try: os.write(w, repr(f()).encode()); os._exit(0)
        except BaseException as e: os.write(w, repr(repr(e)).encode()); os._exit(9)
    os.close(w)
    d = b""
    while b := os.read(r, 65536): d += b
    os.close(r)
    return eval(d.decode() or "None"), os.waitpid(pid, 0)[1], pid

def spawn(f):
    pid = os.fork()
    if pid == 0:
        try: os._exit(f() or 0)
        except BaseException as e: print("child:", repr(e), flush=True); os._exit(99)
    return pid

outer = os.getpid()

def basics():
    os.unshare(NEWPID)
    def first():
        out = {"pid": os.getpid(), "ppid": os.getppid(), "pgid": os.getpgid(0), "self": os.readlink("/proc/self/ns/pid")}
        kid = spawn(lambda: 0 if (os.getpid(), os.getppid()) == (2, 1) else 1)
        out["kid"] = kid
        out["wait"] = os.waitpid(kid, 0)
        libc.mount(b"proc", b"/proc", b"proc", 0, None)
        out["proc"] = sorted(int(x) for x in os.listdir("/proc") if x.isdigit())
        out["stat"] = open("/proc/self/stat").read().split()[0]
        out["nspid"] = [l for l in open("/proc/self/status").read().splitlines() if l.startswith("NSpid")]
        try: os.kill(outer, 0); out["see"] = True
        except ProcessLookupError: out["see"] = False
        os.setsid(); out["sid"] = os.getsid(0)
        # a signal it does not handle, and one it cannot
        os.kill(1, signal.SIGTERM); os.kill(1, signal.SIGKILL)
        return out
    r = child(first)
    return r[0], r[1], os.readlink("/proc/self/ns/pid"), os.readlink("/proc/self/ns/pid_for_children")
(got, st, mine, kids), _, _ = child(basics)
print(got)
check("first process is 1, its parent 0", got["pid"] == 1 and got["ppid"] == 0)
check("its child is 2 and is waited for as 2", got["kid"] == 2 and got["wait"] == (2, 0))
check("/proc shows this namespace", got["proc"] == [1] and got["stat"] == "1" and got["nspid"] == ["NSpid:\t1"])
check("nobody outside can be reached", got["see"] is False)
check("setsid gives 1", got["sid"] == 1)
check("process 1 survives its own SIGTERM and SIGKILL", st == 0)
check("the descriptors differ", got["self"] == kids != mine)

def killed():
    """the others end with process 1"""
    os.unshare(NEWPID)
    r, w = os.pipe()
    def first():
        for i in range(3): spawn(lambda: time.sleep(60))
        def deep():
            os.unshare(NEWPID); spawn(lambda: time.sleep(60)); time.sleep(60)
        spawn(deep); time.sleep(0.5); return 7
    p = spawn(first); os.close(w)
    st = os.waitpid(p, 0)[1]
    t = time.time(); os.read(r, 1)          # until every copy of w is closed
    try: os.fork(); late = "born"
    except OSError as e: late = e.errno
    if os.getpid() == 0: os._exit(0)
    return st, time.time() - t < 5, late
r, _, _ = child(killed)
check("all end with process 1, and nobody is born after", r == (7 << 8, True, 12), r)

def orphans():
    os.unshare(NEWPID)
    def first():
        def mid(): spawn(lambda: (time.sleep(0.3), os._exit(5 if os.getppid() == 1 else 6))); return 0
        a = spawn(mid); got = {}
        while True:
            try: p, s = os.wait(); got[p] = s >> 8
            except ChildProcessError: return got
    return child(first)[0]
r, _, _ = child(orphans)
check("orphans go to process 1", r == {2: 0, 3: 5}, r)

def siginfo():
    os.unshare(NEWPID)
    def first():
        signal.pthread_sigmask(signal.SIG_BLOCK, [signal.SIGUSR1, signal.SIGCHLD])
        k = spawn(lambda: os.kill(1, signal.SIGUSR1))
        a = signal.sigwaitinfo([signal.SIGUSR1]).si_pid; b = signal.sigwaitinfo([signal.SIGCHLD]).si_pid
        i = os.waitid(os.P_PID, k, os.WEXITED).si_pid
        x, y = socket.socketpair(); 
        s = socket.socket(socket.AF_UNIX); s.bind("\0nstest"); s.listen(1)
        def conn(): c = socket.socket(socket.AF_UNIX); c.connect("\0nstest"); time.sleep(0.2)
        k2 = spawn(conn); c, _ = s.accept()
        peer = struct.unpack("3i", c.getsockopt(socket.SOL_SOCKET, 17, 12))[0]
        fd = os.pidfd_open(k2); w = os.waitid(os.P_PIDFD, fd, os.WEXITED).si_pid
        return k, a, b, i, k2, peer, w
    return child(first)[0]
r, _, _ = child(siginfo)
check("numbers in signals, waitid, sockets, pidfds", r == (2, 2, 2, 2, 3, 3, 3), r)

def outside():
    os.unshare(NEWPID)
    p = spawn(lambda: time.sleep(60))
    time.sleep(0.2)
    os.kill(p, signal.SIGTERM); time.sleep(0.2)
    alive = os.waitpid(p, os.WNOHANG) == (0, 0)
    fd = os.open(f"/proc/{p}/ns/pid", os.O_RDONLY)
    def joiner():
        os.setns(fd, NEWPID); me = os.getpid()
        return me == os.getpid(), child(lambda: (os.getpid(), os.getppid()))[0]
    j = child(joiner)[0]
    os.kill(p, signal.SIGKILL)
    return alive, j, os.waitpid(p, 0)[1]
r, _, _ = child(outside)
check("from outside: SIGTERM ignored, setns joins, SIGKILL ends it", r == (True, (True, (3, 2)), 9), r)

def uts():
    old = os.uname().nodename
    os.unshare(NEWUTS); socket.sethostname("inside")
    return old, os.uname().nodename
r, _, _ = child(uts)
check("host name of its own", r[1] == "inside" and os.uname().nodename == r[0], r)

def ipc():
    a = libc.shmget(4711, 4096, 0o1600)
    os.unshare(NEWIPC)
    b = libc.shmget(4711, 4096, 0)
    c = libc.shmget(4711, 4096, 0o1600)
    return a >= 0, b, c >= 0
r, _, _ = child(ipc)
check("System V objects of its own", r == (True, -1, True), r)
libc.shmctl(libc.shmget(4711, 0, 0), 0, None)

def user():
    os.setgid(1000); os.setuid(1000)
    try: os.unshare(NEWPID); plain = True
    except PermissionError: plain = False
    os.unshare(NEWUSER | NEWPID | NEWUTS | NEWIPC | NEWNS)
    socket.sethostname("mine")
    return plain, child(lambda: os.getpid())[0], os.uname().nodename
r, _, _ = child(user)
check("an ordinary user needs a user namespace", r == (False, 1, "mine"), r)

def net():
    """a network of its own: only a loopback, down until asked"""
    out = socket.socket(); out.bind(("127.0.0.1", 0)); out.listen(1); port = out.getsockname()[1]
    ab = socket.socket(socket.AF_UNIX); ab.bind("\0outside"); ab.listen(1)
    fs = socket.socket(socket.AF_UNIX)
    try: os.unlink("/tmp/nsock")
    except OSError: pass
    fs.bind("/tmp/nsock"); fs.listen(1)
    os.unshare(0x40000000)
    def tryit(fam, addr):
        s = socket.socket(fam)
        try: s.connect(addr); return 0
        except OSError as e: return e.errno
    down = tryit(socket.AF_INET, ("127.0.0.1", port))
    import fcntl
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    fcntl.ioctl(s, 0x8914, struct.pack("16sh22x", b"lo", 0x41))
    refused = tryit(socket.AF_INET, ("127.0.0.1", port))
    l = socket.socket(); l.bind(("127.0.0.1", port)); l.listen(1)
    c = socket.create_connection(("127.0.0.1", port), 3); a, _ = l.accept(); c.sendall(b"hello"); got = a.recv(9); c.close(); eof = a.recv(9)
    names = [n for _, n in socket.if_nameindex()]
    return down, refused, got, eof, tryit(socket.AF_INET, ("10.0.2.2", 80)), tryit(socket.AF_UNIX, "\0outside"), tryit(socket.AF_UNIX, "/tmp/nsock"), len(names), len(open("/proc/net/dev").readlines())
r, _, _ = child(net)
check("network of its own", r == (101, 111, b"hello", b"", 101, 111, 0, 1, 3), r)

def thread():
    import threading
    os.unshare(NEWPID)
    def first():
        t = []
        x = threading.Thread(target=lambda: t.append(threading.get_native_id())); x.start(); x.join()
        k = os.fork()
        if k == 0:
            threading.Thread(target=lambda: os.execv("/bin/sh", ["sh", "-c", "exit $$"])).start(); time.sleep(5)
        return t, k, os.waitpid(k, 0)[1] >> 8
    return child(first)[0]
r, _, _ = child(thread)
check("threads have numbers; execve from a thread keeps the process's", r and r[0] == [2] and r[1] == r[2] == 3, r)
print("pidns:", "all ok" if not bad else f"{bad} failed")
sys.exit(bad != 0)
