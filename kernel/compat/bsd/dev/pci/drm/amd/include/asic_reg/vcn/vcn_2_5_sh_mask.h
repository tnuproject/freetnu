/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/vcn/vcn_2_5_sh_mask.h. */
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

#ifndef _vcn_2_5_SH_MASK_HEADER

// addressBlock: uvd0_mmsch_dec
//MMSCH_UCODE_ADDR
//MMSCH_UCODE_DATA
//MMSCH_SRAM_ADDR
//MMSCH_SRAM_DATA
//MMSCH_VF_SRAM_OFFSET
//MMSCH_DB_SRAM_OFFSET
//MMSCH_CTX_SRAM_OFFSET
//MMSCH_CTL
//MMSCH_INTR
//MMSCH_INTR_ACK
//MMSCH_INTR_STATUS
//MMSCH_VF_VMID
#define MMSCH_VF_VMID__VF_CTX_VMID__SHIFT                                                                     0x0
#define MMSCH_VF_VMID__VF_CTX_VMID_MASK                                                                       0x0000001FL
//MMSCH_VF_CTX_ADDR_LO
//MMSCH_VF_CTX_ADDR_HI
//MMSCH_VF_CTX_SIZE
//MMSCH_VF_GPCOM_ADDR_LO
//MMSCH_VF_GPCOM_ADDR_HI
//MMSCH_VF_GPCOM_SIZE
//MMSCH_VF_MAILBOX_HOST
//MMSCH_VF_MAILBOX_RESP
//MMSCH_VF_MAILBOX_0
//MMSCH_VF_MAILBOX_0_RESP
//MMSCH_VF_MAILBOX_1
//MMSCH_VF_MAILBOX_1_RESP
//MMSCH_CNTL
//MMSCH_NONCACHE_OFFSET0
//MMSCH_NONCACHE_SIZE0
//MMSCH_NONCACHE_OFFSET1
//MMSCH_NONCACHE_SIZE1
//MMSCH_PROC_STATE1
//MMSCH_LAST_MC_ADDR
//MMSCH_LAST_MEM_ACCESS_HI
//MMSCH_LAST_MEM_ACCESS_LO
//MMSCH_IOV_ACTIVE_FCN_ID
//MMSCH_SCRATCH_0
//MMSCH_SCRATCH_1
//MMSCH_GPUIOV_SCH_BLOCK_0
//MMSCH_GPUIOV_CMD_CONTROL_0
//MMSCH_GPUIOV_CMD_STATUS_0
//MMSCH_GPUIOV_VM_BUSY_STATUS_0
//MMSCH_GPUIOV_ACTIVE_FCNS_0
//MMSCH_GPUIOV_ACTIVE_FCN_ID_0
//MMSCH_GPUIOV_DW6_0
//MMSCH_GPUIOV_DW7_0
//MMSCH_GPUIOV_DW8_0
//MMSCH_GPUIOV_SCH_BLOCK_1
//MMSCH_GPUIOV_CMD_CONTROL_1
//MMSCH_GPUIOV_CMD_STATUS_1
//MMSCH_GPUIOV_VM_BUSY_STATUS_1
//MMSCH_GPUIOV_ACTIVE_FCNS_1
//MMSCH_GPUIOV_ACTIVE_FCN_ID_1
//MMSCH_GPUIOV_DW6_1
//MMSCH_GPUIOV_DW7_1
//MMSCH_GPUIOV_DW8_1
//MMSCH_GPUIOV_CNTXT
//MMSCH_SCRATCH_2
//MMSCH_SCRATCH_3
//MMSCH_SCRATCH_4
//MMSCH_SCRATCH_5
//MMSCH_SCRATCH_6
//MMSCH_SCRATCH_7
//MMSCH_VFID_FIFO_HEAD_0
//MMSCH_VFID_FIFO_TAIL_0
//MMSCH_VFID_FIFO_HEAD_1
//MMSCH_VFID_FIFO_TAIL_1
//MMSCH_NACK_STATUS
//MMSCH_VF_MAILBOX0_DATA
//MMSCH_VF_MAILBOX1_DATA
//MMSCH_GPUIOV_SCH_BLOCK_IP_0
//MMSCH_GPUIOV_CMD_STATUS_IP_0
//MMSCH_GPUIOV_ACTIVE_FCN_ID_IP_0
//MMSCH_GPUIOV_SCH_BLOCK_IP_1
//MMSCH_GPUIOV_CMD_STATUS_IP_1
//MMSCH_GPUIOV_ACTIVE_FCN_ID_IP_1
//MMSCH_GPUIOV_CNTXT_IP
//MMSCH_GPUIOV_SCH_BLOCK_2
//MMSCH_GPUIOV_CMD_CONTROL_2
//MMSCH_GPUIOV_CMD_STATUS_2
//MMSCH_GPUIOV_VM_BUSY_STATUS_2
//MMSCH_GPUIOV_ACTIVE_FCNS_2
//MMSCH_GPUIOV_ACTIVE_FCN_ID_2
//MMSCH_GPUIOV_DW6_2
//MMSCH_GPUIOV_DW7_2
//MMSCH_GPUIOV_DW8_2
//MMSCH_GPUIOV_SCH_BLOCK_IP_2
//MMSCH_GPUIOV_CMD_STATUS_IP_2
//MMSCH_GPUIOV_ACTIVE_FCN_ID_IP_2
//MMSCH_VFID_FIFO_HEAD_2
//MMSCH_VFID_FIFO_TAIL_2
//MMSCH_VM_BUSY_STATUS_0
//MMSCH_VM_BUSY_STATUS_1
//MMSCH_VM_BUSY_STATUS_2


// addressBlock: uvd0_jpegnpdec
//UVD_JPEG_CNTL
//UVD_JPEG_RB_BASE
//UVD_JPEG_RB_WPTR
//UVD_JPEG_RB_RPTR
//UVD_JPEG_RB_SIZE
//UVD_JPEG_DEC_SCRATCH0
//UVD_JPEG_INT_EN
//UVD_JPEG_INT_STAT
//UVD_JPEG_PITCH
//UVD_JPEG_UV_PITCH
//JPEG_DEC_Y_GFX8_TILING_SURFACE
//JPEG_DEC_UV_GFX8_TILING_SURFACE
//JPEG_DEC_GFX8_ADDR_CONFIG
//JPEG_DEC_Y_GFX10_TILING_SURFACE
//JPEG_DEC_UV_GFX10_TILING_SURFACE
//JPEG_DEC_GFX10_ADDR_CONFIG
//JPEG_DEC_ADDR_MODE
//UVD_JPEG_OUTPUT_XY
//UVD_JPEG_GPCOM_CMD
//UVD_JPEG_GPCOM_DATA0
//UVD_JPEG_GPCOM_DATA1
//UVD_JPEG_SCRATCH1
//UVD_JPEG_DEC_SOFT_RST


