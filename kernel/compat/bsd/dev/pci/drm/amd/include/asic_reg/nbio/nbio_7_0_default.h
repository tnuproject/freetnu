/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/nbio/nbio_7_0_default.h. */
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
#ifndef _nbio_7_0_DEFAULT_HEADER


// addressBlock: nbio_iohub_nb_nbcfg_nb_cfgdec


// addressBlock: nbio_iohub_iommu_l2_iommul2cfg


// addressBlock: nbio_nbif0_bif_cfg_dev0_rc_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev1_rc_bifcfgdecp


// addressBlock: nbio_iohub_nb_pciedummy0_pciedummy_cfgdec


// addressBlock: nbio_iohub_nb_pciedummy1_pciedummy_cfgdec


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf1_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf2_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf3_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf4_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf5_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf6_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf7_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev1_epf0_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev1_epf1_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev1_epf2_bifcfgdecp


// addressBlock: nbio_pcie0_bifplr0_cfgdecp


// addressBlock: nbio_pcie0_bifplr1_cfgdecp


// addressBlock: nbio_pcie0_bifplr2_cfgdecp


// addressBlock: nbio_pcie0_bifplr3_cfgdecp


// addressBlock: nbio_pcie0_bifplr4_cfgdecp


// addressBlock: nbio_pcie0_bifplr5_cfgdecp


// addressBlock: nbio_pcie0_bifplr6_cfgdecp


// addressBlock: nbio_dbgu0_dbgudec


// addressBlock: nbio_nbif0_gdc_GDCDEC


// addressBlock: nbio_nbif0_syshub_mmreg_direct_syshubdirect


// addressBlock: nbio_nbif0_nbif_sion_SIONDEC


// addressBlock: nbio_nbif0_gdc_rst_GDCRST_DEC


// addressBlock: nbio_nbif0_gdc_ras_gdc_ras_regblk


// addressBlock: nbio_iohub_iommu_l2mmio_l2mmiocfg


// addressBlock: nbio_iohub_nb_ioapicmio_ioapic_miodec


// addressBlock: nbio_iohub_nb_ioapicmioindex_ioapic_mioindexdec


// addressBlock: nbio_nbif0_bif_cfg_dev0_rc_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev1_rc_bifcfgdecp


// addressBlock: nbio_nbif0_bif_bx_pf_SYSPFVFDEC


// addressBlock: nbio_nbif0_bif_bx_pf_SYSDEC


// addressBlock: nbio_nbif0_rcc_strap_BIFDEC1


// addressBlock: nbio_nbif0_rcc_ep_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dwn_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dwnp_dev0_BIFDEC1


// addressBlock: nbio_nbif0_bif_bx_pf_BIFDEC1


// addressBlock: nbio_nbif0_bif_bx_pf_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_shadow_reg_shadowdec


// addressBlock: nbio_nbif0_rcc_ep_dev0_RCCPORTDEC


// addressBlock: nbio_nbif0_rcc_dwn_dev0_RCCPORTDEC


// addressBlock: nbio_nbif0_rcc_dwnp_dev0_RCCPORTDEC


// addressBlock: nbio_nbif0_rcc_ep_dev1_RCCPORTDEC


// addressBlock: nbio_nbif0_rcc_dwn_dev1_RCCPORTDEC


// addressBlock: nbio_nbif0_rcc_dwnp_dev1_RCCPORTDEC


// addressBlock: nbio_nbif0_rcc_strap_rcc_strap_internal


// addressBlock: nbio_nbif0_bif_bx_pf_SUMDEC


// addressBlock: nbio_nbif0_bif_misc_bif_misc_regblk


// addressBlock: nbio_nbif0_rcc_pfc_amdgfx_RCCPFCDEC


// addressBlock: nbio_nbif0_rcc_pfc_amdgfxaz_RCCPFCDEC


// addressBlock: nbio_nbif0_rcc_pfc_psp_RCCPFCDEC


