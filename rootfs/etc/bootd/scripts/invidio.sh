# apply /etc/invidio.conf (invidio power off --boot, brightness=NN%)
test -s /etc/invidio.conf || exit 0
exec /usr/bin/invidio boot
