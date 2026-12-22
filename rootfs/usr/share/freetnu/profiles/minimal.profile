# Minimal profile (format: docs/design/editions-contract.md, section 1)
name=Minimal
description=Text console, package manager, Wi-Fi and the installer; everything else is added when needed
variant_id=minimal
variant=Minimal
# curl gives tpkg its HTTPS transport; iwx-firmware lets Intel Wi-Fi 6/6E
# adapters work out of the box
packages=curl ca-certificates-bundle ncurses-terminfo-base iwx-firmware
sysctl=kernel.profile=balanced
order=30
size=11
