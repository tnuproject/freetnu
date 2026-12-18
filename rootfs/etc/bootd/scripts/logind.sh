# org.freedesktop.login1 for Wayland compositors and display managers
test -x /usr/bin/dbus-daemon || exit 0
exec /usr/libexec/tnu-logind
