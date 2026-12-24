# Desktop profile: Plasma itself; applications are in apps/ (format: docs/design/editions-contract.md, section 1)
name=Desktop (KDE Plasma)
description=KDE Plasma on Wayland with the SDDM login, PipeWire sound and the applications of a complete desktop
variant_id=kde-desktop
variant=KDE Desktop
packages=dbus kwin plasma-workspace plasma-desktop xdg-desktop-portal-kde kscreen systemsettings powerdevil polkit-kde-agent-1 fastfetch kinfocenter kde-cli-tools kcm-freetnu-update
packages=breeze breeze-icons breeze-cursors sddm sddm-breeze konsole dolphin plasma-nm networkmanager-cli
packages=font-dejavu gsettings-desktop-schemas shared-mime-info mesa-dri-gallium mesa-egl dash-binsh
packages=pipewire wireplumber pipewire-pulse pipewire-alsa plasma-pa alsa-utils
packages=bluedevil pipewire-spa-bluez bt-firmware sof-firmware
# the GPU: firmware for the kernel's drivers, Vulkan and video for Intel and AMD
packages=i915-firmware xe-firmware radeon-firmware amdgpu-firmware mesa-vulkan-intel mesa-vulkan-ati mesa-va-gallium intel-media-driver
# in this order: the buses first, the login screen last
services=dbus logind nm upower udisks sddm
sysctl=kernel.profile=desktop
order=10
size=780
hint=The login screen starts now and at every boot. Text consoles: Ctrl+Alt+F2 to F6
