# FreeTNU: no 3D GPU driver yet (the display is the boot framebuffer through
# DRM/KMS): KWin composites with QPainter, applications render OpenGL in
# software (Mesa llvmpipe) into shared memory.
export KWIN_COMPOSE=Q
export LIBGL_ALWAYS_SOFTWARE=1
export XCURSOR_THEME=breeze_cursors
# Qt programs started by the session use Wayland even before KWin has
# exported WAYLAND_DISPLAY (libwayland falls back to wayland-0, KWin's socket)
export QT_QPA_PLATFORM=wayland
# QtQuick draws with its software renderer into shared memory: faster than
# llvmpipe and independent of EGL
export QT_QUICK_BACKEND=software
# Firefox: native Wayland; the kernel has no seccomp filters or user
# namespaces yet, so Firefox's process sandboxes are turned off
export MOZ_ENABLE_WAYLAND=1
export MOZ_DISABLE_CONTENT_SANDBOX=1 MOZ_DISABLE_RDD_SANDBOX=1 MOZ_DISABLE_GMP_SANDBOX=1
export MOZ_DISABLE_SOCKET_PROCESS_SANDBOX=1 MOZ_DISABLE_UTILITY_SANDBOX=1
