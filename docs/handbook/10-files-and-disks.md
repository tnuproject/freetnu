# Files and disks

## What is where

| Directory | |
|---|---|
| `/home` | your files |
| `/etc` | settings of the system |
| `/apps` | applications that have a directory of their own |
| `/usr` | programs and libraries |
| `/var` | logs, databases, mail |
| `/media` | USB sticks and external disks |
| `/tmp` | temporary files, gone after a restart |

`man hier` has the whole tree.

## USB sticks and external disks

They are mounted when you plug them in, below `/media` under their name, and
appear in the file manager. Before pulling one out, choose *Safely remove*
there, or:

    sudo umount /media/NAME

| File system | |
|---|---|
| FAT12/16/32, exFAT | read and write |
| ext2, ext3, ext4 | read and write |
| NTFS | read and write; only read while Windows is asleep on it (turn off its "fast startup") |
| Btrfs, XFS, ZFS | not supported |

## Disks

    lsblk               # disks and partitions
    lsblk -f            # with file systems and names
    df -h               # how full they are

To have a second disk at every start, add a line to `/etc/fstab`:

    LABEL=DATA  /data  exfat  nofail,uid=1000

and try it with `sudo mount -a`.

If programs need more memory than the computer has, add swap space:

    sudo mkswap -F -s 4G /swapfile
    sudo swapon /swapfile
    echo '/swapfile none swap sw 0 0' | sudo tee -a /etc/fstab

### Encrypted disks

LUKS works with the tools you know from Linux:

    sudo tpkg install cryptsetup e2fsprogs
    sudo cryptsetup luksFormat /dev/sdX1        # deletes what is on it
    sudo cryptsetup open /dev/sdX1 private
    sudo mke2fs -t ext4 /dev/mapper/private
    sudo mount /dev/mapper/private /mnt

`umount` it and run `sudo cryptsetup close private` to lock it. To have it
opened at every start, list it in `/etc/crypttab` (`man cryptdisks`); one with a
password is opened with `sudo cryptdisks start`. The ciphers are AES-XTS and
AES-CBC.

**The system itself** is encrypted if you choose so when you install it: the
installer asks under *Encryption*. The kernel then asks for the passphrase at
every start, with the keyboard layout you chose. Only the boot partition, with
the kernel on it, stays readable. A forgotten passphrase cannot be replaced; a
second one is a good idea:

    lsblk                                       # the partition above /dev/dm-0
    sudo cryptsetup luksAddKey /dev/nvme0n1p3
    sudo cryptsetup luksChangeKey /dev/nvme0n1p3    # to change one
    sudo cryptsetup luksHeaderBackup /dev/nvme0n1p3 --header-backup-file FILE

Keep the backup of the header somewhere else: without the header, too, nothing
can be read.

### Volumes with LVM

    sudo tpkg install lvm2 e2fsprogs e2fsprogs-extra
    sudo vgcreate box /dev/sdX1 /dev/sdY1       # deletes what is on them
    sudo lvcreate -L 200G -n data box
    sudo mke2fs -t ext4 /dev/box/data

`vgextend`, `lvextend` and `resize2fs` make it larger later (unmount it first).
Linear and striped volumes work; mirrors, RAID, snapshots and thin volumes do
not. LVM's volumes are ready after every start. The system itself cannot be on
one.

`dd` copies whole disks: `sudo dd if=image.iso of=/dev/sdX bs=4M
status=progress`. It overwrites its target without a question.

## Rights

Every file has an owner, a group and permissions, as on every Unix. `ls -l`
shows them, `chmod` and `chown` change them. Access control lists work as well:

    setfacl -m u:anna:rw report.odt

## Backups

Files that exist once will be lost one day. For a copy of your own files on an
external disk:

    rsync -a --delete ~/ /media/BACKUP/home/

For a backup every night, with old versions and encryption, there is the role
`backup`: `sudo tnu-setup role add backup`, then `backup(8)`.