// addressBlock: nbio_nbif0_rcc_pfc_usb3_0_RCCPFCDEC


// addressBlock: nbio_nbif0_rcc_pfc_usb3_1_RCCPFCDEC


// addressBlock: nbio_nbif0_rcc_pfc_acp_RCCPFCDEC


// addressBlock: nbio_nbif0_rcc_pfc_az_RCCPFCDEC


// addressBlock: nbio_nbif0_rcc_pfc_mp2_RCCPFCDEC


// addressBlock: nbio_nbif0_rcc_pfc_sata_RCCPFCDEC


// addressBlock: nbio_nbif0_rcc_pfc_gbe0_RCCPFCDEC


// addressBlock: nbio_nbif0_rcc_pfc_gbe1_RCCPFCDEC


// addressBlock: nbio_nbif0_bif_rst_bif_rst_regblk


// addressBlock: nbio_nbif0_bif_ras_bif_ras_regblk


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf1_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf2_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf3_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf4_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf5_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf6_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf7_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev1_epf0_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev1_epf1_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev1_epf2_bifcfgdecp


// addressBlock: nbio_nbif0_pciemsix_amdgfx_MSIXTDEC


// addressBlock: nbio_nbif0_pciemsix_psp_MSIXTDEC


// addressBlock: nbio_nbif0_pciemsix_usb3_0_MSIXTDEC


// addressBlock: nbio_nbif0_pciemsix_usb3_1_MSIXTDEC


// addressBlock: nbio_nbif0_pciemsix_mp2_MSIXTDEC


// addressBlock: nbio_nbif0_pciemsix_gbe0_MSIXTDEC


// addressBlock: nbio_nbif0_pciemsix_gbe1_MSIXTDEC


// addressBlock: nbio_nbif0_pciemsix_amdgfx_MSIXPDEC


// addressBlock: nbio_nbif0_pciemsix_psp_MSIXPDEC


// addressBlock: nbio_nbif0_pciemsix_usb3_0_MSIXPDEC


// addressBlock: nbio_nbif0_pciemsix_usb3_1_MSIXPDEC


// addressBlock: nbio_nbif0_pciemsix_mp2_MSIXPDEC


// addressBlock: nbio_nbif0_pciemsix_gbe0_MSIXPDEC


// addressBlock: nbio_nbif0_pciemsix_gbe1_MSIXPDEC


// addressBlock: nbio_pcie0_bifplr0_cfgdecp


// addressBlock: nbio_pcie0_bifplr1_cfgdecp


// addressBlock: nbio_pcie0_bifplr2_cfgdecp


// addressBlock: nbio_pcie0_bifplr3_cfgdecp


// addressBlock: nbio_pcie0_bifplr4_cfgdecp


// addressBlock: nbio_pcie0_bifplr5_cfgdecp


// addressBlock: nbio_pcie0_bifplr6_cfgdecp


// addressBlock: nbio_pcie0_bifp0_pciedir_p


// addressBlock: nbio_pcie0_bifp1_pciedir_p


// addressBlock: nbio_pcie0_bifp2_pciedir_p


// addressBlock: nbio_pcie0_bifp3_pciedir_p


// addressBlock: nbio_pcie0_bifp4_pciedir_p


// addressBlock: nbio_pcie0_bifp5_pciedir_p


// addressBlock: nbio_pcie0_bifp6_pciedir_p


// addressBlock: nbio_pcie0_pciedir


// addressBlock: nbio_iohub_nb_nbcfg_nb_cfgdec


// addressBlock: nbio_iohub_nb_iommushadow_iommushadow_cfgdecp


// addressBlock: nbio_iohub_nb_PCIE0shadow0_pcieshadow_cfgdecp


// addressBlock: nbio_iohub_nb_PCIE0shadow1_pcieshadow_cfgdecp


// addressBlock: nbio_iohub_nb_PCIE0shadow2_pcieshadow_cfgdecp


