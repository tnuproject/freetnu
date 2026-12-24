# First steps

## Look at the system

    fetch               # what this computer and system are
    tnu-setup status    # which edition, roles and applications are installed

`fastfetch`, part of the desktop edition, says more.

## Bring it up to date

    sudo tnu-update apply
    sudo tpkg update
    sudo tpkg upgrade

The first command updates FreeTNU itself, the other two the packages. On the
desktop both are in System Settings under **Software Update**.
[Updates](07-updates.md) explains the difference, and how to go back.

## Get on the network

A cable needs nothing. For Wi-Fi click on the network in the panel, or:

    sudo wifi connect "NAME OF THE NETWORK"

It asks for the password and remembers it. More in [Networking](06-networking.md).

## Add programs

    tpkg search editor
    sudo tpkg install nano

[Software](05-software.md) has the rest: files with the ending `.tpkg`,
AppImages, Steam, Windows programs.

## Language, keyboard, clock

On the desktop, all three are in System Settings. In a terminal:

    sudo loadkeys it        # keyboard of the text console, until the next start
    sudo tzsetup            # time zone, from a list

The keyboard for every start is in `/etc/vconsole.conf`, the language in
`/etc/profile.d` or in the settings of the desktop. The clock is set from the
network at every start.

## Find help

    man intro               # where to begin
    man -k network          # pages about a word
    man hier                # what is where in the file system

This handbook is also on the system, in `/usr/share/doc/freetnu/handbook`.
Questions and problems are welcome in the
[issues](https://github.com/tnuproject/freetnu/issues).
