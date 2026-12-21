#!/bin/tsh
# Installed systems keep / on an ext3 filesystem. Changes are made in memory
# and committed to disk as one journaled transaction every few seconds
# (sync and fsync commit at once, and so does shutdown). Does nothing when
# / is held in RAM.
while true; do
    sleep 3
    sync
done
