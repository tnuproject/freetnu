/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/umc/umc_6_7_0_sh_mask.h. */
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
#ifndef _umc_6_7_0_SH_MASK_HEADER


// addressBlock: umc_w_phy_umc0_mca_ip_umc0_mca_map
//MCA_UMC_UMC0_MCUMC_STATUST0
#define MCA_UMC_UMC0_MCUMC_STATUST0__ErrorCodeExt__SHIFT                                                      0x10
#define MCA_UMC_UMC0_MCUMC_STATUST0__AddrLsb__SHIFT                                                           0x18
#define MCA_UMC_UMC0_MCUMC_STATUST0__Poison__SHIFT                                                            0x2b
#define MCA_UMC_UMC0_MCUMC_STATUST0__Deferred__SHIFT                                                          0x2c
#define MCA_UMC_UMC0_MCUMC_STATUST0__UECC__SHIFT                                                              0x2d
#define MCA_UMC_UMC0_MCUMC_STATUST0__CECC__SHIFT                                                              0x2e
#define MCA_UMC_UMC0_MCUMC_STATUST0__TCC__SHIFT                                                               0x37
#define MCA_UMC_UMC0_MCUMC_STATUST0__PCC__SHIFT                                                               0x39
#define MCA_UMC_UMC0_MCUMC_STATUST0__AddrV__SHIFT                                                             0x3a
#define MCA_UMC_UMC0_MCUMC_STATUST0__UC__SHIFT                                                                0x3d
#define MCA_UMC_UMC0_MCUMC_STATUST0__Val__SHIFT                                                               0x3f
#define MCA_UMC_UMC0_MCUMC_STATUST0__ErrorCodeExt_MASK                                                        0x00000000003F0000L
#define MCA_UMC_UMC0_MCUMC_STATUST0__AddrLsb_MASK                                                             0x000000003F000000L
#define MCA_UMC_UMC0_MCUMC_STATUST0__Poison_MASK                                                              0x0000080000000000L
#define MCA_UMC_UMC0_MCUMC_STATUST0__Deferred_MASK                                                            0x0000100000000000L
#define MCA_UMC_UMC0_MCUMC_STATUST0__UECC_MASK                                                                0x0000200000000000L
#define MCA_UMC_UMC0_MCUMC_STATUST0__CECC_MASK                                                                0x0000400000000000L
#define MCA_UMC_UMC0_MCUMC_STATUST0__TCC_MASK                                                                 0x0080000000000000L
#define MCA_UMC_UMC0_MCUMC_STATUST0__PCC_MASK                                                                 0x0200000000000000L
#define MCA_UMC_UMC0_MCUMC_STATUST0__AddrV_MASK                                                               0x0400000000000000L
#define MCA_UMC_UMC0_MCUMC_STATUST0__UC_MASK                                                                  0x2000000000000000L
#define MCA_UMC_UMC0_MCUMC_STATUST0__Val_MASK                                                                 0x8000000000000000L
//MCA_UMC_UMC0_MCUMC_ADDRT0
#define MCA_UMC_UMC0_MCUMC_ADDRT0__ErrorAddr__SHIFT                                                           0x0
#define MCA_UMC_UMC0_MCUMC_ADDRT0__ErrorAddr_MASK                                                             0x00FFFFFFFFFFFFFFL


