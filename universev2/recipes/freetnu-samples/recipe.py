"""Small native FreeTNU programs (also shipped on the live ISO's offline repository)."""
FORTUNES = "\n%\n".join([
    "The best way to predict the future is to invent it. -- Alan Kay",
    "Talk is cheap. Show me the code. -- Linus Torvalds",
    "Simplicity is prerequisite for reliability. -- Edsger W. Dijkstra",
    "Programs must be written for people to read, and only incidentally for machines to execute. -- H. Abelson",
    "Fearless concurrency: the compiler has your back.",
    "Snapshots first, regrets never. -- the FreeTNU handbook",
    "There are only two hard things in computer science: cache invalidation and naming things. -- Phil Karlton",
]) + "\n"

def build(ctx):
    d = lambda p: {"path": p, "type": "dir", "mode": 0o755}
    return [
        {"meta": {"Package": "hello", "Version": "1.0.0", "Type": "app", "App-Name": "Hello", "Architecture": "x86_64", "Section": "apps",
                  "Description": "Sample FreeTNU application bundle (installs to /Applications/Hello)"},
         "files": [d("bin"), {"path": "bin/hello", "data": ctx.userland_bin("hello"), "mode": 0o755},
                   {"path": "Info.plist", "data": b"Name=Hello\nVersion=1.0.0\nExecutable=bin/hello\nCategory=Utility\n"}]},
        {"meta": {"Package": "cowsay", "Version": "3.8.0", "Type": "legacy", "Architecture": "x86_64", "Section": "games",
                  "Description": "Configurable talking cow"},
         "files": [d("usr/bin"), {"path": "usr/bin/cowsay", "data": ctx.userland_bin("cowsay"), "mode": 0o755}]},
        {"meta": {"Package": "fortune-data", "Version": "1.0.0", "Type": "legacy", "Architecture": "all", "Section": "games",
                  "Description": "Database of quotations for fortune"},
         "files": [d("usr/share/fortune"), {"path": "usr/share/fortune/fortunes", "data": FORTUNES.encode()}]},
        {"meta": {"Package": "fortune", "Version": "2.0.1", "Type": "legacy", "Architecture": "x86_64", "Section": "games",
                  "Depends": "fortune-data", "Description": "Print a random, hopefully interesting, adage"},
         "files": [d("usr/bin"), {"path": "usr/bin/fortune", "data": ctx.userland_bin("fortune"), "mode": 0o755}]},
    ]
