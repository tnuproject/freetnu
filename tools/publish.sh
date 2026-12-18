#!/bin/sh
# Publish FreeTNU and universev2 to GitHub (run after `gh auth login`).
set -e
cd "$(dirname "$0")/.."
gh auth status >/dev/null
gh repo view tnuproject/freetnu >/dev/null 2>&1 || gh repo create tnuproject/freetnu --public \
    -d "FreeTNU: a Unix-like x86_64 kernel and base system in Rust"
git remote get-url origin >/dev/null 2>&1 || git remote add origin https://github.com/tnuproject/freetnu.git
git push -u origin main
git subtree split --prefix=universev2 -b universev2-split
gh repo view tnuproject/universev2 >/dev/null 2>&1 || gh repo create tnuproject/universev2 --public \
    -d "universev2: the default tpkg package repository of FreeTNU"
git push https://github.com/tnuproject/universev2.git universev2-split:main
gh release view stable-x86_64 -R tnuproject/universev2 >/dev/null 2>&1 || \
    gh release create stable-x86_64 -R tnuproject/universev2 -t "stable (x86_64)" -n "tpkg packages for FreeTNU"
gh release upload stable-x86_64 -R tnuproject/universev2 --clobber universev2/out/stable-x86_64/*.tpkg
echo "published"