// addressBlock: nbio_iohub_nb_PCIE0shadow3_pcieshadow_cfgdecp


// addressBlock: nbio_iohub_nb_PCIE0shadow4_pcieshadow_cfgdecp


// addressBlock: nbio_iohub_nb_PCIE0shadow5_pcieshadow_cfgdecp


// addressBlock: nbio_iohub_nb_PCIE0shadow6_pcieshadow_cfgdecp


// addressBlock: nbio_iohub_nb_NBIF1shadow0_pcieshadow_cfgdecp


// addressBlock: nbio_iohub_nb_NBIF1shadow1_pcieshadow_cfgdecp


// addressBlock: nbio_iohub_nb_fastreg_fastreg_cfgdec


// addressBlock: nbio_iohub_nb_misc_misc_cfgdec


// addressBlock: nbio_iohub_nb_rascfg_ras_cfgdec


// addressBlock: nbio_iohub_nb_psprascfg_pspras_cfgdec


// addressBlock: nbio_iohub_nb_PCIE0devindcfg0_devind_cfgdecp


// addressBlock: nbio_iohub_nb_PCIE0devindcfg1_devind_cfgdecp


// addressBlock: nbio_iohub_nb_PCIE0devindcfg2_devind_cfgdecp


// addressBlock: nbio_iohub_nb_PCIE0devindcfg3_devind_cfgdecp


// addressBlock: nbio_iohub_nb_PCIE0devindcfg4_devind_cfgdecp


// addressBlock: nbio_iohub_nb_PCIE0devindcfg5_devind_cfgdecp


// addressBlock: nbio_iohub_nb_PCIE0devindcfg6_devind_cfgdecp


// addressBlock: nbio_iohub_nb_NBIF1devindcfg0_devind_cfgdecp


// addressBlock: nbio_iohub_nb_NBIF1devindcfg1_devind_cfgdecp


// addressBlock: nbio_iohub_nb_intSBdevindcfg0_devind_cfgdecp


// addressBlock: nbio_iohub_nb_pciedummy0_pciedummy_cfgdec


// addressBlock: nbio_iohub_nb_pciedummy1_pciedummy_cfgdec


// addressBlock: nbio_iohub_iommu_indcfg_iommuind_cfgdec


// addressBlock: nbio_iohub_ioapic_indcfg_ioapicind_cfgdec


// addressBlock: nbio_iohub_nb_PCIE0rcbdg_indcfg0_pciercbdgind_cfgdec


// addressBlock: nbio_iohub_nb_PCIE0rcbdg_indcfg1_pciercbdgind_cfgdec


// addressBlock: nbio_iohub_nb_PCIE0rcbdg_indcfg2_pciercbdgind_cfgdec


// addressBlock: nbio_iohub_nb_PCIE0rcbdg_indcfg3_pciercbdgind_cfgdec


// addressBlock: nbio_iohub_nb_PCIE0rcbdg_indcfg4_pciercbdgind_cfgdec


// addressBlock: nbio_iohub_nb_PCIE0rcbdg_indcfg5_pciercbdgind_cfgdec


// addressBlock: nbio_iohub_nb_PCIE0rcbdg_indcfg6_pciercbdgind_cfgdec


// addressBlock: nbio_iohub_nb_NBIF1rcbdg_indcfg0_pciercbdgind_cfgdec


// addressBlock: nbio_iohub_nb_NBIF1rcbdg_indcfg1_pciercbdgind_cfgdec


// addressBlock: nbio_iohub_iommu_l2_iommul2cfg


// addressBlock: nbio_iohub_iommu_l2indx_l2indxcfg


// addressBlock: nbio_iohub_iommu_l2bshdw_l2bshdw


// addressBlock: nbio_iohub_iommu_l2bpsp_l2bpsp


// addressBlock: nbio_iohub_nb_ioapiccfg_ioapic_cfgdec


// addressBlock: nbio_iohub_nb_ioapicshdw_ioapic_shdwdec


