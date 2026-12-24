# Updates and going back

FreeTNU has two parts that are updated separately.

| | What | With |
|---|---|---|
| The system | kernel, base commands, drivers | `tnu-update` |
| The packages | everything from the repository | `tpkg upgrade` |

On the desktop, System Settings → **Software Update** does both.

## The system

    tnu-update check            # is there a newer version, and what is new?
    sudo tnu-update apply
    sudo reboot

`apply` checks the signature of the update, takes a snapshot, replaces the
files of the system and upgrades the packages. The kernel in use until then
stays on the disk: the boot menu has it as **previous kernel**.

Your files are never touched. A configuration file in `/etc` that you changed
stays as it is, and the new version is put beside it as `FILE.new`.

Thirty seconds after every start the system looks whether there is an update,
and says so at the login. It installs nothing by itself. `AutoCheck=no` in
`/etc/tnu-update.conf` turns that off.

## Going back

    sudo tnu-update rollback
    sudo reboot

brings back the system as it was before the last update, with its kernel. If
the computer does not start any more, choose the previous kernel in the boot
menu, or the recovery entry, and run the command there.

## Snapshots

A snapshot is a picture of the system you can return to. One is taken before
every system update, and before every change of packages if `AutoSnapshot=yes`
is in `/etc/tpkg/tpkg.conf`. The last three are kept.

    sudo tnusnap list
    sudo tnusnap create before-the-experiment
    sudo tnusnap rollback 4

Those made by updates hold the system and leave `/home` alone. One made with
`create` holds your files too, so going back to it undoes changes in them.

A snapshot is on the same disk. It is no backup: see
[Backups](10-files-and-disks.md#backups).