// addressBlock: umc_w_phy_umc0_umcch0_umcchdec
//UMCCH0_0_BaseAddrCS0
//UMCCH0_0_AddrMaskCS01
//UMCCH0_0_AddrSelCS01
//UMCCH0_0_AddrHashBank0
//UMCCH0_0_AddrHashBank1
//UMCCH0_0_AddrHashBank2
//UMCCH0_0_AddrHashBank3
//UMCCH0_0_AddrHashBank4
//UMCCH0_0_AddrHashBank5
//UMCCH0_0_UMC_CONFIG
//UMCCH0_0_EccCtrl
#define UMCCH0_0_EccCtrl__UCFatalEn__SHIFT                                                                    0x8
#define UMCCH0_0_EccCtrl__UCFatalEn_MASK                                                                      0x00000100L
//UMCCH0_0_UmcLocalCap
//UMCCH0_0_EccErrCntSel
#define UMCCH0_0_EccErrCntSel__EccErrCntCsSel__SHIFT                                                          0x0
#define UMCCH0_0_EccErrCntSel__EccErrInt__SHIFT                                                               0xc
#define UMCCH0_0_EccErrCntSel__EccErrCntCsSel_MASK                                                            0x0000000FL
#define UMCCH0_0_EccErrCntSel__EccErrInt_MASK                                                                 0x00003000L
//UMCCH0_0_EccErrCnt
#define UMCCH0_0_EccErrCnt__EccErrCnt__SHIFT                                                                  0x0
#define UMCCH0_0_EccErrCnt__EccErrCnt_MASK                                                                    0x0000FFFFL
//UMCCH0_0_PerfMonCtlClk
//UMCCH0_0_PerfMonCtrClk_Lo
//UMCCH0_0_PerfMonCtrClk_Hi
//UMCCH0_0_PerfMonCtl1
//UMCCH0_0_PerfMonCtr1_Lo
//UMCCH0_0_PerfMonCtr1_Hi
//UMCCH0_0_PerfMonCtl2
//UMCCH0_0_PerfMonCtr2_Lo
//UMCCH0_0_PerfMonCtr2_Hi
//UMCCH0_0_PerfMonCtl3
//UMCCH0_0_PerfMonCtr3_Lo
//UMCCH0_0_PerfMonCtr3_Hi
//UMCCH0_0_PerfMonCtl4
//UMCCH0_0_PerfMonCtr4_Lo
//UMCCH0_0_PerfMonCtr4_Hi
//UMCCH0_0_PerfMonCtl5
//UMCCH0_0_PerfMonCtr5_Lo
//UMCCH0_0_PerfMonCtr5_Hi
//UMCCH0_0_PerfMonCtl6
//UMCCH0_0_PerfMonCtr6_Lo
//UMCCH0_0_PerfMonCtr6_Hi
//UMCCH0_0_PerfMonCtl7
//UMCCH0_0_PerfMonCtr7_Lo
//UMCCH0_0_PerfMonCtr7_Hi
//UMCCH0_0_PerfMonCtl8
//UMCCH0_0_PerfMonCtr8_Lo
//UMCCH0_0_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc0_umcch1_umcchdec
//UMCCH1_0_BaseAddrCS0
//UMCCH1_0_AddrMaskCS01
//UMCCH1_0_AddrSelCS01
//UMCCH1_0_AddrHashBank0
//UMCCH1_0_AddrHashBank1
//UMCCH1_0_AddrHashBank2
//UMCCH1_0_AddrHashBank3
//UMCCH1_0_AddrHashBank4
//UMCCH1_0_AddrHashBank5
//UMCCH1_0_UMC_CONFIG
//UMCCH1_0_EccCtrl
//UMCCH1_0_UmcLocalCap
//UMCCH1_0_EccErrCntSel
//UMCCH1_0_EccErrCnt
//UMCCH1_0_PerfMonCtlClk
//UMCCH1_0_PerfMonCtrClk_Lo
//UMCCH1_0_PerfMonCtrClk_Hi
//UMCCH1_0_PerfMonCtl1
//UMCCH1_0_PerfMonCtr1_Lo
//UMCCH1_0_PerfMonCtr1_Hi
//UMCCH1_0_PerfMonCtl2
//UMCCH1_0_PerfMonCtr2_Lo
//UMCCH1_0_PerfMonCtr2_Hi
//UMCCH1_0_PerfMonCtl3
//UMCCH1_0_PerfMonCtr3_Lo
//UMCCH1_0_PerfMonCtr3_Hi
//UMCCH1_0_PerfMonCtl4
//UMCCH1_0_PerfMonCtr4_Lo
//UMCCH1_0_PerfMonCtr4_Hi
//UMCCH1_0_PerfMonCtl5
//UMCCH1_0_PerfMonCtr5_Lo
//UMCCH1_0_PerfMonCtr5_Hi
//UMCCH1_0_PerfMonCtl6
//UMCCH1_0_PerfMonCtr6_Lo
//UMCCH1_0_PerfMonCtr6_Hi
//UMCCH1_0_PerfMonCtl7
//UMCCH1_0_PerfMonCtr7_Lo
//UMCCH1_0_PerfMonCtr7_Hi
//UMCCH1_0_PerfMonCtl8
//UMCCH1_0_PerfMonCtr8_Lo
//UMCCH1_0_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc0_umcch2_umcchdec
//UMCCH2_0_BaseAddrCS0
//UMCCH2_0_AddrMaskCS01
//UMCCH2_0_AddrSelCS01
//UMCCH2_0_AddrHashBank0
//UMCCH2_0_AddrHashBank1
//UMCCH2_0_AddrHashBank2
//UMCCH2_0_AddrHashBank3
//UMCCH2_0_AddrHashBank4
//UMCCH2_0_AddrHashBank5
//UMCCH2_0_UMC_CONFIG
//UMCCH2_0_EccCtrl
//UMCCH2_0_UmcLocalCap
//UMCCH2_0_EccErrCntSel
//UMCCH2_0_EccErrCnt
//UMCCH2_0_PerfMonCtlClk
//UMCCH2_0_PerfMonCtrClk_Lo
//UMCCH2_0_PerfMonCtrClk_Hi
//UMCCH2_0_PerfMonCtl1
//UMCCH2_0_PerfMonCtr1_Lo
//UMCCH2_0_PerfMonCtr1_Hi
//UMCCH2_0_PerfMonCtl2
//UMCCH2_0_PerfMonCtr2_Lo
//UMCCH2_0_PerfMonCtr2_Hi
//UMCCH2_0_PerfMonCtl3
//UMCCH2_0_PerfMonCtr3_Lo
//UMCCH2_0_PerfMonCtr3_Hi
//UMCCH2_0_PerfMonCtl4
//UMCCH2_0_PerfMonCtr4_Lo
//UMCCH2_0_PerfMonCtr4_Hi
//UMCCH2_0_PerfMonCtl5
//UMCCH2_0_PerfMonCtr5_Lo
//UMCCH2_0_PerfMonCtr5_Hi
//UMCCH2_0_PerfMonCtl6
//UMCCH2_0_PerfMonCtr6_Lo
//UMCCH2_0_PerfMonCtr6_Hi
//UMCCH2_0_PerfMonCtl7
//UMCCH2_0_PerfMonCtr7_Lo
//UMCCH2_0_PerfMonCtr7_Hi
//UMCCH2_0_PerfMonCtl8
//UMCCH2_0_PerfMonCtr8_Lo
//UMCCH2_0_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc0_umcch3_umcchdec
//UMCCH3_0_BaseAddrCS0
//UMCCH3_0_AddrMaskCS01
//UMCCH3_0_AddrSelCS01
//UMCCH3_0_AddrHashBank0
//UMCCH3_0_AddrHashBank1
//UMCCH3_0_AddrHashBank2
//UMCCH3_0_AddrHashBank3
//UMCCH3_0_AddrHashBank4
//UMCCH3_0_AddrHashBank5
//UMCCH3_0_UMC_CONFIG
//UMCCH3_0_EccCtrl
//UMCCH3_0_UmcLocalCap
//UMCCH3_0_EccErrCntSel
//UMCCH3_0_EccErrCnt
//UMCCH3_0_PerfMonCtlClk
//UMCCH3_0_PerfMonCtrClk_Lo
//UMCCH3_0_PerfMonCtrClk_Hi
//UMCCH3_0_PerfMonCtl1
//UMCCH3_0_PerfMonCtr1_Lo
//UMCCH3_0_PerfMonCtr1_Hi
//UMCCH3_0_PerfMonCtl2
//UMCCH3_0_PerfMonCtr2_Lo
//UMCCH3_0_PerfMonCtr2_Hi
//UMCCH3_0_PerfMonCtl3
//UMCCH3_0_PerfMonCtr3_Lo
//UMCCH3_0_PerfMonCtr3_Hi
//UMCCH3_0_PerfMonCtl4
//UMCCH3_0_PerfMonCtr4_Lo
//UMCCH3_0_PerfMonCtr4_Hi
//UMCCH3_0_PerfMonCtl5
//UMCCH3_0_PerfMonCtr5_Lo
//UMCCH3_0_PerfMonCtr5_Hi
//UMCCH3_0_PerfMonCtl6
//UMCCH3_0_PerfMonCtr6_Lo
//UMCCH3_0_PerfMonCtr6_Hi
//UMCCH3_0_PerfMonCtl7
//UMCCH3_0_PerfMonCtr7_Lo
//UMCCH3_0_PerfMonCtr7_Hi
//UMCCH3_0_PerfMonCtl8
//UMCCH3_0_PerfMonCtr8_Lo
//UMCCH3_0_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc0_umcch4_umcchdec
//UMCCH4_0_BaseAddrCS0
//UMCCH4_0_AddrMaskCS01
//UMCCH4_0_AddrSelCS01
//UMCCH4_0_AddrHashBank0
//UMCCH4_0_AddrHashBank1
//UMCCH4_0_AddrHashBank2
//UMCCH4_0_AddrHashBank3
//UMCCH4_0_AddrHashBank4
//UMCCH4_0_AddrHashBank5
//UMCCH4_0_EccErrCntSel
//UMCCH4_0_EccErrCnt
//UMCCH4_0_PerfMonCtlClk
//UMCCH4_0_PerfMonCtrClk_Lo
//UMCCH4_0_PerfMonCtrClk_Hi
//UMCCH4_0_PerfMonCtl1
//UMCCH4_0_PerfMonCtr1_Lo
//UMCCH4_0_PerfMonCtr1_Hi
//UMCCH4_0_PerfMonCtl2
//UMCCH4_0_PerfMonCtr2_Lo
//UMCCH4_0_PerfMonCtr2_Hi
//UMCCH4_0_PerfMonCtl3
//UMCCH4_0_PerfMonCtr3_Lo
//UMCCH4_0_PerfMonCtr3_Hi
//UMCCH4_0_PerfMonCtl4
//UMCCH4_0_PerfMonCtr4_Lo
//UMCCH4_0_PerfMonCtr4_Hi
//UMCCH4_0_PerfMonCtl5
//UMCCH4_0_PerfMonCtr5_Lo
//UMCCH4_0_PerfMonCtr5_Hi
//UMCCH4_0_PerfMonCtl6
//UMCCH4_0_PerfMonCtr6_Lo
//UMCCH4_0_PerfMonCtr6_Hi
//UMCCH4_0_PerfMonCtl7
//UMCCH4_0_PerfMonCtr7_Lo
//UMCCH4_0_PerfMonCtr7_Hi
//UMCCH4_0_PerfMonCtl8
//UMCCH4_0_PerfMonCtr8_Lo
//UMCCH4_0_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc0_umcch5_umcchdec
//UMCCH5_0_BaseAddrCS0
//UMCCH5_0_AddrMaskCS01
//UMCCH5_0_AddrSelCS01
//UMCCH5_0_AddrHashBank0
//UMCCH5_0_AddrHashBank1
//UMCCH5_0_AddrHashBank2
//UMCCH5_0_AddrHashBank3
//UMCCH5_0_AddrHashBank4
//UMCCH5_0_AddrHashBank5
//UMCCH5_0_EccErrCntSel
//UMCCH5_0_EccErrCnt
//UMCCH5_0_PerfMonCtlClk
//UMCCH5_0_PerfMonCtrClk_Lo
//UMCCH5_0_PerfMonCtrClk_Hi
//UMCCH5_0_PerfMonCtl1
//UMCCH5_0_PerfMonCtr1_Lo
//UMCCH5_0_PerfMonCtr1_Hi
//UMCCH5_0_PerfMonCtl2
//UMCCH5_0_PerfMonCtr2_Lo
//UMCCH5_0_PerfMonCtr2_Hi
//UMCCH5_0_PerfMonCtl3
//UMCCH5_0_PerfMonCtr3_Lo
//UMCCH5_0_PerfMonCtr3_Hi
//UMCCH5_0_PerfMonCtl4
//UMCCH5_0_PerfMonCtr4_Lo
//UMCCH5_0_PerfMonCtr4_Hi
//UMCCH5_0_PerfMonCtl5
//UMCCH5_0_PerfMonCtr5_Lo
//UMCCH5_0_PerfMonCtr5_Hi
//UMCCH5_0_PerfMonCtl6
//UMCCH5_0_PerfMonCtr6_Lo
//UMCCH5_0_PerfMonCtr6_Hi
//UMCCH5_0_PerfMonCtl7
//UMCCH5_0_PerfMonCtr7_Lo
//UMCCH5_0_PerfMonCtr7_Hi
//UMCCH5_0_PerfMonCtl8
//UMCCH5_0_PerfMonCtr8_Lo
//UMCCH5_0_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc0_umcch6_umcchdec
//UMCCH6_0_BaseAddrCS0
//UMCCH6_0_AddrMaskCS01
//UMCCH6_0_AddrSelCS01
//UMCCH6_0_AddrHashBank0
//UMCCH6_0_AddrHashBank1
//UMCCH6_0_AddrHashBank2
//UMCCH6_0_AddrHashBank3
//UMCCH6_0_AddrHashBank4
//UMCCH6_0_AddrHashBank5
//UMCCH6_0_EccErrCntSel
//UMCCH6_0_EccErrCnt
//UMCCH6_0_PerfMonCtlClk
//UMCCH6_0_PerfMonCtrClk_Lo
//UMCCH6_0_PerfMonCtrClk_Hi
//UMCCH6_0_PerfMonCtl1
//UMCCH6_0_PerfMonCtr1_Lo
//UMCCH6_0_PerfMonCtr1_Hi
//UMCCH6_0_PerfMonCtl2
//UMCCH6_0_PerfMonCtr2_Lo
//UMCCH6_0_PerfMonCtr2_Hi
//UMCCH6_0_PerfMonCtl3
//UMCCH6_0_PerfMonCtr3_Lo
//UMCCH6_0_PerfMonCtr3_Hi
//UMCCH6_0_PerfMonCtl4
//UMCCH6_0_PerfMonCtr4_Lo
//UMCCH6_0_PerfMonCtr4_Hi
//UMCCH6_0_PerfMonCtl5
//UMCCH6_0_PerfMonCtr5_Lo
//UMCCH6_0_PerfMonCtr5_Hi
//UMCCH6_0_PerfMonCtl6
//UMCCH6_0_PerfMonCtr6_Lo
//UMCCH6_0_PerfMonCtr6_Hi
//UMCCH6_0_PerfMonCtl7
//UMCCH6_0_PerfMonCtr7_Lo
//UMCCH6_0_PerfMonCtr7_Hi
//UMCCH6_0_PerfMonCtl8
//UMCCH6_0_PerfMonCtr8_Lo
//UMCCH6_0_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc0_umcch7_umcchdec
//UMCCH7_0_BaseAddrCS0
//UMCCH7_0_AddrMaskCS01
//UMCCH7_0_AddrSelCS01
//UMCCH7_0_AddrHashBank0
//UMCCH7_0_AddrHashBank1
//UMCCH7_0_AddrHashBank2
//UMCCH7_0_AddrHashBank3
//UMCCH7_0_AddrHashBank4
//UMCCH7_0_AddrHashBank5
//UMCCH7_0_EccErrCntSel
//UMCCH7_0_EccErrCnt
//UMCCH7_0_PerfMonCtlClk
//UMCCH7_0_PerfMonCtrClk_Lo
//UMCCH7_0_PerfMonCtrClk_Hi
//UMCCH7_0_PerfMonCtl1
//UMCCH7_0_PerfMonCtr1_Lo
//UMCCH7_0_PerfMonCtr1_Hi
//UMCCH7_0_PerfMonCtl2
//UMCCH7_0_PerfMonCtr2_Lo
//UMCCH7_0_PerfMonCtr2_Hi
//UMCCH7_0_PerfMonCtl3
//UMCCH7_0_PerfMonCtr3_Lo
//UMCCH7_0_PerfMonCtr3_Hi
//UMCCH7_0_PerfMonCtl4
//UMCCH7_0_PerfMonCtr4_Lo
//UMCCH7_0_PerfMonCtr4_Hi
//UMCCH7_0_PerfMonCtl5
//UMCCH7_0_PerfMonCtr5_Lo
//UMCCH7_0_PerfMonCtr5_Hi
//UMCCH7_0_PerfMonCtl6
//UMCCH7_0_PerfMonCtr6_Lo
//UMCCH7_0_PerfMonCtr6_Hi
//UMCCH7_0_PerfMonCtl7
//UMCCH7_0_PerfMonCtr7_Lo
//UMCCH7_0_PerfMonCtr7_Hi
//UMCCH7_0_PerfMonCtl8
//UMCCH7_0_PerfMonCtr8_Lo
//UMCCH7_0_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc1_umcch0_umcchdec
//UMCCH0_1_BaseAddrCS0
//UMCCH0_1_AddrMaskCS01
//UMCCH0_1_AddrSelCS01
//UMCCH0_1_AddrHashBank0
//UMCCH0_1_AddrHashBank1
//UMCCH0_1_AddrHashBank2
//UMCCH0_1_AddrHashBank3
//UMCCH0_1_AddrHashBank4
//UMCCH0_1_AddrHashBank5
//UMCCH0_1_EccErrCntSel
//UMCCH0_1_EccErrCnt
//UMCCH0_1_PerfMonCtlClk
//UMCCH0_1_PerfMonCtrClk_Lo
//UMCCH0_1_PerfMonCtrClk_Hi
//UMCCH0_1_PerfMonCtl1
//UMCCH0_1_PerfMonCtr1_Lo
//UMCCH0_1_PerfMonCtr1_Hi
//UMCCH0_1_PerfMonCtl2
//UMCCH0_1_PerfMonCtr2_Lo
//UMCCH0_1_PerfMonCtr2_Hi
//UMCCH0_1_PerfMonCtl3
//UMCCH0_1_PerfMonCtr3_Lo
//UMCCH0_1_PerfMonCtr3_Hi
//UMCCH0_1_PerfMonCtl4
//UMCCH0_1_PerfMonCtr4_Lo
//UMCCH0_1_PerfMonCtr4_Hi
//UMCCH0_1_PerfMonCtl5
//UMCCH0_1_PerfMonCtr5_Lo
//UMCCH0_1_PerfMonCtr5_Hi
//UMCCH0_1_PerfMonCtl6
//UMCCH0_1_PerfMonCtr6_Lo
//UMCCH0_1_PerfMonCtr6_Hi
//UMCCH0_1_PerfMonCtl7
//UMCCH0_1_PerfMonCtr7_Lo
//UMCCH0_1_PerfMonCtr7_Hi
//UMCCH0_1_PerfMonCtl8
//UMCCH0_1_PerfMonCtr8_Lo
//UMCCH0_1_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc1_umcch1_umcchdec
//UMCCH1_1_BaseAddrCS0
//UMCCH1_1_AddrMaskCS01
//UMCCH1_1_AddrSelCS01
//UMCCH1_1_AddrHashBank0
//UMCCH1_1_AddrHashBank1
//UMCCH1_1_AddrHashBank2
//UMCCH1_1_AddrHashBank3
//UMCCH1_1_AddrHashBank4
//UMCCH1_1_AddrHashBank5
//UMCCH1_1_EccErrCntSel
//UMCCH1_1_EccErrCnt
//UMCCH1_1_PerfMonCtlClk
//UMCCH1_1_PerfMonCtrClk_Lo
//UMCCH1_1_PerfMonCtrClk_Hi
//UMCCH1_1_PerfMonCtl1
//UMCCH1_1_PerfMonCtr1_Lo
//UMCCH1_1_PerfMonCtr1_Hi
//UMCCH1_1_PerfMonCtl2
//UMCCH1_1_PerfMonCtr2_Lo
//UMCCH1_1_PerfMonCtr2_Hi
//UMCCH1_1_PerfMonCtl3
//UMCCH1_1_PerfMonCtr3_Lo
//UMCCH1_1_PerfMonCtr3_Hi
//UMCCH1_1_PerfMonCtl4
//UMCCH1_1_PerfMonCtr4_Lo
//UMCCH1_1_PerfMonCtr4_Hi
//UMCCH1_1_PerfMonCtl5
//UMCCH1_1_PerfMonCtr5_Lo
//UMCCH1_1_PerfMonCtr5_Hi
//UMCCH1_1_PerfMonCtl6
//UMCCH1_1_PerfMonCtr6_Lo
//UMCCH1_1_PerfMonCtr6_Hi
//UMCCH1_1_PerfMonCtl7
//UMCCH1_1_PerfMonCtr7_Lo
//UMCCH1_1_PerfMonCtr7_Hi
//UMCCH1_1_PerfMonCtl8
//UMCCH1_1_PerfMonCtr8_Lo
//UMCCH1_1_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc1_umcch2_umcchdec
//UMCCH2_1_BaseAddrCS0
//UMCCH2_1_AddrMaskCS01
//UMCCH2_1_AddrSelCS01
//UMCCH2_1_AddrHashBank0
//UMCCH2_1_AddrHashBank1
//UMCCH2_1_AddrHashBank2
//UMCCH2_1_AddrHashBank3
//UMCCH2_1_AddrHashBank4
//UMCCH2_1_AddrHashBank5
//UMCCH2_1_EccErrCntSel
//UMCCH2_1_EccErrCnt
//UMCCH2_1_PerfMonCtlClk
//UMCCH2_1_PerfMonCtrClk_Lo
//UMCCH2_1_PerfMonCtrClk_Hi
//UMCCH2_1_PerfMonCtl1
//UMCCH2_1_PerfMonCtr1_Lo
//UMCCH2_1_PerfMonCtr1_Hi
//UMCCH2_1_PerfMonCtl2
//UMCCH2_1_PerfMonCtr2_Lo
//UMCCH2_1_PerfMonCtr2_Hi
//UMCCH2_1_PerfMonCtl3
//UMCCH2_1_PerfMonCtr3_Lo
//UMCCH2_1_PerfMonCtr3_Hi
//UMCCH2_1_PerfMonCtl4
//UMCCH2_1_PerfMonCtr4_Lo
//UMCCH2_1_PerfMonCtr4_Hi
//UMCCH2_1_PerfMonCtl5
//UMCCH2_1_PerfMonCtr5_Lo
//UMCCH2_1_PerfMonCtr5_Hi
//UMCCH2_1_PerfMonCtl6
//UMCCH2_1_PerfMonCtr6_Lo
//UMCCH2_1_PerfMonCtr6_Hi
//UMCCH2_1_PerfMonCtl7
//UMCCH2_1_PerfMonCtr7_Lo
//UMCCH2_1_PerfMonCtr7_Hi
//UMCCH2_1_PerfMonCtl8
//UMCCH2_1_PerfMonCtr8_Lo
//UMCCH2_1_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc1_umcch3_umcchdec
//UMCCH3_1_BaseAddrCS0
//UMCCH3_1_AddrMaskCS01
//UMCCH3_1_AddrSelCS01
//UMCCH3_1_AddrHashBank0
//UMCCH3_1_AddrHashBank1
//UMCCH3_1_AddrHashBank2
//UMCCH3_1_AddrHashBank3
//UMCCH3_1_AddrHashBank4
//UMCCH3_1_AddrHashBank5
//UMCCH3_1_EccErrCntSel
//UMCCH3_1_EccErrCnt
//UMCCH3_1_PerfMonCtlClk
//UMCCH3_1_PerfMonCtrClk_Lo
//UMCCH3_1_PerfMonCtrClk_Hi
//UMCCH3_1_PerfMonCtl1
//UMCCH3_1_PerfMonCtr1_Lo
//UMCCH3_1_PerfMonCtr1_Hi
//UMCCH3_1_PerfMonCtl2
//UMCCH3_1_PerfMonCtr2_Lo
//UMCCH3_1_PerfMonCtr2_Hi
//UMCCH3_1_PerfMonCtl3
//UMCCH3_1_PerfMonCtr3_Lo
//UMCCH3_1_PerfMonCtr3_Hi
//UMCCH3_1_PerfMonCtl4
//UMCCH3_1_PerfMonCtr4_Lo
//UMCCH3_1_PerfMonCtr4_Hi
//UMCCH3_1_PerfMonCtl5
//UMCCH3_1_PerfMonCtr5_Lo
//UMCCH3_1_PerfMonCtr5_Hi
//UMCCH3_1_PerfMonCtl6
//UMCCH3_1_PerfMonCtr6_Lo
//UMCCH3_1_PerfMonCtr6_Hi
//UMCCH3_1_PerfMonCtl7
//UMCCH3_1_PerfMonCtr7_Lo
//UMCCH3_1_PerfMonCtr7_Hi
//UMCCH3_1_PerfMonCtl8
//UMCCH3_1_PerfMonCtr8_Lo
//UMCCH3_1_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc1_umcch4_umcchdec
//UMCCH4_1_BaseAddrCS0
//UMCCH4_1_AddrMaskCS01
//UMCCH4_1_AddrSelCS01
//UMCCH4_1_AddrHashBank0
//UMCCH4_1_AddrHashBank1
//UMCCH4_1_AddrHashBank2
//UMCCH4_1_AddrHashBank3
//UMCCH4_1_AddrHashBank4
//UMCCH4_1_AddrHashBank5
//UMCCH4_1_EccErrCntSel
//UMCCH4_1_EccErrCnt
//UMCCH4_1_PerfMonCtlClk
//UMCCH4_1_PerfMonCtrClk_Lo
//UMCCH4_1_PerfMonCtrClk_Hi
//UMCCH4_1_PerfMonCtl1
//UMCCH4_1_PerfMonCtr1_Lo
//UMCCH4_1_PerfMonCtr1_Hi
//UMCCH4_1_PerfMonCtl2
//UMCCH4_1_PerfMonCtr2_Lo
//UMCCH4_1_PerfMonCtr2_Hi
//UMCCH4_1_PerfMonCtl3
//UMCCH4_1_PerfMonCtr3_Lo
//UMCCH4_1_PerfMonCtr3_Hi
//UMCCH4_1_PerfMonCtl4
//UMCCH4_1_PerfMonCtr4_Lo
//UMCCH4_1_PerfMonCtr4_Hi
//UMCCH4_1_PerfMonCtl5
//UMCCH4_1_PerfMonCtr5_Lo
//UMCCH4_1_PerfMonCtr5_Hi
//UMCCH4_1_PerfMonCtl6
//UMCCH4_1_PerfMonCtr6_Lo
//UMCCH4_1_PerfMonCtr6_Hi
//UMCCH4_1_PerfMonCtl7
//UMCCH4_1_PerfMonCtr7_Lo
//UMCCH4_1_PerfMonCtr7_Hi
//UMCCH4_1_PerfMonCtl8
//UMCCH4_1_PerfMonCtr8_Lo
//UMCCH4_1_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc1_umcch5_umcchdec
//UMCCH5_1_BaseAddrCS0
//UMCCH5_1_AddrMaskCS01
//UMCCH5_1_AddrSelCS01
//UMCCH5_1_AddrHashBank0
//UMCCH5_1_AddrHashBank1
//UMCCH5_1_AddrHashBank2
//UMCCH5_1_AddrHashBank3
//UMCCH5_1_AddrHashBank4
//UMCCH5_1_AddrHashBank5
//UMCCH5_1_EccErrCntSel
//UMCCH5_1_EccErrCnt
//UMCCH5_1_PerfMonCtlClk
//UMCCH5_1_PerfMonCtrClk_Lo
//UMCCH5_1_PerfMonCtrClk_Hi
//UMCCH5_1_PerfMonCtl1
//UMCCH5_1_PerfMonCtr1_Lo
//UMCCH5_1_PerfMonCtr1_Hi
//UMCCH5_1_PerfMonCtl2
//UMCCH5_1_PerfMonCtr2_Lo
//UMCCH5_1_PerfMonCtr2_Hi
//UMCCH5_1_PerfMonCtl3
//UMCCH5_1_PerfMonCtr3_Lo
//UMCCH5_1_PerfMonCtr3_Hi
//UMCCH5_1_PerfMonCtl4
//UMCCH5_1_PerfMonCtr4_Lo
//UMCCH5_1_PerfMonCtr4_Hi
//UMCCH5_1_PerfMonCtl5
//UMCCH5_1_PerfMonCtr5_Lo
//UMCCH5_1_PerfMonCtr5_Hi
//UMCCH5_1_PerfMonCtl6
//UMCCH5_1_PerfMonCtr6_Lo
//UMCCH5_1_PerfMonCtr6_Hi
//UMCCH5_1_PerfMonCtl7
//UMCCH5_1_PerfMonCtr7_Lo
//UMCCH5_1_PerfMonCtr7_Hi
//UMCCH5_1_PerfMonCtl8
//UMCCH5_1_PerfMonCtr8_Lo
//UMCCH5_1_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc1_umcch6_umcchdec
//UMCCH6_1_BaseAddrCS0
//UMCCH6_1_AddrMaskCS01
//UMCCH6_1_AddrSelCS01
//UMCCH6_1_AddrHashBank0
//UMCCH6_1_AddrHashBank1
//UMCCH6_1_AddrHashBank2
//UMCCH6_1_AddrHashBank3
//UMCCH6_1_AddrHashBank4
//UMCCH6_1_AddrHashBank5
//UMCCH6_1_EccErrCntSel
//UMCCH6_1_EccErrCnt
//UMCCH6_1_PerfMonCtlClk
//UMCCH6_1_PerfMonCtrClk_Lo
//UMCCH6_1_PerfMonCtrClk_Hi
//UMCCH6_1_PerfMonCtl1
//UMCCH6_1_PerfMonCtr1_Lo
//UMCCH6_1_PerfMonCtr1_Hi
//UMCCH6_1_PerfMonCtl2
//UMCCH6_1_PerfMonCtr2_Lo
//UMCCH6_1_PerfMonCtr2_Hi
//UMCCH6_1_PerfMonCtl3
//UMCCH6_1_PerfMonCtr3_Lo
//UMCCH6_1_PerfMonCtr3_Hi
//UMCCH6_1_PerfMonCtl4
//UMCCH6_1_PerfMonCtr4_Lo
//UMCCH6_1_PerfMonCtr4_Hi
//UMCCH6_1_PerfMonCtl5
//UMCCH6_1_PerfMonCtr5_Lo
//UMCCH6_1_PerfMonCtr5_Hi
//UMCCH6_1_PerfMonCtl6
//UMCCH6_1_PerfMonCtr6_Lo
//UMCCH6_1_PerfMonCtr6_Hi
//UMCCH6_1_PerfMonCtl7
//UMCCH6_1_PerfMonCtr7_Lo
//UMCCH6_1_PerfMonCtr7_Hi
//UMCCH6_1_PerfMonCtl8
//UMCCH6_1_PerfMonCtr8_Lo
//UMCCH6_1_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc1_umcch7_umcchdec
//UMCCH7_1_BaseAddrCS0
//UMCCH7_1_AddrMaskCS01
//UMCCH7_1_AddrSelCS01
//UMCCH7_1_AddrHashBank0
//UMCCH7_1_AddrHashBank1
//UMCCH7_1_AddrHashBank2
//UMCCH7_1_AddrHashBank3
//UMCCH7_1_AddrHashBank4
//UMCCH7_1_AddrHashBank5
//UMCCH7_1_EccErrCntSel
//UMCCH7_1_EccErrCnt
//UMCCH7_1_PerfMonCtlClk
//UMCCH7_1_PerfMonCtrClk_Lo
//UMCCH7_1_PerfMonCtrClk_Hi
//UMCCH7_1_PerfMonCtl1
//UMCCH7_1_PerfMonCtr1_Lo
//UMCCH7_1_PerfMonCtr1_Hi
//UMCCH7_1_PerfMonCtl2
//UMCCH7_1_PerfMonCtr2_Lo
//UMCCH7_1_PerfMonCtr2_Hi
//UMCCH7_1_PerfMonCtl3
//UMCCH7_1_PerfMonCtr3_Lo
//UMCCH7_1_PerfMonCtr3_Hi
//UMCCH7_1_PerfMonCtl4
//UMCCH7_1_PerfMonCtr4_Lo
//UMCCH7_1_PerfMonCtr4_Hi
//UMCCH7_1_PerfMonCtl5
//UMCCH7_1_PerfMonCtr5_Lo
//UMCCH7_1_PerfMonCtr5_Hi
//UMCCH7_1_PerfMonCtl6
//UMCCH7_1_PerfMonCtr6_Lo
//UMCCH7_1_PerfMonCtr6_Hi
//UMCCH7_1_PerfMonCtl7
//UMCCH7_1_PerfMonCtr7_Lo
//UMCCH7_1_PerfMonCtr7_Hi
//UMCCH7_1_PerfMonCtl8
//UMCCH7_1_PerfMonCtr8_Lo
//UMCCH7_1_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc2_umcch0_umcchdec
//UMCCH0_2_BaseAddrCS0
//UMCCH0_2_AddrMaskCS01
//UMCCH0_2_AddrSelCS01
//UMCCH0_2_AddrHashBank0
//UMCCH0_2_AddrHashBank1
//UMCCH0_2_AddrHashBank2
//UMCCH0_2_AddrHashBank3
//UMCCH0_2_AddrHashBank4
//UMCCH0_2_AddrHashBank5
//UMCCH0_2_EccErrCntSel
//UMCCH0_2_EccErrCnt
//UMCCH0_2_PerfMonCtlClk
//UMCCH0_2_PerfMonCtrClk_Lo
//UMCCH0_2_PerfMonCtrClk_Hi
//UMCCH0_2_PerfMonCtl1
//UMCCH0_2_PerfMonCtr1_Lo
//UMCCH0_2_PerfMonCtr1_Hi
//UMCCH0_2_PerfMonCtl2
//UMCCH0_2_PerfMonCtr2_Lo
//UMCCH0_2_PerfMonCtr2_Hi
//UMCCH0_2_PerfMonCtl3
//UMCCH0_2_PerfMonCtr3_Lo
//UMCCH0_2_PerfMonCtr3_Hi
//UMCCH0_2_PerfMonCtl4
//UMCCH0_2_PerfMonCtr4_Lo
//UMCCH0_2_PerfMonCtr4_Hi
//UMCCH0_2_PerfMonCtl5
//UMCCH0_2_PerfMonCtr5_Lo
//UMCCH0_2_PerfMonCtr5_Hi
//UMCCH0_2_PerfMonCtl6
//UMCCH0_2_PerfMonCtr6_Lo
//UMCCH0_2_PerfMonCtr6_Hi
//UMCCH0_2_PerfMonCtl7
//UMCCH0_2_PerfMonCtr7_Lo
//UMCCH0_2_PerfMonCtr7_Hi
//UMCCH0_2_PerfMonCtl8
//UMCCH0_2_PerfMonCtr8_Lo
//UMCCH0_2_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc2_umcch1_umcchdec
//UMCCH1_2_BaseAddrCS0
//UMCCH1_2_AddrMaskCS01
//UMCCH1_2_AddrSelCS01
//UMCCH1_2_AddrHashBank0
//UMCCH1_2_AddrHashBank1
//UMCCH1_2_AddrHashBank2
//UMCCH1_2_AddrHashBank3
//UMCCH1_2_AddrHashBank4
//UMCCH1_2_AddrHashBank5
//UMCCH1_2_EccErrCntSel
//UMCCH1_2_EccErrCnt
//UMCCH1_2_PerfMonCtlClk
//UMCCH1_2_PerfMonCtrClk_Lo
//UMCCH1_2_PerfMonCtrClk_Hi
//UMCCH1_2_PerfMonCtl1
//UMCCH1_2_PerfMonCtr1_Lo
//UMCCH1_2_PerfMonCtr1_Hi
//UMCCH1_2_PerfMonCtl2
//UMCCH1_2_PerfMonCtr2_Lo
//UMCCH1_2_PerfMonCtr2_Hi
//UMCCH1_2_PerfMonCtl3
//UMCCH1_2_PerfMonCtr3_Lo
//UMCCH1_2_PerfMonCtr3_Hi
//UMCCH1_2_PerfMonCtl4
//UMCCH1_2_PerfMonCtr4_Lo
//UMCCH1_2_PerfMonCtr4_Hi
//UMCCH1_2_PerfMonCtl5
//UMCCH1_2_PerfMonCtr5_Lo
//UMCCH1_2_PerfMonCtr5_Hi
//UMCCH1_2_PerfMonCtl6
//UMCCH1_2_PerfMonCtr6_Lo
//UMCCH1_2_PerfMonCtr6_Hi
//UMCCH1_2_PerfMonCtl7
//UMCCH1_2_PerfMonCtr7_Lo
//UMCCH1_2_PerfMonCtr7_Hi
//UMCCH1_2_PerfMonCtl8
//UMCCH1_2_PerfMonCtr8_Lo
//UMCCH1_2_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc2_umcch2_umcchdec
//UMCCH2_2_BaseAddrCS0
//UMCCH2_2_AddrMaskCS01
//UMCCH2_2_AddrSelCS01
//UMCCH2_2_AddrHashBank0
//UMCCH2_2_AddrHashBank1
//UMCCH2_2_AddrHashBank2
//UMCCH2_2_AddrHashBank3
//UMCCH2_2_AddrHashBank4
//UMCCH2_2_AddrHashBank5
//UMCCH2_2_EccErrCntSel
//UMCCH2_2_EccErrCnt
//UMCCH2_2_PerfMonCtlClk
//UMCCH2_2_PerfMonCtrClk_Lo
//UMCCH2_2_PerfMonCtrClk_Hi
//UMCCH2_2_PerfMonCtl1
//UMCCH2_2_PerfMonCtr1_Lo
//UMCCH2_2_PerfMonCtr1_Hi
//UMCCH2_2_PerfMonCtl2
//UMCCH2_2_PerfMonCtr2_Lo
//UMCCH2_2_PerfMonCtr2_Hi
//UMCCH2_2_PerfMonCtl3
//UMCCH2_2_PerfMonCtr3_Lo
//UMCCH2_2_PerfMonCtr3_Hi
//UMCCH2_2_PerfMonCtl4
//UMCCH2_2_PerfMonCtr4_Lo
//UMCCH2_2_PerfMonCtr4_Hi
//UMCCH2_2_PerfMonCtl5
//UMCCH2_2_PerfMonCtr5_Lo
//UMCCH2_2_PerfMonCtr5_Hi
//UMCCH2_2_PerfMonCtl6
//UMCCH2_2_PerfMonCtr6_Lo
//UMCCH2_2_PerfMonCtr6_Hi
//UMCCH2_2_PerfMonCtl7
//UMCCH2_2_PerfMonCtr7_Lo
//UMCCH2_2_PerfMonCtr7_Hi
//UMCCH2_2_PerfMonCtl8
//UMCCH2_2_PerfMonCtr8_Lo
//UMCCH2_2_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc2_umcch3_umcchdec
//UMCCH3_2_BaseAddrCS0
//UMCCH3_2_AddrMaskCS01
//UMCCH3_2_AddrSelCS01
//UMCCH3_2_AddrHashBank0
//UMCCH3_2_AddrHashBank1
//UMCCH3_2_AddrHashBank2
//UMCCH3_2_AddrHashBank3
//UMCCH3_2_AddrHashBank4
//UMCCH3_2_AddrHashBank5
//UMCCH3_2_EccErrCntSel
//UMCCH3_2_EccErrCnt
//UMCCH3_2_PerfMonCtlClk
//UMCCH3_2_PerfMonCtrClk_Lo
//UMCCH3_2_PerfMonCtrClk_Hi
//UMCCH3_2_PerfMonCtl1
//UMCCH3_2_PerfMonCtr1_Lo
//UMCCH3_2_PerfMonCtr1_Hi
//UMCCH3_2_PerfMonCtl2
//UMCCH3_2_PerfMonCtr2_Lo
//UMCCH3_2_PerfMonCtr2_Hi
//UMCCH3_2_PerfMonCtl3
//UMCCH3_2_PerfMonCtr3_Lo
//UMCCH3_2_PerfMonCtr3_Hi
//UMCCH3_2_PerfMonCtl4
//UMCCH3_2_PerfMonCtr4_Lo
//UMCCH3_2_PerfMonCtr4_Hi
//UMCCH3_2_PerfMonCtl5
//UMCCH3_2_PerfMonCtr5_Lo
//UMCCH3_2_PerfMonCtr5_Hi
//UMCCH3_2_PerfMonCtl6
//UMCCH3_2_PerfMonCtr6_Lo
//UMCCH3_2_PerfMonCtr6_Hi
//UMCCH3_2_PerfMonCtl7
//UMCCH3_2_PerfMonCtr7_Lo
//UMCCH3_2_PerfMonCtr7_Hi
//UMCCH3_2_PerfMonCtl8
//UMCCH3_2_PerfMonCtr8_Lo
//UMCCH3_2_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc2_umcch4_umcchdec
//UMCCH4_2_BaseAddrCS0
//UMCCH4_2_AddrMaskCS01
//UMCCH4_2_AddrSelCS01
//UMCCH4_2_AddrHashBank0
//UMCCH4_2_AddrHashBank1
//UMCCH4_2_AddrHashBank2
//UMCCH4_2_AddrHashBank3
//UMCCH4_2_AddrHashBank4
//UMCCH4_2_AddrHashBank5
//UMCCH4_2_EccErrCntSel
//UMCCH4_2_EccErrCnt
//UMCCH4_2_PerfMonCtlClk
//UMCCH4_2_PerfMonCtrClk_Lo
//UMCCH4_2_PerfMonCtrClk_Hi
//UMCCH4_2_PerfMonCtl1
//UMCCH4_2_PerfMonCtr1_Lo
//UMCCH4_2_PerfMonCtr1_Hi
//UMCCH4_2_PerfMonCtl2
//UMCCH4_2_PerfMonCtr2_Lo
//UMCCH4_2_PerfMonCtr2_Hi
//UMCCH4_2_PerfMonCtl3
//UMCCH4_2_PerfMonCtr3_Lo
//UMCCH4_2_PerfMonCtr3_Hi
//UMCCH4_2_PerfMonCtl4
//UMCCH4_2_PerfMonCtr4_Lo
//UMCCH4_2_PerfMonCtr4_Hi
//UMCCH4_2_PerfMonCtl5
//UMCCH4_2_PerfMonCtr5_Lo
//UMCCH4_2_PerfMonCtr5_Hi
//UMCCH4_2_PerfMonCtl6
//UMCCH4_2_PerfMonCtr6_Lo
//UMCCH4_2_PerfMonCtr6_Hi
//UMCCH4_2_PerfMonCtl7
//UMCCH4_2_PerfMonCtr7_Lo
//UMCCH4_2_PerfMonCtr7_Hi
//UMCCH4_2_PerfMonCtl8
//UMCCH4_2_PerfMonCtr8_Lo
//UMCCH4_2_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc2_umcch5_umcchdec
//UMCCH5_2_BaseAddrCS0
//UMCCH5_2_AddrMaskCS01
//UMCCH5_2_AddrSelCS01
//UMCCH5_2_AddrHashBank0
//UMCCH5_2_AddrHashBank1
//UMCCH5_2_AddrHashBank2
//UMCCH5_2_AddrHashBank3
//UMCCH5_2_AddrHashBank4
//UMCCH5_2_AddrHashBank5
//UMCCH5_2_EccErrCntSel
//UMCCH5_2_EccErrCnt
//UMCCH5_2_PerfMonCtlClk
//UMCCH5_2_PerfMonCtrClk_Lo
//UMCCH5_2_PerfMonCtrClk_Hi
//UMCCH5_2_PerfMonCtl1
//UMCCH5_2_PerfMonCtr1_Lo
//UMCCH5_2_PerfMonCtr1_Hi
//UMCCH5_2_PerfMonCtl2
//UMCCH5_2_PerfMonCtr2_Lo
//UMCCH5_2_PerfMonCtr2_Hi
//UMCCH5_2_PerfMonCtl3
//UMCCH5_2_PerfMonCtr3_Lo
//UMCCH5_2_PerfMonCtr3_Hi
//UMCCH5_2_PerfMonCtl4
//UMCCH5_2_PerfMonCtr4_Lo
//UMCCH5_2_PerfMonCtr4_Hi
//UMCCH5_2_PerfMonCtl5
//UMCCH5_2_PerfMonCtr5_Lo
//UMCCH5_2_PerfMonCtr5_Hi
//UMCCH5_2_PerfMonCtl6
//UMCCH5_2_PerfMonCtr6_Lo
//UMCCH5_2_PerfMonCtr6_Hi
//UMCCH5_2_PerfMonCtl7
//UMCCH5_2_PerfMonCtr7_Lo
//UMCCH5_2_PerfMonCtr7_Hi
//UMCCH5_2_PerfMonCtl8
//UMCCH5_2_PerfMonCtr8_Lo
//UMCCH5_2_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc2_umcch6_umcchdec
//UMCCH6_2_BaseAddrCS0
//UMCCH6_2_AddrMaskCS01
//UMCCH6_2_AddrSelCS01
//UMCCH6_2_AddrHashBank0
//UMCCH6_2_AddrHashBank1
//UMCCH6_2_AddrHashBank2
//UMCCH6_2_AddrHashBank3
//UMCCH6_2_AddrHashBank4
//UMCCH6_2_AddrHashBank5
//UMCCH6_2_EccErrCntSel
//UMCCH6_2_EccErrCnt
//UMCCH6_2_PerfMonCtlClk
//UMCCH6_2_PerfMonCtrClk_Lo
//UMCCH6_2_PerfMonCtrClk_Hi
//UMCCH6_2_PerfMonCtl1
//UMCCH6_2_PerfMonCtr1_Lo
//UMCCH6_2_PerfMonCtr1_Hi
//UMCCH6_2_PerfMonCtl2
//UMCCH6_2_PerfMonCtr2_Lo
//UMCCH6_2_PerfMonCtr2_Hi
//UMCCH6_2_PerfMonCtl3
//UMCCH6_2_PerfMonCtr3_Lo
//UMCCH6_2_PerfMonCtr3_Hi
//UMCCH6_2_PerfMonCtl4
//UMCCH6_2_PerfMonCtr4_Lo
//UMCCH6_2_PerfMonCtr4_Hi
//UMCCH6_2_PerfMonCtl5
//UMCCH6_2_PerfMonCtr5_Lo
//UMCCH6_2_PerfMonCtr5_Hi
//UMCCH6_2_PerfMonCtl6
//UMCCH6_2_PerfMonCtr6_Lo
//UMCCH6_2_PerfMonCtr6_Hi
//UMCCH6_2_PerfMonCtl7
//UMCCH6_2_PerfMonCtr7_Lo
//UMCCH6_2_PerfMonCtr7_Hi
//UMCCH6_2_PerfMonCtl8
//UMCCH6_2_PerfMonCtr8_Lo
//UMCCH6_2_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc2_umcch7_umcchdec
//UMCCH7_2_BaseAddrCS0
//UMCCH7_2_AddrMaskCS01
//UMCCH7_2_AddrSelCS01
//UMCCH7_2_AddrHashBank0
//UMCCH7_2_AddrHashBank1
//UMCCH7_2_AddrHashBank2
//UMCCH7_2_AddrHashBank3
//UMCCH7_2_AddrHashBank4
//UMCCH7_2_AddrHashBank5
//UMCCH7_2_EccErrCntSel
//UMCCH7_2_EccErrCnt
//UMCCH7_2_PerfMonCtlClk
//UMCCH7_2_PerfMonCtrClk_Lo
//UMCCH7_2_PerfMonCtrClk_Hi
//UMCCH7_2_PerfMonCtl1
//UMCCH7_2_PerfMonCtr1_Lo
//UMCCH7_2_PerfMonCtr1_Hi
//UMCCH7_2_PerfMonCtl2
//UMCCH7_2_PerfMonCtr2_Lo
//UMCCH7_2_PerfMonCtr2_Hi
//UMCCH7_2_PerfMonCtl3
//UMCCH7_2_PerfMonCtr3_Lo
//UMCCH7_2_PerfMonCtr3_Hi
//UMCCH7_2_PerfMonCtl4
//UMCCH7_2_PerfMonCtr4_Lo
//UMCCH7_2_PerfMonCtr4_Hi
//UMCCH7_2_PerfMonCtl5
//UMCCH7_2_PerfMonCtr5_Lo
//UMCCH7_2_PerfMonCtr5_Hi
//UMCCH7_2_PerfMonCtl6
//UMCCH7_2_PerfMonCtr6_Lo
//UMCCH7_2_PerfMonCtr6_Hi
//UMCCH7_2_PerfMonCtl7
//UMCCH7_2_PerfMonCtr7_Lo
//UMCCH7_2_PerfMonCtr7_Hi
//UMCCH7_2_PerfMonCtl8
//UMCCH7_2_PerfMonCtr8_Lo
//UMCCH7_2_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc3_umcch0_umcchdec
//UMCCH0_3_BaseAddrCS0
//UMCCH0_3_AddrMaskCS01
//UMCCH0_3_AddrSelCS01
//UMCCH0_3_AddrHashBank0
//UMCCH0_3_AddrHashBank1
//UMCCH0_3_AddrHashBank2
//UMCCH0_3_AddrHashBank3
//UMCCH0_3_AddrHashBank4
//UMCCH0_3_AddrHashBank5
//UMCCH0_3_EccErrCntSel
//UMCCH0_3_EccErrCnt
//UMCCH0_3_PerfMonCtlClk
//UMCCH0_3_PerfMonCtrClk_Lo
//UMCCH0_3_PerfMonCtrClk_Hi
//UMCCH0_3_PerfMonCtl1
//UMCCH0_3_PerfMonCtr1_Lo
//UMCCH0_3_PerfMonCtr1_Hi
//UMCCH0_3_PerfMonCtl2
//UMCCH0_3_PerfMonCtr2_Lo
//UMCCH0_3_PerfMonCtr2_Hi
//UMCCH0_3_PerfMonCtl3
//UMCCH0_3_PerfMonCtr3_Lo
//UMCCH0_3_PerfMonCtr3_Hi
//UMCCH0_3_PerfMonCtl4
//UMCCH0_3_PerfMonCtr4_Lo
//UMCCH0_3_PerfMonCtr4_Hi
//UMCCH0_3_PerfMonCtl5
//UMCCH0_3_PerfMonCtr5_Lo
//UMCCH0_3_PerfMonCtr5_Hi
//UMCCH0_3_PerfMonCtl6
//UMCCH0_3_PerfMonCtr6_Lo
//UMCCH0_3_PerfMonCtr6_Hi
//UMCCH0_3_PerfMonCtl7
//UMCCH0_3_PerfMonCtr7_Lo
//UMCCH0_3_PerfMonCtr7_Hi
//UMCCH0_3_PerfMonCtl8
//UMCCH0_3_PerfMonCtr8_Lo
//UMCCH0_3_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc3_umcch1_umcchdec
//UMCCH1_3_BaseAddrCS0
//UMCCH1_3_AddrMaskCS01
//UMCCH1_3_AddrSelCS01
//UMCCH1_3_AddrHashBank0
//UMCCH1_3_AddrHashBank1
//UMCCH1_3_AddrHashBank2
//UMCCH1_3_AddrHashBank3
//UMCCH1_3_AddrHashBank4
//UMCCH1_3_AddrHashBank5
//UMCCH1_3_EccErrCntSel
//UMCCH1_3_EccErrCnt
//UMCCH1_3_PerfMonCtlClk
//UMCCH1_3_PerfMonCtrClk_Lo
//UMCCH1_3_PerfMonCtrClk_Hi
//UMCCH1_3_PerfMonCtl1
//UMCCH1_3_PerfMonCtr1_Lo
//UMCCH1_3_PerfMonCtr1_Hi
//UMCCH1_3_PerfMonCtl2
//UMCCH1_3_PerfMonCtr2_Lo
//UMCCH1_3_PerfMonCtr2_Hi
//UMCCH1_3_PerfMonCtl3
//UMCCH1_3_PerfMonCtr3_Lo
//UMCCH1_3_PerfMonCtr3_Hi
//UMCCH1_3_PerfMonCtl4
//UMCCH1_3_PerfMonCtr4_Lo
//UMCCH1_3_PerfMonCtr4_Hi
//UMCCH1_3_PerfMonCtl5
//UMCCH1_3_PerfMonCtr5_Lo
//UMCCH1_3_PerfMonCtr5_Hi
//UMCCH1_3_PerfMonCtl6
//UMCCH1_3_PerfMonCtr6_Lo
//UMCCH1_3_PerfMonCtr6_Hi
//UMCCH1_3_PerfMonCtl7
//UMCCH1_3_PerfMonCtr7_Lo
//UMCCH1_3_PerfMonCtr7_Hi
//UMCCH1_3_PerfMonCtl8
//UMCCH1_3_PerfMonCtr8_Lo
//UMCCH1_3_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc3_umcch2_umcchdec
//UMCCH2_3_BaseAddrCS0
//UMCCH2_3_AddrMaskCS01
//UMCCH2_3_AddrSelCS01
//UMCCH2_3_AddrHashBank0
//UMCCH2_3_AddrHashBank1
//UMCCH2_3_AddrHashBank2
//UMCCH2_3_AddrHashBank3
//UMCCH2_3_AddrHashBank4
//UMCCH2_3_AddrHashBank5
//UMCCH2_3_EccErrCntSel
//UMCCH2_3_EccErrCnt
//UMCCH2_3_PerfMonCtlClk
//UMCCH2_3_PerfMonCtrClk_Lo
//UMCCH2_3_PerfMonCtrClk_Hi
//UMCCH2_3_PerfMonCtl1
//UMCCH2_3_PerfMonCtr1_Lo
//UMCCH2_3_PerfMonCtr1_Hi
//UMCCH2_3_PerfMonCtl2
//UMCCH2_3_PerfMonCtr2_Lo
//UMCCH2_3_PerfMonCtr2_Hi
//UMCCH2_3_PerfMonCtl3
//UMCCH2_3_PerfMonCtr3_Lo
//UMCCH2_3_PerfMonCtr3_Hi
//UMCCH2_3_PerfMonCtl4
//UMCCH2_3_PerfMonCtr4_Lo
//UMCCH2_3_PerfMonCtr4_Hi
//UMCCH2_3_PerfMonCtl5
//UMCCH2_3_PerfMonCtr5_Lo
//UMCCH2_3_PerfMonCtr5_Hi
//UMCCH2_3_PerfMonCtl6
//UMCCH2_3_PerfMonCtr6_Lo
//UMCCH2_3_PerfMonCtr6_Hi
//UMCCH2_3_PerfMonCtl7
//UMCCH2_3_PerfMonCtr7_Lo
//UMCCH2_3_PerfMonCtr7_Hi
//UMCCH2_3_PerfMonCtl8
//UMCCH2_3_PerfMonCtr8_Lo
//UMCCH2_3_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc3_umcch3_umcchdec
//UMCCH3_3_BaseAddrCS0
//UMCCH3_3_AddrMaskCS01
//UMCCH3_3_AddrSelCS01
//UMCCH3_3_AddrHashBank0
//UMCCH3_3_AddrHashBank1
//UMCCH3_3_AddrHashBank2
//UMCCH3_3_AddrHashBank3
//UMCCH3_3_AddrHashBank4
//UMCCH3_3_AddrHashBank5
//UMCCH3_3_EccErrCntSel
//UMCCH3_3_EccErrCnt
//UMCCH3_3_PerfMonCtlClk
//UMCCH3_3_PerfMonCtrClk_Lo
//UMCCH3_3_PerfMonCtrClk_Hi
//UMCCH3_3_PerfMonCtl1
//UMCCH3_3_PerfMonCtr1_Lo
//UMCCH3_3_PerfMonCtr1_Hi
//UMCCH3_3_PerfMonCtl2
//UMCCH3_3_PerfMonCtr2_Lo
//UMCCH3_3_PerfMonCtr2_Hi
//UMCCH3_3_PerfMonCtl3
//UMCCH3_3_PerfMonCtr3_Lo
//UMCCH3_3_PerfMonCtr3_Hi
//UMCCH3_3_PerfMonCtl4
//UMCCH3_3_PerfMonCtr4_Lo
//UMCCH3_3_PerfMonCtr4_Hi
//UMCCH3_3_PerfMonCtl5
//UMCCH3_3_PerfMonCtr5_Lo
//UMCCH3_3_PerfMonCtr5_Hi
//UMCCH3_3_PerfMonCtl6
//UMCCH3_3_PerfMonCtr6_Lo
//UMCCH3_3_PerfMonCtr6_Hi
//UMCCH3_3_PerfMonCtl7
//UMCCH3_3_PerfMonCtr7_Lo
//UMCCH3_3_PerfMonCtr7_Hi
//UMCCH3_3_PerfMonCtl8
//UMCCH3_3_PerfMonCtr8_Lo
//UMCCH3_3_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc3_umcch4_umcchdec
//UMCCH4_3_BaseAddrCS0
//UMCCH4_3_AddrMaskCS01
//UMCCH4_3_AddrSelCS01
//UMCCH4_3_AddrHashBank0
//UMCCH4_3_AddrHashBank1
//UMCCH4_3_AddrHashBank2
//UMCCH4_3_AddrHashBank3
//UMCCH4_3_AddrHashBank4
//UMCCH4_3_AddrHashBank5
//UMCCH4_3_EccErrCntSel
//UMCCH4_3_EccErrCnt
//UMCCH4_3_PerfMonCtlClk
//UMCCH4_3_PerfMonCtrClk_Lo
//UMCCH4_3_PerfMonCtrClk_Hi
//UMCCH4_3_PerfMonCtl1
//UMCCH4_3_PerfMonCtr1_Lo
//UMCCH4_3_PerfMonCtr1_Hi
//UMCCH4_3_PerfMonCtl2
//UMCCH4_3_PerfMonCtr2_Lo
//UMCCH4_3_PerfMonCtr2_Hi
//UMCCH4_3_PerfMonCtl3
//UMCCH4_3_PerfMonCtr3_Lo
//UMCCH4_3_PerfMonCtr3_Hi
//UMCCH4_3_PerfMonCtl4
//UMCCH4_3_PerfMonCtr4_Lo
//UMCCH4_3_PerfMonCtr4_Hi
//UMCCH4_3_PerfMonCtl5
//UMCCH4_3_PerfMonCtr5_Lo
//UMCCH4_3_PerfMonCtr5_Hi
//UMCCH4_3_PerfMonCtl6
//UMCCH4_3_PerfMonCtr6_Lo
//UMCCH4_3_PerfMonCtr6_Hi
//UMCCH4_3_PerfMonCtl7
//UMCCH4_3_PerfMonCtr7_Lo
//UMCCH4_3_PerfMonCtr7_Hi
//UMCCH4_3_PerfMonCtl8
//UMCCH4_3_PerfMonCtr8_Lo
//UMCCH4_3_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc3_umcch5_umcchdec
//UMCCH5_3_BaseAddrCS0
//UMCCH5_3_AddrMaskCS01
//UMCCH5_3_AddrSelCS01
//UMCCH5_3_AddrHashBank0
//UMCCH5_3_AddrHashBank1
//UMCCH5_3_AddrHashBank2
//UMCCH5_3_AddrHashBank3
//UMCCH5_3_AddrHashBank4
//UMCCH5_3_AddrHashBank5
//UMCCH5_3_EccErrCntSel
//UMCCH5_3_EccErrCnt
//UMCCH5_3_PerfMonCtlClk
//UMCCH5_3_PerfMonCtrClk_Lo
//UMCCH5_3_PerfMonCtrClk_Hi
//UMCCH5_3_PerfMonCtl1
//UMCCH5_3_PerfMonCtr1_Lo
//UMCCH5_3_PerfMonCtr1_Hi
//UMCCH5_3_PerfMonCtl2
//UMCCH5_3_PerfMonCtr2_Lo
//UMCCH5_3_PerfMonCtr2_Hi
//UMCCH5_3_PerfMonCtl3
//UMCCH5_3_PerfMonCtr3_Lo
//UMCCH5_3_PerfMonCtr3_Hi
//UMCCH5_3_PerfMonCtl4
//UMCCH5_3_PerfMonCtr4_Lo
//UMCCH5_3_PerfMonCtr4_Hi
//UMCCH5_3_PerfMonCtl5
//UMCCH5_3_PerfMonCtr5_Lo
//UMCCH5_3_PerfMonCtr5_Hi
//UMCCH5_3_PerfMonCtl6
//UMCCH5_3_PerfMonCtr6_Lo
//UMCCH5_3_PerfMonCtr6_Hi
//UMCCH5_3_PerfMonCtl7
//UMCCH5_3_PerfMonCtr7_Lo
//UMCCH5_3_PerfMonCtr7_Hi
//UMCCH5_3_PerfMonCtl8
//UMCCH5_3_PerfMonCtr8_Lo
//UMCCH5_3_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc3_umcch6_umcchdec
//UMCCH6_3_BaseAddrCS0
//UMCCH6_3_AddrMaskCS01
//UMCCH6_3_AddrSelCS01
//UMCCH6_3_AddrHashBank0
//UMCCH6_3_AddrHashBank1
//UMCCH6_3_AddrHashBank2
//UMCCH6_3_AddrHashBank3
//UMCCH6_3_AddrHashBank4
//UMCCH6_3_AddrHashBank5
//UMCCH6_3_EccErrCntSel
//UMCCH6_3_EccErrCnt
//UMCCH6_3_PerfMonCtlClk
//UMCCH6_3_PerfMonCtrClk_Lo
//UMCCH6_3_PerfMonCtrClk_Hi
//UMCCH6_3_PerfMonCtl1
//UMCCH6_3_PerfMonCtr1_Lo
//UMCCH6_3_PerfMonCtr1_Hi
//UMCCH6_3_PerfMonCtl2
//UMCCH6_3_PerfMonCtr2_Lo
//UMCCH6_3_PerfMonCtr2_Hi
//UMCCH6_3_PerfMonCtl3
//UMCCH6_3_PerfMonCtr3_Lo
//UMCCH6_3_PerfMonCtr3_Hi
//UMCCH6_3_PerfMonCtl4
//UMCCH6_3_PerfMonCtr4_Lo
//UMCCH6_3_PerfMonCtr4_Hi
//UMCCH6_3_PerfMonCtl5
//UMCCH6_3_PerfMonCtr5_Lo
//UMCCH6_3_PerfMonCtr5_Hi
//UMCCH6_3_PerfMonCtl6
//UMCCH6_3_PerfMonCtr6_Lo
//UMCCH6_3_PerfMonCtr6_Hi
//UMCCH6_3_PerfMonCtl7
//UMCCH6_3_PerfMonCtr7_Lo
//UMCCH6_3_PerfMonCtr7_Hi
//UMCCH6_3_PerfMonCtl8
//UMCCH6_3_PerfMonCtr8_Lo
//UMCCH6_3_PerfMonCtr8_Hi


