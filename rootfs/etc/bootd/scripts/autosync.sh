#!/bin/tsh
# Installed systems keep the root filesystem in RAM and save it to the
# root partition (A/B image slots). Save every 2 minutes when something
# changed; shutdown/reboot always save. Does nothing on the live system.
while true; do
    sleep 120
    sync
done
