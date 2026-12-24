# PolicyKit for the desktop (what a user may do as root): only with D-Bus
test -x /usr/bin/dbus-daemon || exit 0
exec /usr/libexec/tnu-polkitd
