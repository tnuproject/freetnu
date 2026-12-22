/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/gc/gc_11_0_0_default.h. */
/*
 * Copyright 2021 Advanced Micro Devices, Inc.
 *
 * Permission is hereby granted, free of charge, to any person obtaining a
 * copy of this software and associated documentation files (the "Software"),
 * to deal in the Software without restriction, including without limitation
 * the rights to use, copy, modify, merge, publish, distribute, sublicense,
 * and/or sell copies of the Software, and to permit persons to whom the
 * Software is furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in
 * all copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.  IN NO EVENT SHALL
 * THE COPYRIGHT HOLDER(S) OR AUTHOR(S) BE LIABLE FOR ANY CLAIM, DAMAGES OR
 * OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE,
 * ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR
 * OTHER DEALINGS IN THE SOFTWARE.
 *
 */
#ifndef _gc_11_0_0_DEFAULT_HEADER


// addressBlock: gc_sdma0_sdma0dec
#define regSDMA0_QUEUE0_DUMMY_REG_DEFAULT                                         0x0000000f
#define regSDMA0_QUEUE0_RB_AQL_CNTL_DEFAULT                                       0x00004000


// addressBlock: gc_sdma0_sdma1dec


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


// addressBlock: gc_pmmdec


// addressBlock: gc_utcl1dec


// addressBlock: gc_gcvmsharedpfdec


// addressBlock: gc_gcvml2pfdec
#define regGCVM_L2_CNTL3_DEFAULT                                                  0x80120007
#define regGCVM_L2_CNTL4_DEFAULT                                                  0x000000c1
#define regGCVM_L2_CNTL5_DEFAULT                                                  0x00003fe0


// addressBlock: gc_gcvmsharedvcdec


// addressBlock: gc_gcvml2vcdec


// addressBlock: gc_gceadec


// addressBlock: gc_shdec


// addressBlock: gc_cppdec
#define regCP_GFX_HQD_VMID_DEFAULT                                                0x00000000
#define regCP_GFX_HQD_QUEUE_PRIORITY_DEFAULT                                      0x00000000
#define regCP_GFX_HQD_QUANTUM_DEFAULT                                             0x00000a01
#define regCP_GFX_HQD_RPTR_DEFAULT                                                0x00000000
#define regCP_RB_DOORBELL_CONTROL_DEFAULT                                         0x00000000
#define regCP_GFX_HQD_CNTL_DEFAULT                                                0x00a00000
#define regCP_GFX_MQD_CONTROL_DEFAULT                                             0x00000100


// addressBlock: gc_spipdec


// addressBlock: gc_cpphqddec
#define regCP_HQD_PERSISTENT_STATE_DEFAULT                                        0x0be05501
#define regCP_HQD_QUANTUM_DEFAULT                                                 0x00000000
#define regCP_HQD_PQ_RPTR_DEFAULT                                                 0x00000000
#define regCP_HQD_PQ_DOORBELL_CONTROL_DEFAULT                                     0x00000000
#define regCP_HQD_PQ_CONTROL_DEFAULT                                              0x00308509
#define regCP_HQD_IB_CONTROL_DEFAULT                                              0x00300000
#define regCP_HQD_IQ_TIMER_DEFAULT                                                0x00000000
#define regCP_MQD_CONTROL_DEFAULT                                                 0x00000100
#define regCP_HQD_EOP_CONTROL_DEFAULT                                             0x00000006


// addressBlock: gc_tcpdec


// addressBlock: gc_gdspdec


// addressBlock: gc_gfxdec0


// addressBlock: gc_pfvf_cpdec


// addressBlock: gc_pfvf_grbmdec


// addressBlock: gc_pfvf_padec


// addressBlock: gc_pfvfdec_rlc


// addressBlock: gc_pfvf_sqdec


// addressBlock: gc_pfonly_cpdec


// addressBlock: gc_pfonly_cpphqddec


// addressBlock: gc_rmi_rmidec


// addressBlock: gc_pfonly_didtdec


// addressBlock: gc_pfonly_spidec


// addressBlock: gc_pfonly_utcl1dec


// addressBlock: gc_pfonly_pmmdec


// addressBlock: gc_pfonly_tcpdec


// addressBlock: gc_pfonly_gdsdec


// addressBlock: gc_sedcdec


// addressBlock: gc_pfonly_gccacdec


// addressBlock: gc_pfonly2_spidec


// addressBlock: gc_gfxudec
#define regGRBM_GFX_INDEX_DEFAULT                                                 0xe0000000


// addressBlock: gc_cprs64dec


// addressBlock: gc_gusdec


// addressBlock: gc_gl1dec


// addressBlock: gc_chdec


// addressBlock: gc_gl2dec


// addressBlock: gc_gl1hdec


// addressBlock: gc_perfddec


// addressBlock: gc_gcvml2perfddec


// addressBlock: gc_gcvml2prdec


// addressBlock: gc_sdma0_sdma0perfddec


// addressBlock: gc_sdma0_sdma1perfddec


// addressBlock: gc_perfsdec


// addressBlock: gc_gcvml2perfsdec


// addressBlock: gc_gcvml2pldec


// addressBlock: gc_sdma0_sdma0perfsdec


// addressBlock: gc_sdma0_sdma1perfsdec


// addressBlock: gc_gfx_imu_gfx_imudec


// addressBlock: gc_gdfll_gdfll_dec


// addressBlock: gc_gdfll_se_gdfll_dec


// addressBlock: gc_grtavfs_grtavfs_dec


// addressBlock: gc_grtavfsdec


// addressBlock: gc_grtavfs_se_grtavfs_dec


// addressBlock: gc_rlcdec


// addressBlock: gc_rlcsdec


// addressBlock: gc_pwrdec


// addressBlock: gc_cphypdec


// addressBlock: gc_hypdec


// addressBlock: gc_sdma0_sdma0hypdec


// addressBlock: gc_sdma0_sdma1hypdec


// addressBlock: gc_gcvmsharedhvdec


// addressBlock: gc_pspdec


// addressBlock: gc_gcvml2pspdec


// addressBlock: gc_gfx_imu_gfx_imu_pspdec


// addressBlock: gccacind


// addressBlock: secacind


// addressBlock: grtavfsind


// addressBlock: sqind


#endif