// addressBlock: uvd0_uvd_jpeg_enc_dec
//UVD_JPEG_ENC_INT_EN
//UVD_JPEG_ENC_INT_STATUS
//UVD_JPEG_ENC_ENGINE_CNTL
//UVD_JPEG_ENC_SCRATCH1


// addressBlock: uvd0_uvd_jpeg_enc_sclk_dec
//UVD_JPEG_ENC_STATUS
//UVD_JPEG_ENC_PITCH
//UVD_JPEG_ENC_LUMA_BASE
//UVD_JPEG_ENC_CHROMAU_BASE
//UVD_JPEG_ENC_CHROMAV_BASE
//JPEG_ENC_Y_GFX10_TILING_SURFACE
//JPEG_ENC_UV_GFX10_TILING_SURFACE
//JPEG_ENC_GFX10_ADDR_CONFIG
//JPEG_ENC_ADDR_MODE
//UVD_JPEG_ENC_GPCOM_CMD
//UVD_JPEG_ENC_GPCOM_DATA0
//UVD_JPEG_ENC_GPCOM_DATA1
//UVD_JPEG_ENC_CGC_CNTL
//UVD_JPEG_ENC_SCRATCH0
//UVD_JPEG_ENC_SOFT_RST


// addressBlock: uvd0_uvd_jrbc_dec
//UVD_JRBC_RB_WPTR
//UVD_JRBC_RB_CNTL
#define UVD_JRBC_RB_CNTL__RB_NO_FETCH_MASK                                                                    0x00000001L
#define UVD_JRBC_RB_CNTL__RB_RPTR_WR_EN_MASK                                                                  0x00000002L
//UVD_JRBC_IB_SIZE
//UVD_JRBC_URGENT_CNTL
//UVD_JRBC_RB_REF_DATA
//UVD_JRBC_RB_COND_RD_TIMER
//UVD_JRBC_SOFT_RESET
//UVD_JRBC_STATUS
#define UVD_JRBC_STATUS__RB_JOB_DONE_MASK                                                                     0x00000001L
//UVD_JRBC_RB_RPTR
//UVD_JRBC_RB_BUF_STATUS
//UVD_JRBC_IB_BUF_STATUS
//UVD_JRBC_IB_SIZE_UPDATE
//UVD_JRBC_IB_COND_RD_TIMER
//UVD_JRBC_IB_REF_DATA
//UVD_JPEG_PREEMPT_CMD
//UVD_JPEG_PREEMPT_FENCE_DATA0
//UVD_JPEG_PREEMPT_FENCE_DATA1
//UVD_JRBC_RB_SIZE
//UVD_JRBC_SCRATCH0


// addressBlock: uvd0_uvd_jrbc_enc_dec
//UVD_JRBC_ENC_RB_WPTR
//UVD_JRBC_ENC_RB_CNTL
//UVD_JRBC_ENC_IB_SIZE
//UVD_JRBC_ENC_URGENT_CNTL
//UVD_JRBC_ENC_RB_REF_DATA
//UVD_JRBC_ENC_RB_COND_RD_TIMER
//UVD_JRBC_ENC_SOFT_RESET
//UVD_JRBC_ENC_STATUS
//UVD_JRBC_ENC_RB_RPTR
//UVD_JRBC_ENC_RB_BUF_STATUS
//UVD_JRBC_ENC_IB_BUF_STATUS
//UVD_JRBC_ENC_IB_SIZE_UPDATE
//UVD_JRBC_ENC_IB_COND_RD_TIMER
//UVD_JRBC_ENC_IB_REF_DATA
//UVD_JPEG_ENC_PREEMPT_CMD
//UVD_JPEG_ENC_PREEMPT_FENCE_DATA0
//UVD_JPEG_ENC_PREEMPT_FENCE_DATA1
//UVD_JRBC_ENC_RB_SIZE
//UVD_JRBC_ENC_SCRATCH0


// addressBlock: uvd0_uvd_jmi_dec
//UVD_JMI_CTRL
//UVD_LMI_JRBC_CTRL
//UVD_LMI_JPEG_CTRL
//UVD_JMI_EJRBC_CTRL
//UVD_LMI_EJPEG_CTRL
//UVD_LMI_JRBC_IB_VMID
//UVD_LMI_JRBC_RB_VMID
//UVD_LMI_JPEG_VMID
//UVD_JMI_ENC_JRBC_IB_VMID
//UVD_JMI_ENC_JRBC_RB_VMID
//UVD_JMI_ENC_JPEG_VMID
//UVD_JMI_PERFMON_CTRL
//UVD_JMI_PERFMON_COUNT_LO
//UVD_JMI_PERFMON_COUNT_HI
//UVD_LMI_JPEG_READ_64BIT_BAR_LOW
//UVD_LMI_JPEG_READ_64BIT_BAR_HIGH
//UVD_LMI_JPEG_WRITE_64BIT_BAR_LOW
//UVD_LMI_JPEG_WRITE_64BIT_BAR_HIGH
//UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_LOW
//UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_HIGH
//UVD_LMI_JRBC_RB_64BIT_BAR_LOW
//UVD_LMI_JRBC_RB_64BIT_BAR_HIGH
//UVD_LMI_JRBC_IB_64BIT_BAR_LOW
//UVD_LMI_JRBC_IB_64BIT_BAR_HIGH
//UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_LOW
//UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_HIGH
//UVD_LMI_JRBC_RB_MEM_RD_64BIT_BAR_LOW
//UVD_LMI_JRBC_RB_MEM_RD_64BIT_BAR_HIGH
//UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_LOW
//UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_HIGH
//UVD_LMI_JRBC_IB_MEM_RD_64BIT_BAR_LOW
//UVD_LMI_JRBC_IB_MEM_RD_64BIT_BAR_HIGH
//UVD_LMI_EJPEG_PREEMPT_FENCE_64BIT_BAR_LOW
//UVD_LMI_EJPEG_PREEMPT_FENCE_64BIT_BAR_HIGH
//UVD_LMI_EJRBC_RB_64BIT_BAR_LOW
//UVD_LMI_EJRBC_RB_64BIT_BAR_HIGH
//UVD_LMI_EJRBC_IB_64BIT_BAR_LOW
//UVD_LMI_EJRBC_IB_64BIT_BAR_HIGH
//UVD_LMI_EJRBC_RB_MEM_WR_64BIT_BAR_LOW
//UVD_LMI_EJRBC_RB_MEM_WR_64BIT_BAR_HIGH
//UVD_LMI_EJRBC_RB_MEM_RD_64BIT_BAR_LOW
//UVD_LMI_EJRBC_RB_MEM_RD_64BIT_BAR_HIGH
//UVD_LMI_EJRBC_IB_MEM_WR_64BIT_BAR_LOW
//UVD_LMI_EJRBC_IB_MEM_WR_64BIT_BAR_HIGH
//UVD_LMI_EJRBC_IB_MEM_RD_64BIT_BAR_LOW
//UVD_LMI_EJRBC_IB_MEM_RD_64BIT_BAR_HIGH
//UVD_LMI_JPEG_PREEMPT_VMID
//UVD_LMI_ENC_JPEG_PREEMPT_VMID
//UVD_LMI_JPEG2_VMID
//UVD_LMI_JPEG2_READ_64BIT_BAR_LOW
//UVD_LMI_JPEG2_READ_64BIT_BAR_HIGH
//UVD_LMI_JPEG2_WRITE_64BIT_BAR_LOW
//UVD_LMI_JPEG2_WRITE_64BIT_BAR_HIGH
//UVD_LMI_JPEG_CTRL2
//UVD_JMI_DEC_SWAP_CNTL
//UVD_JMI_ENC_SWAP_CNTL
//UVD_JMI_CNTL
#define UVD_JMI_CNTL__SOFT_RESET_MASK                                                                         0x00000001L
//UVD_JMI_HUFF_FENCE_64BIT_BAR_LOW
//UVD_JMI_HUFF_FENCE_64BIT_BAR_HIGH
//UVD_JMI_DEC_SWAP_CNTL2


