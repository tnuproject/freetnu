# The installed root filesystem

On an installed FreeTNU system `/` lives on the `FreeTNU` GPT partition as an
**ext3/ext4** filesystem (ext3 journal plus the ext4 extent format). The kernel mounts it from `root=PARTUUID=...` on the boot
command line (written by `sysinstall`).

## On-disk format

A standard ext2 revision 1 layout plus an ext3 journal, created by the kernel
itself (`fs/ext2.rs`, `mkfs`):

| | |
|---|---|
| Block size | 4 KiB, 32768 blocks per group |
| Inodes | 256 bytes, one per 16 KiB of disk |
| Features | `has_journal ext_attr filetype extent sparse_super large_file uninit_bg` |
| Journal | JBD2 (v2 superblock) in inode 8: 16 MiB below 1 GiB, 64 MiB below 4 GiB, 128 MiB above |
| Files | ext4 extent trees (any depth; installs made before 0.4 keep block-mapped files, which still work) |
| Directories | linear `ext2_dir_entry_2` lists |
| Symlinks | inline below 60 bytes |
| Extended attributes | in the inode (256-byte inodes) and one attribute block; `user.*`, `trusted.*`, `security.*`, POSIX ACLs |

`e2fsck`, `debugfs`, `dumpe2fs` and the Linux ext4 driver read it.

**Filesystems made elsewhere.** FreeTNU reads every ext2/ext3/ext4 filesystem
that does not use compression or an external journal, and writes it: extents,
64bit, flex_bg, meta_bg, metadata checksums, inline data, orphan lists, huge
files, and so what a default `mkfs.ext4` creates. Directories
with an htree index (Linux) are read linearly; when FreeTNU rewrites one it
drops the index (the directory stays valid; `e2fsck -D` rebuilds it).

## How it works

* **Lazy loading.** A directory's entries are read the first time a path
  goes through it; a file's data is read when it is opened, executed or
  mapped. `stat` uses the size from the inode, without reading the data.
* **Write-back.** Changes are made to the in-memory nodes. Every 3 seconds
  (`/etc/bootd/scripts/autosync.sh`), on `sync` and at shutdown the
  kernel takes the list of changed nodes (`fsync` takes only its file), writes the changed file data, rewrites the
  changed directories and inodes, and commits all metadata as **one
  journal transaction**: descriptor and block copies, then the commit block.
  Transactions follow each other in the journal; the blocks go to their home
  location when it is two thirds full, after five quiet seconds, at unmount
  and shutdown, and when a block that the journal holds is given back.
  Contents of changed files are written before that, a few milliseconds at a
  time. A program that waits (`fsync`, `sync`) waits for the disk without the
  kernel lock: the commit goes on in steps (journal, flush, commit block,
  flush), and other programs run meanwhile. What a disk is given stands in a
  line of up to 16 MiB for each disk (`drivers/block/mod.rs`), which a thread of
  the kernel empties; a read looks there first, and a flush keeps its place, so
  the order that the journal needs is the order on the disk. A program that
  writes more than a slow disk takes is the one that waits. Blocks that a commit gives back
  are used again only after it has ended.
* **Copy-on-write file data (files below 1 MiB).** Changed data blocks go
  to newly allocated blocks; the old blocks are freed only when the
  transaction commits. If the power fails before the commit, the old metadata
  still points at intact old data: after a crash such a file is either
  entirely old or entirely new. The journal is replayed at the next mount
  (`dmesg | grep ext4`).
* **Page cache (files of 1 MiB and more).** Large files are not held in
  memory as a whole: they are page-cache objects. A page is read from disk
  when it is first touched (sequential reads fetch 128 KiB at once), written
  pages are remembered as dirty and written back **in place** at the next
  commit, like ext3/ext4 `data=ordered` (data blocks first, then the
  metadata transaction). Clean pages that no mapping uses are dropped,
  least recently used files first, when the cache passes half of memory or
  when memory runs short. When more than 1/16 of memory (16..256 MiB) is
  dirty, a write sends pages out at once, 512 KiB at a time, so that other
  programs get their turn; much data before a `sync` goes the same way. A single file can therefore be
  far larger than RAM (tested: 1.4 GiB on a 1 GiB machine), and `MAP_SHARED`
  writable mappings of files on disk write back to the file. After a crash
  the pages written since the last commit may be partly old and partly new
  (as with ext4 ordered mode); metadata is always consistent.
* **Memory (small files).** Clean file data that no process has open is
  dropped from memory again when the cache grows beyond about 1/6 of the
  kernel heap, and at once when an allocation would fail. `Cached:` and
  `Dirty:` in `/proc/meminfo` show the page cache.
* **Extended attributes and ACLs.** `setxattr`/`getxattr`/`listxattr`/
  `removexattr` (and their `l`/`f` variants) work on every file; on disk they
  are stored as ext4 does it. POSIX ACLs (`system.posix_acl_access`,
  `system.posix_acl_default`) are enforced by the permission checks (named
  users and groups, mask, supplementary groups), follow `chmod`, and default
  ACLs are inherited by new files and directories. Tools: `getfattr`,
  `setfattr`, `getfacl`, `setfacl`.
* **RAM trees.** `/dev`, `/proc`, `/sys`, `/run`, `/tmp`, `/var/tmp`, `/mnt`,
  `/media` and `/var/cache/tpkg/tmp` are RAM directories grafted over their
  (empty) directories on disk. Renaming a file between a RAM directory and the
  disk moves it (it is written at the next commit); hard links across them
  fail with `EXDEV`.

`cat /proc/rootimage` shows the device, UUID, free blocks and inodes, the
journal size and whether uncommitted changes are pending; `df /`, `mount` and
`lsblk` show the ext3 root.

## Upgrading from FreeTNU 0.2

0.2 kept the root in RAM and saved it as tar images in two slots on the
partition. When a kernel with ext3 support boots such a partition, it loads the
image as before, then formats the partition as ext3 and copies the system onto
it (`ext3: converting the root image ...` in `dmesg`), and mounts it. Do not
power off during that minute: the old image is overwritten. If the conversion
fails, the kernel writes the old image back. Boot with `noconvert` on the
kernel command line to keep the old format for one boot.

## Checking a disk from another machine

```
e2fsck -fn /dev/sdX2          # read-only check
debugfs -R "ls -l /etc" /dev/sdX2
```

## Testing

`kernel/src/fs/ext2.rs` was checked with a host harness that runs it against a
file-backed disk, cuts the power at every write of a commit (including
multi-descriptor transactions of 950 blocks) and verifies the result with
`e2fsck -fn` and the file contents. In QEMU: install, reboot, power loss in the
middle of a metadata-heavy workload (5 runs), OTA upgrade of a 0.2 install
(automatic conversion), `tpkg install`, snapshots and 512 MiB of RAM.
