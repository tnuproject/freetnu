# D-Bus system bus (only when the dbus package is installed: tpkg install dbus)
test -x /usr/bin/dbus-daemon || exit 0
test -e /var/run || ln -s ../run /var/run
mkdir -p /run/dbus /run/lock /var/lib/dbus
chown 101:101 /run/dbus
# the bus runs as messagebus (101) and starts the helpers of the desktop that
# need root through this program, which only it may run
L=/usr/libexec/dbus-daemon-launch-helper
test -f $L && chown 0:101 $L && chmod 4750 $L
test -s /etc/machine-id || dbus-uuidgen --ensure=/etc/machine-id
test -s /var/lib/dbus/machine-id || cp /etc/machine-id /var/lib/dbus/machine-id
rm -f /run/dbus/pid /run/dbus/system_bus_socket
exec /usr/bin/dbus-daemon --system --nofork --nopidfile
