#!/usr/bin/env python3
"""A package repository for the VMs of the tests, on this machine only.

usage: tests/qemu/repo_server.py PORT DIR [--fail-after N]

DIR is universev2/out-glibc (its index is signed, so tpkg needs no option). In the
guest the host is 10.0.2.2:
    echo 'repo universe http://10.0.2.2:PORT glibc' > /etc/tpkg/sources.list
--fail-after N: after N packages every request fails with 503, as when a
connection breaks half way, until somebody asks for /repair.
"""
import http.server, os, sys

port, root = int(sys.argv[1]), sys.argv[2]
limit = int(sys.argv[sys.argv.index("--fail-after") + 1]) if "--fail-after" in sys.argv else None
served = 0

class H(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a): super().__init__(*a, directory=root)
    def do_GET(self):
        global served, limit
        if self.path == "/repair": limit = None; self.send_response(204); self.end_headers(); return
        if self.path.endswith(".tpkg"): served += 1
        if limit is not None and served > limit: self.send_error(503); return
        super().do_GET()
    def log_message(self, f, *a): sys.stderr.write("%s\n" % (f % a))

http.server.ThreadingHTTPServer(("127.0.0.1", port), H).serve_forever()
