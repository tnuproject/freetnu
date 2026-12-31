# Desktop profile: Plasma itself; applications are in apps/ (format: docs/design/editions-contract.md, section 1)
name=Desktop (KDE Plasma)
description=KDE Plasma on Wayland with the SDDM login, PipeWire sound and the applications of a complete desktop
variant_id=kde-desktop
variant=KDE Desktop
packages=dbus kwin plasma-workspace plasma-desktop xdg-desktop-portal-kde kscreen systemsettings powerdevil polkit-kde-agent fastfetch kinfocenter kde-cli-tools kcm-freetnu-update
packages=breeze breeze-icons sddm konsole dolphin plasma-nm networkmanager
packages=ttf-dejavu noto-fonts-emoji gsettings-desktop-schemas shared-mime-info mesa bash
packages=pipewire wireplumber pipewire-pulse pipewire-alsa plasma-pa alsa-utils
packages=bluedevil pipewire-audio bt-firmware sof-firmware
# an iPhone asks whether this computer is trusted before it shares its network
packages=usbmuxd
# Wi-Fi of companies and universities, where one signs in with a name (eduroam)
packages=wpa_supplicant
# the GPU: firmware for the kernel's drivers, Vulkan and video for Intel and AMD
packages=i915-firmware xe-firmware radeon-firmware amdgpu-firmware vulkan-intel vulkan-radeon vulkan-nouveau vulkan-swrast intel-media-driver
# in this order: the buses first, the login screen last
services=dbus logind nm upower udisks sddm
sysctl=kernel.profile=desktop
order=10
size=780
hint=The login screen starts now and at every boot. Text consoles: Ctrl+Alt+F2 to F6
