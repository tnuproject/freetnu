"""Overlay file systems (kernel/src/fs/overlay.rs). As root."""
import ctypes, os, shutil, stat, errno, sys, mmap, subprocess
libc = ctypes.CDLL(None, use_errno=True)
bad = 0
def check(what, ok, more=""):
    global bad
    print(("ok   " if ok else "FAIL ") + what, "" if ok else more, flush=True); bad += not ok
def mount(src, to, fs, fl, data):
    if libc.mount(src.encode(), to.encode(), fs.encode(), fl, data.encode()): raise OSError(ctypes.get_errno(), os.strerror(ctypes.get_errno()))
def err(f, *a, **k):
    try: f(*a, **k); return 0
    except OSError as e: return e.errno
def put(p, s, m="w"):
    with open(p, m) as f: f.write(s)
def get(p):
    with open(p) as f: return f.read()
R = sys.argv[1] if len(sys.argv) > 1 else "/tmp/ovl"
libc.umount2((R + "/m").encode(), 0); shutil.rmtree(R, ignore_errors=True)
for d in ("l1/both/deep", "l1/only/x/y", "l2/both", "l2/gone", "u", "w", "m"): os.makedirs(f"{R}/{d}")
put(R + "/l1/a", "a1"); put(R + "/l2/a", "a2"); put(R + "/l2/b", "b2"); put(R + "/l1/both/1", "1"); put(R + "/l2/both/2", "2")
put(R + "/l1/only/x/y/f", "deep"); put(R + "/l2/gone/z", "z"); os.symlink("a", R + "/l1/ln"); os.chmod(R + "/l1/a", 0o640); os.setxattr(R + "/l1/a", "user.k", b"v")
O = f"lowerdir={R}/l1:{R}/l2,upperdir={R}/u,workdir={R}/w"
mount("overlay", R + "/m", "overlay", 0, O)
os.chdir(R + "/m")
check("both layers, the first on top", sorted(os.listdir(".")) == ["a", "b", "both", "gone", "ln", "only"] and get("a") == "a1" and get("b") == "b2" and sorted(os.listdir("both")) == ["1", "2", "deep"])
old = open("a"); check("a file is open", old.read() == "a1")
put("a", "+", "a")
old.seek(0); check("which goes on with what it had", old.read() == "a1"); old.close(); check("writing copies up", get("a") == "a1+" and get(R + "/l1/a") == "a1" and get(R + "/u/a") == "a1+" and stat.S_IMODE(os.stat("a").st_mode) == 0o640 and os.getxattr("a", "user.k") == b"v")
put("ln", "via", "a"); check("through a symbolic link", get("a") == "a1+via" and os.readlink("ln") == "a")
put("only/x/y/f", "new"); check("directories above are made", get(R + "/u/only/x/y/f") == "new" and get(R + "/l1/only/x/y/f") == "deep")
os.chmod("b", 0o600); os.chown("b", 5, 6); s = os.stat("b"); check("chmod and chown copy up", (stat.S_IMODE(s.st_mode), s.st_uid, s.st_gid) == (0o600, 5, 6) and os.stat(R + "/l2/b").st_uid == 0)
os.chmod("both/deep", 0o700); check("of a directory", stat.S_IMODE(os.stat(R + "/u/both/deep").st_mode) == 0o700 and stat.S_IMODE(os.stat(R + "/l1/both/deep").st_mode) != 0o700)
os.unlink("both/1"); check("a deleted name stays deleted", not os.path.exists("both/1") and os.path.exists(R + "/l1/both/1") and err(open, "both/1") == errno.ENOENT)
put("both/1", "again"); check("and can be made again", get("both/1") == "again" and get(R + "/l1/both/1") == "1")
check("a full directory is not removed", err(os.rmdir, "gone") == errno.ENOTEMPTY)
os.unlink("gone/z"); os.rmdir("gone"); os.mkdir("gone"); check("a new directory hides the old", os.listdir("gone") == [])
os.rename("a", "c"); check("rename", get("c") == "a1+via" and not os.path.exists("a") and os.path.exists(R + "/l1/a"))
check("a lower directory is not renamed (EXDEV)", err(os.rename, "only", "only2") == errno.EXDEV)
os.makedirs("n/e/w"); put("n/e/w/f", "x"); os.rename("n/e", "both/e"); check("a new one is", get("both/e/w/f") == "x" and os.listdir("n") == [])
os.link("c", "d"); put("d", "!", "a"); check("hard links", get("c") == "a1+via!" and os.stat("c").st_nlink == 2)
put("b", "xx"); put("b.new", "yy"); os.replace("b.new", "b"); check("replace", get("b") == "yy")
with open("only/x/y/f", "r+b") as f:
    m = mmap.mmap(f.fileno(), 3); m[0:1] = b"N"; m.flush(); m.close()
check("shared mappings", get("only/x/y/f") == "New")
check("tar and find see it", subprocess.run("find . | wc -l; tar cf - . | tar tf - | wc -l", shell=True, capture_output=True, text=True).stdout.split() == [str(sum(1 + len(f) for _, _, f in os.walk(".")))] * 2)
want = sorted((p, tuple(sorted(d)), tuple(sorted(f))) for p, d, f in os.walk("."))
os.chdir("/"); assert libc.umount(f"{R}/m".encode()) == 0
check("unmounted", os.listdir(R + "/m") == [])
mount("overlay", R + "/m", "overlay", 0, O); os.chdir(R + "/m")
check("mounted again it is the same", sorted((p, tuple(sorted(d)), tuple(sorted(f))) for p, d, f in os.walk(".")) == want and get("c") == "a1+via!", (want, sorted(os.walk("."))))
os.chdir("/"); libc.umount(f"{R}/m".encode())
mount("overlay", R + "/m", "overlay", 0, f"lowerdir={R}/l1:{R}/l2")
check("without an upper directory it is read-only", err(put, R + "/m/a", "x") == errno.EROFS and err(os.mkdir, R + "/m/q") == errno.EROFS and get(R + "/m/a") == "a1")
libc.umount(f"{R}/m".encode())
check("the lower ones are untouched", get(R + "/l1/a") == "a1" and sorted(os.listdir(R + "/l2")) == ["a", "b", "both", "gone"])
print("overlay:", "all ok" if not bad else f"{bad} failed"); sys.exit(bad != 0)