// addressBlock: uvd0_uvd_jpeg_common_dec
//JPEG_SOFT_RESET_STATUS
//JPEG_SYS_INT_EN
#define JPEG_SYS_INT_EN__DJRBC_MASK                                                                           0x00000002L
//JPEG_SYS_INT_STATUS
//JPEG_SYS_INT_ACK
//JPEG_MASTINT_EN
//JPEG_IH_CTRL
#define JPEG_IH_CTRL__IH_VMID__SHIFT                                                                          0x3
//JRBBM_ARB_CTRL


// addressBlock: uvd0_uvd_jpeg_common_sclk_dec
//JPEG_CGC_GATE
#define JPEG_CGC_GATE__JPEG_DEC_MASK                                                                          0x00000001L
#define JPEG_CGC_GATE__JPEG2_DEC_MASK                                                                         0x00000002L
#define JPEG_CGC_GATE__JPEG_ENC_MASK                                                                          0x00000004L
#define JPEG_CGC_GATE__JMCIF_MASK                                                                             0x00000008L
#define JPEG_CGC_GATE__JRBBM_MASK                                                                             0x00000010L
//JPEG_CGC_CTRL
#define JPEG_CGC_CTRL__DYN_CLOCK_MODE__SHIFT                                                                  0x0
#define JPEG_CGC_CTRL__CLK_GATE_DLY_TIMER__SHIFT                                                              0x1
#define JPEG_CGC_CTRL__CLK_OFF_DELAY__SHIFT                                                                   0x5
#define JPEG_CGC_CTRL__DYN_CLOCK_MODE_MASK                                                                    0x00000001L
#define JPEG_CGC_CTRL__JPEG_DEC_MODE_MASK                                                                     0x00010000L
#define JPEG_CGC_CTRL__JPEG2_DEC_MODE_MASK                                                                    0x00020000L
#define JPEG_CGC_CTRL__JPEG_ENC_MODE_MASK                                                                     0x00040000L
#define JPEG_CGC_CTRL__JMCIF_MODE_MASK                                                                        0x00080000L
#define JPEG_CGC_CTRL__JRBBM_MODE_MASK                                                                        0x00100000L
//JPEG_CGC_STATUS
//JPEG_COMN_CGC_MEM_CTRL
//JPEG_DEC_CGC_MEM_CTRL
//JPEG2_DEC_CGC_MEM_CTRL
//JPEG_ENC_CGC_MEM_CTRL
//JPEG_SOFT_RESET2
//JPEG_PERF_BANK_CONF
//JPEG_PERF_BANK_EVENT_SEL
//JPEG_PERF_BANK_COUNT0
//JPEG_PERF_BANK_COUNT1
//JPEG_PERF_BANK_COUNT2
//JPEG_PERF_BANK_COUNT3


