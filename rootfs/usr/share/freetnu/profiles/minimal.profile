# Minimal profile (format: docs/design/editions-contract.md, section 1)
name=Minimal
description=Text console, package manager, Wi-Fi and the installer; everything else is added when needed
variant_id=minimal
variant=Minimal
# curl gives tpkg its HTTPS transport; the firmware packages let Wi-Fi
# and Ethernet cards work out of the box
packages=curl ca-certificates-bundle ncurses-terminfo-base iwx-firmware wifi-firmware bsd-firmware
sysctl=kernel.profile=balanced
order=30
size=95
