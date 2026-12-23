/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/hdp/hdp_7_0_0_sh_mask.h. */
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
#ifndef _hdp_7_0_0_SH_MASK_HEADER


// addressBlock: hdp_hdpdec
//HDP_MMHUB_TLVL
//HDP_MMHUB_UNITID
//HDP_NONSURFACE_BASE
//HDP_NONSURFACE_INFO
//HDP_NONSURFACE_BASE_HI
//HDP_SURFACE_WRITE_FLAGS
//HDP_SURFACE_READ_FLAGS
//HDP_SURFACE_WRITE_FLAGS_CLR
//HDP_SURFACE_READ_FLAGS_CLR
//HDP_NONSURF_FLAGS
//HDP_NONSURF_FLAGS_CLR
//HDP_SW_SEMAPHORE
//HDP_DEBUG0
//HDP_LAST_SURFACE_HIT
//HDP_OUTSTANDING_REQ
//HDP_HOST_PATH_CNTL
//HDP_MISC_CNTL
#define HDP_MISC_CNTL__READ_BUFFER_WATERMARK__SHIFT                                                           0xe
#define HDP_MISC_CNTL__READ_BUFFER_WATERMARK_MASK                                                             0x0000C000L
//HDP_MEM_POWER_CTRL
#define HDP_MEM_POWER_CTRL__ATOMIC_MEM_POWER_CTRL_EN__SHIFT                                                   0x0
#define HDP_MEM_POWER_CTRL__ATOMIC_MEM_POWER_LS_EN__SHIFT                                                     0x1
#define HDP_MEM_POWER_CTRL__ATOMIC_MEM_POWER_DS_EN__SHIFT                                                     0x2
#define HDP_MEM_POWER_CTRL__ATOMIC_MEM_POWER_SD_EN__SHIFT                                                     0x3
#define HDP_MEM_POWER_CTRL__RC_MEM_POWER_CTRL_EN__SHIFT                                                       0x10
#define HDP_MEM_POWER_CTRL__RC_MEM_POWER_LS_EN__SHIFT                                                         0x11
#define HDP_MEM_POWER_CTRL__RC_MEM_POWER_DS_EN__SHIFT                                                         0x12
#define HDP_MEM_POWER_CTRL__RC_MEM_POWER_SD_EN__SHIFT                                                         0x13
#define HDP_MEM_POWER_CTRL__ATOMIC_MEM_POWER_CTRL_EN_MASK                                                     0x00000001L
#define HDP_MEM_POWER_CTRL__ATOMIC_MEM_POWER_LS_EN_MASK                                                       0x00000002L
#define HDP_MEM_POWER_CTRL__ATOMIC_MEM_POWER_DS_EN_MASK                                                       0x00000004L
#define HDP_MEM_POWER_CTRL__ATOMIC_MEM_POWER_SD_EN_MASK                                                       0x00000008L
#define HDP_MEM_POWER_CTRL__RC_MEM_POWER_CTRL_EN_MASK                                                         0x00010000L
#define HDP_MEM_POWER_CTRL__RC_MEM_POWER_LS_EN_MASK                                                           0x00020000L
#define HDP_MEM_POWER_CTRL__RC_MEM_POWER_DS_EN_MASK                                                           0x00040000L
#define HDP_MEM_POWER_CTRL__RC_MEM_POWER_SD_EN_MASK                                                           0x00080000L
//HDP_CLK_CNTL
#define HDP_CLK_CNTL__ATOMIC_MEM_CLK_SOFT_OVERRIDE__SHIFT                                                     0x1a
#define HDP_CLK_CNTL__RC_MEM_CLK_SOFT_OVERRIDE__SHIFT                                                         0x1b
#define HDP_CLK_CNTL__ATOMIC_MEM_CLK_SOFT_OVERRIDE_MASK                                                       0x04000000L
#define HDP_CLK_CNTL__RC_MEM_CLK_SOFT_OVERRIDE_MASK                                                           0x08000000L
#define HDP_CLK_CNTL__DBUS_CLK_SOFT_OVERRIDE_MASK                                                             0x10000000L
#define HDP_CLK_CNTL__DYN_CLK_SOFT_OVERRIDE_MASK                                                              0x20000000L
#define HDP_CLK_CNTL__XDP_REG_CLK_SOFT_OVERRIDE_MASK                                                          0x40000000L
#define HDP_CLK_CNTL__HDP_REG_CLK_SOFT_OVERRIDE_MASK                                                          0x80000000L
//HDP_MMHUB_CNTL
#define HDP_MMHUB_CNTL__HDP_MMHUB_GCC__SHIFT                                                                  0x1
#define HDP_MMHUB_CNTL__HDP_MMHUB_GCC_MASK                                                                    0x00000002L
//HDP_XDP_BUSY_STS
//HDP_XDP_MMHUB_ERROR
//HDP_XDP_MMHUB_ERROR_CLR
//HDP_VERSION
//HDP_MEMIO_CNTL
//HDP_MEMIO_ADDR
//HDP_MEMIO_STATUS
//HDP_MEMIO_WR_DATA
//HDP_MEMIO_RD_DATA
//HDP_XDP_DIRECT2HDP_FIRST
//HDP_XDP_D2H_FLUSH
//HDP_XDP_D2H_BAR_UPDATE
//HDP_XDP_D2H_RSVD_3
//HDP_XDP_D2H_RSVD_4
//HDP_XDP_D2H_RSVD_5
//HDP_XDP_D2H_RSVD_6
//HDP_XDP_D2H_RSVD_7
//HDP_XDP_D2H_RSVD_8
//HDP_XDP_D2H_RSVD_9
//HDP_XDP_D2H_RSVD_10
//HDP_XDP_D2H_RSVD_11
//HDP_XDP_D2H_RSVD_12
//HDP_XDP_D2H_RSVD_13
//HDP_XDP_D2H_RSVD_14
//HDP_XDP_D2H_RSVD_15
//HDP_XDP_D2H_RSVD_16
//HDP_XDP_D2H_RSVD_17
//HDP_XDP_D2H_RSVD_18
//HDP_XDP_D2H_RSVD_19
//HDP_XDP_D2H_RSVD_20
//HDP_XDP_D2H_RSVD_21
//HDP_XDP_D2H_RSVD_22
//HDP_XDP_D2H_RSVD_23
//HDP_XDP_D2H_RSVD_24
//HDP_XDP_D2H_RSVD_25
//HDP_XDP_D2H_RSVD_26
//HDP_XDP_D2H_RSVD_27
//HDP_XDP_D2H_RSVD_28
//HDP_XDP_D2H_RSVD_29
//HDP_XDP_D2H_RSVD_30
//HDP_XDP_D2H_RSVD_31
//HDP_XDP_D2H_RSVD_32
//HDP_XDP_D2H_RSVD_33
//HDP_XDP_D2H_RSVD_34
//HDP_XDP_DIRECT2HDP_LAST
//HDP_XDP_P2P_BAR_CFG
//HDP_XDP_P2P_MBX_OFFSET
//HDP_XDP_P2P_MBX_ADDR0
//HDP_XDP_P2P_MBX_ADDR1
//HDP_XDP_P2P_MBX_ADDR2
//HDP_XDP_P2P_MBX_ADDR3
//HDP_XDP_P2P_MBX_ADDR4
//HDP_XDP_P2P_MBX_ADDR5
//HDP_XDP_P2P_MBX_ADDR6
//HDP_XDP_HDP_MBX_MC_CFG
//HDP_XDP_HDP_MC_CFG
//HDP_XDP_HST_CFG
//HDP_XDP_HDP_IPH_CFG
//HDP_XDP_P2P_BAR0
//HDP_XDP_P2P_BAR1
//HDP_XDP_P2P_BAR2
//HDP_XDP_P2P_BAR3
//HDP_XDP_P2P_BAR4
//HDP_XDP_P2P_BAR5
//HDP_XDP_P2P_BAR6
//HDP_XDP_P2P_BAR7
//HDP_XDP_FLUSH_ARMED_STS
//HDP_XDP_FLUSH_CNTR0_STS
//HDP_XDP_STICKY
//HDP_XDP_CHKN
//HDP_XDP_BARS_ADDR_39_36
//HDP_XDP_MC_VM_FB_LOCATION_BASE
//HDP_XDP_GPU_IOV_VIOLATION_LOG
//HDP_XDP_GPU_IOV_VIOLATION_LOG2

#endif