// addressBlock: nbio_iohub_iommu_l1_PCIE0_iommul1cfg


// addressBlock: nbio_iohub_iommu_l1shdw_PCIE0_l1shdw


// addressBlock: nbio_iohub_iommu_l1psp_PCIE0_l1psp


// addressBlock: nbio_iohub_iommu_l1_IOAGR_iommul1cfg


// addressBlock: nbio_iohub_iommu_l1shdw_IOAGR_l1shdw


// addressBlock: nbio_iohub_iommu_l1psp_IOAGR_l1psp


// addressBlock: nbio_iohub_iommu_l2a_l2acfg


// addressBlock: nbio_iohub_iommu_l2ashdw_l2ashdw


// addressBlock: nbio_iohub_smmu_mmio_smmummiocfg


// addressBlock: nbio_iohub_nb_ioagrcfg_ioagr_cfgdec


// addressBlock: nbio_sst0_sst_core_sstcorecfg


// addressBlock: nbio_sst1_sst_core_sstcorecfg


// addressBlock: nbio_iohub_iommu_l2mmio_l2mmiocfg


// addressBlock: nbio_iohub_nb_nbcfg_nb_cfgdec


// addressBlock: nbio_iohub_iommu_l2_iommul2cfg


// addressBlock: nbio_iohub_nb_pciedummy0_pciedummy_cfgdec


// addressBlock: nbio_pcie0_bifplr0_cfgdecp


// addressBlock: nbio_pcie0_bifplr1_cfgdecp


// addressBlock: nbio_pcie0_bifplr2_cfgdecp


// addressBlock: nbio_pcie0_bifplr3_cfgdecp


// addressBlock: nbio_pcie0_bifplr4_cfgdecp


// addressBlock: nbio_pcie0_bifplr5_cfgdecp


// addressBlock: nbio_pcie0_bifplr6_cfgdecp


// addressBlock: nbio_iohub_nb_pciedummy1_pciedummy_cfgdec


// addressBlock: nbio_nbif0_bif_cfg_dev0_rc_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev1_rc_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf1_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf2_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf3_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf4_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf5_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf6_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf7_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev1_epf0_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev1_epf1_bifcfgdecp


// addressBlock: nbio_nbif0_bif_cfg_dev1_epf2_bifcfgdecp


// addressBlock: nbio_nbif0_bif_bx_pf_SYSPFVFDEC


// addressBlock: nbio_nbif0_bif_bx_pf_SYSDEC


// addressBlock: nbio_nbif0_syshub_mmreg_ind_syshubdec


// addressBlock: nbio_nbif0_rcc_strap_BIFDEC1


// addressBlock: nbio_nbif0_rcc_ep_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dwn_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dwnp_dev0_BIFDEC1


// addressBlock: nbio_nbif0_bif_bx_pf_BIFDEC1


// addressBlock: nbio_nbif0_bif_bx_pf_BIFPFVFDEC1


// addressBlock: nbio_nbif0_gdc_GDCDEC


// addressBlock: nbio_nbif0_bif_bx_pf_SYSPFVFDEC


// addressBlock: nbio_nbif0_bif_bx_pf_SYSDEC


// addressBlock: nbio_nbif0_syshub_mmreg_ind_syshubdec


// addressBlock: nbio_nbif0_rcc_strap_BIFDEC1


// addressBlock: nbio_nbif0_rcc_ep_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dwn_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dwnp_dev0_BIFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_BIFPFVFDEC1


// addressBlock: nbio_nbif0_rcc_dev0_BIFDEC1


// addressBlock: nbio_nbif0_bif_bx_pf_BIFDEC1


// addressBlock: nbio_nbif0_bif_bx_pf_BIFPFVFDEC1


// addressBlock: nbio_nbif0_gdc_GDCDEC


// addressBlock: nbio_nbif0_rcc_dev0_BIFDEC2


// addressBlock: syshub_mmreg_ind_syshubind

#endif
