#!/usr/bin/env python3
"""The website (GitHub Pages): site/ with the facts of the latest release put
in, the handbook (docs/handbook, Markdown) under docs/, and the manual pages as
HTML under man/ (needs mandoc).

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
    p = os.path.join(ROOT, "universev2/dists/glibc/Packages")
    if not os.path.exists(p):
        q = urllib.request.Request("https://raw.githubusercontent.com/tnuproject/universev2/main/dists/glibc/Packages", headers={"User-Agent": "curl/8"})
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
<nav><a class="name" href="{up or './'}">FreeTNU</a><a href="{up}#download">Download</a><a href="{up}#hardware">Hardware</a><a href="{up}docs/">Documentation</a><a href="{up}man/">Manual</a><a href="{REPO}">Source</a></nav>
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

def slug(t): return re.sub(r"[^a-z0-9]+", "-", re.sub(r"[`*]", "", t).lower()).strip("-")

def markdown(text, pages):
    """The Markdown that the handbook uses, as HTML; and its headings of level 2."""
    def link(m):
        t, u = m[1], m[2]
        f, _, frag = u.partition("#")
        if f.endswith(".md") and "://" not in f: u = re.sub(r"^\d+-|\.md$", "", f) + ".html" + (f"#{frag}" if frag else "")
        return f'<a href="{u}">{t}</a>'
    def inline(t):
        keep = []
        def code(m):
            c = m[1]
            p = re.fullmatch(r"([A-Za-z0-9_.\[-]+)\((\d)\)", c)
            keep.append(f'<a href="../man/{p[1]}.{p[2]}.html"><code>{c}</code></a>' if p and (p[1], p[2]) in pages else f"<code>{html.escape(c, quote=False)}</code>")
            return f"\0{len(keep) - 1}\0"
        t = html.escape(re.sub(r"`([^`]+)`", code, t), quote=False)
        t = re.sub(r"\[([^\]]+)\]\(([^)\s]+)\)", link, t)
        t = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", t)
        t = re.sub(r"(?<![\w*])\*([^*]+)\*(?![\w*])", r"<em>\1</em>", t)
        return re.sub("\0(\\d+)\0", lambda m: keep[int(m[1])], t)
    out, heads, para = [], [], []
    L = text.split("\n")
    i = 0
    def flush():
        if para: out.append(f"<p>{inline(' '.join(para))}</p>"); para.clear()
    while i < len(L):
        l = L[i]
        if m := re.match(r"(#{1,3}) (.+)", l):
            flush(); n, t = len(m[1]), m[2]
            if n == 2: heads.append((slug(t), inline(t)))
            out.append(f'<h{n} id="{slug(t)}">{inline(t)}</h{n}>')
        elif l.startswith("    ") and not para:
            flush(); b = []
            while i < len(L) and (L[i].startswith("    ") or not L[i].strip()): b.append(L[i][4:]); i += 1
            out.append("<pre>" + html.escape("\n".join(b).strip("\n"), quote=False) + "</pre>"); continue
        elif l.startswith("|"):
            flush(); rows = []
            while i < len(L) and L[i].startswith("|"):
                rows.append([c.replace("\\|", "|").strip() for c in re.split(r"(?<!\\)\|", L[i])[1:-1]]); i += 1
            head = "" if not any(rows[0][1:]) and not rows[0][0] else "<thead><tr>" + "".join(f"<th>{inline(c)}</th>" for c in rows[0]) + "</tr></thead>"
            out.append(f'<div class="scroll"><table>{head}<tbody>' + "".join("<tr>" + "".join(f"<td>{inline(c)}</td>" for c in r) + "</tr>" for r in rows[2:]) + "</tbody></table></div>"); continue
        elif l.startswith("> "):
            flush(); b = []
            while i < len(L) and L[i].startswith(">"): b.append(L[i][1:].strip()); i += 1
            out.append(f"<blockquote><p>{inline(' '.join(b))}</p></blockquote>"); continue
        elif m := re.match(r"(- |\d+\. )", l):
            flush(); tag = "ul" if m[1] == "- " else "ol"; items = []
            while i < len(L) and L[i].strip():
                if re.match(r"(- |\d+\. )", L[i]): items.append(re.sub(r"^(- |\d+\. )", "", L[i]))
                else: items[-1] += " " + L[i].strip()
                i += 1
            out.append(f"<{tag}>" + "".join(f"<li>{inline(t)}</li>" for t in items) + f"</{tag}>"); continue
        elif not l.strip(): flush()
        else: para.append(l.strip())
        i += 1
    flush()
    return "\n".join(out), heads

def handbook():
    base = os.path.join(ROOT, "docs/handbook")
    man = os.path.join(ROOT, "rootfs/usr/share/man")
    pages = {(f.rpartition(".")[0], f.rpartition(".")[2]) for d in os.listdir(man) for f in os.listdir(os.path.join(man, d))}
    os.makedirs(f"{OUT}/docs")
    ch = []
    for f in sorted(os.listdir(base)):
        t = open(os.path.join(base, f), encoding="utf-8").read()
        ch.append((re.sub(r"^\d+-|\.md$", "", f) + ".html", re.match(r"# (.+)", t)[1], *markdown(t, pages)))
    def toc(now):
        o = []
        for url, title, _, heads in ch:
            here = url == now
            o.append(f'<li{" class=here" if here else ""}><a href="{url}"{" aria-current=page" if here else ""}>{title}</a>' + ("<ul>" + "".join(f'<li><a href="#{a}">{t}</a></li>' for a, t in heads) + "</ul>" if here and heads else "") + "</li>")
        return "<ol>" + "".join(o) + "</ol>"
    for i, (url, title, body, _) in enumerate(ch):
        nxt = "".join(f'<a href="{ch[j][0]}"><span class="dim">{w}</span>{ch[j][1]}</a>' for j, w in ((i - 1, "Before"), (i + 1, "Next")) if 0 <= j < len(ch))
        b = f'<div class="book"><details class="toc"><summary>Contents</summary>{toc(url)}</details><nav class="toc" aria-label="Chapters">{toc(url)}</nav><article>{body}<div class="turn">{nxt}</div></article></div>'
        open(f"{OUT}/docs/{url}", "w", encoding="utf-8").write(page(f"{title} - FreeTNU documentation", b, "../"))
    b = ['<h1>Documentation</h1><p style="margin-top:18px">The handbook: from the download to daily use, on a desktop, a laptop or a server. For a single command, file or option, look in the <a href="../man/">manual</a>.</p><ol class="chapters">']
    for url, title, _, heads in ch:
        b.append(f'<li><h2><a href="{url}">{title}</a></h2><p class="dim">' + ", ".join(f'<a href="{url}#{a}">{t}</a>' for a, t in heads) + "</p></li>")
    open(f"{OUT}/docs/index.html", "w", encoding="utf-8").write(page("FreeTNU documentation", "\n".join(b) + "</ol>", "../"))
    return len(ch)

def main():
    rel = release()
    v = re.sub(r"^v|-\d+$", "", rel["tag_name"]) # (v0.7.0-2 is 0.7.0)
    if os.path.exists(OUT): shutil.rmtree(OUT)
    shutil.copytree(os.path.join(ROOT, "site"), OUT)
    os.makedirs(f"{OUT}/img")
    shutil.copy(os.path.join(ROOT, "docs/screenshots/kde-installer.png"), f"{OUT}/img/")
    facts = {"VERSION": v, "TAG": rel["tag_name"], "DL": f"{REPO}/releases/download/{rel['tag_name']}", "REPO": REPO, "SITE": SITE, "FOOTER": FOOTER, "PACKAGES": packages(), "PAGES": str(manual()), "CHAPTERS": str(handbook()),
             "SIZE_KDE": size(rel, "x86_64-kde-desktop"), "SIZE_SERVER": size(rel, "x86_64-server"), "SIZE_MINIMAL": size(rel, "x86_64-minimal")}
    p = f"{OUT}/index.html"
    t = re.sub(r"@([A-Z_]+)@", lambda m: facts[m[1]], open(p, encoding="utf-8").read())
    open(p, "w", encoding="utf-8").write(t)
    nf = page("Page not found", '<h1>There is no such page</h1><p style="margin-top:18px">Look in the <a href="/freetnu/docs/">documentation</a>, in the <a href="/freetnu/man/">manual</a>, or start from the <a href="/freetnu/">first page</a>.</p>', "/freetnu/")
    open(f"{OUT}/404.html", "w", encoding="utf-8").write(nf)
    print(f"site: {OUT}, FreeTNU {v}, {facts['CHAPTERS']} chapters, {facts['PAGES']} manual pages")

main()
