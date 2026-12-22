/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/nbio/nbio_6_1_default.h. */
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
#ifndef _nbio_6_1_DEFAULT_HEADER


// addressBlock: nbio_pcie_pswuscfg0_cfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf1_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_swds_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf0_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf1_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf2_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf3_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf4_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf5_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf6_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf7_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf8_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf9_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf10_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf11_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf12_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf13_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf14_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf15_bifcfgdecp


// addressBlock: nbio_nbif_bif_bx_pf_SYSPFVFDEC[0..767]


// addressBlock: nbio_nbif_bif_bx_pf_SYSDEC[0..767]


// addressBlock: nbio_nbif_syshub_mmreg_ind_syshubdec[32..39]


// addressBlock: nbio_nbif_rcc_strap_BIFDEC1[13440..14975]


// addressBlock: nbio_nbif_rcc_ep_dev0_BIFDEC1[13440..14975]


// addressBlock: nbio_nbif_rcc_dwn_dev0_BIFDEC1[13440..14975]


// addressBlock: nbio_nbif_rcc_dwnp_dev0_BIFDEC1[13440..14975]


// addressBlock: nbio_nbif_rcc_pf_0_BIFPFVFDEC1[13440..14975]


// addressBlock: nbio_nbif_rcc_pf_0_BIFDEC1[13440..14975]


// addressBlock: nbio_nbif_bif_bx_pf_BIFDEC1[13440..14975]


// addressBlock: nbio_nbif_bif_bx_pf_BIFPFVFDEC1


// addressBlock: nbio_nbif_gdc_GDCDEC[14976..15487]


// addressBlock: nbio_nbif_rcc_pf_0_BIFDEC2


// addressBlock: nbio_nbif_gdc_GDCDEC


// addressBlock: nbio_nbif_syshub_mmreg_direct_syshubdirect


// addressBlock: nbio_nbif_nbif_sion_SIONDEC


// addressBlock: nbio_nbif_gdc_rst_GDCRST_DEC


// addressBlock: nbio_nbif_gdc_ras_gdc_ras_regblk


// addressBlock: nbio_nbif_bif_cfg_dev0_swds_bifcfgdecp


// addressBlock: nbio_nbif_bif_bx_pf_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_pf_SYSDEC


// addressBlock: nbio_nbif_rcc_strap_BIFDEC1


// addressBlock: nbio_nbif_rcc_pf_0_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_pf_BIFDEC1


// addressBlock: nbio_nbif_bif_bx_pf_BIFPFVFDEC1


// addressBlock: nbio_nbif_rcc_shadow_reg_shadowdec


// addressBlock: nbio_nbif_rcc_ep_dev0_RCCPORTDEC


// addressBlock: nbio_nbif_rcc_dwn_dev0_RCCPORTDEC


// addressBlock: nbio_nbif_rcc_dwnp_dev0_RCCPORTDEC


// addressBlock: nbio_nbif_rcc_strap_rcc_strap_internal


// addressBlock: nbio_nbif_bif_bx_pf_SUMDEC


// addressBlock: nbio_nbif_bif_misc_bif_misc_regblk


// addressBlock: nbio_nbif_rcc_pfc_amdgfx_RCCPFCDEC


// addressBlock: nbio_nbif_rcc_pfc_amdgfxaz_RCCPFCDEC


// addressBlock: nbio_nbif_bif_rst_bif_rst_regblk


// addressBlock: nbio_nbif_bif_ras_bif_ras_regblk


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf1_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf0_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf1_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf2_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf3_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf4_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf5_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf6_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf7_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf8_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf9_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf10_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf11_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf12_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf13_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf14_bifcfgdecp


// addressBlock: nbio_nbif_bif_cfg_dev0_epf0_vf15_bifcfgdecp


// addressBlock: nbio_nbif_pciemsix_amdgfx_MSIXTDEC


// addressBlock: nbio_nbif_pciemsix_amdgfx_MSIXPDEC


// addressBlock: nbio_pcie_pswusp0_pciedir_p


// addressBlock: nbio_pcie_pciedir


// addressBlock: nbio_pipe_pcs_dwc_e12mp_phy_x4_ns0_dwc_e12mp_phy_x4_ns_UP16_dwc_e12mp_phy_x4_ns_UP16_mem_map


// addressBlock: nbio_pipe_pcs_lcu_pcie_pcs_prime_phyx4_pcs_prime_dir


// addressBlock: nbio_lcu_kpfifo_kpfifo0_kpfifo_dir


// addressBlock: nbio_lcu_kpnp_kpnp0_kpnp_dir


// addressBlock: nbio_pipe_pcs_pcs_core0_dir


// addressBlock: nbio_pipe_pcs_pcs_pciex16_gaskt_pcs_pciex16_gaskt_dir


// addressBlock: nbio_pipe_pcs_dwc_e12mp_phy_x4_ns1_dwc_e12mp_phy_x4_ns_UP16_dwc_e12mp_phy_x4_ns_UP16_mem_map


// addressBlock: nbio_lcu_kpfifo_kpfifo1_kpfifo_dir


// addressBlock: nbio_lcu_kpnp_kpnp1_kpnp_dir


// addressBlock: nbio_pipe_pcs_dwc_e12mp_phy_x4_ns2_dwc_e12mp_phy_x4_ns_UP16_dwc_e12mp_phy_x4_ns_UP16_mem_map


// addressBlock: nbio_lcu_kpfifo_kpfifo2_kpfifo_dir


// addressBlock: nbio_lcu_kpnp_kpnp2_kpnp_dir


// addressBlock: nbio_pipe_pcs_dwc_e12mp_phy_x4_ns3_dwc_e12mp_phy_x4_ns_UP16_dwc_e12mp_phy_x4_ns_UP16_mem_map


// addressBlock: nbio_lcu_kpfifo_kpfifo3_kpfifo_dir


// addressBlock: nbio_lcu_kpnp_kpnp3_kpnp_dir


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf0_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf0_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf1_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf1_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf2_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf2_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf3_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf3_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf4_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf4_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf5_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf5_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf6_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf6_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf7_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf7_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf8_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf8_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf9_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf9_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf10_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf10_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf11_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf11_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf12_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf12_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf13_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf13_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf14_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf14_BIFPFVFDEC1


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf15_SYSPFVFDEC


// addressBlock: nbio_nbif_bif_bx_dev0_epf0_vf15_BIFPFVFDEC1


// addressBlock: syshub_mmreg_ind_syshubind

#endif
