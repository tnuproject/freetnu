/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/nbio/nbio_2_3_default.h. */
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
#ifndef _nbio_2_3_DEFAULT_HEADER


// addressBlock: nbio_nbif0_bif_bx_pf_SYSPFVFDEC


// addressBlock: nbio_nbif0_bif_bx_SYSDEC


// addressBlock: nbio_nbif0_syshub_mmreg_syshubdec


// addressBlock: nbio_nbif0_rcc_strap_BIFDEC1


// addressBlock: nbio_nbif0_rcc_ep_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dwn_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dwnp_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_BIFPFVFDEC1[13440..14975]


// addressBlock: nbio_nbif0_rcc_dev0_BIFDEC1


// addressBlock: nbio_nbif0_bif_bx_BIFDEC1


// addressBlock: nbio_nbif0_bif_bx_pf_BIFPFVFDEC1


// addressBlock: nbio_nbif0_gdc_GDCDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_BIFDEC2


// addressBlock: nbio_pcie0_pswuscfg0_cfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf1_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf2_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf3_bifcfgdecp


// addressBlock: nbio_nbif0_gdc_GDCDEC


// addressBlock: nbio_nbif0_syshub_mmreg_syshubdirect


// addressBlock: nbio_nbif0_nbif_sion_SIONDEC


// addressBlock: nbio_nbif0_gdc_rst_GDCRST_DEC


// addressBlock: nbio_nbif0_gdc_ras_gdc_ras_regblk


// addressBlock: nbio_nbif0_bif_cfg_dev0_swds_bifcfgdecp


// addressBlock: nbio_nbif0_bif_bx_pf_SYSPFVFDEC


// addressBlock: nbio_nbif0_bif_bx_SYSDEC


// addressBlock: nbio_nbif0_rcc_strap_BIFDEC1


// addressBlock: nbio_nbif0_rcc_ep_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dwn_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dwnp_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_BIFDEC1


// addressBlock: nbio_nbif0_bif_bx_BIFDEC1


// addressBlock: nbio_nbif0_bif_bx_pf_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_shadow_reg_shadowdec


// addressBlock: nbio_nbif0_rcc_strap_rcc_strap_internal


// addressBlock: nbio_nbif0_rcc_dev0_RCCPORTDEC


// addressBlock: nbio_nbif0_rcc_ep_dev0_RCCPORTDEC


// addressBlock: nbio_nbif0_rcc_dwn_dev0_RCCPORTDEC


// addressBlock: nbio_nbif0_rcc_dwnp_dev0_RCCPORTDEC


// addressBlock: nbio_nbif0_bif_misc_bif_misc_regblk


// addressBlock: nbio_nbif0_rcc_pfc_amdgfx_RCCPFCDEC


// addressBlock: nbio_nbif0_rcc_pfc_amdgfxaz_RCCPFCDEC


// addressBlock: nbio_nbif0_rcc_pfc_usb_RCCPFCDEC


// addressBlock: nbio_nbif0_rcc_pfc_pd_controller_RCCPFCDEC


// addressBlock: nbio_nbif0_bif_rst_bif_rst_regblk


// addressBlock: nbio_nbif0_bif_ras_bif_ras_regblk


// addressBlock: nbio_nbif0_bif_swus_SUMDEC


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf1_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf2_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf3_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf0_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf1_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf2_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf3_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf4_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf5_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf6_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf7_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf8_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf9_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf10_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf11_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf12_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf13_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf14_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf15_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf16_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf17_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf18_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf19_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf20_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf21_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf22_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf23_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf24_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf25_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf26_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf27_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf28_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf29_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf30_bifcfgdecp


// addressBlock: nbio_nbif0_pciemsix_0_usb_MSIXTDEC


// addressBlock: nbio_nbif0_pciemsix_0_usb_MSIXPDEC


// addressBlock: nbio_pcie0_pswusp0_pciedir_p


// addressBlock: nbio_pcie0_pciedir


