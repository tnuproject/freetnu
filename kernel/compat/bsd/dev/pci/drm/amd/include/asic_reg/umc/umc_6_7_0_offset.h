/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/umc/umc_6_7_0_offset.h. */
/*
 * Copyright 2020 Advanced Micro Devices, Inc.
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
#ifndef _umc_6_7_0_OFFSET_HEADER



// addressBlock: umc_w_phy_umc0_mca_ip_umc0_mca_map
// base address: 0x50f00
#define regMCA_UMC_UMC0_MCUMC_STATUST0                                                                  0x03c2
#define regMCA_UMC_UMC0_MCUMC_STATUST0_BASE_IDX                                                         0
#define regMCA_UMC_UMC0_MCUMC_ADDRT0                                                                    0x03c4
#define regMCA_UMC_UMC0_MCUMC_ADDRT0_BASE_IDX                                                           0
#define regMCA_UMC_UMC0_MCUMC_MISC0T0                                                                   0x03c6
#define regMCA_UMC_UMC0_MCUMC_MISC0T0_BASE_IDX                                                          0
#define regMCA_UMC_UMC0_MCUMC_IPIDT0                                                                    0x03ca
#define regMCA_UMC_UMC0_MCUMC_IPIDT0_BASE_IDX                                                           0
#define regMCA_UMC_UMC0_MCUMC_SYNDT0                                                                    0x03cc
#define regMCA_UMC_UMC0_MCUMC_SYNDT0_BASE_IDX                                                           0


// addressBlock: umc_w_phy_umc0_umcch0_umcchdec
// base address: 0x50000
#define regUMCCH0_0_EccCtrl                                                                             0x0053
#define regUMCCH0_0_EccCtrl_BASE_IDX                                                                    0
#define regUMCCH0_0_EccErrCntSel                                                                        0x0328
#define regUMCCH0_0_EccErrCntSel_BASE_IDX                                                               0
#define regUMCCH0_0_EccErrCnt                                                                           0x0329
#define regUMCCH0_0_EccErrCnt_BASE_IDX                                                                  0


// addressBlock: umc_w_phy_umc0_umcch1_umcchdec
// base address: 0x51000


// addressBlock: umc_w_phy_umc0_umcch2_umcchdec
// base address: 0x52000


// addressBlock: umc_w_phy_umc0_umcch3_umcchdec
// base address: 0x53000


// addressBlock: umc_w_phy_umc0_umcch4_umcchdec
// base address: 0x150000


// addressBlock: umc_w_phy_umc0_umcch5_umcchdec
// base address: 0x151000


// addressBlock: umc_w_phy_umc0_umcch6_umcchdec
// base address: 0x152000


// addressBlock: umc_w_phy_umc0_umcch7_umcchdec
// base address: 0x153000


// addressBlock: umc_w_phy_umc1_umcch0_umcchdec
// base address: 0x250000


// addressBlock: umc_w_phy_umc1_umcch1_umcchdec
// base address: 0x251000


// addressBlock: umc_w_phy_umc1_umcch2_umcchdec
// base address: 0x252000


// addressBlock: umc_w_phy_umc1_umcch3_umcchdec
// base address: 0x253000


// addressBlock: umc_w_phy_umc1_umcch4_umcchdec
// base address: 0x350000


// addressBlock: umc_w_phy_umc1_umcch5_umcchdec
// base address: 0x351000


// addressBlock: umc_w_phy_umc1_umcch6_umcchdec
// base address: 0x352000


// addressBlock: umc_w_phy_umc1_umcch7_umcchdec
// base address: 0x353000


// addressBlock: umc_w_phy_umc2_umcch0_umcchdec
// base address: 0x450000


// addressBlock: umc_w_phy_umc2_umcch1_umcchdec
// base address: 0x451000


// addressBlock: umc_w_phy_umc2_umcch2_umcchdec
// base address: 0x452000


// addressBlock: umc_w_phy_umc2_umcch3_umcchdec
// base address: 0x453000


// addressBlock: umc_w_phy_umc2_umcch4_umcchdec
// base address: 0x550000


// addressBlock: umc_w_phy_umc2_umcch5_umcchdec
// base address: 0x551000


// addressBlock: umc_w_phy_umc2_umcch6_umcchdec
// base address: 0x552000


// addressBlock: umc_w_phy_umc2_umcch7_umcchdec
// base address: 0x553000


// addressBlock: umc_w_phy_umc3_umcch0_umcchdec
// base address: 0x650000


// addressBlock: umc_w_phy_umc3_umcch1_umcchdec
// base address: 0x651000


// addressBlock: umc_w_phy_umc3_umcch2_umcchdec
// base address: 0x652000


// addressBlock: umc_w_phy_umc3_umcch3_umcchdec
// base address: 0x653000


// addressBlock: umc_w_phy_umc3_umcch4_umcchdec
// base address: 0x750000


// addressBlock: umc_w_phy_umc3_umcch5_umcchdec
// base address: 0x751000


// addressBlock: umc_w_phy_umc3_umcch6_umcchdec
// base address: 0x752000


// addressBlock: umc_w_phy_umc3_umcch7_umcchdec
// base address: 0x753000


#endif
