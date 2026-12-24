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
