#!/bin/sh
# Prepare a git worktree of FreeTNU for building: the ignored directories
# (universev2 packages, limine) are linked from the main checkout and the
# invidio submodule is checked out.   usage: tools/worktree-setup.sh [MAIN_CHECKOUT]
set -eu
cd "$(dirname "$0")/.."
here="$(pwd)"
main="${1:-$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")}"
[ "$main" != "$here" ] || { echo "this is the main checkout: nothing to do"; exit 0; }
for d in universev2 third_party; do
    [ -e "$d" ] || ln -s "$main/$d" "$d"
done
git submodule update --init --reference "$main/invidio" invidio 2>/dev/null || git submodule update --init invidio
echo "worktree ready: $here (packages and limine from $main)"
