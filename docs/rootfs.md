# The installed root filesystem

On an installed FreeTNU system `/` lives on the `FreeTNU` GPT partition as an
**ext3** filesystem. The kernel mounts it from `root=PARTUUID=...` on the boot
command line (written by `sysinstall`).

## On-disk format

A standard ext2 revision 1 layout plus an ext3 journal, created by the kernel
itself (`fs/ext2.rs`, `mkfs`):

| | |
|---|---|
| Block size | 4 KiB, 32768 blocks per group |
| Inodes | 256 bytes, one per 16 KiB of disk |
| Features | `has_journal filetype sparse_super large_file uninit_bg` |
| Journal | JBD2 (v2 superblock) in inode 8: 16 MiB below 1 GiB, 64 MiB below 4 GiB, 128 MiB above |
| Files | direct, indirect, double and triple indirect block maps |
| Directories | linear `ext2_dir_entry_2` lists |
| Symlinks | inline below 60 bytes |

`e2fsck`, `debugfs`, `dumpe2fs` and the Linux ext4 driver read it. FreeTNU can
also mount ext2/ext3 partitions made elsewhere as long as they do not use
ext4-only incompatible features (extents, 64bit, flex_bg, inline data).
Directories with an htree index are read linearly and rewritten without the
index.

## How it works

* **Lazy loading.** A directory's entries are read the first time a path
  goes through it; a file's data is read when it is opened, executed or
  mapped. `stat` uses the size from the inode, without reading the data.
* **Write-back.** Changes are made to the in-memory nodes. Every 3 seconds
  (`/etc/bootd/scripts/autosync.sh`), on `sync`/`fsync` and at shutdown the
  kernel walks the changed nodes, writes the changed file data, rewrites the
  changed directories and inodes, and commits all metadata as **one
  journal transaction**: descriptor and block copies, commit block, then the
  blocks at their home location.
* **Copy-on-write file data.** Changed data blocks go to newly allocated
  blocks; the old blocks are freed only when the transaction commits. If the
  power fails before the commit, the old metadata still points at intact old
  data. After any crash each file is either entirely old or entirely new, and
  the journal is replayed at the next mount (`dmesg | grep ext3`).
* **Memory.** Clean file data that no process has open is dropped from memory
  again when the cache grows beyond about 1/6 of the kernel heap, and at once
  when an allocation would fail. A file that is open, or written but not yet
  committed, is held whole in RAM: a single file cannot be larger than free
  memory, and writing more dirty data than fits between two commits fails with
  `ENOSPC`.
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
