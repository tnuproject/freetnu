#!/bin/tsh
# Installed systems keep the root filesystem in RAM. Every change is written
# to the root partition's journal within a few seconds (sync and fsync write
# it at once); a full image is written when the journal is half full and at
# shutdown. Does nothing on the live system.
while true; do
    sleep 3
    sync
done