// addressBlock: uvd0_uvd_pg_dec
//UVD_PGFSM_CONFIG
#define UVD_PGFSM_CONFIG__UVDM_PWR_CONFIG__SHIFT                                                              0x0
#define UVD_PGFSM_CONFIG__UVDU_PWR_CONFIG__SHIFT                                                              0x2
#define UVD_PGFSM_CONFIG__UVDF_PWR_CONFIG__SHIFT                                                              0x4
#define UVD_PGFSM_CONFIG__UVDC_PWR_CONFIG__SHIFT                                                              0x6
#define UVD_PGFSM_CONFIG__UVDB_PWR_CONFIG__SHIFT                                                              0x8
#define UVD_PGFSM_CONFIG__UVDIL_PWR_CONFIG__SHIFT                                                             0xa
#define UVD_PGFSM_CONFIG__UVDIR_PWR_CONFIG__SHIFT                                                             0xc
#define UVD_PGFSM_CONFIG__UVDTD_PWR_CONFIG__SHIFT                                                             0xe
#define UVD_PGFSM_CONFIG__UVDTE_PWR_CONFIG__SHIFT                                                             0x10
#define UVD_PGFSM_CONFIG__UVDE_PWR_CONFIG__SHIFT                                                              0x12
#define UVD_PGFSM_CONFIG__UVDW_PWR_CONFIG__SHIFT                                                              0x14
#define UVD_PGFSM_CONFIG__UVDJ_PWR_CONFIG__SHIFT                                                              0x16
//UVD_PGFSM_STATUS
#define UVD_PGFSM_STATUS__UVDM_PWR_STATUS__SHIFT                                                              0x0
#define UVD_PGFSM_STATUS__UVDU_PWR_STATUS__SHIFT                                                              0x2
#define UVD_PGFSM_STATUS__UVDF_PWR_STATUS__SHIFT                                                              0x4
#define UVD_PGFSM_STATUS__UVDC_PWR_STATUS__SHIFT                                                              0x6
#define UVD_PGFSM_STATUS__UVDB_PWR_STATUS__SHIFT                                                              0x8
#define UVD_PGFSM_STATUS__UVDIL_PWR_STATUS__SHIFT                                                             0xa
#define UVD_PGFSM_STATUS__UVDIR_PWR_STATUS__SHIFT                                                             0xc
#define UVD_PGFSM_STATUS__UVDTD_PWR_STATUS__SHIFT                                                             0xe
#define UVD_PGFSM_STATUS__UVDTE_PWR_STATUS__SHIFT                                                             0x10
#define UVD_PGFSM_STATUS__UVDE_PWR_STATUS__SHIFT                                                              0x12
#define UVD_PGFSM_STATUS__UVDW_PWR_STATUS__SHIFT                                                              0x14
#define UVD_PGFSM_STATUS__UVDJ_PWR_STATUS__SHIFT                                                              0x16
#define UVD_PGFSM_STATUS__UVDJ_PWR_STATUS_MASK                                                                0x00C00000L
//UVD_POWER_STATUS
#define UVD_POWER_STATUS__UVD_POWER_STATUS_MASK                                                               0x00000003L
#define UVD_POWER_STATUS__UVD_PG_MODE_MASK                                                                    0x00000004L
#define UVD_POWER_STATUS__UVD_PG_EN_MASK                                                                      0x00000100L
#define UVD_POWER_STATUS__STALL_DPG_POWER_UP_MASK                                                             0x80000000L
//UVD_PG_IND_INDEX
//UVD_PG_IND_DATA
//CC_UVD_HARVESTING
#define CC_UVD_HARVESTING__UVD_DISABLE_MASK                                                                   0x00000002L
//UVD_JPEG_POWER_STATUS
#define UVD_JPEG_POWER_STATUS__JPEG_POWER_STATUS_MASK                                                         0x00000001L
#define UVD_JPEG_POWER_STATUS__JPEG_PG_MODE_MASK                                                              0x00000010L
//UVD_DPG_LMA_CTL
#define UVD_DPG_LMA_CTL__READ_WRITE__SHIFT                                                                    0x0
#define UVD_DPG_LMA_CTL__MASK_EN__SHIFT                                                                       0x1
#define UVD_DPG_LMA_CTL__SRAM_SEL__SHIFT                                                                      0x4
#define UVD_DPG_LMA_CTL__READ_WRITE_ADDR__SHIFT                                                               0x10
#define UVD_DPG_LMA_CTL__READ_WRITE_MASK                                                                      0x00000001L
#define UVD_DPG_LMA_CTL__MASK_EN_MASK                                                                         0x00000002L
//UVD_DPG_LMA_DATA
//UVD_DPG_LMA_MASK
//UVD_DPG_PAUSE
#define UVD_DPG_PAUSE__JPEG_PAUSE_DPG_REQ_MASK                                                                0x00000001L
#define UVD_DPG_PAUSE__JPEG_PAUSE_DPG_ACK_MASK                                                                0x00000002L
#define UVD_DPG_PAUSE__NJ_PAUSE_DPG_REQ_MASK                                                                  0x00000004L
#define UVD_DPG_PAUSE__NJ_PAUSE_DPG_ACK_MASK                                                                  0x00000008L
//UVD_SCRATCH1
//UVD_SCRATCH2
//UVD_SCRATCH3
//UVD_SCRATCH4
//UVD_SCRATCH5
//UVD_SCRATCH6
//UVD_SCRATCH7
//UVD_SCRATCH8
//UVD_SCRATCH9
//UVD_SCRATCH10
//UVD_SCRATCH11
//UVD_SCRATCH12
//UVD_SCRATCH13
//UVD_SCRATCH14
//UVD_FREE_COUNTER_REG
//UVD_DPG_LMI_VCPU_CACHE_64BIT_BAR_LOW
//UVD_DPG_LMI_VCPU_CACHE_64BIT_BAR_HIGH
//UVD_DPG_VCPU_CACHE_OFFSET0
//UVD_DPG_LMI_VCPU_CACHE_VMID
//UVD_PF_STATUS
//UVD_DPG_CLK_EN_VCPU_REPORT
//UVD_GFX8_ADDR_CONFIG
//UVD_GFX10_ADDR_CONFIG
//UVD_GPCNT2_CNTL
//UVD_GPCNT2_TARGET_LOWER
//UVD_GPCNT2_STATUS_LOWER
//UVD_GPCNT2_TARGET_UPPER
//UVD_GPCNT2_STATUS_UPPER
//UVD_GPCNT3_CNTL
//UVD_GPCNT3_TARGET_LOWER
//UVD_GPCNT3_STATUS_LOWER
//UVD_GPCNT3_TARGET_UPPER
//UVD_GPCNT3_STATUS_UPPER


