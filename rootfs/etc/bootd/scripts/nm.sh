# org.freedesktop.NetworkManager for Plasma's network applet and nmcli
test -x /usr/bin/dbus-daemon || exit 0
exec /usr/libexec/tnu-nmd
