# UPower for the desktop (Plasma's battery applet, PowerDevil): only with D-Bus
test -x /usr/bin/dbus-daemon || exit 0
exec /usr/libexec/tnu-upowerd