// addressBlock: nbio_nbif0_bif_cfg_dev0_swds_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf0_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf1_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf2_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf3_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf4_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf5_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf6_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf7_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf8_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf9_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf10_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf11_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf12_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf13_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf14_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf15_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf16_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf17_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf18_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf19_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf20_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf21_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf22_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf23_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf24_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf25_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf26_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf27_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf28_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf29_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf30_bifcfgdecp


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf0_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf0_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf0_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf0_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf1_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf1_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf1_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf1_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf2_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf2_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf2_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf2_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf3_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf3_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf3_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf3_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf4_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf4_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf4_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf4_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf5_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf5_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf5_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf5_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf6_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf6_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf6_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf6_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf7_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf7_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf7_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf7_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf8_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf8_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf8_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf8_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf9_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf9_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf9_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf9_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf10_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf10_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf10_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf10_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf11_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf11_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf11_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf11_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf12_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf12_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf12_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf12_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf13_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf13_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf13_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf13_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf14_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf14_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf14_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf14_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf15_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf15_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf15_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf15_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf16_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf16_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf16_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf16_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf17_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf17_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf17_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf17_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf18_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf18_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf18_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf18_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf19_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf19_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf19_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf19_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf20_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf20_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf20_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf20_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf21_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf21_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf21_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf21_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf22_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf22_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf22_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf22_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf23_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf23_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf23_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf23_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf24_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf24_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf24_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf24_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf25_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf25_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf25_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf25_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf26_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf26_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf26_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf26_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf27_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf27_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf27_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf27_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf28_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf28_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf28_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf28_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf29_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf29_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf29_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf29_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf30_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf30_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf30_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf30_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf0_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf0_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf0_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf0_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf1_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf1_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf1_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf1_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf2_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf2_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf2_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf2_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf3_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf3_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf3_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf3_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf4_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf4_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf4_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf4_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf5_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf5_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf5_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf5_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf6_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf6_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf6_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf6_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf7_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf7_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf7_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf7_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf8_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf8_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf8_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf8_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf9_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf9_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf9_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf9_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf10_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf10_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf10_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf10_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf11_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf11_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf11_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf11_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf12_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf12_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf12_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf12_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf13_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf13_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf13_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf13_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf14_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf14_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf14_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf14_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf15_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf15_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf15_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf15_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf16_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf16_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf16_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf16_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf17_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf17_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf17_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf17_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf18_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf18_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf18_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf18_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf19_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf19_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf19_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf19_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf20_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf20_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf20_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf20_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf21_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf21_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf21_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf21_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf22_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf22_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf22_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf22_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf23_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf23_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf23_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf23_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf24_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf24_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf24_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf24_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf25_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf25_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf25_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf25_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf26_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf26_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf26_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf26_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf27_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf27_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf27_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf27_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf28_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf28_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf28_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf28_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf29_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf29_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf29_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf29_BIFDEC2


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf30_SYSPFVFDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf30_BIFPFVFDEC1


// addressBlock: nbio_nbif0_bif_bx_dev0_epf0_vf30_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_vf30_BIFDEC2


// addressBlock: nbio_pcie0_pswuscfg0_cfgdecp


// addressBlock: nbio_nbif0_bif_bx_pf_SYSPFVFDEC:1


// addressBlock: nbio_nbif0_bif_swus_SUMDEC


// addressBlock: nbio_nbif0_bif_cfg_dev0_swds_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf1_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf2_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf3_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf0_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf1_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf2_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf3_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf4_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf5_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf6_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf7_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf8_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf9_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf10_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf11_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf12_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf13_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf14_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf15_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf16_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf17_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf18_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf19_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf20_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf21_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf22_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf23_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf24_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf25_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf26_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf27_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf28_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf29_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_vf30_bifcfgdecp


// addressBlock: nbio_nbif0_rcc_shadow_reg_shadowdec


// addressBlock: nbio_nbif0_bif_bx_pf_SYSPFVFDEC


// addressBlock: nbio_nbif0_bif_bx_SYSDEC


// addressBlock: nbio_nbif0_syshub_mmreg_syshubdec


// addressBlock: nbio_nbif0_rcc_strap_BIFDEC1


// addressBlock: nbio_nbif0_rcc_ep_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dwn_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dwnp_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_epf0_BIFPFVFDEC1[13440..14975]


// addressBlock: nbio_nbif0_rcc_dev0_BIFDEC1


// addressBlock: nbio_nbif0_bif_bx_BIFDEC1


// addressBlock: nbio_nbif0_bif_bx_pf_BIFPFVFDEC1


// addressBlock: nbio_nbif0_gdc_GDCDEC


// addressBlock: nbio_nbif0_rcc_dev0_epf0_BIFDEC2

#endif
