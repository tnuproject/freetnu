# D-Bus system bus (only when the dbus package is installed: tpkg install dbus)
test -x /usr/bin/dbus-daemon || exit 0
test -e /var/run || ln -s ../run /var/run
mkdir -p /run/dbus /run/lock /var/lib/dbus
# the bus runs as a user of its own (messagebus until FreeTNU 0.7) and starts
# the helpers of the desktop that need root through a program only it may run
U=81
L=/usr/lib/dbus-daemon-launch-helper
if [ -f /usr/libexec/dbus-daemon-launch-helper ]; then U=101; L=/usr/libexec/dbus-daemon-launch-helper; fi
chown $U:$U /run/dbus
test -f $L && chown 0:$U $L && chmod 4750 $L
test -s /etc/machine-id || dbus-uuidgen --ensure=/etc/machine-id
test -s /var/lib/dbus/machine-id || cp /etc/machine-id /var/lib/dbus/machine-id
rm -f /run/dbus/pid /run/dbus/system_bus_socket
exec /usr/bin/dbus-daemon --system --nofork --nopidfile
