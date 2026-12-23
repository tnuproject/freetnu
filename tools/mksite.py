#!/usr/bin/env python3
"""The website (GitHub Pages): site/ with the facts of the latest release put
in, and the manual pages as HTML (needs mandoc).

    python3 tools/mksite.py [OUTPUT]      (default build/site)

FREETNU_RELEASE: JSON of the release as `gh api repos/.../releases/latest`
gives it, or a file with it; without it the program asks GitHub."""
import html, json, os, re, shutil, subprocess, sys, urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "build/site"))
REPO, SITE = "https://github.com/tnuproject/freetnu", "https://tnuproject.github.io/freetnu"
SECTIONS = {"1": "Commands", "5": "File formats", "7": "Concepts", "8": "System administration", "4": "Devices"}

def release():
    v = os.environ.get("FREETNU_RELEASE", "")
    if v: return json.load(open(v)) if os.path.exists(v) else json.loads(v)
    q = urllib.request.Request("https://api.github.com/repos/tnuproject/freetnu/releases/latest", headers={"User-Agent": "curl/8"})
    if os.environ.get("GH_TOKEN"): q.add_header("Authorization", "Bearer " + os.environ["GH_TOKEN"])
    return json.load(urllib.request.urlopen(q, timeout=30))

def size(rel, edition):
    for a in rel["assets"]:
        if a["name"].endswith(f"-{edition}.iso"): return f"{a['size'] / 1e9:.1f} GB" if a["size"] >= 995e6 else f"{a['size'] / 1e6:.0f} MB"
    raise SystemExit(f"mksite: the release has no {edition} image")

def packages():
    p = os.path.join(ROOT, "universev2/dists/stable/Packages")
    if not os.path.exists(p):
        q = urllib.request.Request("https://raw.githubusercontent.com/tnuproject/universev2/main/dists/stable/Packages", headers={"User-Agent": "curl/8"})
        t = urllib.request.urlopen(q, timeout=60).read().decode()
    else: t = open(p, encoding="utf-8").read()
    n = len(re.findall(r"^Package: ", t, re.M))
    return f"more than {n // 100 * 100:,}"

FOOTER = f"""<footer class="band"><div class="in"><p>FreeTNU is free software under the BSD 2-clause licence. Drivers and firmware by others keep theirs: see the <a href="{REPO}/blob/main/NOTICE.md">notices</a>.</p>
<a href="{REPO}">Source</a><a href="{REPO}/blob/main/ROADMAP.md">Roadmap</a><a href="{REPO}/issues">Issues</a><a href="{REPO}/releases">Releases</a></div></footer>"""

def page(title, body, up=""):
    return f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{html.escape(title)}</title>
<link rel="icon" href="{up}icon.svg" type="image/svg+xml"><link rel="stylesheet" href="{up}style.css"></head><body>
<nav><a class="name" href="{up or './'}">FreeTNU</a><a href="{up}#download">Download</a><a href="{up}#hardware">Hardware</a><a href="{up}man/">Manual</a><a href="{REPO}">Source</a></nav>
<main class="band"><div class="in">{body}</div></main>
{FOOTER}</body></html>
"""

def manual():
    base = os.path.join(ROOT, "rootfs/usr/share/man")
    names = {}
    for d in sorted(os.listdir(base)):
        for f in sorted(os.listdir(os.path.join(base, d))) if re.fullmatch(r"man\d", d) else []:
            n, _, s = f.rpartition(".")
            names[(n, s)] = os.path.join(base, d, f)
    os.makedirs(f"{OUT}/man")
    url = lambda n, s: (n if n != "[" else "bracket") + f".{s}.html"
    index = {}
    for (n, s), path in names.items():
        src = open(path, encoding="utf-8").read()
        m = re.match(r"\.so (?:.*/)?(.+)\.(\d)\s*$", src)       # another name for a page
        if m: path = names[(m[1], m[2])]
        t = subprocess.run(["mandoc", "-T", "html", "-O", "fragment,man=@@%N.%S@@", path], stdout=subprocess.PIPE, check=True).stdout.decode()
        def link(m):
            a, _, b = m[1].rpartition(".")
            return f'href="{url(a, b)}"' if (a, b) in names else ""
        t = re.sub(r'href="@@(.+?)@@"', link, t)
        nd = re.search(r'class="Nd"[^>]*>(.*?)</span>', t, re.S)
        index.setdefault(s, []).append((n, re.sub(r"\s+", " ", re.sub(r"<.*?>", "", nd[1])) if nd else ""))
        open(f"{OUT}/man/{url(n, s)}", "w", encoding="utf-8").write(page(f"{n}({s})", f'<div class="man">{t}</div>', "../"))
    b = ['<h1>Manual</h1><p style="margin-top:18px">The pages of the current development version.</p><label for="q" class="dim">Find a page by name or description</label><br><input type="search" id="q" autocomplete="off">']
    for s in "1857":
        b.append(f'<section><h2 style="margin-top:44px">{SECTIONS[s]}</h2><ul class="list">' + "".join(f'<li><a href="{url(n, s)}">{html.escape(n)}</a> <span class="dim">{d}</span></li>' for n, d in index.get(s, [])) + "</ul></section>")
    b.append("""<script>{const q=document.getElementById('q'),go=()=>{const w=q.value.trim().toLowerCase();for(const s of document.querySelectorAll('main section')){let n=0;for(const l of s.querySelectorAll('li')){const y=l.textContent.toLowerCase().includes(w);l.hidden=!y;n+=y}s.hidden=!n}};q.addEventListener('input',go);go()}</script>""")
    open(f"{OUT}/man/index.html", "w", encoding="utf-8").write(page("FreeTNU manual", "\n".join(b), "../"))
    return len(names)

def main():
    rel = release()
    v = rel["tag_name"].lstrip("v")
    if os.path.exists(OUT): shutil.rmtree(OUT)
    shutil.copytree(os.path.join(ROOT, "site"), OUT)
    os.makedirs(f"{OUT}/img")
    shutil.copy(os.path.join(ROOT, "docs/screenshots/kde-installer.png"), f"{OUT}/img/")
    facts = {"VERSION": v, "DL": f"{REPO}/releases/download/v{v}", "REPO": REPO, "SITE": SITE, "FOOTER": FOOTER, "PACKAGES": packages(), "PAGES": str(manual()),
             "SIZE_KDE": size(rel, "kde-desktop"), "SIZE_SERVER": size(rel, "server"), "SIZE_MINIMAL": size(rel, "minimal")}
    p = f"{OUT}/index.html"
    t = re.sub(r"@([A-Z_]+)@", lambda m: facts[m[1]], open(p, encoding="utf-8").read())
    open(p, "w", encoding="utf-8").write(t)
    nf = page("Page not found", '<h1>There is no such page</h1><p style="margin-top:18px">Look in the <a href="/freetnu/man/">manual</a> or start from the <a href="/freetnu/">first page</a>.</p>', "/freetnu/")
    open(f"{OUT}/404.html", "w", encoding="utf-8").write(nf)
    print(f"site: {OUT}, FreeTNU {v}, {facts['PAGES']} manual pages")

main()