// addressBlock: uvd0_uvddec
//UVD_STATUS
#define UVD_STATUS__VCPU_REPORT__SHIFT                                                                        0x1
//UVD_ENC_PIPE_BUSY
//UVD_SOFT_RESET
#define UVD_SOFT_RESET__VCPU_SOFT_RESET__SHIFT                                                                0x3
#define UVD_SOFT_RESET__RBC_SOFT_RESET_MASK                                                                   0x00000001L
#define UVD_SOFT_RESET__LBSI_SOFT_RESET_MASK                                                                  0x00000002L
#define UVD_SOFT_RESET__LMI_SOFT_RESET_MASK                                                                   0x00000004L
#define UVD_SOFT_RESET__VCPU_SOFT_RESET_MASK                                                                  0x00000008L
#define UVD_SOFT_RESET__CXW_SOFT_RESET_MASK                                                                   0x00000040L
#define UVD_SOFT_RESET__TAP_SOFT_RESET_MASK                                                                   0x00000080L
#define UVD_SOFT_RESET__LMI_UMC_SOFT_RESET_MASK                                                               0x00002000L
//UVD_SOFT_RESET2
//UVD_MMSCH_SOFT_RESET
//UVD_CGC_GATE
#define UVD_CGC_GATE__SYS_MASK                                                                                0x00000001L
#define UVD_CGC_GATE__UDEC_MASK                                                                               0x00000002L
#define UVD_CGC_GATE__MPEG2_MASK                                                                              0x00000004L
#define UVD_CGC_GATE__REGS_MASK                                                                               0x00000008L
#define UVD_CGC_GATE__RBC_MASK                                                                                0x00000010L
#define UVD_CGC_GATE__LMI_MC_MASK                                                                             0x00000020L
#define UVD_CGC_GATE__LMI_UMC_MASK                                                                            0x00000040L
#define UVD_CGC_GATE__IDCT_MASK                                                                               0x00000080L
#define UVD_CGC_GATE__MPRD_MASK                                                                               0x00000100L
#define UVD_CGC_GATE__MPC_MASK                                                                                0x00000200L
#define UVD_CGC_GATE__LBSI_MASK                                                                               0x00000400L
#define UVD_CGC_GATE__LRBBM_MASK                                                                              0x00000800L
#define UVD_CGC_GATE__UDEC_RE_MASK                                                                            0x00001000L
#define UVD_CGC_GATE__UDEC_CM_MASK                                                                            0x00002000L
#define UVD_CGC_GATE__UDEC_IT_MASK                                                                            0x00004000L
#define UVD_CGC_GATE__UDEC_DB_MASK                                                                            0x00008000L
#define UVD_CGC_GATE__UDEC_MP_MASK                                                                            0x00010000L
#define UVD_CGC_GATE__WCB_MASK                                                                                0x00020000L
#define UVD_CGC_GATE__VCPU_MASK                                                                               0x00040000L
#define UVD_CGC_GATE__MMSCH_MASK                                                                              0x00100000L
//UVD_CGC_STATUS
//UVD_CGC_CTRL
#define UVD_CGC_CTRL__DYN_CLOCK_MODE__SHIFT                                                                   0x0
#define UVD_CGC_CTRL__CLK_GATE_DLY_TIMER__SHIFT                                                               0x2
#define UVD_CGC_CTRL__CLK_OFF_DELAY__SHIFT                                                                    0x6
#define UVD_CGC_CTRL__DYN_CLOCK_MODE_MASK                                                                     0x00000001L
#define UVD_CGC_CTRL__CLK_GATE_DLY_TIMER_MASK                                                                 0x0000003CL
#define UVD_CGC_CTRL__CLK_OFF_DELAY_MASK                                                                      0x000007C0L
#define UVD_CGC_CTRL__UDEC_RE_MODE_MASK                                                                       0x00000800L
#define UVD_CGC_CTRL__UDEC_CM_MODE_MASK                                                                       0x00001000L
#define UVD_CGC_CTRL__UDEC_IT_MODE_MASK                                                                       0x00002000L
#define UVD_CGC_CTRL__UDEC_DB_MODE_MASK                                                                       0x00004000L
#define UVD_CGC_CTRL__UDEC_MP_MODE_MASK                                                                       0x00008000L
#define UVD_CGC_CTRL__SYS_MODE_MASK                                                                           0x00010000L
#define UVD_CGC_CTRL__UDEC_MODE_MASK                                                                          0x00020000L
#define UVD_CGC_CTRL__MPEG2_MODE_MASK                                                                         0x00040000L
#define UVD_CGC_CTRL__REGS_MODE_MASK                                                                          0x00080000L
#define UVD_CGC_CTRL__RBC_MODE_MASK                                                                           0x00100000L
#define UVD_CGC_CTRL__LMI_MC_MODE_MASK                                                                        0x00200000L
#define UVD_CGC_CTRL__LMI_UMC_MODE_MASK                                                                       0x00400000L
#define UVD_CGC_CTRL__IDCT_MODE_MASK                                                                          0x00800000L
#define UVD_CGC_CTRL__MPRD_MODE_MASK                                                                          0x01000000L
#define UVD_CGC_CTRL__MPC_MODE_MASK                                                                           0x02000000L
#define UVD_CGC_CTRL__LBSI_MODE_MASK                                                                          0x04000000L
#define UVD_CGC_CTRL__LRBBM_MODE_MASK                                                                         0x08000000L
#define UVD_CGC_CTRL__WCB_MODE_MASK                                                                           0x10000000L
#define UVD_CGC_CTRL__VCPU_MODE_MASK                                                                          0x20000000L
#define UVD_CGC_CTRL__MMSCH_MODE_MASK                                                                         0x80000000L
//UVD_CGC_UDEC_STATUS
//UVD_SUVD_CGC_GATE
#define UVD_SUVD_CGC_GATE__SRE_MASK                                                                           0x00000001L
#define UVD_SUVD_CGC_GATE__SIT_MASK                                                                           0x00000002L
#define UVD_SUVD_CGC_GATE__SMP_MASK                                                                           0x00000004L
#define UVD_SUVD_CGC_GATE__SCM_MASK                                                                           0x00000008L
#define UVD_SUVD_CGC_GATE__SDB_MASK                                                                           0x00000010L
#define UVD_SUVD_CGC_GATE__SRE_H264_MASK                                                                      0x00000020L
#define UVD_SUVD_CGC_GATE__SRE_HEVC_MASK                                                                      0x00000040L
#define UVD_SUVD_CGC_GATE__SIT_H264_MASK                                                                      0x00000080L
#define UVD_SUVD_CGC_GATE__SIT_HEVC_MASK                                                                      0x00000100L
#define UVD_SUVD_CGC_GATE__SCM_H264_MASK                                                                      0x00000200L
#define UVD_SUVD_CGC_GATE__SCM_HEVC_MASK                                                                      0x00000400L
#define UVD_SUVD_CGC_GATE__SDB_H264_MASK                                                                      0x00000800L
#define UVD_SUVD_CGC_GATE__SDB_HEVC_MASK                                                                      0x00001000L
#define UVD_SUVD_CGC_GATE__SCLR_MASK                                                                          0x00002000L
#define UVD_SUVD_CGC_GATE__UVD_SC_MASK                                                                        0x00004000L
#define UVD_SUVD_CGC_GATE__ENT_MASK                                                                           0x00008000L
#define UVD_SUVD_CGC_GATE__IME_MASK                                                                           0x00010000L
#define UVD_SUVD_CGC_GATE__SIT_HEVC_DEC_MASK                                                                  0x00020000L
#define UVD_SUVD_CGC_GATE__SIT_HEVC_ENC_MASK                                                                  0x00040000L
#define UVD_SUVD_CGC_GATE__SITE_MASK                                                                          0x00080000L
#define UVD_SUVD_CGC_GATE__SRE_VP9_MASK                                                                       0x00100000L
#define UVD_SUVD_CGC_GATE__SCM_VP9_MASK                                                                       0x00200000L
#define UVD_SUVD_CGC_GATE__SIT_VP9_DEC_MASK                                                                   0x00400000L
#define UVD_SUVD_CGC_GATE__SDB_VP9_MASK                                                                       0x00800000L
#define UVD_SUVD_CGC_GATE__IME_HEVC_MASK                                                                      0x01000000L
#define UVD_SUVD_CGC_GATE__EFC_MASK                                                                           0x02000000L
//UVD_SUVD_CGC_STATUS
//UVD_SUVD_CGC_CTRL
#define UVD_SUVD_CGC_CTRL__SRE_MODE_MASK                                                                      0x00000001L
#define UVD_SUVD_CGC_CTRL__SIT_MODE_MASK                                                                      0x00000002L
#define UVD_SUVD_CGC_CTRL__SMP_MODE_MASK                                                                      0x00000004L
#define UVD_SUVD_CGC_CTRL__SCM_MODE_MASK                                                                      0x00000008L
#define UVD_SUVD_CGC_CTRL__SDB_MODE_MASK                                                                      0x00000010L
#define UVD_SUVD_CGC_CTRL__SCLR_MODE_MASK                                                                     0x00000020L
#define UVD_SUVD_CGC_CTRL__UVD_SC_MODE_MASK                                                                   0x00000040L
#define UVD_SUVD_CGC_CTRL__ENT_MODE_MASK                                                                      0x00000080L
#define UVD_SUVD_CGC_CTRL__IME_MODE_MASK                                                                      0x00000100L
#define UVD_SUVD_CGC_CTRL__SITE_MODE_MASK                                                                     0x00000200L
#define UVD_SUVD_CGC_CTRL__EFC_MODE_MASK                                                                      0x00000400L
//UVD_GPCOM_VCPU_CMD
//UVD_GPCOM_VCPU_DATA0
//UVD_GPCOM_VCPU_DATA1
//UVD_GPCOM_SYS_CMD
//UVD_GPCOM_SYS_DATA0
//UVD_GPCOM_SYS_DATA1
//UVD_VCPU_INT_EN
//UVD_VCPU_INT_ACK
//UVD_VCPU_INT_ROUTE
//UVD_ENC_VCPU_INT_EN
//UVD_ENC_VCPU_INT_ACK
//UVD_MASTINT_EN
#define UVD_MASTINT_EN__VCPU_EN__SHIFT                                                                        0x1
#define UVD_MASTINT_EN__VCPU_EN_MASK                                                                          0x00000002L
#define UVD_MASTINT_EN__SYS_EN_MASK                                                                           0x00000004L
//UVD_SYS_INT_EN
//UVD_SYS_INT_STATUS
//UVD_SYS_INT_ACK
//UVD_JOB_DONE
//UVD_CBUF_ID
//UVD_CONTEXT_ID
//UVD_CONTEXT_ID2
//UVD_NO_OP
//UVD_RB_BASE_LO
//UVD_RB_BASE_HI
//UVD_RB_SIZE
//UVD_RB_RPTR
//UVD_RB_WPTR
//UVD_RB_BASE_LO2
//UVD_RB_BASE_HI2
//UVD_RB_SIZE2
//UVD_RB_RPTR2
//UVD_RB_WPTR2
//UVD_RB_BASE_LO3
//UVD_RB_BASE_HI3
//UVD_RB_SIZE3
//UVD_RB_RPTR3
//UVD_RB_WPTR3
//UVD_RB_BASE_LO4
//UVD_RB_BASE_HI4
//UVD_RB_SIZE4
//UVD_RB_RPTR4
//UVD_RB_WPTR4
//UVD_OUT_RB_BASE_LO
//UVD_OUT_RB_BASE_HI
//UVD_OUT_RB_SIZE
//UVD_OUT_RB_RPTR
//UVD_OUT_RB_WPTR
//UVD_RB_ARB_CTRL
#define UVD_RB_ARB_CTRL__VCPU_DIS_MASK                                                                        0x00000008L
//UVD_CTX_INDEX
//UVD_CTX_DATA
//UVD_CXW_WR
//UVD_CXW_WR_INT_ID
//UVD_CXW_WR_INT_CTX_ID
//UVD_CXW_INT_ID
//UVD_TOP_CTRL
//UVD_YBASE
//UVD_UVBASE
//UVD_PITCH
//UVD_WIDTH
//UVD_HEIGHT
//UVD_PICCOUNT
//UVD_SCRATCH_NP
//UVD_VERSION
//UVD_GP_SCRATCH0
//UVD_GP_SCRATCH1
//UVD_GP_SCRATCH2
//UVD_GP_SCRATCH3
//UVD_GP_SCRATCH4
//UVD_GP_SCRATCH5
//UVD_GP_SCRATCH6
//UVD_GP_SCRATCH7
//UVD_GP_SCRATCH8
//UVD_GP_SCRATCH9
//UVD_GP_SCRATCH10
//UVD_GP_SCRATCH11
//UVD_GP_SCRATCH12
//UVD_GP_SCRATCH13
//UVD_GP_SCRATCH14
//UVD_GP_SCRATCH15
//UVD_GP_SCRATCH16
//UVD_GP_SCRATCH17
//UVD_GP_SCRATCH18
//UVD_GP_SCRATCH19
//UVD_GP_SCRATCH20
//UVD_GP_SCRATCH21
//UVD_GP_SCRATCH22
//UVD_GP_SCRATCH23


