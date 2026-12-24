#!/usr/bin/env python3
"""The graphics drivers taken from Linux: copy them, prove the copy.

OpenBSD's DRM code (tools/drm_sync.py) has no driver for Intel's Xe graphics
and none for NVIDIA's. Those two, xe and nouveau, come from Linux, where they
have the MIT licence, and live in kernel/compat/bsd/fromlinux. They run on
OpenBSD's port of the same DRM version.

A file is Linux's after a mechanical rewrite (REWRITE below: OpenBSD's names
for a lock, a timer, a page) and with FreeTNU's changes inside `#ifdef __FreeTNU__`
blocks: taking the blocks out gives the rewritten file back. Files whose
licence is not MIT are never taken; what the drivers need of them is written
again (fromlinux/SYNC lists those as `own`). The headers in fromlinux/include
are FreeTNU's, but for those SYNC names.

usage: tools/linux_sync.py COMMAND [--src DIR]
  DIR: a Linux tree of the version in fromlinux/SYNC (default
  third_party/linux-src; only drivers/gpu/drm and include are read)

  check     every file of SYNC exists and still is Linux's outside FreeTNU
            blocks. Exit 1 on drift
  pull      copy again the files of SYNC that have no FreeTNU blocks
  changes   the files with FreeTNU blocks and the size of the blocks
"""
import os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import drm_sync as d

ROOT = os.path.join(d.REPO, "kernel", "compat", "bsd", "fromlinux")
SYNC = os.path.join(ROOT, "SYNC")
# Linux's name -> the type OpenBSD's DRM code has for it
REWRITE = [(r"\bstruct mutex\b", "struct rwlock"), (r"\bstruct rw_semaphore\b", "struct rwlock"),
           (r"\bstruct timer_list\b", "struct timeout"), (r"\bstruct page\b", "struct vm_page"),
           (r"\bstruct task_struct\b", "struct proc"), (r"\bmsleep\(", "drm_msleep("), (r"\bLIST_HEAD\(", "DRM_LIST_HEAD("),
           (r"\bPAGE_MASK\b", "LINUX_PAGE_MASK"),     # (the BSDs' is the other half of the bits)
           (r"&(\w+(?:->\w+)*)->dev\b(?=[,);])(?<=pdev->dev)", r"\1->_dev")]
LICENCE = re.compile(r"SPDX-License-Identifier:\s*(.*?)(\s*\*/)?\s*$", re.M)

def rewrite(text):
    for a, b in REWRITE: text = re.sub(a, b, text)
    return text

def free(text):
    """May the file be used under the MIT licence?"""
    m = LICENCE.search(text)
    if not m: return "Permission is hereby granted, free of charge" in text
    return m.group(1).strip() in ("MIT", "GPL-2.0-only OR MIT", "GPL-2.0 OR MIT", "(GPL-2.0-only OR MIT)", "(GPL-2.0 OR MIT)")

def origin(p):
    """Where a file of fromlinux/ is in Linux's tree."""
    return p if p.startswith("include/") else "drivers/gpu/drm/" + p

def sync_read():
    files = {}
    for line in d.read(SYNC).splitlines():
        if line.strip() and not line.startswith("#"):
            p = line.split()
            files[p[0]] = p[1] if len(p) > 1 else "copy"
    return files

def main():
    a = sys.argv[1:]
    src = os.path.join(d.REPO, "third_party", "linux-src")
    if "--src" in a: i = a.index("--src"); src = a[i + 1]; del a[i:i + 2]
    if a[:1] not in (["check"], ["pull"], ["changes"]): print(__doc__); return 2
    bad = blocks = 0
    files = sync_read()
    for p, kind in sorted(files.items()):
        here = os.path.join(ROOT, p)
        if a[0] != "pull" and not os.path.exists(here): print(f"{p}: missing"); bad += 1; continue
        if kind == "own": continue
        if a[0] == "changes":
            t = d.read(here)
            if d.patched(t):
                n = len(t.split("\n")) - len(d.strip_freetnu(t).split("\n"))
                blocks += n; print(f"{n:5} {p}")
            continue
        text = d.read(os.path.join(src, origin(p)))
        if not free(text): print(f"{p}: not under the MIT licence"); bad += 1; continue
        if a[0] == "pull":
            if not os.path.exists(here) or not d.patched(d.read(here)): d.write(here, rewrite(text))
        elif d.strip_freetnu(d.read(here)) != rewrite(text): print(f"{p}: is not Linux's file"); bad += 1
    print(f"{blocks} lines of FreeTNU" if a[0] == "changes" else f"{len(files)} files, {bad} wrong")
    return 1 if bad else 0

if __name__ == "__main__": sys.exit(main())
