# Services and logs

A service is a program that runs in the background: the login screen, the
network, a web server. `bootd`, the first process, starts them in order and
starts them again when they fail.

## Looking after services

| Command | |
|---|---|
| `bootctl list` | all services and their state |
| `bootctl status NAME` | one of them, with its last messages |
| `sudo bootctl start NAME` | start now; also `stop`, `restart`, `reload` |
| `sudo bootctl enable --now NAME` | start now and at every boot |
| `sudo bootctl disable --now NAME` | the opposite |
| `bootctl logs NAME -n 50` | its messages; `-f` follows them |

A service that a package brings does not run until you enable it.

## Logs

| Where | What |
|---|---|
| `/var/log/bootd/NAME.log` | what a service printed |
| `dmesg` | messages of the kernel |
| `/var/log/boot.log` | the kernel's messages of this start |

## A service of your own

Write `/etc/bootd/services/70-hello.service`:

    [Service]
    Description=A small web server for my files
    User=anna
    Exec=/usr/bin/python3 -m http.server 8080 --directory /srv/files
    Restart=on-failure

and start it with `sudo bootctl enable --now hello`. The command must stay in
the foreground. There is no shell between: for variables, pipes or a `cd`,
write a script and give `/bin/tsh /path/to/script`. The number in the file name
is the place in the order of starting.

To change a service of a package without editing its file, put lines into
`/etc/bootd/override/NAME`. All keys are in `bootd.unit(5)`.

## Work at fixed times

    sudo tpkg install cronie
    sudo bootctl enable --now crond
    crontab -e

The server edition has it already, with the directories `/etc/periodic/daily`,
`weekly` and `monthly` for scripts.

## Change what the system is

`tnu-setup` adds and removes whole purposes. Without arguments it shows menus.

    sudo tnu-setup desktop                        # make this a desktop
    sudo tnu-setup server --roles ssh,web         # make it a server
    sudo tnu-setup minimal                        # back to the console
    sudo tnu-setup app add libreoffice            # an application
    tnu-setup list                                # all there is

Data is always kept.