// addressBlock: uvd0_ecpudec
//UVD_VCPU_CACHE_OFFSET0
//UVD_VCPU_CACHE_SIZE0
//UVD_VCPU_CACHE_OFFSET1
//UVD_VCPU_CACHE_SIZE1
//UVD_VCPU_CACHE_OFFSET2
//UVD_VCPU_CACHE_SIZE2
//UVD_VCPU_CACHE_OFFSET3
//UVD_VCPU_CACHE_SIZE3
//UVD_VCPU_CACHE_OFFSET4
//UVD_VCPU_CACHE_SIZE4
//UVD_VCPU_CACHE_OFFSET5
//UVD_VCPU_CACHE_SIZE5
//UVD_VCPU_CACHE_OFFSET6
//UVD_VCPU_CACHE_SIZE6
//UVD_VCPU_CACHE_OFFSET7
//UVD_VCPU_CACHE_SIZE7
//UVD_VCPU_CACHE_OFFSET8
//UVD_VCPU_CACHE_SIZE8
//UVD_VCPU_NONCACHE_OFFSET0
//UVD_VCPU_NONCACHE_SIZE0
//UVD_VCPU_NONCACHE_OFFSET1
//UVD_VCPU_NONCACHE_SIZE1
//UVD_VCPU_CNTL
#define UVD_VCPU_CNTL__PRB_TIMEOUT_VAL__SHIFT                                                                 0x14
#define UVD_VCPU_CNTL__CLK_EN_MASK                                                                            0x00000200L
#define UVD_VCPU_CNTL__BLK_RST_MASK                                                                           0x10000000L
//UVD_VCPU_PRID
//UVD_VCPU_TRCE
//UVD_VCPU_TRCE_RD


