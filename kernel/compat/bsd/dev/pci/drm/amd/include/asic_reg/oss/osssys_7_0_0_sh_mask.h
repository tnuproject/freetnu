/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/oss/osssys_7_0_0_sh_mask.h. */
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
#ifndef _osssys_7_0_0_SH_MASK_HEADER


// addressBlock: osssys_osssysdec
//IH_VMID_0_LUT
//IH_VMID_1_LUT
//IH_VMID_2_LUT
//IH_VMID_3_LUT
//IH_VMID_4_LUT
//IH_VMID_5_LUT
//IH_VMID_6_LUT
//IH_VMID_7_LUT
//IH_VMID_8_LUT
//IH_VMID_9_LUT
//IH_VMID_10_LUT
//IH_VMID_11_LUT
//IH_VMID_12_LUT
//IH_VMID_13_LUT
//IH_VMID_14_LUT
//IH_VMID_15_LUT
//IH_VMID_0_LUT_MM
//IH_VMID_1_LUT_MM
//IH_VMID_2_LUT_MM
//IH_VMID_3_LUT_MM
//IH_VMID_4_LUT_MM
//IH_VMID_5_LUT_MM
//IH_VMID_6_LUT_MM
//IH_VMID_7_LUT_MM
//IH_VMID_8_LUT_MM
//IH_VMID_9_LUT_MM
//IH_VMID_10_LUT_MM
//IH_VMID_11_LUT_MM
//IH_VMID_12_LUT_MM
//IH_VMID_13_LUT_MM
//IH_VMID_14_LUT_MM
//IH_VMID_15_LUT_MM
//IH_COOKIE_0
//IH_COOKIE_1
//IH_COOKIE_2
//IH_COOKIE_3
//IH_COOKIE_4
//IH_COOKIE_5
//IH_COOKIE_6
//IH_COOKIE_7
//IH_REGISTER_LAST_PART0
//IH_RB_CNTL
#define IH_RB_CNTL__RB_ENABLE__SHIFT                                                                          0x0
#define IH_RB_CNTL__RB_SIZE__SHIFT                                                                            0x1
#define IH_RB_CNTL__WPTR_WRITEBACK_ENABLE__SHIFT                                                              0x8
#define IH_RB_CNTL__RB_FULL_DRAIN_ENABLE__SHIFT                                                               0x9
#define IH_RB_CNTL__WPTR_OVERFLOW_ENABLE__SHIFT                                                               0x10
#define IH_RB_CNTL__ENABLE_INTR__SHIFT                                                                        0x11
#define IH_RB_CNTL__MC_SNOOP__SHIFT                                                                           0x14
#define IH_RB_CNTL__RPTR_REARM__SHIFT                                                                         0x15
#define IH_RB_CNTL__MC_RO__SHIFT                                                                              0x16
#define IH_RB_CNTL__MC_VMID__SHIFT                                                                            0x18
#define IH_RB_CNTL__MC_SPACE__SHIFT                                                                           0x1c
#define IH_RB_CNTL__WPTR_OVERFLOW_CLEAR__SHIFT                                                                0x1f
#define IH_RB_CNTL__RB_ENABLE_MASK                                                                            0x00000001L
#define IH_RB_CNTL__RB_SIZE_MASK                                                                              0x0000003EL
#define IH_RB_CNTL__WPTR_WRITEBACK_ENABLE_MASK                                                                0x00000100L
#define IH_RB_CNTL__RB_FULL_DRAIN_ENABLE_MASK                                                                 0x00000200L
#define IH_RB_CNTL__WPTR_OVERFLOW_ENABLE_MASK                                                                 0x00010000L
#define IH_RB_CNTL__ENABLE_INTR_MASK                                                                          0x00020000L
#define IH_RB_CNTL__MC_SNOOP_MASK                                                                             0x00100000L
#define IH_RB_CNTL__RPTR_REARM_MASK                                                                           0x00200000L
#define IH_RB_CNTL__MC_RO_MASK                                                                                0x00400000L
#define IH_RB_CNTL__MC_VMID_MASK                                                                              0x0F000000L
#define IH_RB_CNTL__MC_SPACE_MASK                                                                             0x70000000L
#define IH_RB_CNTL__WPTR_OVERFLOW_CLEAR_MASK                                                                  0x80000000L
//IH_RB_RPTR
//IH_RB_WPTR
#define IH_RB_WPTR__RB_OVERFLOW__SHIFT                                                                        0x0
#define IH_RB_WPTR__RB_OVERFLOW_MASK                                                                          0x00000001L
//IH_RB_BASE
//IH_RB_BASE_HI
//IH_RB_WPTR_ADDR_HI
//IH_RB_WPTR_ADDR_LO
//IH_DOORBELL_RPTR
#define IH_DOORBELL_RPTR__OFFSET__SHIFT                                                                       0x0
#define IH_DOORBELL_RPTR__ENABLE__SHIFT                                                                       0x1c
#define IH_DOORBELL_RPTR__OFFSET_MASK                                                                         0x03FFFFFFL
#define IH_DOORBELL_RPTR__ENABLE_MASK                                                                         0x10000000L
//IH_DOORBELL_RETRY_CAM
//IH_RB_CNTL_RING1
#define IH_RB_CNTL_RING1__RB_USED_INT_THRESHOLD__SHIFT                                                        0xc
#define IH_RB_CNTL_RING1__RB_USED_INT_THRESHOLD_MASK                                                          0x0000F000L
//IH_RB_RPTR_RING1
//IH_RB_WPTR_RING1
//IH_RB_BASE_RING1
//IH_RB_BASE_HI_RING1
//IH_DOORBELL_RPTR_RING1
//IH_RETRY_CAM_ACK
//IH_VERSION
//IH_CNTL
//IH_CLK_CTRL
#define IH_CLK_CTRL__IH_RETRY_INT_CAM_MEM_CLK_SOFT_OVERRIDE__SHIFT                                            0x19
#define IH_CLK_CTRL__IH_BUFFER_MEM_CLK_SOFT_OVERRIDE__SHIFT                                                   0x1a
#define IH_CLK_CTRL__DBUS_MUX_CLK_SOFT_OVERRIDE__SHIFT                                                        0x1b
#define IH_CLK_CTRL__OSSSYS_SHARE_CLK_SOFT_OVERRIDE__SHIFT                                                    0x1c
#define IH_CLK_CTRL__LIMIT_SMN_CLK_SOFT_OVERRIDE__SHIFT                                                       0x1d
#define IH_CLK_CTRL__DYN_CLK_SOFT_OVERRIDE__SHIFT                                                             0x1e
#define IH_CLK_CTRL__REG_CLK_SOFT_OVERRIDE__SHIFT                                                             0x1f
#define IH_CLK_CTRL__IH_RETRY_INT_CAM_MEM_CLK_SOFT_OVERRIDE_MASK                                              0x02000000L
#define IH_CLK_CTRL__IH_BUFFER_MEM_CLK_SOFT_OVERRIDE_MASK                                                     0x04000000L
#define IH_CLK_CTRL__DBUS_MUX_CLK_SOFT_OVERRIDE_MASK                                                          0x08000000L
#define IH_CLK_CTRL__OSSSYS_SHARE_CLK_SOFT_OVERRIDE_MASK                                                      0x10000000L
#define IH_CLK_CTRL__LIMIT_SMN_CLK_SOFT_OVERRIDE_MASK                                                         0x20000000L
#define IH_CLK_CTRL__DYN_CLK_SOFT_OVERRIDE_MASK                                                               0x40000000L
#define IH_CLK_CTRL__REG_CLK_SOFT_OVERRIDE_MASK                                                               0x80000000L
//IH_STORM_CLIENT_LIST_CNTL
#define IH_STORM_CLIENT_LIST_CNTL__CLIENT18_IS_STORM_CLIENT__SHIFT                                            0x12
#define IH_STORM_CLIENT_LIST_CNTL__CLIENT18_IS_STORM_CLIENT_MASK                                              0x00040000L
//IH_LIMIT_INT_RATE_CNTL
//IH_RETRY_INT_CAM_CNTL
#define IH_RETRY_INT_CAM_CNTL__ENABLE__SHIFT                                                                  0x10
#define IH_RETRY_INT_CAM_CNTL__ENABLE_MASK                                                                    0x00010000L
//IH_MEM_POWER_CTRL
#define IH_MEM_POWER_CTRL__IH_BUFFER_MEM_POWER_CTRL_EN__SHIFT                                                 0x0
#define IH_MEM_POWER_CTRL__IH_BUFFER_MEM_POWER_LS_EN__SHIFT                                                   0x1
#define IH_MEM_POWER_CTRL__IH_BUFFER_MEM_POWER_DS_EN__SHIFT                                                   0x2
#define IH_MEM_POWER_CTRL__IH_BUFFER_MEM_POWER_SD_EN__SHIFT                                                   0x3
#define IH_MEM_POWER_CTRL__IH_RETRY_INT_CAM_MEM_POWER_LS_EN__SHIFT                                            0x11
#define IH_MEM_POWER_CTRL__IH_RETRY_INT_CAM_MEM_POWER_DS_EN__SHIFT                                            0x12
#define IH_MEM_POWER_CTRL__IH_RETRY_INT_CAM_MEM_POWER_SD_EN__SHIFT                                            0x13
#define IH_MEM_POWER_CTRL__IH_BUFFER_MEM_POWER_CTRL_EN_MASK                                                   0x00000001L
#define IH_MEM_POWER_CTRL__IH_BUFFER_MEM_POWER_LS_EN_MASK                                                     0x00000002L
#define IH_MEM_POWER_CTRL__IH_BUFFER_MEM_POWER_DS_EN_MASK                                                     0x00000004L
#define IH_MEM_POWER_CTRL__IH_BUFFER_MEM_POWER_SD_EN_MASK                                                     0x00000008L
#define IH_MEM_POWER_CTRL__IH_RETRY_INT_CAM_MEM_POWER_LS_EN_MASK                                              0x00020000L
#define IH_MEM_POWER_CTRL__IH_RETRY_INT_CAM_MEM_POWER_DS_EN_MASK                                              0x00040000L
#define IH_MEM_POWER_CTRL__IH_RETRY_INT_CAM_MEM_POWER_SD_EN_MASK                                              0x00080000L
//IH_MEM_POWER_CTRL2
//IH_CNTL2
#define IH_CNTL2__SELF_IV_FORCE_WPTR_UPDATE_TIMEOUT__SHIFT                                                    0x0
#define IH_CNTL2__SELF_IV_FORCE_WPTR_UPDATE_ENABLE__SHIFT                                                     0x8
#define IH_CNTL2__SELF_IV_FORCE_WPTR_UPDATE_TIMEOUT_MASK                                                      0x0000001FL
#define IH_CNTL2__SELF_IV_FORCE_WPTR_UPDATE_ENABLE_MASK                                                       0x00000100L
//IH_STATUS
//IH_PERFMON_CNTL
//IH_PERFCOUNTER0_RESULT
//IH_PERFCOUNTER1_RESULT
//IH_DSM_MATCH_VALUE_BIT_31_0
//IH_DSM_MATCH_VALUE_BIT_63_32
//IH_DSM_MATCH_VALUE_BIT_95_64
//IH_DSM_MATCH_FIELD_CONTROL
//IH_DSM_MATCH_DATA_CONTROL
//IH_DSM_MATCH_FCN_ID
//IH_VF_RB_STATUS
//IH_VF_RB_STATUS2
//IH_VF_RB1_STATUS
//IH_VF_RB1_STATUS2
//IH_RB_STATUS
//IH_INT_FLOOD_CNTL
#define IH_INT_FLOOD_CNTL__FLOOD_CNTL_ENABLE__SHIFT                                                           0x3
#define IH_INT_FLOOD_CNTL__FLOOD_CNTL_ENABLE_MASK                                                             0x00000008L
//IH_RB0_INT_FLOOD_STATUS
//IH_RB1_INT_FLOOD_STATUS
//IH_INT_FLOOD_STATUS
//IH_INT_FLAGS
//IH_SCRATCH
//IH_CLIENT_CREDIT_ERROR
//IH_GPU_IOV_VIOLATION_LOG
//IH_GPU_IOV_VIOLATION_LOG2
//IH_COOKIE_REC_VIOLATION_LOG
//IH_CREDIT_STATUS
//IH_MMHUB_ERROR
//IH_VF_RB_STATUS3
//IH_VF_RB_STATUS4
//IH_VF_RB1_STATUS3
//IH_MSI_STORM_CTRL
#define IH_MSI_STORM_CTRL__DELAY__SHIFT                                                                       0x0
#define IH_MSI_STORM_CTRL__DELAY_MASK                                                                         0x00000FFFL
//IH_MSI_STORM_CLIENT_INDEX
//IH_MSI_STORM_CLIENT_DATA
//IH_LAST_INT_INFO0
//IH_LAST_INT_INFO1
//IH_LAST_INT_INFO2
//IH_REGISTER_LAST_PART2
//SEM_MAILBOX
//SEM_MAILBOX_CLEAR
//SEM_REGISTER_LAST_PART2
//IH_ACTIVE_FCN_ID
//IH_VIRT_RESET_REQ
//IH_CLIENT_CFG
//IH_RING1_CLIENT_CFG_INDEX
#define IH_RING1_CLIENT_CFG_INDEX__INDEX__SHIFT                                                               0x0
#define IH_RING1_CLIENT_CFG_INDEX__INDEX_MASK                                                                 0x00000007L
//IH_RING1_CLIENT_CFG_DATA
#define IH_RING1_CLIENT_CFG_DATA__CLIENT_ID__SHIFT                                                            0x0
#define IH_RING1_CLIENT_CFG_DATA__SOURCE_ID__SHIFT                                                            0x8
#define IH_RING1_CLIENT_CFG_DATA__SOURCE_ID_MATCH_ENABLE__SHIFT                                               0x10
#define IH_RING1_CLIENT_CFG_DATA__CLIENT_ID_MASK                                                              0x000000FFL
#define IH_RING1_CLIENT_CFG_DATA__SOURCE_ID_MASK                                                              0x0000FF00L
#define IH_RING1_CLIENT_CFG_DATA__SOURCE_ID_MATCH_ENABLE_MASK                                                 0x00010000L
//IH_CLIENT_CFG_INDEX
//IH_CLIENT_CFG_DATA
#define IH_CLIENT_CFG_DATA__CLIENT_TYPE__SHIFT                                                                0x12
#define IH_CLIENT_CFG_DATA__CLIENT_TYPE_MASK                                                                  0x000C0000L
//IH_CLIENT_CFG_DATA2
//IH_CID_REMAP_INDEX
//IH_CID_REMAP_DATA
//IH_CHICKEN
#define IH_CHICKEN__MC_SPACE_GPA_ENABLE__SHIFT                                                                0x4
#define IH_CHICKEN__MC_SPACE_GPA_ENABLE_MASK                                                                  0x00000010L
//IH_INT_DROP_CNTL
//IH_INT_DROP_MATCH_VALUE0
//IH_INT_DROP_MATCH_VALUE1
//IH_INT_DROP_MATCH_MASK0
//IH_INT_DROP_MATCH_MASK1
//IH_MMHUB_CNTL
//IH_REGISTER_LAST_PART1

#endif