// addressBlock: umc_w_phy_umc3_umcch7_umcchdec
//UMCCH7_3_BaseAddrCS0
//UMCCH7_3_AddrMaskCS01
//UMCCH7_3_AddrSelCS01
//UMCCH7_3_AddrHashBank0
//UMCCH7_3_AddrHashBank1
//UMCCH7_3_AddrHashBank2
//UMCCH7_3_AddrHashBank3
//UMCCH7_3_AddrHashBank4
//UMCCH7_3_AddrHashBank5
//UMCCH7_3_EccErrCntSel
//UMCCH7_3_EccErrCnt
//UMCCH7_3_PerfMonCtlClk
//UMCCH7_3_PerfMonCtrClk_Lo
//UMCCH7_3_PerfMonCtrClk_Hi
//UMCCH7_3_PerfMonCtl1
//UMCCH7_3_PerfMonCtr1_Lo
//UMCCH7_3_PerfMonCtr1_Hi
//UMCCH7_3_PerfMonCtl2
//UMCCH7_3_PerfMonCtr2_Lo
//UMCCH7_3_PerfMonCtr2_Hi
//UMCCH7_3_PerfMonCtl3
//UMCCH7_3_PerfMonCtr3_Lo
//UMCCH7_3_PerfMonCtr3_Hi
//UMCCH7_3_PerfMonCtl4
//UMCCH7_3_PerfMonCtr4_Lo
//UMCCH7_3_PerfMonCtr4_Hi
//UMCCH7_3_PerfMonCtl5
//UMCCH7_3_PerfMonCtr5_Lo
//UMCCH7_3_PerfMonCtr5_Hi
//UMCCH7_3_PerfMonCtl6
//UMCCH7_3_PerfMonCtr6_Lo
//UMCCH7_3_PerfMonCtr6_Hi
//UMCCH7_3_PerfMonCtl7
//UMCCH7_3_PerfMonCtr7_Lo
//UMCCH7_3_PerfMonCtr7_Hi
//UMCCH7_3_PerfMonCtl8
//UMCCH7_3_PerfMonCtr8_Lo
//UMCCH7_3_PerfMonCtr8_Hi


#endif
