# OTA updates and releases

## For users

```
tnu-update check            # is there a newer FreeTNU?
sudo tnu-update apply       # download, verify, snapshot, install
sudo tnu-update rollback    # back to the system before the last update
tnu-update status           # version, server, keys, boot disk
tnu-update history
```

On a system that is made from FreeTNU, such as astraOS, `tnu-update` brings FreeTNU up to date below it and
leaves alone what that system has made of it; the system itself has its own command (`astra-update`). See
"Systems made from FreeTNU" in `man tnu-update`.

`tnu-update` reads `/etc/tnu-update.conf`:

```
Channel=stable
Server=https://github.com/tnuproject/freetnu/releases/latest/download
AutoCheck=yes
```

`Mirror=URL` may name a second place with copies of the bundles (a CDN, say). It
is asked first; the manifest, its signature and so the checksum of the bundle
always come from `Server`, and a missing or a wrong copy is fetched from there.

`latest/download` always points at the newest FreeTNU release on GitHub, so
`<Server>/stable.manifest` describes the newest version. With `AutoCheck=yes`
the `60-update-check` service checks 30 seconds after boot and leaves a notice
that `login` shows when an update is available. Nothing is installed without
`apply`.

An edition such as the desktop first looks for a manifest of its own,
`<Server>/stable-<VARIANT_ID>.manifest`. Its bundle has the files of that edition
as well. If there is none, `stable.manifest` is used.

64-bit ARM has a channel of its own: `stable-aarch64.manifest`, whose bundle is
`freetnu-<version>-aarch64.tnuup`. A bundle made for the other processor is
refused.

The live system is not updated: it starts afresh at every boot
(`apply --live` does it all the same). `check --porcelain` prints `key=value`
lines for programs.

What `apply` does:

1. Downloads the manifest and its `.sig`, and checks the Ed25519
   signature against `/etc/tnu-update/keys/*.pub`. An unsigned or tampered
   manifest is refused.
2. Downloads the bundle the manifest names into `/var/tnu-update/incoming` and
   checks its SHA-256 against the signed manifest.
3. Takes a `pre-update` snapshot (`tnusnap`): copies of `/etc` and `/var/tpkg`,
   hard links to `/usr`, `/bin`, `/sbin` and `/apps`. The last three are kept.
4. Applies the system overlay: binaries, libraries, `/usr/share`, system
   configs. It never touches `/home`, `/root`, `/var`, accounts (`passwd`,
   `shadow`, `group`), `hostname`, `hosts`, `sudoers`, `fstab`, `resolv.conf`,
   `wlan.conf`, `tnu-update.conf` or the tpkg sources (but for one word: at
   the first start of 0.8 `glibc` takes the place of `stable` behind the address of
   universev2).
   - A file in `/etc` that was changed on this machine stays; a new version is
     written beside it as `FILE.new`. (Systems older than 0.5.1 have no checksums
     to tell: there the file is replaced.)
   - A file that belongs to an installed package stays; the new version goes to
     `/var/tpkg/base`, from where it returns when the package is removed.
5. On installed systems, writes the new kernel to the EFI
   system partition. The previous kernel stays as `boot/freetnu.old`, with a
   "FreeTNU (previous kernel)" entry in the boot menu. A live system skips this step.
   Only these files are touched. (The program of 0.7 and before reads the whole
   partition into memory and writes it anew, which ends it on a desktop with
   4 GiB: the bundles since 0.8 have their kernel where it does not look, and the
   hook has the new program write it.)
6. Runs the bundle's post-update hook, then `tpkg update && tpkg upgrade`, and
   installs packages that are new in this edition. Old downloaded bundles are deleted.

Reboot to start the new kernel. `rollback` restores the snapshot and puts the
previous kernel back on the EFI partition. `/home`, `/root` and the rest of
`/var` stay as they are.

A bundle can also be applied from a file: `sudo tnu-update apply freetnu-0.2.1.tnuup`.
It is checked against a `.sha256` file next to it, if there is one. Bundles
downloaded by `tnu-update` are also checked against their signed manifest.

## Bundle format

`freetnu-<version>.tnuup` is a gzip-compressed ustar archive:

| Path | Content |
|---|---|
| `UPDATE/manifest` | Version, Codename, Released, Notes |
| `UPDATE/post-update` | optional tsh script |
| `system/...` | files overlaid onto `/` (symlinks and hard links included) |
| `system/usr/lib/freetnu/kernel-<version>` | kernel (`boot/freetnu` before 0.8); it goes from there to the EFI system partition |

The recovery entry of the boot menu starts the system as it was installed.

The bundle of an edition is `freetnu-<version>-<edition>.tnuup`; its manifest,
`stable-<edition>.manifest`, also has the field `Variant`.

`stable.manifest`:

```
Version: 0.2.1
Codename: Genesis
Released: 2026-12-18
Channel: stable
Build: 1a2b3c4d5e6f
Bundle: freetnu-0.2.1.tnuup
Size: 18526208
SHA256: ...
ISO: freetnu-0.2.1-x86_64.iso
Notes: ...
```

## Making a release (maintainers)

GitHub Actions (`.github/workflows/release.yml`) does everything:

- **Every push and pull request:** builds the ISO and the bundle, boots the ISO
  in QEMU (`tools/ci/smoke.txt`), and uploads the result as a workflow artifact.
- **A `vX.Y.Z` tag:** also publishes the GitHub release "FreeTNU X.Y.Z" with
  the ISO, the bundle, `stable.manifest`, `stable.manifest.sig` and `SHA256SUMS`,
  and the same for 64-bit ARM (`stable-aarch64.manifest`, `SHA256SUMS-aarch64`).
  From then on, every installed FreeTNU sees the update.

```
git tag v0.2.0
git push origin v0.2.0
```

You can also start it from the Actions tab: "Run workflow" with a version.

The release job needs the repository secret **`FREETNU_OTA_KEY`**: the hex
Ed25519 seed in `keys/freetnu-ota.key`. Its public half is
`rootfs/etc/tnu-update/keys/freetnu-ota.pub`, which ships in every image.
`tools/mkota.py` refuses to sign with a key that the image would not accept.
Keep `keys/freetnu-ota.key` private and backed up: if it is lost, already
installed systems cannot accept new updates until the key is replaced through
a reinstall or a manual update.

To rotate the key, add the new `.pub` next to the old one, release once signed
with the old key, then switch the secret to the new key.

Local build of the same files:

```
make universe
FREETNU_VERSION=0.2.1 make release     # -> build/release/
```

## Testing an update locally

Serve `build/release` over HTTP (`python3 -m http.server 8080` in that
directory), boot an installed FreeTNU in QEMU, and point it at the host:

```
printf 'Channel=stable\nServer=http://10.0.2.2:8080\n' > /etc/tnu-update.conf
tnu-update check && tnu-update apply -y
```
