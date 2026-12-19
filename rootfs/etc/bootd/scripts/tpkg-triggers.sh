# build the caches of preinstalled packages once (tpkg does it on every install)
test -e /var/tpkg/triggers-pending || exit 0
/usr/bin/tpkg triggers