// addressBlock: uvd0_uvd_mpcdec
//UVD_MP_SWAP_CNTL
//UVD_MPC_LUMA_SRCH
//UVD_MPC_LUMA_HIT
//UVD_MPC_LUMA_HITPEND
//UVD_MPC_CHROMA_SRCH
//UVD_MPC_CHROMA_HIT
//UVD_MPC_CHROMA_HITPEND
//UVD_MPC_CNTL
#define UVD_MPC_CNTL__REPLACEMENT_MODE__SHIFT                                                                 0x3
#define UVD_MPC_CNTL__REPLACEMENT_MODE_MASK                                                                   0x00000038L
//UVD_MPC_PITCH
//UVD_MPC_SET_MUXA0
#define UVD_MPC_SET_MUXA0__VARA_1__SHIFT                                                                      0x6
#define UVD_MPC_SET_MUXA0__VARA_2__SHIFT                                                                      0xc
#define UVD_MPC_SET_MUXA0__VARA_3__SHIFT                                                                      0x12
#define UVD_MPC_SET_MUXA0__VARA_4__SHIFT                                                                      0x18
//UVD_MPC_SET_MUXA1
//UVD_MPC_SET_MUXB0
#define UVD_MPC_SET_MUXB0__VARB_1__SHIFT                                                                      0x6
#define UVD_MPC_SET_MUXB0__VARB_2__SHIFT                                                                      0xc
#define UVD_MPC_SET_MUXB0__VARB_3__SHIFT                                                                      0x12
#define UVD_MPC_SET_MUXB0__VARB_4__SHIFT                                                                      0x18
//UVD_MPC_SET_MUXB1
//UVD_MPC_SET_MUX
#define UVD_MPC_SET_MUX__SET_0__SHIFT                                                                         0x0
#define UVD_MPC_SET_MUX__SET_1__SHIFT                                                                         0x3
#define UVD_MPC_SET_MUX__SET_2__SHIFT                                                                         0x6
//UVD_MPC_SET_ALU
//UVD_MPC_PERF0
//UVD_MPC_PERF1


// addressBlock: uvd0_uvd_rbcdec
//UVD_RBC_IB_SIZE
//UVD_RBC_IB_SIZE_UPDATE
//UVD_RBC_RB_CNTL
#define UVD_RBC_RB_CNTL__RB_BUFSZ__SHIFT                                                                      0x0
#define UVD_RBC_RB_CNTL__RB_BLKSZ__SHIFT                                                                      0x8
#define UVD_RBC_RB_CNTL__RB_NO_FETCH__SHIFT                                                                   0x10
#define UVD_RBC_RB_CNTL__RB_WPTR_POLL_EN__SHIFT                                                               0x14
#define UVD_RBC_RB_CNTL__RB_NO_UPDATE__SHIFT                                                                  0x18
#define UVD_RBC_RB_CNTL__RB_RPTR_WR_EN__SHIFT                                                                 0x1c
#define UVD_RBC_RB_CNTL__RB_BUFSZ_MASK                                                                        0x0000001FL
#define UVD_RBC_RB_CNTL__RB_BLKSZ_MASK                                                                        0x00001F00L
#define UVD_RBC_RB_CNTL__RB_NO_FETCH_MASK                                                                     0x00010000L
#define UVD_RBC_RB_CNTL__RB_WPTR_POLL_EN_MASK                                                                 0x00100000L
#define UVD_RBC_RB_CNTL__RB_NO_UPDATE_MASK                                                                    0x01000000L
#define UVD_RBC_RB_CNTL__RB_RPTR_WR_EN_MASK                                                                   0x10000000L
//UVD_RBC_RB_RPTR_ADDR
//UVD_RBC_RB_RPTR
//UVD_RBC_RB_WPTR
//UVD_RBC_VCPU_ACCESS
//UVD_RBC_READ_REQ_URGENT_CNTL
//UVD_RBC_RB_WPTR_CNTL
//UVD_RBC_WPTR_STATUS
//UVD_RBC_WPTR_POLL_CNTL
//UVD_RBC_WPTR_POLL_ADDR
//UVD_SEMA_CMD
//UVD_SEMA_ADDR_LOW
//UVD_SEMA_ADDR_HIGH
//UVD_ENGINE_CNTL
//UVD_SEMA_TIMEOUT_STATUS
//UVD_SEMA_CNTL
//UVD_SEMA_SIGNAL_INCOMPLETE_TIMEOUT_CNTL
//UVD_SEMA_WAIT_FAULT_TIMEOUT_CNTL
//UVD_SEMA_WAIT_INCOMPLETE_TIMEOUT_CNTL
//UVD_JOB_START
//UVD_RBC_BUF_STATUS


// addressBlock: uvd0_uvdgendec
//UVD_LCM_CGC_CNTRL


