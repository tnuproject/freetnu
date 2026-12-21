# UDisks2 for the desktop (Plasma's Disks & Devices, Dolphin): only with D-Bus
test -x /usr/bin/dbus-daemon || exit 0
exec /usr/libexec/tnu-udisksd
