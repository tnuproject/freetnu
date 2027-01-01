# Minimal profile (format: docs/design/editions-contract.md, section 1)
name=Minimal
description=Text console, package manager, Wi-Fi and the installer; everything else is added when needed
variant_id=minimal
variant=Minimal
# curl gives tpkg its HTTPS transport; the firmware packages let Wi-Fi
# and Ethernet cards work out of the box. The file system tools make room on
# a disk that has another system on it
packages=glibc curl ca-certificates iwx-firmware wifi-firmware bsd-firmware e2fsprogs ntfsprogs
sysctl=kernel.profile=balanced
order=30
size=109
