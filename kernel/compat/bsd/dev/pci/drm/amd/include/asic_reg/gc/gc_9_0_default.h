/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/gc/gc_9_0_default.h. */
/*
 * Copyright (C) 2017  Advanced Micro Devices, Inc.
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
#ifndef _gc_9_0_DEFAULT_HEADER


// addressBlock: gc_grbmdec


// addressBlock: gc_cpdec


// addressBlock: gc_padec


// addressBlock: gc_sqdec


// addressBlock: gc_shsdec


// addressBlock: gc_tpdec


// addressBlock: gc_gdsdec


// addressBlock: gc_rbdec


// addressBlock: gc_rmi_rmidec


// addressBlock: gc_utcl2_atcl2dec


// addressBlock: gc_utcl2_vml2pfdec
#define mmVM_L2_CNTL3_DEFAULT                                                    0x80100007
#define mmVM_L2_CNTL4_DEFAULT                                                    0x000000c1


// addressBlock: gc_utcl2_vml2vcdec


// addressBlock: gc_utcl2_vmsharedpfdec


// addressBlock: gc_utcl2_vmsharedvcdec


// addressBlock: gc_tcdec


// addressBlock: gc_shdec


// addressBlock: gc_cppdec


// addressBlock: gc_cppdec2


// addressBlock: gc_spipdec
#define mmSPI_WCL_PIPE_PERCENT_GFX_DEFAULT                                       0x07ffffff
#define mmSPI_WCL_PIPE_PERCENT_CS0_DEFAULT                                       0x0000007f


// addressBlock: gc_cpphqddec


// addressBlock: gc_didtdec


// addressBlock: gc_gccacdec


// addressBlock: gc_tcpdec


// addressBlock: gc_gdspdec


// addressBlock: gc_rasdec


// addressBlock: gc_gfxdec0


// addressBlock: gc_gfxudec
#define mmGRBM_GFX_INDEX_DEFAULT                                                 0xe0000000


// addressBlock: gc_perfddec


// addressBlock: gc_utcl2_atcl2pfcntrdec


// addressBlock: gc_utcl2_vml2prdec


// addressBlock: gc_perfsdec


// addressBlock: gc_utcl2_atcl2pfcntldec


// addressBlock: gc_utcl2_vml2pldec


// addressBlock: gc_rlcpdec


// addressBlock: gc_pwrdec


// addressBlock: gc_ea_pwrdec


// addressBlock: gc_utcl2_vmsharedhvdec


// addressBlock: gc_hypdec


// addressBlock: gccacind


// addressBlock: secacind


// addressBlock: sqind


// addressBlock: didtind



#endif
