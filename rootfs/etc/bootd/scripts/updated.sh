# System Settings' "System Update" page: only with D-Bus
test -x /usr/bin/dbus-daemon || exit 0
exec /usr/libexec/tnu-updated
