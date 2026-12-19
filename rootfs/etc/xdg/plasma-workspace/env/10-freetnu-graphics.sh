# FreeTNU: no 3D GPU driver yet (the display is the boot framebuffer through
# DRM/KMS): KWin composites with QPainter, applications render OpenGL in
# software (Mesa llvmpipe) into shared memory.
export KWIN_COMPOSE=Q
export LIBGL_ALWAYS_SOFTWARE=1
export XCURSOR_THEME=breeze_cursors