// addressBlock: uvd0_lmi_adpdec
//UVD_LMI_RBC_RB_64BIT_BAR_LOW
//UVD_LMI_RBC_RB_64BIT_BAR_HIGH
//UVD_LMI_RBC_IB_64BIT_BAR_LOW
//UVD_LMI_RBC_IB_64BIT_BAR_HIGH
//UVD_LMI_LBSI_64BIT_BAR_LOW
//UVD_LMI_LBSI_64BIT_BAR_HIGH
//UVD_LMI_VCPU_NC0_64BIT_BAR_LOW
//UVD_LMI_VCPU_NC0_64BIT_BAR_HIGH
//UVD_LMI_VCPU_NC1_64BIT_BAR_LOW
//UVD_LMI_VCPU_NC1_64BIT_BAR_HIGH
//UVD_LMI_VCPU_CACHE_64BIT_BAR_LOW
//UVD_LMI_VCPU_CACHE_64BIT_BAR_HIGH
//UVD_LMI_VCPU_CACHE1_64BIT_BAR_LOW
//UVD_LMI_VCPU_CACHE1_64BIT_BAR_HIGH
//UVD_LMI_VCPU_CACHE8_64BIT_BAR_LOW
//UVD_LMI_VCPU_CACHE8_64BIT_BAR_HIGH
//UVD_LMI_VCPU_CACHE2_64BIT_BAR_LOW
//UVD_LMI_VCPU_CACHE2_64BIT_BAR_HIGH
//UVD_LMI_VCPU_CACHE3_64BIT_BAR_LOW
//UVD_LMI_VCPU_CACHE3_64BIT_BAR_HIGH
//UVD_LMI_VCPU_CACHE4_64BIT_BAR_LOW
//UVD_LMI_VCPU_CACHE4_64BIT_BAR_HIGH
//UVD_LMI_VCPU_CACHE5_64BIT_BAR_LOW
//UVD_LMI_VCPU_CACHE5_64BIT_BAR_HIGH
//UVD_LMI_VCPU_CACHE6_64BIT_BAR_LOW
//UVD_LMI_VCPU_CACHE6_64BIT_BAR_HIGH
//UVD_LMI_VCPU_CACHE7_64BIT_BAR_LOW
//UVD_LMI_VCPU_CACHE7_64BIT_BAR_HIGH
//UVD_LMI_MMSCH_NC0_64BIT_BAR_LOW
//UVD_LMI_MMSCH_NC0_64BIT_BAR_HIGH
//UVD_LMI_MMSCH_NC1_64BIT_BAR_LOW
//UVD_LMI_MMSCH_NC1_64BIT_BAR_HIGH
//UVD_LMI_MMSCH_NC2_64BIT_BAR_LOW
//UVD_LMI_MMSCH_NC2_64BIT_BAR_HIGH
//UVD_LMI_MMSCH_NC3_64BIT_BAR_LOW
//UVD_LMI_MMSCH_NC3_64BIT_BAR_HIGH
//UVD_LMI_MMSCH_NC4_64BIT_BAR_LOW
//UVD_LMI_MMSCH_NC4_64BIT_BAR_HIGH
//UVD_LMI_MMSCH_NC5_64BIT_BAR_LOW
//UVD_LMI_MMSCH_NC5_64BIT_BAR_HIGH
//UVD_LMI_MMSCH_NC6_64BIT_BAR_LOW
//UVD_LMI_MMSCH_NC6_64BIT_BAR_HIGH
//UVD_LMI_MMSCH_NC7_64BIT_BAR_LOW
//UVD_LMI_MMSCH_NC7_64BIT_BAR_HIGH
//UVD_LMI_MMSCH_NC_VMID
//UVD_LMI_MMSCH_CTRL
//UVD_LMI_ARB_CTRL2
//UVD_LMI_VCPU_CACHE_VMIDS_MULTI
//UVD_LMI_VCPU_NC_VMIDS_MULTI
//UVD_LMI_LAT_CTRL
//UVD_LMI_LAT_CNTR
//UVD_LMI_AVG_LAT_CNTR
//UVD_LMI_SPH
//UVD_LMI_VCPU_CACHE_VMID
//UVD_LMI_CTRL2
#define UVD_LMI_CTRL2__STALL_ARB_UMC__SHIFT                                                                   0x8
#define UVD_LMI_CTRL2__RE_OFLD_MIF_WR_REQ_NUM__SHIFT                                                          0x11
#define UVD_LMI_CTRL2__STALL_ARB_UMC_MASK                                                                     0x00000100L
//UVD_LMI_URGENT_CTRL
//UVD_LMI_CTRL
#define UVD_LMI_CTRL__WRITE_CLEAN_TIMER__SHIFT                                                                0x0
#define UVD_LMI_CTRL__WRITE_CLEAN_TIMER_EN_MASK                                                               0x00000100L
#define UVD_LMI_CTRL__REQ_MODE_MASK                                                                           0x00000200L
#define UVD_LMI_CTRL__MASK_MC_URGENT_MASK                                                                     0x00001000L
#define UVD_LMI_CTRL__DATA_COHERENCY_EN_MASK                                                                  0x00002000L
#define UVD_LMI_CTRL__CRC_RESET_MASK                                                                          0x00004000L
#define UVD_LMI_CTRL__VCPU_DATA_COHERENCY_EN_MASK                                                             0x00200000L
//UVD_LMI_STATUS
#define UVD_LMI_STATUS__READ_CLEAN_MASK                                                                       0x00000001L
#define UVD_LMI_STATUS__WRITE_CLEAN_MASK                                                                      0x00000002L
#define UVD_LMI_STATUS__WRITE_CLEAN_RAW_MASK                                                                  0x00000004L
#define UVD_LMI_STATUS__VCPU_LMI_WRITE_CLEAN_MASK                                                             0x00000008L
#define UVD_LMI_STATUS__UMC_WRITE_CLEAN_RAW_MASK                                                              0x00000040L
#define UVD_LMI_STATUS__UMC_READ_CLEAN_RAW_MASK                                                               0x00000200L
//UVD_LMI_PERFMON_CTRL
//UVD_LMI_PERFMON_COUNT_LO
//UVD_LMI_PERFMON_COUNT_HI
//UVD_LMI_RBC_RB_VMID
//UVD_LMI_RBC_IB_VMID
//UVD_LMI_MC_CREDITS


// addressBlock: uvd0_uvdnpdec
//MDM_DMA_CMD
//MDM_DMA_STATUS
//MDM_DMA_CTL
//MDM_ENC_PIPE_BUSY
//MDM_WIG_PIPE_BUSY


// addressBlock: lmi_adp_indirect
//UVD_LMI_CRC0
//UVD_LMI_CRC1
//UVD_LMI_CRC2
//UVD_LMI_CRC3


/* VCN 2_6_0 UVD_RAS_VCPU_VCODEC_STATUS */
#define UVD_RAS_VCPU_VCODEC_STATUS__POISONED_PF__SHIFT          0x1f
#define UVD_RAS_VCPU_VCODEC_STATUS__POISONED_PF_MASK            0x80000000L

/* VCN 2_6_0 UVD_RAS_MMSCH_FATAL_ERROR */

//VCN 2_6_0 VCN_RAS_CNTL
#define VCN_RAS_CNTL__VCPU_VCODEC_IH_EN_MASK                                                                  0x00000001L
#define VCN_RAS_CNTL__VCPU_VCODEC_PMI_EN_MASK                                                                 0x00000010L
#define VCN_RAS_CNTL__VCPU_VCODEC_REARM_MASK                                                                  0x00000100L
#define VCN_RAS_CNTL__VCPU_VCODEC_STALL_EN_MASK                                                               0x00001000L

//VCN 2_6_0 UVD_VCPU_INT_EN
#define UVD_VCPU_INT_EN__RASCNTL_VCPU_VCODEC_EN_MASK                                                          0x00400000L

//VCN 2_6_0 UVD_SYS_INT_EN
#define UVD_SYS_INT_EN__RASCNTL_VCPU_VCODEC_EN_MASK                                                           0x04000000L

/* JPEG 2_6_0 UVD_RAS_JPEG0_STATUS */
#define UVD_RAS_JPEG0_STATUS__POISONED_PF__SHIFT                0x1f
#define UVD_RAS_JPEG0_STATUS__POISONED_PF_MASK                  0x80000000L

/* JPEG 2_6_0 UVD_RAS_JPEG1_STATUS */
#define UVD_RAS_JPEG1_STATUS__POISONED_PF__SHIFT                0x1f
#define UVD_RAS_JPEG1_STATUS__POISONED_PF_MASK                  0x80000000L

#endif
