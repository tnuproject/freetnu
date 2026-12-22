# units for tests/qemu/bootd.txt (run in the guest: tsh /mnt/d/bootd-units.sh)
S=/etc/bootd/services
cp /mnt/d/stubborn /usr/bin/stubborn
chmod 755 /usr/bin/stubborn
printf '[Service]\nDescription=ignores SIGTERM\nExec=/usr/bin/stubborn ignore\nTimeoutStop=3\nEnabled=no\n' > $S/66-deaf.service
printf '[Service]\nDescription=prints a lot\nExec=/usr/bin/stubborn chatty\nLogMax=256K\nEnabled=no\n' > $S/66-chatty.service
printf '[Service]\nDescription=fails\nExec=/usr/bin/stubborn fail 7\nRestart=on-failure\nEnabled=no\n' > $S/66-broken.service
printf '[Service]\nDescription=no program\nExec=/usr/bin/nothing-here\nEnabled=no\n' > $S/66-absent.service
printf '[Service]\nDescription=job\nType=oneshot\nExec=/bin/sleep 60\nTimeoutStart=2\nEnabled=no\n' > $S/66-slow.service
