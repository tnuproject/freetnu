# FreeTNU: invidio writes the settings of the graphics driver in use at boot
# (`invidio select` shows the choice and its reason). When the kernel runs the
# display with a GPU driver the file sets nothing and KWin, QtQuick and the
# applications render with Mesa's driver for that GPU. On the firmware
# framebuffer, on a safe-graphics boot and with driver=software in
# /etc/invidio.conf it selects software rendering: KWin composites with
# QPainter, applications render OpenGL with Mesa llvmpipe into shared memory,
# QtQuick with its software renderer (faster than llvmpipe and independent of
# EGL). The same settings are the fallback when the file is missing.
if [ -r /run/invidio/env.sh ]; then
    . /run/invidio/env.sh
else
    export KWIN_COMPOSE=Q LIBGL_ALWAYS_SOFTWARE=1 QT_QUICK_BACKEND=software
fi
export XCURSOR_THEME=breeze_cursors
# Qt programs started by the session use Wayland even before KWin has
# exported WAYLAND_DISPLAY (libwayland falls back to wayland-0, KWin's socket)
export QT_QPA_PLATFORM=wayland
# Firefox: native Wayland
export MOZ_ENABLE_WAYLAND=1
