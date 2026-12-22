# apply /etc/invidio.conf: driver (with software rendering as the fallback),
# power of the discrete GPU, brightness. Runs without the file too: the
# graphical session reads what it writes to /run/invidio.
exec /usr/bin/invidio boot
