# Check for a FreeTNU update once the network had time to come up.
grep -q '^AutoCheck=yes' /etc/tnu-update.conf || exit 0
sleep 30
/usr/sbin/tnu-update check --boot
