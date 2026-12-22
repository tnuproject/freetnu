/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/nbio/nbio_7_11_0_offset.h. */
/*
 * Copyright 2023 Advanced Micro Devices, Inc.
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
#ifndef _nbio_7_11_0_OFFSET_HEADER



// addressBlock: nbio_iohub_nb_nbcfg_nb_cfgdec
// base address: 0x0


// addressBlock: nbio_iohub_iommu_l2_iommul2cfg
// base address: 0x0


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_bifcfgdecp
// base address: 0x0


// addressBlock: nbio_iohub_nb_nbcfg_nb_cfgdec
// base address: 0x13b00000


// addressBlock: nbio_iohub_nb_fastreg_fastreg_cfgdec
// base address: 0x13b07000


// addressBlock: nbio_iohub_nb_misc_misc_cfgdec
// base address: 0x13b10000


// addressBlock: nbio_iohub_nb_rascfg_ras_cfgdec
// base address: 0x13b20000


// addressBlock: nbio_iohub_nb_psprascfg_pspras_cfgdec
// base address: 0x13b23000


// addressBlock: nbio_iohub_nb_intSBdevindcfg0_devind_cfgdecp
// base address: 0x13b3c000


// addressBlock: nbio_iohub_nb_PCIE0rcbdg_indcfg0_pciercbdgind_cfgdec
// base address: 0x13b7d600


// addressBlock: nbio_iohub_nb_PCIE0rcbdg_indcfg1_pciercbdgind_cfgdec
// base address: 0x13b7d700


// addressBlock: nbio_iohub_nb_PCIE0rcbdg_indcfg2_pciercbdgind_cfgdec
// base address: 0x13b7d800


// addressBlock: nbio_iohub_iommu_l2a_l2acfg
// base address: 0x15700000


// addressBlock: nbio_iohub_nb_ioapiccfg_ioapic_cfgdec
// base address: 0x14300000


// addressBlock: nbio_pcie0_pciedir
// base address: 0x11180000
#define regBIF_BIF256_CI256_RC3X4_USB4_CPM_CONTROL                                                      0x420118
#define regBIF_BIF256_CI256_RC3X4_USB4_CPM_CONTROL_BASE_IDX                                             5
#define regBIF_BIF256_CI256_RC3X4_USB4_PCIE_CNTL2                                                       0x42001c
#define regBIF_BIF256_CI256_RC3X4_USB4_PCIE_CNTL2_BASE_IDX                                              5
#define regBIF_BIF256_CI256_RC3X4_USB4_PCIE_TX_POWER_CTRL_1                                             0x420187
#define regBIF_BIF256_CI256_RC3X4_USB4_PCIE_TX_POWER_CTRL_1_BASE_IDX                                    5
#define regBIF_BIF256_CI256_RC3X4_USB4_PCIE_MST_CTRL_3                                                  0x4201c6
#define regBIF_BIF256_CI256_RC3X4_USB4_PCIE_MST_CTRL_3_BASE_IDX                                         5


// addressBlock: nbio_nbif0_bif_cfg_dev0_rc_bifcfgdecp
// base address: 0x10100000


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf0_bifcfgdecp
// base address: 0x10140000


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf1_bifcfgdecp
// base address: 0x10141000


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf2_bifcfgdecp
// base address: 0x10142000


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf3_bifcfgdecp
// base address: 0x10143000


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf4_bifcfgdecp
// base address: 0x10144000


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf5_bifcfgdecp
// base address: 0x10145000


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf6_bifcfgdecp
// base address: 0x10146000


// addressBlock: nbio_nbif0_bif_cfg_dev0_epf7_bifcfgdecp
// base address: 0x10147000


// addressBlock: nbio_nbif0_bif_cfg_dev1_rc_bifcfgdecp
// base address: 0x10101000


// addressBlock: nbio_nbif0_bif_cfg_dev1_epf0_bifcfgdecp
// base address: 0x10148000


// addressBlock: nbio_nbif0_bif_cfg_dev1_epf1_bifcfgdecp
// base address: 0x10149000


// addressBlock: nbio_nbif0_bif_cfg_dev2_rc_bifcfgdecp
// base address: 0x10102000


// addressBlock: nbio_nbif0_bif_cfg_dev2_epf0_bifcfgdecp
// base address: 0x10150000


// addressBlock: nbio_nbif0_bif_cfg_dev2_epf1_bifcfgdecp
// base address: 0x10151000


// addressBlock: nbio_nbif0_bif_cfg_dev2_epf2_bifcfgdecp
// base address: 0x10152000


// addressBlock: nbio_nbif0_bif_cfg_dev2_epf3_bifcfgdecp
// base address: 0x10153000


// addressBlock: nbio_nbif0_bif_cfg_dev2_epf4_bifcfgdecp
// base address: 0x10154000


// addressBlock: nbio_nbif0_bif_cfg_dev2_epf5_bifcfgdecp
// base address: 0x10155000


// addressBlock: nbio_nbif0_bif_cfg_dev2_epf6_bifcfgdecp
// base address: 0x10156000


// addressBlock: nbio_nbif0_rcc_ep_dev0_RCCPORTDEC
// base address: 0x10131000
#define regRCC_EP_DEV0_0_EP_PCIE_TX_LTR_CNTL                                                            0xc454
#define regRCC_EP_DEV0_0_EP_PCIE_TX_LTR_CNTL_BASE_IDX                                                   5


// addressBlock: nbio_nbif0_rcc_dwn_dev0_RCCPORTDEC
// base address: 0x10131000


// addressBlock: nbio_nbif0_rcc_dwnp_dev0_RCCPORTDEC
// base address: 0x10131000


// addressBlock: nbio_nbif0_rcc_ep_dev1_RCCPORTDEC
// base address: 0x10131200


// addressBlock: nbio_nbif0_rcc_dwn_dev1_RCCPORTDEC
// base address: 0x10131200


// addressBlock: nbio_nbif0_rcc_dwnp_dev1_RCCPORTDEC
// base address: 0x10131200


// addressBlock: nbio_nbif0_rcc_ep_dev2_RCCPORTDEC
// base address: 0x10131400


// addressBlock: nbio_nbif0_rcc_dwn_dev2_RCCPORTDEC
// base address: 0x10131400


// addressBlock: nbio_nbif0_rcc_dwnp_dev2_RCCPORTDEC
// base address: 0x10131400


// addressBlock: nbio_nbif0_rcc_strap_rcc_strap_internal
// base address: 0x10100000
#define regRCC_STRAP0_RCC_DEV0_EPF0_STRAP0                                                              0xd000
#define regRCC_STRAP0_RCC_DEV0_EPF0_STRAP0_BASE_IDX                                                     5
#define regRCC_DEV0_EPF5_STRAP4                                                                         0xd284
#define regRCC_DEV0_EPF5_STRAP4_BASE_IDX                                                                5


// addressBlock: nbio_nbif0_bif_rst_bif_rst_regblk
// base address: 0x10100000


// addressBlock: nbio_nbif0_bif_misc_bif_misc_regblk
// base address: 0x10100000


// addressBlock: nbio_nbif0_nbif_sion_SIONDEC
// base address: 0x10100000


// addressBlock: nbio_nbif0_bif_ras_bif_ras_regblk
// base address: 0x10100000


// addressBlock: nbio_nbif0_rcc_dwn_dev0_BIFDEC1
// base address: 0x10120000


// addressBlock: nbio_nbif0_rcc_dwnp_dev0_BIFDEC1
// base address: 0x10120000


// addressBlock: nbio_nbif0_rcc_ep_dev0_BIFDEC1
// base address: 0x10120000


// addressBlock: nbio_nbif0_bif_bx_SYSDEC
// base address: 0x10120000
#define regBIF_BX0_PCIE_INDEX2                                                                          0x800e
#define regBIF_BX0_PCIE_INDEX2_BASE_IDX                                                                 0
#define regBIF_BX0_PCIE_DATA2                                                                           0x800f
#define regBIF_BX0_PCIE_DATA2_BASE_IDX                                                                  0
#define regBIF_BX0_BIOS_SCRATCH_2                                                                       0x804e
#define regBIF_BX0_BIOS_SCRATCH_2_BASE_IDX                                                              5
#define regBIF_BX0_BIOS_SCRATCH_3                                                                       0x804f
#define regBIF_BX0_BIOS_SCRATCH_3_BASE_IDX                                                              5
#define regBIF_BX0_BIOS_SCRATCH_6                                                                       0x8052
#define regBIF_BX0_BIOS_SCRATCH_6_BASE_IDX                                                              5


// addressBlock: nbio_nbif0_bif_bx_pf_SYSPFVFDEC
// base address: 0x10120000
#define regBIF_BX_PF0_RSMU_INDEX                                                                        0x8014
#define regBIF_BX_PF0_RSMU_INDEX_BASE_IDX                                                               5
#define regBIF_BX_PF0_RSMU_DATA                                                                         0x8015
#define regBIF_BX_PF0_RSMU_DATA_BASE_IDX                                                                5


// addressBlock: nbio_nbif0_bif_bx_BIFDEC1
// base address: 0x10120000
#define regBIF_BX0_INTERRUPT_CNTL                                                                       0x8e11
#define regBIF_BX0_INTERRUPT_CNTL_BASE_IDX                                                              5
#define regBIF_BX0_INTERRUPT_CNTL2                                                                      0x8e12
#define regBIF_BX0_INTERRUPT_CNTL2_BASE_IDX                                                             5
#define regBIF_BX0_BIF_DOORBELL_INT_CNTL                                                                0x8e1e
#define regBIF_BX0_BIF_DOORBELL_INT_CNTL_BASE_IDX                                                       5
#define regBIF_BX0_BIF_FB_EN                                                                            0x8e20
#define regBIF_BX0_BIF_FB_EN_BASE_IDX                                                                   5
#define regBIF_BX0_BACO_CNTL                                                                            0x8e2b
#define regBIF_BX0_BACO_CNTL_BASE_IDX                                                                   5
#define regBIF_BX0_REMAP_HDP_MEM_FLUSH_CNTL                                                             0x8e4d
#define regBIF_BX0_REMAP_HDP_MEM_FLUSH_CNTL_BASE_IDX                                                    5
#define regBIF_BX0_REMAP_HDP_REG_FLUSH_CNTL                                                             0x8e4e
#define regBIF_BX0_REMAP_HDP_REG_FLUSH_CNTL_BASE_IDX                                                    5


// addressBlock: nbio_nbif0_bif_bx_pf_BIFPFVFDEC1
// base address: 0x10120000
#define regBIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_BASE_HIGH                                              0x8e13
#define regBIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_BASE_HIGH_BASE_IDX                                     5
#define regBIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_BASE_LOW                                               0x8e14
#define regBIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_BASE_LOW_BASE_IDX                                      5
#define regBIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL                                                   0x8e15
#define regBIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL_BASE_IDX                                          5
#define regBIF_BX_PF0_HDP_MEM_COHERENCY_FLUSH_CNTL                                                      0x8e17
#define regBIF_BX_PF0_HDP_MEM_COHERENCY_FLUSH_CNTL_BASE_IDX                                             5
#define regBIF_BX_PF0_GPU_HDP_FLUSH_REQ                                                                 0x8e26
#define regBIF_BX_PF0_GPU_HDP_FLUSH_REQ_BASE_IDX                                                        5
#define regBIF_BX_PF0_GPU_HDP_FLUSH_DONE                                                                0x8e27
#define regBIF_BX_PF0_GPU_HDP_FLUSH_DONE_BASE_IDX                                                       5


// addressBlock: nbio_nbif0_bif_bx_SYSDEC:1
// base address: 0x0
#define regBIF_BX1_PCIE_INDEX2                                                                          0x000e
#define regBIF_BX1_PCIE_INDEX2_BASE_IDX                                                                 0
#define regBIF_BX1_PCIE_DATA2                                                                           0x000f
#define regBIF_BX1_PCIE_DATA2_BASE_IDX                                                                  0
#define regBIF_BX1_BIOS_SCRATCH_2                                                                       0x003a
#define regBIF_BX1_BIOS_SCRATCH_2_BASE_IDX                                                              1
#define regBIF_BX1_BIOS_SCRATCH_3                                                                       0x003b
#define regBIF_BX1_BIOS_SCRATCH_3_BASE_IDX                                                              1
#define regBIF_BX1_BIOS_SCRATCH_6                                                                       0x003e
#define regBIF_BX1_BIOS_SCRATCH_6_BASE_IDX                                                              1


// addressBlock: nbio_nbif0_rcc_dwn_dev0_BIFDEC1:1
// base address: 0x0


// addressBlock: nbio_nbif0_rcc_dwnp_dev0_BIFDEC1:1
// base address: 0x0


// addressBlock: nbio_nbif0_rcc_ep_dev0_BIFDEC1:1
// base address: 0x0


// addressBlock: nbio_nbif0_bif_bx_pf_SYSPFVFDEC:1
// base address: 0x0
#define regBIF_BX_PF1_RSMU_INDEX                                                                        0x0000
#define regBIF_BX_PF1_RSMU_INDEX_BASE_IDX                                                               1
#define regBIF_BX_PF1_RSMU_DATA                                                                         0x0001
#define regBIF_BX_PF1_RSMU_DATA_BASE_IDX                                                                1

// addressBlock: nbio_nbif0_bif_bx_BIFDEC1:1
// base address: 0x0
#define regBIF_BX1_INTERRUPT_CNTL                                                                       0x00f1
#define regBIF_BX1_INTERRUPT_CNTL_BASE_IDX                                                              2
#define regBIF_BX1_INTERRUPT_CNTL2                                                                      0x00f2
#define regBIF_BX1_INTERRUPT_CNTL2_BASE_IDX                                                             2
#define regBIF_BX1_BIF_FB_EN                                                                            0x0100
#define regBIF_BX1_BIF_FB_EN_BASE_IDX                                                                   2


// addressBlock: nbio_nbif0_rcc_strap_BIFDEC1
// base address: 0x0
#define regRCC_STRAP1_RCC_DEV0_EPF0_STRAP0                                                              0x0015
#define regRCC_STRAP1_RCC_DEV0_EPF0_STRAP0_BASE_IDX                                                     2


// addressBlock: nbio_nbif0_bif_bx_pf_BIFPFVFDEC1:1
// base address: 0x0
#define regBIF_BX_PF1_DOORBELL_SELFRING_GPA_APER_BASE_HIGH                                              0x00f3
#define regBIF_BX_PF1_DOORBELL_SELFRING_GPA_APER_BASE_HIGH_BASE_IDX                                     2
#define regBIF_BX_PF1_DOORBELL_SELFRING_GPA_APER_BASE_LOW                                               0x00f4
#define regBIF_BX_PF1_DOORBELL_SELFRING_GPA_APER_BASE_LOW_BASE_IDX                                      2
#define regBIF_BX_PF1_DOORBELL_SELFRING_GPA_APER_CNTL                                                   0x00f5
#define regBIF_BX_PF1_DOORBELL_SELFRING_GPA_APER_CNTL_BASE_IDX                                          2
#define regBIF_BX_PF1_HDP_MEM_COHERENCY_FLUSH_CNTL                                                      0x00f7
#define regBIF_BX_PF1_HDP_MEM_COHERENCY_FLUSH_CNTL_BASE_IDX                                             2
#define regBIF_BX_PF1_GPU_HDP_FLUSH_REQ                                                                 0x0106
#define regBIF_BX_PF1_GPU_HDP_FLUSH_REQ_BASE_IDX                                                        2
#define regBIF_BX_PF1_GPU_HDP_FLUSH_DONE                                                                0x0107
#define regBIF_BX_PF1_GPU_HDP_FLUSH_DONE_BASE_IDX                                                       2


// addressBlock: nbio_nbif0_rcc_dev0_epf0_BIFPFVFDEC1
// base address: 0x0
#define regRCC_DEV0_EPF0_0_RCC_DOORBELL_APER_EN                                                         0x00c0
#define regRCC_DEV0_EPF0_0_RCC_DOORBELL_APER_EN_BASE_IDX                                                2
#define regRCC_DEV0_EPF0_0_RCC_CONFIG_MEMSIZE                                                           0x00c3
#define regRCC_DEV0_EPF0_0_RCC_CONFIG_MEMSIZE_BASE_IDX                                                  2


// addressBlock: nbio_nbif0_rcc_strap_BIFDEC1:1
// base address: 0x10120000


// addressBlock: nbio_nbif0_gdc_GDCDEC
// base address: 0x1400000
#define regGDC0_BIF_SDMA0_DOORBELL_RANGE                                                                0x4f0af0
#define regGDC0_BIF_SDMA0_DOORBELL_RANGE_BASE_IDX                                                       3
#define regGDC0_BIF_IH_DOORBELL_RANGE                                                                   0x4f0af2
#define regGDC0_BIF_IH_DOORBELL_RANGE_BASE_IDX                                                          3
#define regGDC0_BIF_VCN0_DOORBELL_RANGE                                                                 0x4f0af3
#define regGDC0_BIF_VCN0_DOORBELL_RANGE_BASE_IDX                                                        3
#define regGDC0_BIF_VPE1_DOORBELL_RANGE                                                                 0x4f0af4
#define regGDC0_BIF_VPE1_DOORBELL_RANGE_BASE_IDX                                                        3
#define regGDC0_BIF_VCN1_DOORBELL_RANGE                                                                 0x4f0af8
#define regGDC0_BIF_VCN1_DOORBELL_RANGE_BASE_IDX                                                        3
#define regGDC0_BIF_CSDMA_DOORBELL_RANGE                                                                0x4f0afb
#define regGDC0_BIF_CSDMA_DOORBELL_RANGE_BASE_IDX                                                       3
#define regGDC0_BIF_VPE_DOORBELL_RANGE                                                                  0x4f0afc
#define regGDC0_BIF_VPE_DOORBELL_RANGE_BASE_IDX                                                         3


// addressBlock: nbio_nbif0_gdc_GDC_LINEAR_REGION
// base address: 0x1400000


// addressBlock: nbio_nbif0_bif_bx_SYSDEC
// base address: 0xd0000000
#define regBIF_BX2_BIOS_SCRATCH_2                                                                       0x2ffc004e
#define regBIF_BX2_BIOS_SCRATCH_2_BASE_IDX                                                              5
#define regBIF_BX2_BIOS_SCRATCH_3                                                                       0x2ffc004f
#define regBIF_BX2_BIOS_SCRATCH_3_BASE_IDX                                                              5
#define regBIF_BX2_BIOS_SCRATCH_6                                                                       0x2ffc0052
#define regBIF_BX2_BIOS_SCRATCH_6_BASE_IDX                                                              5


// addressBlock: nbio_nbif0_rcc_dwn_dev0_BIFDEC1
// base address: 0xd0000000


// addressBlock: nbio_nbif0_rcc_dwnp_dev0_BIFDEC1
// base address: 0xd0000000


// addressBlock: nbio_nbif0_rcc_ep_dev0_BIFDEC1
// base address: 0xd0000000


// addressBlock: nbio_nbif0_bif_bx_pf_SYSPFVFDEC
// base address: 0xd0000000


// addressBlock: nbio_nbif0_bif_bx_BIFDEC1
// base address: 0xd0000000


// addressBlock: nbio_nbif0_rcc_strap_BIFDEC1
// base address: 0xd0000000


// addressBlock: nbio_nbif0_bif_bx_pf_BIFPFVFDEC1
// base address: 0xd0000000


// addressBlock: nbio_nbif0_rcc_dev0_epf0_BIFPFVFDEC1[13440..14975]
// base address: 0xd0003480


// addressBlock: nbio_nbif0_gdc_GDCDEC
// base address: 0xd0000000


#endif
