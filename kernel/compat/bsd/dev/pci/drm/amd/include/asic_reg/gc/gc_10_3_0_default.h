/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/gc/gc_10_3_0_default.h. */
/*
 * Copyright (C) 2019  Advanced Micro Devices, Inc.
 *
 * Permission is hereby granted, free of charge, to any person obtaining a
 * copy of this software and associated documentation files (the "Software"),
 * to deal in the Software without restriction, including without limitation
 * the rights to use, copy, modify, merge, publish, distribute, sublicense,
 * and/or sell copies of the Software, and to permit persons to whom the
 * Software is furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included
 * in all copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS
 * OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.  IN NO EVENT SHALL
 * THE COPYRIGHT HOLDER(S) BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN
 * AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
 * CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
 */

#ifndef _gc_10_3_0_DEFAULT_HEADER


// addressBlock: gc_sdma0_sdma0dec
#define mmSDMA0_POWER_CNTL_DEFAULT                                               0x40000050


// addressBlock: gc_sdma1_sdma1dec


// addressBlock: gc_grbmdec


// addressBlock: gc_cpdec


// addressBlock: gc_padec


// addressBlock: gc_sqdec


// addressBlock: gc_shsdec


// addressBlock: gc_tpdec


// addressBlock: gc_gdsdec


// addressBlock: gc_rbdec


// addressBlock: gc_gceadec2


// addressBlock: gc_spipdec2


// addressBlock: gc_gceadec3


// addressBlock: gc_rmi_rmidec


// addressBlock: gc_dbgu_gfx_dbgudec


// addressBlock: gc_pmmdec


// addressBlock: gc_utcl1dec


// addressBlock: gc_gcvml2pfdec
#define mmGCVM_L2_CNTL3_DEFAULT                                                  0x80100007
#define mmGCVM_L2_CNTL4_DEFAULT                                                  0x000000c1
#define mmGCVM_L2_CNTL5_DEFAULT                                                  0x00003fe0


// addressBlock: gc_gcvml2vcdec


// addressBlock: gc_gcvmsharedpfdec


// addressBlock: gc_gcvmsharedvcdec


// addressBlock: gc_gceadec


// addressBlock: gc_tcdec


// addressBlock: gc_shdec


// addressBlock: gc_cppdec


// addressBlock: gc_spipdec
#define mmSPI_WCL_PIPE_PERCENT_GFX_DEFAULT                                       0x07c1f07f
#define mmSPI_WCL_PIPE_PERCENT_CS0_DEFAULT                                       0x0000007f


// addressBlock: gc_cpphqddec


// addressBlock: gc_didtdec


// addressBlock: gc_gccacdec


// addressBlock: gc_tcpdec


// addressBlock: gc_gdspdec


// addressBlock: gc_gfxdec0


// addressBlock: gc_gfxudec
#define mmGRBM_GFX_INDEX_DEFAULT                                                 0xe0000000


// addressBlock: gc_cprs64dec


// addressBlock: gc_gusdec


// addressBlock: gc_gl1dec


// addressBlock: gc_chdec


// addressBlock: gc_gl2dec


// addressBlock: gc_perfddec


// addressBlock: gc_gcvml2prdec


// addressBlock: gc_gcvml2perfddec


// addressBlock: gc_sdma0_sdma0perfddec


// addressBlock: gc_sdma1_sdma1perfddec


// addressBlock: gc_sdma2_sdma2perfddec


// addressBlock: gc_sdma3_sdma3perfddec


// addressBlock: gc_perfsdec


// addressBlock: gc_gcvml2pldec


// addressBlock: gc_gcvml2perfsdec


// addressBlock: gc_sdma0_sdma0perfsdec


// addressBlock: gc_sdma1_sdma1perfsdec


// addressBlock: gc_sdma2_sdma2perfsdec


// addressBlock: gc_sdma3_sdma3perfsdec




// addressBlock: gc_grtavfsdec


// addressBlock: gc_rlcdec


// addressBlock: gc_rlcrdec


// addressBlock: gc_rlcsdec


// addressBlock: gc_pwrdec


// addressBlock: gc_hypdec


// addressBlock: gc_sdma0_sdma0hypdec


// addressBlock: gc_sdma1_sdma1hypdec


// addressBlock: gc_sdma2_sdma2hypdec


// addressBlock: gc_sdma3_sdma3hypdec


// addressBlock: gc_gcvmsharedhvdec


// addressBlock: gc_pspdec


// addressBlock: gc_gcvml2pspdec


// addressBlock: gc_sdma2_sdma2dec


// addressBlock: gc_sdma3_sdma3dec


// addressBlock: gccacind


// addressBlock: secacind


// addressBlock: spmglbind


// addressBlock: spmind




// addressBlock: grtavfsind


// addressBlock: spiind


// addressBlock: sqind


// addressBlock: didtind


#endif
