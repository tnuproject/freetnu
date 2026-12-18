# universev2

The default package repository of FreeTNU's `tpkg`.

Layout (what `tpkg` expects):

- `dists/stable/Packages` and `dists/stable/Packages.sig`: the package index and
  its Ed25519 signature. They are committed to git and served from
  `raw.githubusercontent.com/tnuproject/universev2/main/...`.
- The `.tpkg` files are assets of the GitHub release with the tag `stable-x86_64`.
  The index `Filename:` field is `stable-x86_64/<asset>`.

Build:

```bash
python3 tools/build.py          # fetches Alpine packages, builds recipes, signs the index
```

Outputs: `out/stable-x86_64/*.tpkg` (upload them as release assets) and
`dists/stable/Packages(.sig)` (commit these). `keys/universev2.pub` is the public
key shipped in FreeTNU as `/etc/tpkg/keys/universev2.pub`. **`keys/universev2.key`
is the secret signing key: it is git-ignored, keep it private and back it up.**

Contents: `packages.list` (ported Alpine packages and their dependencies:
xorg, nano, git, curl, wget, bash, python3, gcc, firefox, ...) and `recipes/`
(native packages: doomgeneric + freedoom, tuxjail, sample apps).
