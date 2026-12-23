/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/gc/gc_11_5_0_sh_mask.h. */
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
#ifndef _gc_11_5_0_SH_MASK_HEADER


// addressBlock: gc_sdma0_sdma0dec
//SDMA0_DEC_START
//SDMA0_F32_MISC_CNTL
//SDMA0_UCODE_VERSION
//SDMA0_GLOBAL_TIMESTAMP_LO
//SDMA0_GLOBAL_TIMESTAMP_HI
//SDMA0_POWER_CNTL
//SDMA0_CNTL
#define SDMA0_CNTL__TRAP_ENABLE__SHIFT                                                                        0x0
#define SDMA0_CNTL__MIDCMD_PREEMPT_ENABLE__SHIFT                                                              0x5
#define SDMA0_CNTL__CTXEMPTY_INT_ENABLE__SHIFT                                                                0x1c
#define SDMA0_CNTL__TRAP_ENABLE_MASK                                                                          0x00000001L
#define SDMA0_CNTL__MIDCMD_PREEMPT_ENABLE_MASK                                                                0x00000020L
#define SDMA0_CNTL__CTXEMPTY_INT_ENABLE_MASK                                                                  0x10000000L
//SDMA0_CHICKEN_BITS
//SDMA0_GB_ADDR_CONFIG
//SDMA0_GB_ADDR_CONFIG_READ
//SDMA0_RB_RPTR_FETCH
//SDMA0_RB_RPTR_FETCH_HI
//SDMA0_SEM_WAIT_FAIL_TIMER_CNTL
//SDMA0_IB_OFFSET_FETCH
//SDMA0_PROGRAM
//SDMA0_STATUS_REG
#define SDMA0_STATUS_REG__IDLE_MASK                                                                           0x00000001L
//SDMA0_STATUS1_REG
//SDMA0_CNTL1
//SDMA0_HBM_PAGE_CONFIG
//SDMA0_UCODE_CHECKSUM
//SDMA0_FREEZE
#define SDMA0_FREEZE__FREEZE__SHIFT                                                                           0x4
#define SDMA0_FREEZE__FROZEN__SHIFT                                                                           0x5
#define SDMA0_FREEZE__FREEZE_MASK                                                                             0x00000010L
#define SDMA0_FREEZE__FROZEN_MASK                                                                             0x00000020L
//SDMA0_PROCESS_QUANTUM0
//SDMA0_PROCESS_QUANTUM1
//SDMA0_WATCHDOG_CNTL
#define SDMA0_WATCHDOG_CNTL__QUEUE_HANG_COUNT__SHIFT                                                          0x0
#define SDMA0_WATCHDOG_CNTL__QUEUE_HANG_COUNT_MASK                                                            0x000000FFL
//SDMA0_QUEUE_STATUS0
//SDMA0_EDC_CONFIG
#define SDMA0_EDC_CONFIG__ECC_INT_ENABLE__SHIFT                                                               0x2
#define SDMA0_EDC_CONFIG__ECC_INT_ENABLE_MASK                                                                 0x00000004L
//SDMA0_BA_THRESHOLD
//SDMA0_ID
//SDMA0_VERSION
//SDMA0_EDC_COUNTER
#define SDMA0_EDC_COUNTER__SDMA_RB_CMD_BUF_SED__SHIFT                                                         0x2
#define SDMA0_EDC_COUNTER__SDMA_IB_CMD_BUF_SED__SHIFT                                                         0x3
#define SDMA0_EDC_COUNTER__SDMA_UTCL1_RD_FIFO_SED__SHIFT                                                      0x4
#define SDMA0_EDC_COUNTER__SDMA_UTCL1_RDBST_FIFO_SED__SHIFT                                                   0x5
#define SDMA0_EDC_COUNTER__SDMA_DATA_LUT_FIFO_SED__SHIFT                                                      0x6
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF0_SED__SHIFT                                                    0x7
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF1_SED__SHIFT                                                    0x8
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF2_SED__SHIFT                                                    0x9
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF3_SED__SHIFT                                                    0xa
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF4_SED__SHIFT                                                    0xb
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF5_SED__SHIFT                                                    0xc
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF6_SED__SHIFT                                                    0xd
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF7_SED__SHIFT                                                    0xe
#define SDMA0_EDC_COUNTER__SDMA_SPLIT_DAT_BUF_SED__SHIFT                                                      0xf
#define SDMA0_EDC_COUNTER__SDMA_MC_WR_ADDR_FIFO_SED__SHIFT                                                    0x10
#define SDMA0_EDC_COUNTER__SDMA_RB_CMD_BUF_SED_MASK                                                           0x00000004L
#define SDMA0_EDC_COUNTER__SDMA_IB_CMD_BUF_SED_MASK                                                           0x00000008L
#define SDMA0_EDC_COUNTER__SDMA_UTCL1_RD_FIFO_SED_MASK                                                        0x00000010L
#define SDMA0_EDC_COUNTER__SDMA_UTCL1_RDBST_FIFO_SED_MASK                                                     0x00000020L
#define SDMA0_EDC_COUNTER__SDMA_DATA_LUT_FIFO_SED_MASK                                                        0x00000040L
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF0_SED_MASK                                                      0x00000080L
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF1_SED_MASK                                                      0x00000100L
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF2_SED_MASK                                                      0x00000200L
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF3_SED_MASK                                                      0x00000400L
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF4_SED_MASK                                                      0x00000800L
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF5_SED_MASK                                                      0x00001000L
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF6_SED_MASK                                                      0x00002000L
#define SDMA0_EDC_COUNTER__SDMA_MBANK_DATA_BUF7_SED_MASK                                                      0x00004000L
#define SDMA0_EDC_COUNTER__SDMA_SPLIT_DAT_BUF_SED_MASK                                                        0x00008000L
#define SDMA0_EDC_COUNTER__SDMA_MC_WR_ADDR_FIFO_SED_MASK                                                      0x00010000L
//SDMA0_EDC_COUNTER_CLEAR
//SDMA0_STATUS2_REG
//SDMA0_ATOMIC_CNTL
//SDMA0_ATOMIC_PREOP_LO
//SDMA0_ATOMIC_PREOP_HI
//SDMA0_UTCL1_CNTL
#define SDMA0_UTCL1_CNTL__REDO_DELAY__SHIFT                                                                   0x0
#define SDMA0_UTCL1_CNTL__RESP_MODE__SHIFT                                                                    0x9
#define SDMA0_UTCL1_CNTL__REDO_DELAY_MASK                                                                     0x0000001FL
#define SDMA0_UTCL1_CNTL__RESP_MODE_MASK                                                                      0x00000600L
//SDMA0_UTCL1_WATERMK
//SDMA0_UTCL1_TIMEOUT
//SDMA0_UTCL1_PAGE
#define SDMA0_UTCL1_PAGE__LLC_NOALLOC_MASK                                                                    0x01000000L
//SDMA0_UTCL1_RD_STATUS
//SDMA0_UTCL1_WR_STATUS
//SDMA0_UTCL1_INV0
//SDMA0_UTCL1_INV1
//SDMA0_UTCL1_INV2
//SDMA0_UTCL1_RD_XNACK0
//SDMA0_UTCL1_RD_XNACK1
//SDMA0_UTCL1_WR_XNACK0
//SDMA0_UTCL1_WR_XNACK1
//SDMA0_RELAX_ORDERING_LUT
//SDMA0_CHICKEN_BITS_2
//SDMA0_STATUS3_REG
//SDMA0_PHYSICAL_ADDR_LO
//SDMA0_PHYSICAL_ADDR_HI
//SDMA0_GLOBAL_QUANTUM
//SDMA0_ERROR_LOG
//SDMA0_PUB_DUMMY_REG0
//SDMA0_PUB_DUMMY_REG1
//SDMA0_PUB_DUMMY_REG2
//SDMA0_PUB_DUMMY_REG3
//SDMA0_F32_COUNTER
//SDMA0_CRD_CNTL
//SDMA0_RLC_CGCG_CTRL
#define SDMA0_RLC_CGCG_CTRL__CGCG_INT_ENABLE__SHIFT                                                           0x1
#define SDMA0_RLC_CGCG_CTRL__CGCG_INT_ENABLE_MASK                                                             0x00000002L
//SDMA0_AQL_STATUS
//SDMA0_EA_DBIT_ADDR_DATA
//SDMA0_EA_DBIT_ADDR_INDEX
//SDMA0_TLBI_GCR_CNTL
//SDMA0_TILING_CONFIG
//SDMA0_HASH
//SDMA0_INT_STATUS
//SDMA0_HOLE_ADDR_LO
//SDMA0_HOLE_ADDR_HI
//SDMA0_CLOCK_GATING_STATUS
//SDMA0_STATUS4_REG
//SDMA0_SCRATCH_RAM_DATA
//SDMA0_SCRATCH_RAM_ADDR
//SDMA0_TIMESTAMP_CNTL
//SDMA0_STATUS5_REG
//SDMA0_QUEUE_RESET_REQ
//SDMA0_STATUS6_REG
//SDMA0_UCODE1_CHECKSUM
//SDMA0_CE_CTRL
//SDMA0_FED_STATUS
//SDMA0_QUEUE0_RB_CNTL
#define SDMA0_QUEUE0_RB_CNTL__RB_ENABLE__SHIFT                                                                0x0
#define SDMA0_QUEUE0_RB_CNTL__RB_SIZE__SHIFT                                                                  0x1
#define SDMA0_QUEUE0_RB_CNTL__WPTR_POLL_ENABLE__SHIFT                                                         0x8
#define SDMA0_QUEUE0_RB_CNTL__F32_WPTR_POLL_ENABLE__SHIFT                                                     0xb
#define SDMA0_QUEUE0_RB_CNTL__RPTR_WRITEBACK_ENABLE__SHIFT                                                    0xc
#define SDMA0_QUEUE0_RB_CNTL__RPTR_WRITEBACK_TIMER__SHIFT                                                     0x10
#define SDMA0_QUEUE0_RB_CNTL__RB_PRIV__SHIFT                                                                  0x17
#define SDMA0_QUEUE0_RB_CNTL__RB_ENABLE_MASK                                                                  0x00000001L
#define SDMA0_QUEUE0_RB_CNTL__RB_SIZE_MASK                                                                    0x0000003EL
#define SDMA0_QUEUE0_RB_CNTL__WPTR_POLL_ENABLE_MASK                                                           0x00000100L
#define SDMA0_QUEUE0_RB_CNTL__F32_WPTR_POLL_ENABLE_MASK                                                       0x00000800L
#define SDMA0_QUEUE0_RB_CNTL__RPTR_WRITEBACK_ENABLE_MASK                                                      0x00001000L
#define SDMA0_QUEUE0_RB_CNTL__RB_PRIV_MASK                                                                    0x00800000L
//SDMA0_QUEUE0_RB_BASE
//SDMA0_QUEUE0_RB_BASE_HI
//SDMA0_QUEUE0_RB_RPTR
//SDMA0_QUEUE0_RB_RPTR_HI
//SDMA0_QUEUE0_RB_WPTR
//SDMA0_QUEUE0_RB_WPTR_HI
//SDMA0_QUEUE0_RB_RPTR_ADDR_HI
//SDMA0_QUEUE0_RB_RPTR_ADDR_LO
//SDMA0_QUEUE0_IB_CNTL
#define SDMA0_QUEUE0_IB_CNTL__IB_ENABLE__SHIFT                                                                0x0
#define SDMA0_QUEUE0_IB_CNTL__IB_ENABLE_MASK                                                                  0x00000001L
//SDMA0_QUEUE0_IB_RPTR
//SDMA0_QUEUE0_IB_OFFSET
//SDMA0_QUEUE0_IB_BASE_LO
//SDMA0_QUEUE0_IB_BASE_HI
//SDMA0_QUEUE0_IB_SIZE
//SDMA0_QUEUE0_SKIP_CNTL
//SDMA0_QUEUE0_CONTEXT_STATUS
//SDMA0_QUEUE0_DOORBELL
#define SDMA0_QUEUE0_DOORBELL__ENABLE__SHIFT                                                                  0x1c
#define SDMA0_QUEUE0_DOORBELL__ENABLE_MASK                                                                    0x10000000L
//SDMA0_QUEUE0_DOORBELL_LOG
//SDMA0_QUEUE0_DOORBELL_OFFSET
#define SDMA0_QUEUE0_DOORBELL_OFFSET__OFFSET__SHIFT                                                           0x2
#define SDMA0_QUEUE0_DOORBELL_OFFSET__OFFSET_MASK                                                             0x0FFFFFFCL
//SDMA0_QUEUE0_CSA_ADDR_LO
//SDMA0_QUEUE0_CSA_ADDR_HI
//SDMA0_QUEUE0_SCHEDULE_CNTL
//SDMA0_QUEUE0_IB_SUB_REMAIN
//SDMA0_QUEUE0_PREEMPT
//SDMA0_QUEUE0_DUMMY_REG
//SDMA0_QUEUE0_RB_WPTR_POLL_ADDR_HI
//SDMA0_QUEUE0_RB_WPTR_POLL_ADDR_LO
//SDMA0_QUEUE0_RB_AQL_CNTL
//SDMA0_QUEUE0_MINOR_PTR_UPDATE
//SDMA0_QUEUE0_RB_PREEMPT
//SDMA0_QUEUE0_MIDCMD_DATA0
//SDMA0_QUEUE0_MIDCMD_DATA1
//SDMA0_QUEUE0_MIDCMD_DATA2
//SDMA0_QUEUE0_MIDCMD_DATA3
//SDMA0_QUEUE0_MIDCMD_DATA4
//SDMA0_QUEUE0_MIDCMD_DATA5
//SDMA0_QUEUE0_MIDCMD_DATA6
//SDMA0_QUEUE0_MIDCMD_DATA7
//SDMA0_QUEUE0_MIDCMD_DATA8
//SDMA0_QUEUE0_MIDCMD_DATA9
//SDMA0_QUEUE0_MIDCMD_DATA10
//SDMA0_QUEUE0_MIDCMD_CNTL
//SDMA0_QUEUE1_RB_CNTL
//SDMA0_QUEUE1_RB_BASE
//SDMA0_QUEUE1_RB_BASE_HI
//SDMA0_QUEUE1_RB_RPTR
//SDMA0_QUEUE1_RB_RPTR_HI
//SDMA0_QUEUE1_RB_WPTR
//SDMA0_QUEUE1_RB_WPTR_HI
//SDMA0_QUEUE1_RB_RPTR_ADDR_HI
//SDMA0_QUEUE1_RB_RPTR_ADDR_LO
//SDMA0_QUEUE1_IB_CNTL
//SDMA0_QUEUE1_IB_RPTR
//SDMA0_QUEUE1_IB_OFFSET
//SDMA0_QUEUE1_IB_BASE_LO
//SDMA0_QUEUE1_IB_BASE_HI
//SDMA0_QUEUE1_IB_SIZE
//SDMA0_QUEUE1_SKIP_CNTL
//SDMA0_QUEUE1_CONTEXT_STATUS
//SDMA0_QUEUE1_DOORBELL
//SDMA0_QUEUE1_DOORBELL_LOG
//SDMA0_QUEUE1_DOORBELL_OFFSET
//SDMA0_QUEUE1_CSA_ADDR_LO
//SDMA0_QUEUE1_CSA_ADDR_HI
//SDMA0_QUEUE1_SCHEDULE_CNTL
//SDMA0_QUEUE1_IB_SUB_REMAIN
//SDMA0_QUEUE1_PREEMPT
//SDMA0_QUEUE1_DUMMY_REG
//SDMA0_QUEUE1_RB_WPTR_POLL_ADDR_HI
//SDMA0_QUEUE1_RB_WPTR_POLL_ADDR_LO
//SDMA0_QUEUE1_RB_AQL_CNTL
//SDMA0_QUEUE1_MINOR_PTR_UPDATE
//SDMA0_QUEUE1_RB_PREEMPT
//SDMA0_QUEUE1_MIDCMD_DATA0
//SDMA0_QUEUE1_MIDCMD_DATA1
//SDMA0_QUEUE1_MIDCMD_DATA2
//SDMA0_QUEUE1_MIDCMD_DATA3
//SDMA0_QUEUE1_MIDCMD_DATA4
//SDMA0_QUEUE1_MIDCMD_DATA5
//SDMA0_QUEUE1_MIDCMD_DATA6
//SDMA0_QUEUE1_MIDCMD_DATA7
//SDMA0_QUEUE1_MIDCMD_DATA8
//SDMA0_QUEUE1_MIDCMD_DATA9
//SDMA0_QUEUE1_MIDCMD_DATA10
//SDMA0_QUEUE1_MIDCMD_CNTL
//SDMA0_QUEUE2_RB_CNTL
//SDMA0_QUEUE2_RB_BASE
//SDMA0_QUEUE2_RB_BASE_HI
//SDMA0_QUEUE2_RB_RPTR
//SDMA0_QUEUE2_RB_RPTR_HI
//SDMA0_QUEUE2_RB_WPTR
//SDMA0_QUEUE2_RB_WPTR_HI
//SDMA0_QUEUE2_RB_RPTR_ADDR_HI
//SDMA0_QUEUE2_RB_RPTR_ADDR_LO
//SDMA0_QUEUE2_IB_CNTL
//SDMA0_QUEUE2_IB_RPTR
//SDMA0_QUEUE2_IB_OFFSET
//SDMA0_QUEUE2_IB_BASE_LO
//SDMA0_QUEUE2_IB_BASE_HI
//SDMA0_QUEUE2_IB_SIZE
//SDMA0_QUEUE2_SKIP_CNTL
//SDMA0_QUEUE2_CONTEXT_STATUS
//SDMA0_QUEUE2_DOORBELL
//SDMA0_QUEUE2_DOORBELL_LOG
//SDMA0_QUEUE2_DOORBELL_OFFSET
//SDMA0_QUEUE2_CSA_ADDR_LO
//SDMA0_QUEUE2_CSA_ADDR_HI
//SDMA0_QUEUE2_SCHEDULE_CNTL
//SDMA0_QUEUE2_IB_SUB_REMAIN
//SDMA0_QUEUE2_PREEMPT
//SDMA0_QUEUE2_DUMMY_REG
//SDMA0_QUEUE2_RB_WPTR_POLL_ADDR_HI
//SDMA0_QUEUE2_RB_WPTR_POLL_ADDR_LO
//SDMA0_QUEUE2_RB_AQL_CNTL
//SDMA0_QUEUE2_MINOR_PTR_UPDATE
//SDMA0_QUEUE2_RB_PREEMPT
//SDMA0_QUEUE2_MIDCMD_DATA0
//SDMA0_QUEUE2_MIDCMD_DATA1
//SDMA0_QUEUE2_MIDCMD_DATA2
//SDMA0_QUEUE2_MIDCMD_DATA3
//SDMA0_QUEUE2_MIDCMD_DATA4
//SDMA0_QUEUE2_MIDCMD_DATA5
//SDMA0_QUEUE2_MIDCMD_DATA6
//SDMA0_QUEUE2_MIDCMD_DATA7
//SDMA0_QUEUE2_MIDCMD_DATA8
//SDMA0_QUEUE2_MIDCMD_DATA9
//SDMA0_QUEUE2_MIDCMD_DATA10
//SDMA0_QUEUE2_MIDCMD_CNTL
//SDMA0_QUEUE3_RB_CNTL
//SDMA0_QUEUE3_RB_BASE
//SDMA0_QUEUE3_RB_BASE_HI
//SDMA0_QUEUE3_RB_RPTR
//SDMA0_QUEUE3_RB_RPTR_HI
//SDMA0_QUEUE3_RB_WPTR
//SDMA0_QUEUE3_RB_WPTR_HI
//SDMA0_QUEUE3_RB_RPTR_ADDR_HI
//SDMA0_QUEUE3_RB_RPTR_ADDR_LO
//SDMA0_QUEUE3_IB_CNTL
//SDMA0_QUEUE3_IB_RPTR
//SDMA0_QUEUE3_IB_OFFSET
//SDMA0_QUEUE3_IB_BASE_LO
//SDMA0_QUEUE3_IB_BASE_HI
//SDMA0_QUEUE3_IB_SIZE
//SDMA0_QUEUE3_SKIP_CNTL
//SDMA0_QUEUE3_CONTEXT_STATUS
//SDMA0_QUEUE3_DOORBELL
//SDMA0_QUEUE3_DOORBELL_LOG
//SDMA0_QUEUE3_DOORBELL_OFFSET
//SDMA0_QUEUE3_CSA_ADDR_LO
//SDMA0_QUEUE3_CSA_ADDR_HI
//SDMA0_QUEUE3_SCHEDULE_CNTL
//SDMA0_QUEUE3_IB_SUB_REMAIN
//SDMA0_QUEUE3_PREEMPT
//SDMA0_QUEUE3_DUMMY_REG
//SDMA0_QUEUE3_RB_WPTR_POLL_ADDR_HI
//SDMA0_QUEUE3_RB_WPTR_POLL_ADDR_LO
//SDMA0_QUEUE3_RB_AQL_CNTL
//SDMA0_QUEUE3_MINOR_PTR_UPDATE
//SDMA0_QUEUE3_RB_PREEMPT
//SDMA0_QUEUE3_MIDCMD_DATA0
//SDMA0_QUEUE3_MIDCMD_DATA1
//SDMA0_QUEUE3_MIDCMD_DATA2
//SDMA0_QUEUE3_MIDCMD_DATA3
//SDMA0_QUEUE3_MIDCMD_DATA4
//SDMA0_QUEUE3_MIDCMD_DATA5
//SDMA0_QUEUE3_MIDCMD_DATA6
//SDMA0_QUEUE3_MIDCMD_DATA7
//SDMA0_QUEUE3_MIDCMD_DATA8
//SDMA0_QUEUE3_MIDCMD_DATA9
//SDMA0_QUEUE3_MIDCMD_DATA10
//SDMA0_QUEUE3_MIDCMD_CNTL
//SDMA0_QUEUE4_RB_CNTL
//SDMA0_QUEUE4_RB_BASE
//SDMA0_QUEUE4_RB_BASE_HI
//SDMA0_QUEUE4_RB_RPTR
//SDMA0_QUEUE4_RB_RPTR_HI
//SDMA0_QUEUE4_RB_WPTR
//SDMA0_QUEUE4_RB_WPTR_HI
//SDMA0_QUEUE4_RB_RPTR_ADDR_HI
//SDMA0_QUEUE4_RB_RPTR_ADDR_LO
//SDMA0_QUEUE4_IB_CNTL
//SDMA0_QUEUE4_IB_RPTR
//SDMA0_QUEUE4_IB_OFFSET
//SDMA0_QUEUE4_IB_BASE_LO
//SDMA0_QUEUE4_IB_BASE_HI
//SDMA0_QUEUE4_IB_SIZE
//SDMA0_QUEUE4_SKIP_CNTL
//SDMA0_QUEUE4_CONTEXT_STATUS
//SDMA0_QUEUE4_DOORBELL
//SDMA0_QUEUE4_DOORBELL_LOG
//SDMA0_QUEUE4_DOORBELL_OFFSET
//SDMA0_QUEUE4_CSA_ADDR_LO
//SDMA0_QUEUE4_CSA_ADDR_HI
//SDMA0_QUEUE4_SCHEDULE_CNTL
//SDMA0_QUEUE4_IB_SUB_REMAIN
//SDMA0_QUEUE4_PREEMPT
//SDMA0_QUEUE4_DUMMY_REG
//SDMA0_QUEUE4_RB_WPTR_POLL_ADDR_HI
//SDMA0_QUEUE4_RB_WPTR_POLL_ADDR_LO
//SDMA0_QUEUE4_RB_AQL_CNTL
//SDMA0_QUEUE4_MINOR_PTR_UPDATE
//SDMA0_QUEUE4_RB_PREEMPT
//SDMA0_QUEUE4_MIDCMD_DATA0
//SDMA0_QUEUE4_MIDCMD_DATA1
//SDMA0_QUEUE4_MIDCMD_DATA2
//SDMA0_QUEUE4_MIDCMD_DATA3
//SDMA0_QUEUE4_MIDCMD_DATA4
//SDMA0_QUEUE4_MIDCMD_DATA5
//SDMA0_QUEUE4_MIDCMD_DATA6
//SDMA0_QUEUE4_MIDCMD_DATA7
//SDMA0_QUEUE4_MIDCMD_DATA8
//SDMA0_QUEUE4_MIDCMD_DATA9
//SDMA0_QUEUE4_MIDCMD_DATA10
//SDMA0_QUEUE4_MIDCMD_CNTL
//SDMA0_QUEUE5_RB_CNTL
//SDMA0_QUEUE5_RB_BASE
//SDMA0_QUEUE5_RB_BASE_HI
//SDMA0_QUEUE5_RB_RPTR
//SDMA0_QUEUE5_RB_RPTR_HI
//SDMA0_QUEUE5_RB_WPTR
//SDMA0_QUEUE5_RB_WPTR_HI
//SDMA0_QUEUE5_RB_RPTR_ADDR_HI
//SDMA0_QUEUE5_RB_RPTR_ADDR_LO
//SDMA0_QUEUE5_IB_CNTL
//SDMA0_QUEUE5_IB_RPTR
//SDMA0_QUEUE5_IB_OFFSET
//SDMA0_QUEUE5_IB_BASE_LO
//SDMA0_QUEUE5_IB_BASE_HI
//SDMA0_QUEUE5_IB_SIZE
//SDMA0_QUEUE5_SKIP_CNTL
//SDMA0_QUEUE5_CONTEXT_STATUS
//SDMA0_QUEUE5_DOORBELL
//SDMA0_QUEUE5_DOORBELL_LOG
//SDMA0_QUEUE5_DOORBELL_OFFSET
//SDMA0_QUEUE5_CSA_ADDR_LO
//SDMA0_QUEUE5_CSA_ADDR_HI
//SDMA0_QUEUE5_SCHEDULE_CNTL
//SDMA0_QUEUE5_IB_SUB_REMAIN
//SDMA0_QUEUE5_PREEMPT
//SDMA0_QUEUE5_DUMMY_REG
//SDMA0_QUEUE5_RB_WPTR_POLL_ADDR_HI
//SDMA0_QUEUE5_RB_WPTR_POLL_ADDR_LO
//SDMA0_QUEUE5_RB_AQL_CNTL
//SDMA0_QUEUE5_MINOR_PTR_UPDATE
//SDMA0_QUEUE5_RB_PREEMPT
//SDMA0_QUEUE5_MIDCMD_DATA0
//SDMA0_QUEUE5_MIDCMD_DATA1
//SDMA0_QUEUE5_MIDCMD_DATA2
//SDMA0_QUEUE5_MIDCMD_DATA3
//SDMA0_QUEUE5_MIDCMD_DATA4
//SDMA0_QUEUE5_MIDCMD_DATA5
//SDMA0_QUEUE5_MIDCMD_DATA6
//SDMA0_QUEUE5_MIDCMD_DATA7
//SDMA0_QUEUE5_MIDCMD_DATA8
//SDMA0_QUEUE5_MIDCMD_DATA9
//SDMA0_QUEUE5_MIDCMD_DATA10
//SDMA0_QUEUE5_MIDCMD_CNTL
//SDMA0_QUEUE6_RB_CNTL
//SDMA0_QUEUE6_RB_BASE
//SDMA0_QUEUE6_RB_BASE_HI
//SDMA0_QUEUE6_RB_RPTR
//SDMA0_QUEUE6_RB_RPTR_HI
//SDMA0_QUEUE6_RB_WPTR
//SDMA0_QUEUE6_RB_WPTR_HI
//SDMA0_QUEUE6_RB_RPTR_ADDR_HI
//SDMA0_QUEUE6_RB_RPTR_ADDR_LO
//SDMA0_QUEUE6_IB_CNTL
//SDMA0_QUEUE6_IB_RPTR
//SDMA0_QUEUE6_IB_OFFSET
//SDMA0_QUEUE6_IB_BASE_LO
//SDMA0_QUEUE6_IB_BASE_HI
//SDMA0_QUEUE6_IB_SIZE
//SDMA0_QUEUE6_SKIP_CNTL
//SDMA0_QUEUE6_CONTEXT_STATUS
//SDMA0_QUEUE6_DOORBELL
//SDMA0_QUEUE6_DOORBELL_LOG
//SDMA0_QUEUE6_DOORBELL_OFFSET
//SDMA0_QUEUE6_CSA_ADDR_LO
//SDMA0_QUEUE6_CSA_ADDR_HI
//SDMA0_QUEUE6_SCHEDULE_CNTL
//SDMA0_QUEUE6_IB_SUB_REMAIN
//SDMA0_QUEUE6_PREEMPT
//SDMA0_QUEUE6_DUMMY_REG
//SDMA0_QUEUE6_RB_WPTR_POLL_ADDR_HI
//SDMA0_QUEUE6_RB_WPTR_POLL_ADDR_LO
//SDMA0_QUEUE6_RB_AQL_CNTL
//SDMA0_QUEUE6_MINOR_PTR_UPDATE
//SDMA0_QUEUE6_RB_PREEMPT
//SDMA0_QUEUE6_MIDCMD_DATA0
//SDMA0_QUEUE6_MIDCMD_DATA1
//SDMA0_QUEUE6_MIDCMD_DATA2
//SDMA0_QUEUE6_MIDCMD_DATA3
//SDMA0_QUEUE6_MIDCMD_DATA4
//SDMA0_QUEUE6_MIDCMD_DATA5
//SDMA0_QUEUE6_MIDCMD_DATA6
//SDMA0_QUEUE6_MIDCMD_DATA7
//SDMA0_QUEUE6_MIDCMD_DATA8
//SDMA0_QUEUE6_MIDCMD_DATA9
//SDMA0_QUEUE6_MIDCMD_DATA10
//SDMA0_QUEUE6_MIDCMD_CNTL
//SDMA0_QUEUE7_RB_CNTL
//SDMA0_QUEUE7_RB_BASE
//SDMA0_QUEUE7_RB_BASE_HI
//SDMA0_QUEUE7_RB_RPTR
//SDMA0_QUEUE7_RB_RPTR_HI
//SDMA0_QUEUE7_RB_WPTR
//SDMA0_QUEUE7_RB_WPTR_HI
//SDMA0_QUEUE7_RB_RPTR_ADDR_HI
//SDMA0_QUEUE7_RB_RPTR_ADDR_LO
//SDMA0_QUEUE7_IB_CNTL
//SDMA0_QUEUE7_IB_RPTR
//SDMA0_QUEUE7_IB_OFFSET
//SDMA0_QUEUE7_IB_BASE_LO
//SDMA0_QUEUE7_IB_BASE_HI
//SDMA0_QUEUE7_IB_SIZE
//SDMA0_QUEUE7_SKIP_CNTL
//SDMA0_QUEUE7_CONTEXT_STATUS
//SDMA0_QUEUE7_DOORBELL
//SDMA0_QUEUE7_DOORBELL_LOG
//SDMA0_QUEUE7_DOORBELL_OFFSET
//SDMA0_QUEUE7_CSA_ADDR_LO
//SDMA0_QUEUE7_CSA_ADDR_HI
//SDMA0_QUEUE7_SCHEDULE_CNTL
//SDMA0_QUEUE7_IB_SUB_REMAIN
//SDMA0_QUEUE7_PREEMPT
//SDMA0_QUEUE7_DUMMY_REG
//SDMA0_QUEUE7_RB_WPTR_POLL_ADDR_HI
//SDMA0_QUEUE7_RB_WPTR_POLL_ADDR_LO
//SDMA0_QUEUE7_RB_AQL_CNTL
//SDMA0_QUEUE7_MINOR_PTR_UPDATE
//SDMA0_QUEUE7_RB_PREEMPT
//SDMA0_QUEUE7_MIDCMD_DATA0
//SDMA0_QUEUE7_MIDCMD_DATA1
//SDMA0_QUEUE7_MIDCMD_DATA2
//SDMA0_QUEUE7_MIDCMD_DATA3
//SDMA0_QUEUE7_MIDCMD_DATA4
//SDMA0_QUEUE7_MIDCMD_DATA5
//SDMA0_QUEUE7_MIDCMD_DATA6
//SDMA0_QUEUE7_MIDCMD_DATA7
//SDMA0_QUEUE7_MIDCMD_DATA8
//SDMA0_QUEUE7_MIDCMD_DATA9
//SDMA0_QUEUE7_MIDCMD_DATA10
//SDMA0_QUEUE7_MIDCMD_CNTL


// addressBlock: gc_sdma0_sdma0hypdec
//SDMA0_UCODE_ADDR
//SDMA0_UCODE_DATA
//SDMA0_BROADCAST_UCODE_ADDR
//SDMA0_BROADCAST_UCODE_DATA
//SDMA0_VM_CTX_LO
//SDMA0_VM_CTX_HI
//SDMA0_ACTIVE_FCN_ID
//SDMA0_VIRT_RESET_REQ
//SDMA0_VM_CNTL
//SDMA0_F32_CNTL
#define SDMA0_F32_CNTL__HALT__SHIFT                                                                           0x0
#define SDMA0_F32_CNTL__TH1_RESET__SHIFT                                                                      0xd
#define SDMA0_F32_CNTL__HALT_MASK                                                                             0x00000001L
#define SDMA0_F32_CNTL__TH1_RESET_MASK                                                                        0x00002000L


// addressBlock: gc_sdma0_sdma0perfsdec
//SDMA0_PERFCNT_PERFCOUNTER0_CFG
//SDMA0_PERFCNT_PERFCOUNTER1_CFG
//SDMA0_PERFCNT_PERFCOUNTER_RSLT_CNTL
//SDMA0_PERFCNT_MISC_CNTL
//SDMA0_PERFCOUNTER0_SELECT
//SDMA0_PERFCOUNTER0_SELECT1
//SDMA0_PERFCOUNTER1_SELECT
//SDMA0_PERFCOUNTER1_SELECT1


// addressBlock: gc_sdma0_sdma0perfddec
//SDMA0_PERFCNT_PERFCOUNTER_LO
//SDMA0_PERFCNT_PERFCOUNTER_HI
//SDMA0_PERFCOUNTER0_LO
//SDMA0_PERFCOUNTER0_HI
//SDMA0_PERFCOUNTER1_LO
//SDMA0_PERFCOUNTER1_HI


// addressBlock: gc_sdma0_sdma0pwrdec
//GFX_ICG_SDMA0_CTRL


// addressBlock: gc_grbmdec
//GRBM_CNTL
#define GRBM_CNTL__READ_TIMEOUT__SHIFT                                                                        0x0
#define GRBM_CNTL__READ_TIMEOUT_MASK                                                                          0x000000FFL
//GRBM_SKEW_CNTL
//GRBM_STATUS2
#define GRBM_STATUS2__RLC_BUSY__SHIFT                                                                         0x1a
#define GRBM_STATUS2__CPF_BUSY__SHIFT                                                                         0x1c
#define GRBM_STATUS2__CPC_BUSY__SHIFT                                                                         0x1d
#define GRBM_STATUS2__CPG_BUSY__SHIFT                                                                         0x1e
#define GRBM_STATUS2__EA_BUSY_MASK                                                                            0x00010000L
#define GRBM_STATUS2__EA_LINK_BUSY_MASK                                                                       0x00100000L
#define GRBM_STATUS2__RLC_BUSY_MASK                                                                           0x04000000L
#define GRBM_STATUS2__CPF_BUSY_MASK                                                                           0x10000000L
#define GRBM_STATUS2__CPC_BUSY_MASK                                                                           0x20000000L
#define GRBM_STATUS2__CPG_BUSY_MASK                                                                           0x40000000L
//GRBM_PWR_CNTL
//GRBM_STATUS
#define GRBM_STATUS__GUI_ACTIVE__SHIFT                                                                        0x1f
#define GRBM_STATUS__TA_BUSY_MASK                                                                             0x00004000L
#define GRBM_STATUS__GDS_BUSY_MASK                                                                            0x00008000L
#define GRBM_STATUS__GE_BUSY_NO_DMA_MASK                                                                      0x00010000L
#define GRBM_STATUS__SX_BUSY_MASK                                                                             0x00100000L
#define GRBM_STATUS__SPI_BUSY_MASK                                                                            0x00400000L
#define GRBM_STATUS__BCI_BUSY_MASK                                                                            0x00800000L
#define GRBM_STATUS__SC_BUSY_MASK                                                                             0x01000000L
#define GRBM_STATUS__PA_BUSY_MASK                                                                             0x02000000L
#define GRBM_STATUS__DB_BUSY_MASK                                                                             0x04000000L
#define GRBM_STATUS__CP_COHERENCY_BUSY_MASK                                                                   0x10000000L
#define GRBM_STATUS__CP_BUSY_MASK                                                                             0x20000000L
#define GRBM_STATUS__CB_BUSY_MASK                                                                             0x40000000L
#define GRBM_STATUS__GUI_ACTIVE_MASK                                                                          0x80000000L
//GRBM_STATUS_SE0
//GRBM_STATUS3
//GRBM_SOFT_RESET
#define GRBM_SOFT_RESET__SOFT_RESET_CP__SHIFT                                                                 0x0
#define GRBM_SOFT_RESET__SOFT_RESET_RLC__SHIFT                                                                0x2
#define GRBM_SOFT_RESET__SOFT_RESET_GFX__SHIFT                                                                0x10
#define GRBM_SOFT_RESET__SOFT_RESET_CPF__SHIFT                                                                0x11
#define GRBM_SOFT_RESET__SOFT_RESET_CPC__SHIFT                                                                0x12
#define GRBM_SOFT_RESET__SOFT_RESET_CPG__SHIFT                                                                0x13
#define GRBM_SOFT_RESET__SOFT_RESET_SDMA0__SHIFT                                                              0x17
#define GRBM_SOFT_RESET__SOFT_RESET_CP_MASK                                                                   0x00000001L
#define GRBM_SOFT_RESET__SOFT_RESET_RLC_MASK                                                                  0x00000004L
#define GRBM_SOFT_RESET__SOFT_RESET_GFX_MASK                                                                  0x00010000L
#define GRBM_SOFT_RESET__SOFT_RESET_CPF_MASK                                                                  0x00020000L
#define GRBM_SOFT_RESET__SOFT_RESET_CPC_MASK                                                                  0x00040000L
#define GRBM_SOFT_RESET__SOFT_RESET_CPG_MASK                                                                  0x00080000L
#define GRBM_SOFT_RESET__SOFT_RESET_SDMA0_MASK                                                                0x00800000L
//GRBM_GFX_CLKEN_CNTL
//GRBM_WAIT_IDLE_CLOCKS
//GRBM_READ_ERROR
//GRBM_READ_ERROR2
//GRBM_INT_CNTL
//GRBM_TRAP_OP
//GRBM_TRAP_ADDR
//GRBM_TRAP_ADDR_MSK
//GRBM_TRAP_WD
//GRBM_TRAP_WD_MSK
//GRBM_WRITE_ERROR
//GRBM_CHIP_REVISION
//GRBM_IH_CREDIT
//GRBM_PWR_CNTL2
//GRBM_UTCL2_INVAL_RANGE_START
//GRBM_UTCL2_INVAL_RANGE_END
//GRBM_INVALID_PIPE
//GRBM_FENCE_RANGE0
//GRBM_FENCE_RANGE1
//GRBM_SCRATCH_REG0
//GRBM_SCRATCH_REG1
//GRBM_SCRATCH_REG2
//GRBM_SCRATCH_REG3
//GRBM_SCRATCH_REG4
//GRBM_SCRATCH_REG5
//GRBM_SCRATCH_REG6
//GRBM_SCRATCH_REG7
//VIOLATION_DATA_ASYNC_VF_PROG


// addressBlock: gc_cpdec
//CP_CPC_DEBUG_CNTL
//CP_CPC_DEBUG_DATA
//CP_CPC_STATUS
//CP_CPC_BUSY_STAT
//CP_CPC_STALLED_STAT1
//CP_CPF_STATUS
//CP_CPF_BUSY_STAT
//CP_CPF_STALLED_STAT1
//CP_CPC_BUSY_STAT2
//CP_CPC_GRBM_FREE_COUNT
//CP_MEC_ME1_HEADER_DUMP
//CP_MEC_ME2_HEADER_DUMP
//CP_CPC_SCRATCH_INDEX
//CP_CPC_SCRATCH_DATA
//CP_CPF_GRBM_FREE_COUNT
//CP_CPF_BUSY_STAT2
//CP_CPC_HALT_HYST_COUNT
//CP_STALLED_STAT3
//CP_STALLED_STAT1
//CP_STALLED_STAT2
//CP_BUSY_STAT
//CP_STAT
//CP_ME_HEADER_DUMP
//CP_PFP_HEADER_DUMP
//CP_GRBM_FREE_COUNT
//CP_PFP_INSTR_PNTR
//CP_ME_INSTR_PNTR
//CP_MEC1_INSTR_PNTR
//CP_MEC2_INSTR_PNTR
//CP_CSF_STAT
//CP_CNTX_STAT
//CP_ME_PREEMPTION
//CP_RB1_RPTR
//CP_RB0_RPTR
//CP_RB_RPTR
//CP_RB_WPTR_DELAY
//CP_RB_WPTR_POLL_CNTL
#define CP_RB_WPTR_POLL_CNTL__POLL_FREQUENCY__SHIFT                                                           0x0
#define CP_RB_WPTR_POLL_CNTL__IDLE_POLL_COUNT__SHIFT                                                          0x10
#define CP_RB_WPTR_POLL_CNTL__POLL_FREQUENCY_MASK                                                             0x0000FFFFL
#define CP_RB_WPTR_POLL_CNTL__IDLE_POLL_COUNT_MASK                                                            0xFFFF0000L
//CP_ROQ1_THRESHOLDS
//CP_ROQ2_THRESHOLDS
//CP_STQ_THRESHOLDS
//CP_MEQ_THRESHOLDS
//CP_ROQ_AVAIL
//CP_STQ_AVAIL
//CP_ROQ2_AVAIL
//CP_MEQ_AVAIL
//CP_CMD_INDEX
//CP_CMD_DATA
//CP_ROQ_RB_STAT
//CP_ROQ_IB1_STAT
//CP_ROQ_IB2_STAT
//CP_STQ_STAT
//CP_STQ_WR_STAT
//CP_MEQ_STAT
//CP_ROQ3_THRESHOLDS
//CP_ROQ_DB_STAT


// addressBlock: gc_padec
//VGT_DMA_DATA_FIFO_DEPTH
//VGT_DMA_REQ_FIFO_DEPTH
//VGT_DRAW_INIT_FIFO_DEPTH
//VGT_MC_LAT_CNTL
//WD_CNTL_STATUS
//CC_GC_PRIM_CONFIG
//WD_QOS
//WD_UTCL1_CNTL
//WD_UTCL1_STATUS
//IA_UTCL1_CNTL
//IA_UTCL1_STATUS
//CC_GC_SA_UNIT_DISABLE
#define CC_GC_SA_UNIT_DISABLE__SA_DISABLE__SHIFT                                                              0x8
#define CC_GC_SA_UNIT_DISABLE__SA_DISABLE_MASK                                                                0x00FFFF00L
//GE_RATE_CNTL_1
//GE_RATE_CNTL_2
//VGT_SYS_CONFIG
//GE_PRIV_CONTROL
//GE_STATUS
//VGT_GS_MAX_WAVE_ID
//GFX_PIPE_CONTROL
//CC_GC_SHADER_ARRAY_CONFIG
#define CC_GC_SHADER_ARRAY_CONFIG__INACTIVE_WGPS__SHIFT                                                       0x10
#define CC_GC_SHADER_ARRAY_CONFIG__INACTIVE_WGPS_MASK                                                         0xFFFF0000L
//GE2_SE_CNTL_STATUS
//GE_SPI_IF_SAFE_REG
//GE_PA_IF_SAFE_REG
//PA_CL_CNTL_STATUS
//PA_CL_ENHANCE
//PA_SU_CNTL_STATUS
//PA_SC_FIFO_DEPTH_CNTL


// addressBlock: gc_sqdec
//SQ_CONFIG
//SQC_CONFIG
//LDS_CONFIG
//SQ_RANDOM_WAVE_PRI
//SQG_STATUS
//SQ_FIFO_SIZES
//SP_CONFIG
//SQ_ARB_CONFIG
//SQ_DEBUG_HOST_TRAP_STATUS
//SQG_GL1H_STATUS
//SQG_CONFIG
//CC_GC_SHADER_RATE_CONFIG
//SQ_INTERRUPT_AUTO_MASK
//SQ_INTERRUPT_MSG_CTRL
#define SQ_INTERRUPT_MSG_CTRL__STALL__SHIFT                                                                   0x0
#define SQ_INTERRUPT_MSG_CTRL__STALL_MASK                                                                     0x00000001L
//SQ_WATCH0_ADDR_H
//SQ_WATCH0_ADDR_L
//SQ_WATCH0_CNTL
//SQ_WATCH1_ADDR_H
//SQ_WATCH1_ADDR_L
//SQ_WATCH1_CNTL
//SQ_WATCH2_ADDR_H
//SQ_WATCH2_ADDR_L
//SQ_WATCH2_CNTL
//SQ_WATCH3_ADDR_H
//SQ_WATCH3_ADDR_L
//SQ_WATCH3_CNTL
//SQ_IND_INDEX
#define SQ_IND_INDEX__WAVE_ID__SHIFT                                                                          0x0
#define SQ_IND_INDEX__WORKITEM_ID__SHIFT                                                                      0x5
#define SQ_IND_INDEX__INDEX__SHIFT                                                                            0x10
#define SQ_IND_INDEX__AUTO_INCR_MASK                                                                          0x00000800L
//SQ_IND_DATA
//SQ_CMD
#define SQ_CMD__CMD__SHIFT                                                                                    0x0
#define SQ_CMD__MODE__SHIFT                                                                                   0x4
#define SQ_CMD__CHECK_VMID__SHIFT                                                                             0x7
#define SQ_CMD__VM_ID__SHIFT                                                                                  0x1c
#define SQ_CMD__CMD_MASK                                                                                      0x0000000FL
#define SQ_CMD__MODE_MASK                                                                                     0x00000070L
#define SQ_CMD__CHECK_VMID_MASK                                                                               0x00000080L
#define SQ_CMD__VM_ID_MASK                                                                                    0xF0000000L
//SQC_MISC_CONFIG


// addressBlock: gc_shsdec
//SX_DEBUG_1
//SPI_PS_MAX_WAVE_ID
//SPI_GFX_CNTL
//SPI_CSG_PIPE_CONTROL
//SPI_EDC_CNT
#define SPI_EDC_CNT__SPI_SR_MEM_SED_COUNT__SHIFT                                                              0x0
#define SPI_EDC_CNT__SPI_SR_MEM_SED_COUNT_MASK                                                                0x00000003L
//SPI_CONFIG_PS_CU_EN
//SPI_WF_LIFETIME_CNTL
//SPI_WF_LIFETIME_LIMIT_0
//SPI_WF_LIFETIME_LIMIT_1
//SPI_WF_LIFETIME_LIMIT_2
//SPI_WF_LIFETIME_LIMIT_3
//SPI_WF_LIFETIME_LIMIT_4
//SPI_WF_LIFETIME_LIMIT_5
//SPI_WF_LIFETIME_STATUS_0
//SPI_WF_LIFETIME_STATUS_2
//SPI_WF_LIFETIME_STATUS_4
//SPI_WF_LIFETIME_STATUS_6
//SPI_WF_LIFETIME_STATUS_7
//SPI_WF_LIFETIME_STATUS_9
//SPI_WF_LIFETIME_STATUS_11
//SPI_WF_LIFETIME_STATUS_13
//SPI_WF_LIFETIME_STATUS_14
//SPI_WF_LIFETIME_STATUS_15
//SPI_WF_LIFETIME_STATUS_16
//SPI_WF_LIFETIME_STATUS_17
//SPI_WF_LIFETIME_STATUS_18
//SPI_WF_LIFETIME_STATUS_19
//SPI_WF_LIFETIME_STATUS_20
//SPI_WF_LIFETIME_STATUS_21
//SPI_LB_CTR_CTRL
//SPI_LB_WGP_MASK
//SPI_LB_DATA_REG
//SPI_PG_ENABLE_STATIC_WGP_MASK
//SPI_SX_EXPORT_BUFFER_SIZES
//SPI_SX_SCOREBOARD_BUFFER_SIZES
//SPI_CSQ_WF_ACTIVE_STATUS
//SPI_CSQ_WF_ACTIVE_COUNT_0
//SPI_CSQ_WF_ACTIVE_COUNT_1
//SPI_CSQ_WF_ACTIVE_COUNT_2
//SPI_CSQ_WF_ACTIVE_COUNT_3
//SPI_LB_DATA_WAVES
//SPI_LB_DATA_PERWGP_WAVE_HSGS
//SPI_LB_DATA_PERWGP_WAVE_PS
//SPI_LB_DATA_PERWGP_WAVE_CS
//SPI_WF_ACTIVE_COUNT_GFX
//SPI_WF_ACTIVE_COUNT_HPG
//SPI_P0_TRAP_SCREEN_PSBA_LO
//SPI_P0_TRAP_SCREEN_PSBA_HI
//SPI_P0_TRAP_SCREEN_PSMA_LO
//SPI_P0_TRAP_SCREEN_PSMA_HI
//SPI_P0_TRAP_SCREEN_GPR_MIN
//SPI_P1_TRAP_SCREEN_PSBA_LO
//SPI_P1_TRAP_SCREEN_PSBA_HI
//SPI_P1_TRAP_SCREEN_PSMA_LO
//SPI_P1_TRAP_SCREEN_PSMA_HI
//SPI_P1_TRAP_SCREEN_GPR_MIN
//SPI_GFX_CRAWLER_CONFIG
//SPI_CS_CRAWLER_CONFIG


// addressBlock: gc_tpdec
//TD_CNTL
//TD_STATUS
//TD_POWER_CNTL
//TD_CNTL2
//TD_SCRATCH
//TA_CNTL
//TA_CNTL_AUX
//TA_CNTL2
#define TA_CNTL2__TRUNCATE_COORD_MODE__SHIFT                                                                  0x12
#define TA_CNTL2__TRUNCATE_COORD_MODE_MASK                                                                    0x00040000L
//TA_STATUS
//TA_SCRATCH


// addressBlock: gc_gdsdec
//GDS_CONFIG
//GDS_CNTL_STATUS
//GDS_ENHANCE
//GDS_PROTECTION_FAULT
//GDS_VM_PROTECTION_FAULT
//GDS_EDC_CNT
#define GDS_EDC_CNT__GDS_MEM_DED__SHIFT                                                                       0x0
#define GDS_EDC_CNT__GDS_INPUT_QUEUE_SED__SHIFT                                                               0x2
#define GDS_EDC_CNT__GDS_MEM_SEC__SHIFT                                                                       0x4
#define GDS_EDC_CNT__GDS_MEM_DED_MASK                                                                         0x00000003L
#define GDS_EDC_CNT__GDS_INPUT_QUEUE_SED_MASK                                                                 0x0000000CL
#define GDS_EDC_CNT__GDS_MEM_SEC_MASK                                                                         0x00000030L
//GDS_EDC_GRBM_CNT
#define GDS_EDC_GRBM_CNT__DED__SHIFT                                                                          0x0
#define GDS_EDC_GRBM_CNT__SEC__SHIFT                                                                          0x2
#define GDS_EDC_GRBM_CNT__DED_MASK                                                                            0x00000003L
#define GDS_EDC_GRBM_CNT__SEC_MASK                                                                            0x0000000CL
//GDS_EDC_OA_DED
#define GDS_EDC_OA_DED__ME0_GFXHP3D_PIX_DED__SHIFT                                                            0x0
#define GDS_EDC_OA_DED__ME0_GFXHP3D_VTX_DED__SHIFT                                                            0x1
#define GDS_EDC_OA_DED__ME0_CS_DED__SHIFT                                                                     0x2
#define GDS_EDC_OA_DED__ME0_GFXHP3D_GS_DED__SHIFT                                                             0x3
#define GDS_EDC_OA_DED__ME1_PIPE0_DED__SHIFT                                                                  0x4
#define GDS_EDC_OA_DED__ME1_PIPE1_DED__SHIFT                                                                  0x5
#define GDS_EDC_OA_DED__ME1_PIPE2_DED__SHIFT                                                                  0x6
#define GDS_EDC_OA_DED__ME1_PIPE3_DED__SHIFT                                                                  0x7
#define GDS_EDC_OA_DED__ME2_PIPE0_DED__SHIFT                                                                  0x8
#define GDS_EDC_OA_DED__ME2_PIPE1_DED__SHIFT                                                                  0x9
#define GDS_EDC_OA_DED__ME2_PIPE2_DED__SHIFT                                                                  0xa
#define GDS_EDC_OA_DED__ME2_PIPE3_DED__SHIFT                                                                  0xb
#define GDS_EDC_OA_DED__ME0_GFXHP3D_PIX_DED_MASK                                                              0x00000001L
#define GDS_EDC_OA_DED__ME0_GFXHP3D_VTX_DED_MASK                                                              0x00000002L
#define GDS_EDC_OA_DED__ME0_CS_DED_MASK                                                                       0x00000004L
#define GDS_EDC_OA_DED__ME0_GFXHP3D_GS_DED_MASK                                                               0x00000008L
#define GDS_EDC_OA_DED__ME1_PIPE0_DED_MASK                                                                    0x00000010L
#define GDS_EDC_OA_DED__ME1_PIPE1_DED_MASK                                                                    0x00000020L
#define GDS_EDC_OA_DED__ME1_PIPE2_DED_MASK                                                                    0x00000040L
#define GDS_EDC_OA_DED__ME1_PIPE3_DED_MASK                                                                    0x00000080L
#define GDS_EDC_OA_DED__ME2_PIPE0_DED_MASK                                                                    0x00000100L
#define GDS_EDC_OA_DED__ME2_PIPE1_DED_MASK                                                                    0x00000200L
#define GDS_EDC_OA_DED__ME2_PIPE2_DED_MASK                                                                    0x00000400L
#define GDS_EDC_OA_DED__ME2_PIPE3_DED_MASK                                                                    0x00000800L
//GDS_EDC_OA_PHY_CNT
#define GDS_EDC_OA_PHY_CNT__ME0_CS_PIPE_MEM_SEC__SHIFT                                                        0x0
#define GDS_EDC_OA_PHY_CNT__ME0_CS_PIPE_MEM_DED__SHIFT                                                        0x2
#define GDS_EDC_OA_PHY_CNT__PHY_CMD_RAM_MEM_SEC__SHIFT                                                        0x4
#define GDS_EDC_OA_PHY_CNT__PHY_CMD_RAM_MEM_DED__SHIFT                                                        0x6
#define GDS_EDC_OA_PHY_CNT__PHY_DATA_RAM_MEM_SED__SHIFT                                                       0x8
#define GDS_EDC_OA_PHY_CNT__ME0_CS_PIPE_MEM_SEC_MASK                                                          0x00000003L
#define GDS_EDC_OA_PHY_CNT__ME0_CS_PIPE_MEM_DED_MASK                                                          0x0000000CL
#define GDS_EDC_OA_PHY_CNT__PHY_CMD_RAM_MEM_SEC_MASK                                                          0x00000030L
#define GDS_EDC_OA_PHY_CNT__PHY_CMD_RAM_MEM_DED_MASK                                                          0x000000C0L
#define GDS_EDC_OA_PHY_CNT__PHY_DATA_RAM_MEM_SED_MASK                                                         0x00000300L
//GDS_EDC_OA_PIPE_CNT
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE0_PIPE_MEM_SEC__SHIFT                                                    0x0
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE0_PIPE_MEM_DED__SHIFT                                                    0x2
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE1_PIPE_MEM_SEC__SHIFT                                                    0x4
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE1_PIPE_MEM_DED__SHIFT                                                    0x6
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE2_PIPE_MEM_SEC__SHIFT                                                    0x8
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE2_PIPE_MEM_DED__SHIFT                                                    0xa
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE3_PIPE_MEM_SEC__SHIFT                                                    0xc
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE3_PIPE_MEM_DED__SHIFT                                                    0xe
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE0_PIPE_MEM_SEC_MASK                                                      0x00000003L
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE0_PIPE_MEM_DED_MASK                                                      0x0000000CL
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE1_PIPE_MEM_SEC_MASK                                                      0x00000030L
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE1_PIPE_MEM_DED_MASK                                                      0x000000C0L
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE2_PIPE_MEM_SEC_MASK                                                      0x00000300L
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE2_PIPE_MEM_DED_MASK                                                      0x00000C00L
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE3_PIPE_MEM_SEC_MASK                                                      0x00003000L
#define GDS_EDC_OA_PIPE_CNT__ME1_PIPE3_PIPE_MEM_DED_MASK                                                      0x0000C000L


// addressBlock: gc_rbdec
//DB_DEBUG
//DB_DEBUG2
//DB_DEBUG3
//DB_DEBUG4
//DB_ETILE_STUTTER_CONTROL
//DB_LTILE_STUTTER_CONTROL
//DB_EQUAD_STUTTER_CONTROL
//DB_LQUAD_STUTTER_CONTROL
//DB_CREDIT_LIMIT
//DB_WATERMARKS
//DB_SUBTILE_CONTROL
//DB_FREE_CACHELINES
//DB_FIFO_DEPTH1
//DB_FIFO_DEPTH2
//DB_LAST_OF_BURST_CONFIG
//DB_RING_CONTROL
#define DB_RING_CONTROL__COUNTER_CONTROL__SHIFT                                                               0x0
#define DB_RING_CONTROL__COUNTER_CONTROL_MASK                                                                 0x00000003L
//DB_MEM_ARB_WATERMARKS
//DB_FIFO_DEPTH3
//DB_DEBUG6
//DB_EXCEPTION_CONTROL
//DB_DEBUG7
//DB_DEBUG5
//DB_FGCG_SRAMS_CLK_CTRL
//DB_FGCG_INTERFACES_CLK_CTRL
//DB_FIFO_DEPTH4
//CC_RB_REDUNDANCY
//CC_RB_BACKEND_DISABLE
#define CC_RB_BACKEND_DISABLE__BACKEND_DISABLE__SHIFT                                                         0x4
#define CC_RB_BACKEND_DISABLE__BACKEND_DISABLE_MASK                                                           0xFFFFFFF0L
//GB_ADDR_CONFIG
#define GB_ADDR_CONFIG__NUM_PIPES__SHIFT                                                                      0x0
#define GB_ADDR_CONFIG__PIPE_INTERLEAVE_SIZE__SHIFT                                                           0x3
#define GB_ADDR_CONFIG__MAX_COMPRESSED_FRAGS__SHIFT                                                           0x6
#define GB_ADDR_CONFIG__NUM_PKRS__SHIFT                                                                       0x8
#define GB_ADDR_CONFIG__NUM_SHADER_ENGINES__SHIFT                                                             0x13
#define GB_ADDR_CONFIG__NUM_RB_PER_SE__SHIFT                                                                  0x1a
#define GB_ADDR_CONFIG__NUM_PIPES_MASK                                                                        0x00000007L
#define GB_ADDR_CONFIG__PIPE_INTERLEAVE_SIZE_MASK                                                             0x00000038L
#define GB_ADDR_CONFIG__MAX_COMPRESSED_FRAGS_MASK                                                             0x000000C0L
#define GB_ADDR_CONFIG__NUM_PKRS_MASK                                                                         0x00000700L
#define GB_ADDR_CONFIG__NUM_SHADER_ENGINES_MASK                                                               0x00180000L
#define GB_ADDR_CONFIG__NUM_RB_PER_SE_MASK                                                                    0x0C000000L
//GB_BACKEND_MAP
//GB_GPU_ID
//CC_RB_DAISY_CHAIN
//GB_ADDR_CONFIG_READ
//CB_KEY_OVERRIDE_0
//CB_KEY_OVERRIDE_1
//CB_KEY_OVERRIDE_2
//CB_KEY_OVERRIDE_3
//CB_KEY_OVERRIDE_4
//CB_KEY_OVERRIDE_5
//CB_KEY_OVERRIDE_6
//CB_KEY_OVERRIDE_7
//CB_HW_CONTROL_4
//CB_HW_CONTROL_3
//CB_HW_CONTROL
//CB_HW_CONTROL_1
//CB_HW_CONTROL_2
//CB_DCC_CONFIG
//CB_HW_MEM_ARBITER_RD
//CB_HW_MEM_ARBITER_WR
//CB_FGCG_SRAM_OVERRIDE
//CB_DCC_CONFIG2
//CHICKEN_BITS
//CB_CACHE_EVICT_POINTS


// addressBlock: gc_gceadec
//GCEA_DRAM_RD_CLI2GRP_MAP0
//GCEA_DRAM_RD_CLI2GRP_MAP1
//GCEA_DRAM_WR_CLI2GRP_MAP0
//GCEA_DRAM_WR_CLI2GRP_MAP1
//GCEA_DRAM_RD_GRP2VC_MAP
//GCEA_DRAM_WR_GRP2VC_MAP
//GCEA_DRAM_RD_LAZY
//GCEA_DRAM_WR_LAZY
//GCEA_DRAM_RD_CAM_CNTL
//GCEA_DRAM_WR_CAM_CNTL
//GCEA_DRAM_PAGE_BURST
//GCEA_DRAM_RD_PRI_AGE
//GCEA_DRAM_WR_PRI_AGE
//GCEA_DRAM_RD_PRI_QUEUING
//GCEA_DRAM_WR_PRI_QUEUING
//GCEA_DRAM_RD_PRI_FIXED
//GCEA_DRAM_WR_PRI_FIXED
//GCEA_DRAM_RD_PRI_URGENCY
//GCEA_DRAM_WR_PRI_URGENCY
//GCEA_DRAM_RD_PRI_QUANT_PRI1
//GCEA_DRAM_RD_PRI_QUANT_PRI2
//GCEA_DRAM_RD_PRI_QUANT_PRI3
//GCEA_DRAM_WR_PRI_QUANT_PRI1
//GCEA_DRAM_WR_PRI_QUANT_PRI2
//GCEA_DRAM_WR_PRI_QUANT_PRI3
//GCEA_IO_RD_CLI2GRP_MAP0
//GCEA_IO_RD_CLI2GRP_MAP1
//GCEA_IO_WR_CLI2GRP_MAP0
//GCEA_IO_WR_CLI2GRP_MAP1
//GCEA_IO_RD_COMBINE_FLUSH
//GCEA_IO_WR_COMBINE_FLUSH
//GCEA_IO_GROUP_BURST
//GCEA_IO_RD_PRI_AGE
//GCEA_IO_WR_PRI_AGE
//GCEA_IO_RD_PRI_QUEUING
//GCEA_IO_WR_PRI_QUEUING
//GCEA_IO_RD_PRI_FIXED
//GCEA_IO_WR_PRI_FIXED
//GCEA_IO_RD_PRI_URGENCY
//GCEA_IO_WR_PRI_URGENCY
//GCEA_IO_RD_PRI_URGENCY_MASKING
//GCEA_IO_WR_PRI_URGENCY_MASKING
//GCEA_IO_RD_PRI_QUANT_PRI1
//GCEA_IO_RD_PRI_QUANT_PRI2
//GCEA_IO_RD_PRI_QUANT_PRI3
//GCEA_IO_WR_PRI_QUANT_PRI1
//GCEA_IO_WR_PRI_QUANT_PRI2
//GCEA_IO_WR_PRI_QUANT_PRI3
//GCEA_SDP_ARB_DRAM
//GCEA_SDP_ARB_FINAL
//GCEA_SDP_DRAM_PRIORITY
//GCEA_SDP_IO_PRIORITY
//GCEA_SDP_CREDITS
//GCEA_SDP_TAG_RESERVE0
//GCEA_SDP_TAG_RESERVE1
//GCEA_SDP_VCC_RESERVE0
//GCEA_SDP_VCC_RESERVE1
//GCEA_SDP_VCD_RESERVE0


// addressBlock: gc_gceadec2
//GCEA_SDP_VCD_RESERVE1
//GCEA_SDP_REQ_CNTL
//GCEA_MISC
//GCEA_LATENCY_SAMPLING
//GCEA_MAM_CTRL2
//GCEA_MAM_CTRL
//GCEA_EDC_CNT
#define GCEA_EDC_CNT__DRAMRD_CMDMEM_SEC_COUNT__SHIFT                                                          0x0
#define GCEA_EDC_CNT__DRAMRD_CMDMEM_DED_COUNT__SHIFT                                                          0x2
#define GCEA_EDC_CNT__DRAMWR_CMDMEM_SEC_COUNT__SHIFT                                                          0x4
#define GCEA_EDC_CNT__DRAMWR_CMDMEM_DED_COUNT__SHIFT                                                          0x6
#define GCEA_EDC_CNT__DRAMWR_DATAMEM_SEC_COUNT__SHIFT                                                         0x8
#define GCEA_EDC_CNT__DRAMWR_DATAMEM_DED_COUNT__SHIFT                                                         0xa
#define GCEA_EDC_CNT__RRET_TAGMEM_SEC_COUNT__SHIFT                                                            0xc
#define GCEA_EDC_CNT__RRET_TAGMEM_DED_COUNT__SHIFT                                                            0xe
#define GCEA_EDC_CNT__WRET_TAGMEM_SEC_COUNT__SHIFT                                                            0x10
#define GCEA_EDC_CNT__WRET_TAGMEM_DED_COUNT__SHIFT                                                            0x12
#define GCEA_EDC_CNT__IOWR_DATAMEM_SEC_COUNT__SHIFT                                                           0x14
#define GCEA_EDC_CNT__IOWR_DATAMEM_DED_COUNT__SHIFT                                                           0x16
#define GCEA_EDC_CNT__DRAMRD_PAGEMEM_SED_COUNT__SHIFT                                                         0x18
#define GCEA_EDC_CNT__DRAMWR_PAGEMEM_SED_COUNT__SHIFT                                                         0x1a
#define GCEA_EDC_CNT__IORD_CMDMEM_SED_COUNT__SHIFT                                                            0x1c
#define GCEA_EDC_CNT__IOWR_CMDMEM_SED_COUNT__SHIFT                                                            0x1e
#define GCEA_EDC_CNT__DRAMRD_CMDMEM_SEC_COUNT_MASK                                                            0x00000003L
#define GCEA_EDC_CNT__DRAMRD_CMDMEM_DED_COUNT_MASK                                                            0x0000000CL
#define GCEA_EDC_CNT__DRAMWR_CMDMEM_SEC_COUNT_MASK                                                            0x00000030L
#define GCEA_EDC_CNT__DRAMWR_CMDMEM_DED_COUNT_MASK                                                            0x000000C0L
#define GCEA_EDC_CNT__DRAMWR_DATAMEM_SEC_COUNT_MASK                                                           0x00000300L
#define GCEA_EDC_CNT__DRAMWR_DATAMEM_DED_COUNT_MASK                                                           0x00000C00L
#define GCEA_EDC_CNT__RRET_TAGMEM_SEC_COUNT_MASK                                                              0x00003000L
#define GCEA_EDC_CNT__RRET_TAGMEM_DED_COUNT_MASK                                                              0x0000C000L
#define GCEA_EDC_CNT__WRET_TAGMEM_SEC_COUNT_MASK                                                              0x00030000L
#define GCEA_EDC_CNT__WRET_TAGMEM_DED_COUNT_MASK                                                              0x000C0000L
#define GCEA_EDC_CNT__IOWR_DATAMEM_SEC_COUNT_MASK                                                             0x00300000L
#define GCEA_EDC_CNT__IOWR_DATAMEM_DED_COUNT_MASK                                                             0x00C00000L
#define GCEA_EDC_CNT__DRAMRD_PAGEMEM_SED_COUNT_MASK                                                           0x03000000L
#define GCEA_EDC_CNT__DRAMWR_PAGEMEM_SED_COUNT_MASK                                                           0x0C000000L
#define GCEA_EDC_CNT__IORD_CMDMEM_SED_COUNT_MASK                                                              0x30000000L
#define GCEA_EDC_CNT__IOWR_CMDMEM_SED_COUNT_MASK                                                              0xC0000000L
//GCEA_EDC_CNT2
#define GCEA_EDC_CNT2__GMIRD_CMDMEM_SEC_COUNT__SHIFT                                                          0x0
#define GCEA_EDC_CNT2__GMIRD_CMDMEM_DED_COUNT__SHIFT                                                          0x2
#define GCEA_EDC_CNT2__GMIWR_CMDMEM_SEC_COUNT__SHIFT                                                          0x4
#define GCEA_EDC_CNT2__GMIWR_CMDMEM_DED_COUNT__SHIFT                                                          0x6
#define GCEA_EDC_CNT2__GMIWR_DATAMEM_SEC_COUNT__SHIFT                                                         0x8
#define GCEA_EDC_CNT2__GMIWR_DATAMEM_DED_COUNT__SHIFT                                                         0xa
#define GCEA_EDC_CNT2__GMIRD_PAGEMEM_SED_COUNT__SHIFT                                                         0xc
#define GCEA_EDC_CNT2__GMIWR_PAGEMEM_SED_COUNT__SHIFT                                                         0xe
#define GCEA_EDC_CNT2__MAM_D0MEM_SED_COUNT__SHIFT                                                             0x10
#define GCEA_EDC_CNT2__MAM_D1MEM_SED_COUNT__SHIFT                                                             0x12
#define GCEA_EDC_CNT2__MAM_D2MEM_SED_COUNT__SHIFT                                                             0x14
#define GCEA_EDC_CNT2__MAM_D3MEM_SED_COUNT__SHIFT                                                             0x16
#define GCEA_EDC_CNT2__MAM_D0MEM_DED_COUNT__SHIFT                                                             0x18
#define GCEA_EDC_CNT2__MAM_D1MEM_DED_COUNT__SHIFT                                                             0x1a
#define GCEA_EDC_CNT2__MAM_D2MEM_DED_COUNT__SHIFT                                                             0x1c
#define GCEA_EDC_CNT2__MAM_D3MEM_DED_COUNT__SHIFT                                                             0x1e
#define GCEA_EDC_CNT2__GMIRD_CMDMEM_SEC_COUNT_MASK                                                            0x00000003L
#define GCEA_EDC_CNT2__GMIRD_CMDMEM_DED_COUNT_MASK                                                            0x0000000CL
#define GCEA_EDC_CNT2__GMIWR_CMDMEM_SEC_COUNT_MASK                                                            0x00000030L
#define GCEA_EDC_CNT2__GMIWR_CMDMEM_DED_COUNT_MASK                                                            0x000000C0L
#define GCEA_EDC_CNT2__GMIWR_DATAMEM_SEC_COUNT_MASK                                                           0x00000300L
#define GCEA_EDC_CNT2__GMIWR_DATAMEM_DED_COUNT_MASK                                                           0x00000C00L
#define GCEA_EDC_CNT2__GMIRD_PAGEMEM_SED_COUNT_MASK                                                           0x00003000L
#define GCEA_EDC_CNT2__GMIWR_PAGEMEM_SED_COUNT_MASK                                                           0x0000C000L
#define GCEA_EDC_CNT2__MAM_D0MEM_SED_COUNT_MASK                                                               0x00030000L
#define GCEA_EDC_CNT2__MAM_D1MEM_SED_COUNT_MASK                                                               0x000C0000L
#define GCEA_EDC_CNT2__MAM_D2MEM_SED_COUNT_MASK                                                               0x00300000L
#define GCEA_EDC_CNT2__MAM_D3MEM_SED_COUNT_MASK                                                               0x00C00000L
#define GCEA_EDC_CNT2__MAM_D0MEM_DED_COUNT_MASK                                                               0x03000000L
#define GCEA_EDC_CNT2__MAM_D1MEM_DED_COUNT_MASK                                                               0x0C000000L
#define GCEA_EDC_CNT2__MAM_D2MEM_DED_COUNT_MASK                                                               0x30000000L
#define GCEA_EDC_CNT2__MAM_D3MEM_DED_COUNT_MASK                                                               0xC0000000L
//GCEA_GL2C_XBR_MAXBURST
//GCEA_PROBE_CNTL
//GCEA_PROBE_MAP
//GCEA_ERR_STATUS
#define GCEA_ERR_STATUS__SDP_RDRSP_STATUS__SHIFT                                                              0x0
#define GCEA_ERR_STATUS__SDP_WRRSP_STATUS__SHIFT                                                              0x4
#define GCEA_ERR_STATUS__SDP_RDRSP_DATAPARITY_ERROR__SHIFT                                                    0xa
#define GCEA_ERR_STATUS__CLEAR_ERROR_STATUS__SHIFT                                                            0xb
#define GCEA_ERR_STATUS__SDP_RDRSP_STATUS_MASK                                                                0x0000000FL
#define GCEA_ERR_STATUS__SDP_WRRSP_STATUS_MASK                                                                0x000000F0L
#define GCEA_ERR_STATUS__SDP_RDRSP_DATAPARITY_ERROR_MASK                                                      0x00000400L
#define GCEA_ERR_STATUS__CLEAR_ERROR_STATUS_MASK                                                              0x00000800L
//GCEA_MISC2


// addressBlock: gc_gceadec3
//GCEA_RRET_MEM_RESERVE
//GCEA_EDC_CNT3
#define GCEA_EDC_CNT3__DRAMRD_PAGEMEM_DED_COUNT__SHIFT                                                        0x0
#define GCEA_EDC_CNT3__DRAMWR_PAGEMEM_DED_COUNT__SHIFT                                                        0x2
#define GCEA_EDC_CNT3__IORD_CMDMEM_DED_COUNT__SHIFT                                                           0x4
#define GCEA_EDC_CNT3__IOWR_CMDMEM_DED_COUNT__SHIFT                                                           0x6
#define GCEA_EDC_CNT3__GMIRD_PAGEMEM_DED_COUNT__SHIFT                                                         0x8
#define GCEA_EDC_CNT3__GMIWR_PAGEMEM_DED_COUNT__SHIFT                                                         0xa
#define GCEA_EDC_CNT3__MAM_A0MEM_SEC_COUNT__SHIFT                                                             0xc
#define GCEA_EDC_CNT3__MAM_A0MEM_DED_COUNT__SHIFT                                                             0xe
#define GCEA_EDC_CNT3__MAM_A1MEM_SEC_COUNT__SHIFT                                                             0x10
#define GCEA_EDC_CNT3__MAM_A1MEM_DED_COUNT__SHIFT                                                             0x12
#define GCEA_EDC_CNT3__MAM_A2MEM_SEC_COUNT__SHIFT                                                             0x14
#define GCEA_EDC_CNT3__MAM_A2MEM_DED_COUNT__SHIFT                                                             0x16
#define GCEA_EDC_CNT3__MAM_A3MEM_SEC_COUNT__SHIFT                                                             0x18
#define GCEA_EDC_CNT3__MAM_A3MEM_DED_COUNT__SHIFT                                                             0x1a
#define GCEA_EDC_CNT3__MAM_AFMEM_SEC_COUNT__SHIFT                                                             0x1c
#define GCEA_EDC_CNT3__MAM_AFMEM_DED_COUNT__SHIFT                                                             0x1e
#define GCEA_EDC_CNT3__DRAMRD_PAGEMEM_DED_COUNT_MASK                                                          0x00000003L
#define GCEA_EDC_CNT3__DRAMWR_PAGEMEM_DED_COUNT_MASK                                                          0x0000000CL
#define GCEA_EDC_CNT3__IORD_CMDMEM_DED_COUNT_MASK                                                             0x00000030L
#define GCEA_EDC_CNT3__IOWR_CMDMEM_DED_COUNT_MASK                                                             0x000000C0L
#define GCEA_EDC_CNT3__GMIRD_PAGEMEM_DED_COUNT_MASK                                                           0x00000300L
#define GCEA_EDC_CNT3__GMIWR_PAGEMEM_DED_COUNT_MASK                                                           0x00000C00L
#define GCEA_EDC_CNT3__MAM_A0MEM_SEC_COUNT_MASK                                                               0x00003000L
#define GCEA_EDC_CNT3__MAM_A0MEM_DED_COUNT_MASK                                                               0x0000C000L
#define GCEA_EDC_CNT3__MAM_A1MEM_SEC_COUNT_MASK                                                               0x00030000L
#define GCEA_EDC_CNT3__MAM_A1MEM_DED_COUNT_MASK                                                               0x000C0000L
#define GCEA_EDC_CNT3__MAM_A2MEM_SEC_COUNT_MASK                                                               0x00300000L
#define GCEA_EDC_CNT3__MAM_A2MEM_DED_COUNT_MASK                                                               0x00C00000L
#define GCEA_EDC_CNT3__MAM_A3MEM_SEC_COUNT_MASK                                                               0x03000000L
#define GCEA_EDC_CNT3__MAM_A3MEM_DED_COUNT_MASK                                                               0x0C000000L
#define GCEA_EDC_CNT3__MAM_AFMEM_SEC_COUNT_MASK                                                               0x30000000L
#define GCEA_EDC_CNT3__MAM_AFMEM_DED_COUNT_MASK                                                               0xC0000000L
//GCEA_SDP_ENABLE


// addressBlock: gc_spipdec2
//SPI_PQEV_CTRL
//SPI_EXP_THROTTLE_CTRL


// addressBlock: gc_rmi_rmidec
//RMI_GENERAL_CNTL
//RMI_GENERAL_CNTL1
//RMI_GENERAL_STATUS
//RMI_SUBBLOCK_STATUS0
//RMI_SUBBLOCK_STATUS1
//RMI_SUBBLOCK_STATUS2
//RMI_SUBBLOCK_STATUS3
//RMI_XBAR_CONFIG
//RMI_PROBE_POP_LOGIC_CNTL
//RMI_UTC_XNACK_N_MISC_CNTL
//RMI_DEMUX_CNTL
//RMI_UTCL1_CNTL1
//RMI_UTCL1_CNTL2
//RMI_UTC_UNIT_CONFIG
//RMI_TCIW_FORMATTER0_CNTL
//RMI_TCIW_FORMATTER1_CNTL
//RMI_SCOREBOARD_CNTL
//RMI_SCOREBOARD_STATUS0
//RMI_SCOREBOARD_STATUS1
//RMI_SCOREBOARD_STATUS2
//RMI_XBAR_ARBITER_CONFIG
//RMI_XBAR_ARBITER_CONFIG_1
//RMI_CLOCK_CNTRL
//RMI_UTCL1_STATUS
//RMI_RB_GLX_CID_MAP
//RMI_SPARE
//RMI_SPARE_1
//RMI_SPARE_2
//CC_RMI_REDUNDANCY


// addressBlock: gc_pmmdec
//GCR_PIO_CNTL
//GCR_PIO_DATA


// addressBlock: gc_utcl1dec
//UTCL1_CTRL_1
//UTCL1_HASH_CTRL
//UTCL1_ALOG
//UTCL1_STATUS


// addressBlock: gc_gcvmsharedpfdec
//GCMC_VM_NB_MMIOBASE
//GCMC_VM_NB_MMIOLIMIT
//GCMC_VM_NB_PCI_CTRL
//GCMC_VM_NB_PCI_ARB
//GCMC_VM_NB_TOP_OF_DRAM_SLOT1
//GCMC_VM_NB_LOWER_TOP_OF_DRAM2
//GCMC_VM_NB_UPPER_TOP_OF_DRAM2
//GCMC_VM_FB_OFFSET
//GCMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_LSB
//GCMC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_MSB
//GCMC_VM_STEERING
//GCMC_SHARED_VIRT_RESET_REQ
//GCMC_MEM_POWER_LS
//GCMC_VM_CACHEABLE_DRAM_ADDRESS_START
//GCMC_VM_CACHEABLE_DRAM_ADDRESS_END
//GCMC_VM_LOCAL_SYSMEM_ADDRESS_START
//GCMC_VM_LOCAL_SYSMEM_ADDRESS_END
//GCMC_VM_APT_CNTL
//GCMC_VM_LOCAL_FB_ADDRESS_START
//GCMC_VM_LOCAL_FB_ADDRESS_END
//GCMC_VM_LOCAL_FB_ADDRESS_LOCK_CNTL
//GCUTCL2_ICG_CTRL
//GCMC_SHARED_ACTIVE_FCN_ID
//GCMC_VM_VA_1TB_CNTL
//GCUTCL2_CGTT_BUSY_CTRL
//GCMC_VM_FB_NOALLOC_CNTL
//GCUTCL2_HARVEST_BYPASS_GROUPS
//GCUTCL2_GROUP_RET_FAULT_STATUS


// addressBlock: gc_gcvml2pfdec
//GCVM_L2_CNTL
#define GCVM_L2_CNTL__ENABLE_L2_CACHE__SHIFT                                                                  0x0
#define GCVM_L2_CNTL__ENABLE_L2_FRAGMENT_PROCESSING__SHIFT                                                    0x1
#define GCVM_L2_CNTL__L2_PDE0_CACHE_TAG_GENERATION_MODE__SHIFT                                                0x8
#define GCVM_L2_CNTL__ENABLE_DEFAULT_PAGE_OUT_TO_SYSTEM_MEMORY__SHIFT                                         0xb
#define GCVM_L2_CNTL__PDE_FAULT_CLASSIFICATION__SHIFT                                                         0x12
#define GCVM_L2_CNTL__CONTEXT1_IDENTITY_ACCESS_MODE__SHIFT                                                    0x13
#define GCVM_L2_CNTL__IDENTITY_MODE_FRAGMENT_SIZE__SHIFT                                                      0x15
#define GCVM_L2_CNTL__ENABLE_L2_CACHE_MASK                                                                    0x00000001L
#define GCVM_L2_CNTL__ENABLE_L2_FRAGMENT_PROCESSING_MASK                                                      0x00000002L
#define GCVM_L2_CNTL__L2_PDE0_CACHE_TAG_GENERATION_MODE_MASK                                                  0x00000100L
#define GCVM_L2_CNTL__ENABLE_DEFAULT_PAGE_OUT_TO_SYSTEM_MEMORY_MASK                                           0x00000800L
#define GCVM_L2_CNTL__PDE_FAULT_CLASSIFICATION_MASK                                                           0x00040000L
#define GCVM_L2_CNTL__CONTEXT1_IDENTITY_ACCESS_MODE_MASK                                                      0x00180000L
#define GCVM_L2_CNTL__IDENTITY_MODE_FRAGMENT_SIZE_MASK                                                        0x03E00000L
//GCVM_L2_CNTL2
#define GCVM_L2_CNTL2__INVALIDATE_ALL_L1_TLBS__SHIFT                                                          0x0
#define GCVM_L2_CNTL2__INVALIDATE_L2_CACHE__SHIFT                                                             0x1
#define GCVM_L2_CNTL2__INVALIDATE_ALL_L1_TLBS_MASK                                                            0x00000001L
#define GCVM_L2_CNTL2__INVALIDATE_L2_CACHE_MASK                                                               0x00000002L
//GCVM_L2_CNTL3
#define GCVM_L2_CNTL3__BANK_SELECT__SHIFT                                                                     0x0
#define GCVM_L2_CNTL3__L2_CACHE_BIGK_FRAGMENT_SIZE__SHIFT                                                     0xf
#define GCVM_L2_CNTL3__BANK_SELECT_MASK                                                                       0x0000003FL
#define GCVM_L2_CNTL3__L2_CACHE_BIGK_FRAGMENT_SIZE_MASK                                                       0x000F8000L
//GCVM_L2_STATUS
//GCVM_DUMMY_PAGE_FAULT_CNTL
//GCVM_DUMMY_PAGE_FAULT_ADDR_LO32
//GCVM_DUMMY_PAGE_FAULT_ADDR_HI32
//GCVM_INVALIDATE_CNTL
//GCVM_L2_PROTECTION_FAULT_CNTL
#define GCVM_L2_PROTECTION_FAULT_CNTL__RANGE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                           0x2
#define GCVM_L2_PROTECTION_FAULT_CNTL__PDE0_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                            0x3
#define GCVM_L2_PROTECTION_FAULT_CNTL__PDE1_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                            0x4
#define GCVM_L2_PROTECTION_FAULT_CNTL__PDE2_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                            0x5
#define GCVM_L2_PROTECTION_FAULT_CNTL__TRANSLATE_FURTHER_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT               0x6
#define GCVM_L2_PROTECTION_FAULT_CNTL__NACK_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                            0x7
#define GCVM_L2_PROTECTION_FAULT_CNTL__DUMMY_PAGE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                      0x8
#define GCVM_L2_PROTECTION_FAULT_CNTL__VALID_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                           0x9
#define GCVM_L2_PROTECTION_FAULT_CNTL__READ_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                            0xa
#define GCVM_L2_PROTECTION_FAULT_CNTL__WRITE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                           0xb
#define GCVM_L2_PROTECTION_FAULT_CNTL__EXECUTE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                         0xc
#define GCVM_L2_PROTECTION_FAULT_CNTL__CRASH_ON_NO_RETRY_FAULT__SHIFT                                         0x1e
#define GCVM_L2_PROTECTION_FAULT_CNTL__CRASH_ON_RETRY_FAULT__SHIFT                                            0x1f
#define GCVM_L2_PROTECTION_FAULT_CNTL__RANGE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                             0x00000004L
#define GCVM_L2_PROTECTION_FAULT_CNTL__PDE0_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                              0x00000008L
#define GCVM_L2_PROTECTION_FAULT_CNTL__PDE1_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                              0x00000010L
#define GCVM_L2_PROTECTION_FAULT_CNTL__PDE2_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                              0x00000020L
#define GCVM_L2_PROTECTION_FAULT_CNTL__TRANSLATE_FURTHER_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                 0x00000040L
#define GCVM_L2_PROTECTION_FAULT_CNTL__NACK_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                              0x00000080L
#define GCVM_L2_PROTECTION_FAULT_CNTL__DUMMY_PAGE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                        0x00000100L
#define GCVM_L2_PROTECTION_FAULT_CNTL__VALID_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                             0x00000200L
#define GCVM_L2_PROTECTION_FAULT_CNTL__READ_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                              0x00000400L
#define GCVM_L2_PROTECTION_FAULT_CNTL__WRITE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                             0x00000800L
#define GCVM_L2_PROTECTION_FAULT_CNTL__EXECUTE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                           0x00001000L
#define GCVM_L2_PROTECTION_FAULT_CNTL__CRASH_ON_NO_RETRY_FAULT_MASK                                           0x40000000L
#define GCVM_L2_PROTECTION_FAULT_CNTL__CRASH_ON_RETRY_FAULT_MASK                                              0x80000000L
//GCVM_L2_PROTECTION_FAULT_CNTL2
#define GCVM_L2_PROTECTION_FAULT_CNTL2__ACTIVE_PAGE_MIGRATION_PTE_READ_RETRY__SHIFT                           0x12
#define GCVM_L2_PROTECTION_FAULT_CNTL2__ACTIVE_PAGE_MIGRATION_PTE_READ_RETRY_MASK                             0x00040000L
//GCVM_L2_PROTECTION_FAULT_MM_CNTL3
//GCVM_L2_PROTECTION_FAULT_MM_CNTL4
//GCVM_L2_PROTECTION_FAULT_STATUS
#define GCVM_L2_PROTECTION_FAULT_STATUS__MORE_FAULTS__SHIFT                                                   0x0
#define GCVM_L2_PROTECTION_FAULT_STATUS__WALKER_ERROR__SHIFT                                                  0x1
#define GCVM_L2_PROTECTION_FAULT_STATUS__PERMISSION_FAULTS__SHIFT                                             0x4
#define GCVM_L2_PROTECTION_FAULT_STATUS__MAPPING_ERROR__SHIFT                                                 0x8
#define GCVM_L2_PROTECTION_FAULT_STATUS__CID__SHIFT                                                           0x9
#define GCVM_L2_PROTECTION_FAULT_STATUS__RW__SHIFT                                                            0x12
#define GCVM_L2_PROTECTION_FAULT_STATUS__MORE_FAULTS_MASK                                                     0x00000001L
#define GCVM_L2_PROTECTION_FAULT_STATUS__WALKER_ERROR_MASK                                                    0x0000000EL
#define GCVM_L2_PROTECTION_FAULT_STATUS__PERMISSION_FAULTS_MASK                                               0x000000F0L
#define GCVM_L2_PROTECTION_FAULT_STATUS__MAPPING_ERROR_MASK                                                   0x00000100L
#define GCVM_L2_PROTECTION_FAULT_STATUS__CID_MASK                                                             0x0003FE00L
#define GCVM_L2_PROTECTION_FAULT_STATUS__RW_MASK                                                              0x00040000L
//GCVM_L2_PROTECTION_FAULT_ADDR_LO32
//GCVM_L2_PROTECTION_FAULT_ADDR_HI32
//GCVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32
//GCVM_L2_PROTECTION_FAULT_DEFAULT_ADDR_HI32
//GCVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_LO32
//GCVM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_HI32
//GCVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_LO32
//GCVM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_HI32
//GCVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_LO32
//GCVM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_HI32
//GCVM_L2_CNTL4
#define GCVM_L2_CNTL4__VMC_TAP_PDE_REQUEST_PHYSICAL__SHIFT                                                    0x6
#define GCVM_L2_CNTL4__VMC_TAP_PTE_REQUEST_PHYSICAL__SHIFT                                                    0x7
#define GCVM_L2_CNTL4__VMC_TAP_PDE_REQUEST_PHYSICAL_MASK                                                      0x00000040L
#define GCVM_L2_CNTL4__VMC_TAP_PTE_REQUEST_PHYSICAL_MASK                                                      0x00000080L
//GCVM_L2_MM_GROUP_RT_CLASSES
//GCVM_L2_BANK_SELECT_RESERVED_CID
//GCVM_L2_BANK_SELECT_RESERVED_CID2
//GCVM_L2_CACHE_PARITY_CNTL
//GCVM_L2_ICG_CTRL
//GCVM_L2_CNTL5
#define GCVM_L2_CNTL5__L2_CACHE_SMALLK_FRAGMENT_SIZE__SHIFT                                                   0x0
#define GCVM_L2_CNTL5__L2_CACHE_SMALLK_FRAGMENT_SIZE_MASK                                                     0x0000001FL
//GCVM_L2_GCR_CNTL
//GCVML2_WALKER_MACRO_THROTTLE_TIME
//GCVML2_WALKER_MACRO_THROTTLE_FETCH_LIMIT
//GCVML2_WALKER_MICRO_THROTTLE_TIME
//GCVML2_WALKER_MICRO_THROTTLE_FETCH_LIMIT
//GCVM_L2_CGTT_BUSY_CTRL
//GCVM_L2_PTE_CACHE_DUMP_CNTL
//GCVM_L2_PTE_CACHE_DUMP_READ
//GCVM_L2_BANK_SELECT_MASKS
//GCUTCL2_CREDIT_SAFETY_GROUP_RET_CDC
//GCUTCL2_CREDIT_SAFETY_GROUP_CLIENTS_INVREQ_CDC
//GCUTCL2_CREDIT_SAFETY_GROUP_CLIENTS_INVREQ_NOCDC
//GCVML2_CREDIT_SAFETY_IH_FAULT_INTERRUPT
//GCVML2_WALKER_CREDIT_SAFETY_FETCH_RDREQ


// addressBlock: gc_gcatcl2dec
//GC_ATC_L2_CNTL
//GC_ATC_L2_CNTL2
//GC_ATC_L2_CACHE_DATA0
//GC_ATC_L2_CACHE_DATA1
//GC_ATC_L2_CACHE_DATA2
//GC_ATC_L2_CNTL3
//GC_ATC_L2_STATUS
//GC_ATC_L2_STATUS2
//GC_ATC_L2_MISC_CG
//GC_ATC_L2_MEM_POWER_LS
//GC_ATC_L2_ICG_CTRL
//GC_ATC_L2_SDPPORT_CTRL


// addressBlock: gc_gcl2tlbpfdec
//GCL2TLB_TLB0_STATUS
//GCUTC_GPUVA_VMID_TRANSLATION_ASSIST_REQUEST_LO
//GCUTC_GPUVA_VMID_TRANSLATION_ASSIST_REQUEST_HI
//GCUTC_GPUVA_VMID_TRANSLATION_ASSIST_RESPONSE_LO
//GCUTC_GPUVA_VMID_TRANSLATION_ASSIST_RESPONSE_HI
//GCUTCL2_L2TLB_CREDIT_SAFETY_FETCH_RDREQ


// addressBlock: gc_gcvmsharedvcdec
//GCMC_VM_FB_LOCATION_BASE
#define GCMC_VM_FB_LOCATION_BASE__FB_BASE_MASK                                                                0x00FFFFFFL
//GCMC_VM_FB_LOCATION_TOP
//GCMC_VM_AGP_TOP
//GCMC_VM_AGP_BOT
//GCMC_VM_AGP_BASE
//GCMC_VM_SYSTEM_APERTURE_LOW_ADDR
//GCMC_VM_SYSTEM_APERTURE_HIGH_ADDR
//GCMC_VM_MX_L1_TLB_CNTL
#define GCMC_VM_MX_L1_TLB_CNTL__ENABLE_L1_TLB__SHIFT                                                          0x0
#define GCMC_VM_MX_L1_TLB_CNTL__SYSTEM_ACCESS_MODE__SHIFT                                                     0x3
#define GCMC_VM_MX_L1_TLB_CNTL__SYSTEM_APERTURE_UNMAPPED_ACCESS__SHIFT                                        0x5
#define GCMC_VM_MX_L1_TLB_CNTL__ENABLE_ADVANCED_DRIVER_MODEL__SHIFT                                           0x6
#define GCMC_VM_MX_L1_TLB_CNTL__ECO_BITS__SHIFT                                                               0x7
#define GCMC_VM_MX_L1_TLB_CNTL__MTYPE__SHIFT                                                                  0xb
#define GCMC_VM_MX_L1_TLB_CNTL__ENABLE_L1_TLB_MASK                                                            0x00000001L
#define GCMC_VM_MX_L1_TLB_CNTL__SYSTEM_ACCESS_MODE_MASK                                                       0x00000018L
#define GCMC_VM_MX_L1_TLB_CNTL__SYSTEM_APERTURE_UNMAPPED_ACCESS_MASK                                          0x00000020L
#define GCMC_VM_MX_L1_TLB_CNTL__ENABLE_ADVANCED_DRIVER_MODEL_MASK                                             0x00000040L
#define GCMC_VM_MX_L1_TLB_CNTL__ECO_BITS_MASK                                                                 0x00000780L
#define GCMC_VM_MX_L1_TLB_CNTL__MTYPE_MASK                                                                    0x00003800L


// addressBlock: gc_gcvml2vcdec
//GCVM_CONTEXT0_CNTL
#define GCVM_CONTEXT0_CNTL__ENABLE_CONTEXT__SHIFT                                                             0x0
#define GCVM_CONTEXT0_CNTL__PAGE_TABLE_DEPTH__SHIFT                                                           0x1
#define GCVM_CONTEXT0_CNTL__RETRY_PERMISSION_OR_INVALID_PAGE_FAULT__SHIFT                                     0x7
#define GCVM_CONTEXT0_CNTL__ENABLE_CONTEXT_MASK                                                               0x00000001L
#define GCVM_CONTEXT0_CNTL__PAGE_TABLE_DEPTH_MASK                                                             0x00000006L
#define GCVM_CONTEXT0_CNTL__RETRY_PERMISSION_OR_INVALID_PAGE_FAULT_MASK                                       0x00000080L
//GCVM_CONTEXT1_CNTL
#define GCVM_CONTEXT1_CNTL__ENABLE_CONTEXT__SHIFT                                                             0x0
#define GCVM_CONTEXT1_CNTL__PAGE_TABLE_DEPTH__SHIFT                                                           0x1
#define GCVM_CONTEXT1_CNTL__PAGE_TABLE_BLOCK_SIZE__SHIFT                                                      0x3
#define GCVM_CONTEXT1_CNTL__RETRY_PERMISSION_OR_INVALID_PAGE_FAULT__SHIFT                                     0x7
#define GCVM_CONTEXT1_CNTL__RANGE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                      0xa
#define GCVM_CONTEXT1_CNTL__DUMMY_PAGE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                 0xc
#define GCVM_CONTEXT1_CNTL__PDE0_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                       0xe
#define GCVM_CONTEXT1_CNTL__VALID_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                      0x10
#define GCVM_CONTEXT1_CNTL__READ_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                       0x12
#define GCVM_CONTEXT1_CNTL__WRITE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                      0x14
#define GCVM_CONTEXT1_CNTL__EXECUTE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                    0x16
#define GCVM_CONTEXT1_CNTL__ENABLE_CONTEXT_MASK                                                               0x00000001L
#define GCVM_CONTEXT1_CNTL__PAGE_TABLE_DEPTH_MASK                                                             0x00000006L
#define GCVM_CONTEXT1_CNTL__PAGE_TABLE_BLOCK_SIZE_MASK                                                        0x00000078L
#define GCVM_CONTEXT1_CNTL__RETRY_PERMISSION_OR_INVALID_PAGE_FAULT_MASK                                       0x00000080L
#define GCVM_CONTEXT1_CNTL__RANGE_PROTECTION_FAULT_ENABLE_INTERRUPT_MASK                                      0x00000200L
#define GCVM_CONTEXT1_CNTL__RANGE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                        0x00000400L
#define GCVM_CONTEXT1_CNTL__DUMMY_PAGE_PROTECTION_FAULT_ENABLE_INTERRUPT_MASK                                 0x00000800L
#define GCVM_CONTEXT1_CNTL__DUMMY_PAGE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                   0x00001000L
#define GCVM_CONTEXT1_CNTL__PDE0_PROTECTION_FAULT_ENABLE_INTERRUPT_MASK                                       0x00002000L
#define GCVM_CONTEXT1_CNTL__PDE0_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                         0x00004000L
#define GCVM_CONTEXT1_CNTL__VALID_PROTECTION_FAULT_ENABLE_INTERRUPT_MASK                                      0x00008000L
#define GCVM_CONTEXT1_CNTL__VALID_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                        0x00010000L
#define GCVM_CONTEXT1_CNTL__READ_PROTECTION_FAULT_ENABLE_INTERRUPT_MASK                                       0x00020000L
#define GCVM_CONTEXT1_CNTL__READ_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                         0x00040000L
#define GCVM_CONTEXT1_CNTL__WRITE_PROTECTION_FAULT_ENABLE_INTERRUPT_MASK                                      0x00080000L
#define GCVM_CONTEXT1_CNTL__WRITE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                        0x00100000L
#define GCVM_CONTEXT1_CNTL__EXECUTE_PROTECTION_FAULT_ENABLE_INTERRUPT_MASK                                    0x00200000L
#define GCVM_CONTEXT1_CNTL__EXECUTE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                      0x00400000L
//GCVM_CONTEXT2_CNTL
//GCVM_CONTEXT3_CNTL
//GCVM_CONTEXT4_CNTL
//GCVM_CONTEXT5_CNTL
//GCVM_CONTEXT6_CNTL
//GCVM_CONTEXT7_CNTL
//GCVM_CONTEXT8_CNTL
//GCVM_CONTEXT9_CNTL
//GCVM_CONTEXT10_CNTL
//GCVM_CONTEXT11_CNTL
//GCVM_CONTEXT12_CNTL
//GCVM_CONTEXT13_CNTL
//GCVM_CONTEXT14_CNTL
//GCVM_CONTEXT15_CNTL
//GCVM_CONTEXTS_DISABLE
//GCVM_INVALIDATE_ENG0_SEM
//GCVM_INVALIDATE_ENG1_SEM
//GCVM_INVALIDATE_ENG2_SEM
//GCVM_INVALIDATE_ENG3_SEM
//GCVM_INVALIDATE_ENG4_SEM
//GCVM_INVALIDATE_ENG5_SEM
//GCVM_INVALIDATE_ENG6_SEM
//GCVM_INVALIDATE_ENG7_SEM
//GCVM_INVALIDATE_ENG8_SEM
//GCVM_INVALIDATE_ENG9_SEM
//GCVM_INVALIDATE_ENG10_SEM
//GCVM_INVALIDATE_ENG11_SEM
//GCVM_INVALIDATE_ENG12_SEM
//GCVM_INVALIDATE_ENG13_SEM
//GCVM_INVALIDATE_ENG14_SEM
//GCVM_INVALIDATE_ENG15_SEM
//GCVM_INVALIDATE_ENG16_SEM
//GCVM_INVALIDATE_ENG17_SEM
//GCVM_INVALIDATE_ENG0_REQ
#define GCVM_INVALIDATE_ENG0_REQ__PER_VMID_INVALIDATE_REQ__SHIFT                                              0x0
#define GCVM_INVALIDATE_ENG0_REQ__FLUSH_TYPE__SHIFT                                                           0x10
#define GCVM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PTES__SHIFT                                                   0x13
#define GCVM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PDE0__SHIFT                                                   0x14
#define GCVM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PDE1__SHIFT                                                   0x15
#define GCVM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PDE2__SHIFT                                                   0x16
#define GCVM_INVALIDATE_ENG0_REQ__INVALIDATE_L1_PTES__SHIFT                                                   0x17
#define GCVM_INVALIDATE_ENG0_REQ__CLEAR_PROTECTION_FAULT_STATUS_ADDR__SHIFT                                   0x18
#define GCVM_INVALIDATE_ENG0_REQ__PER_VMID_INVALIDATE_REQ_MASK                                                0x0000FFFFL
#define GCVM_INVALIDATE_ENG0_REQ__FLUSH_TYPE_MASK                                                             0x00070000L
#define GCVM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PTES_MASK                                                     0x00080000L
#define GCVM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PDE0_MASK                                                     0x00100000L
#define GCVM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PDE1_MASK                                                     0x00200000L
#define GCVM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PDE2_MASK                                                     0x00400000L
#define GCVM_INVALIDATE_ENG0_REQ__INVALIDATE_L1_PTES_MASK                                                     0x00800000L
#define GCVM_INVALIDATE_ENG0_REQ__CLEAR_PROTECTION_FAULT_STATUS_ADDR_MASK                                     0x01000000L
//GCVM_INVALIDATE_ENG1_REQ
//GCVM_INVALIDATE_ENG2_REQ
//GCVM_INVALIDATE_ENG3_REQ
//GCVM_INVALIDATE_ENG4_REQ
//GCVM_INVALIDATE_ENG5_REQ
//GCVM_INVALIDATE_ENG6_REQ
//GCVM_INVALIDATE_ENG7_REQ
//GCVM_INVALIDATE_ENG8_REQ
//GCVM_INVALIDATE_ENG9_REQ
//GCVM_INVALIDATE_ENG10_REQ
//GCVM_INVALIDATE_ENG11_REQ
//GCVM_INVALIDATE_ENG12_REQ
//GCVM_INVALIDATE_ENG13_REQ
//GCVM_INVALIDATE_ENG14_REQ
//GCVM_INVALIDATE_ENG15_REQ
//GCVM_INVALIDATE_ENG16_REQ
//GCVM_INVALIDATE_ENG17_REQ
//GCVM_INVALIDATE_ENG0_ACK
//GCVM_INVALIDATE_ENG1_ACK
//GCVM_INVALIDATE_ENG2_ACK
//GCVM_INVALIDATE_ENG3_ACK
//GCVM_INVALIDATE_ENG4_ACK
//GCVM_INVALIDATE_ENG5_ACK
//GCVM_INVALIDATE_ENG6_ACK
//GCVM_INVALIDATE_ENG7_ACK
//GCVM_INVALIDATE_ENG8_ACK
//GCVM_INVALIDATE_ENG9_ACK
//GCVM_INVALIDATE_ENG10_ACK
//GCVM_INVALIDATE_ENG11_ACK
//GCVM_INVALIDATE_ENG12_ACK
//GCVM_INVALIDATE_ENG13_ACK
//GCVM_INVALIDATE_ENG14_ACK
//GCVM_INVALIDATE_ENG15_ACK
//GCVM_INVALIDATE_ENG16_ACK
//GCVM_INVALIDATE_ENG17_ACK
//GCVM_INVALIDATE_ENG0_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG0_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG1_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG1_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG2_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG2_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG3_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG3_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG4_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG4_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG5_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG5_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG6_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG6_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG7_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG7_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG8_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG8_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG9_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG9_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG10_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG10_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG11_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG11_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG12_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG12_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG13_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG13_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG14_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG14_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG15_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG15_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG16_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG16_ADDR_RANGE_HI32
//GCVM_INVALIDATE_ENG17_ADDR_RANGE_LO32
//GCVM_INVALIDATE_ENG17_ADDR_RANGE_HI32
//GCVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT1_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT1_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT2_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT2_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT3_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT3_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT4_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT4_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT5_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT5_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT6_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT6_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT7_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT7_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT8_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT8_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT9_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT9_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT10_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT10_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT11_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT11_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT12_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT12_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT13_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT13_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT14_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT14_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT15_PAGE_TABLE_BASE_ADDR_LO32
//GCVM_CONTEXT15_PAGE_TABLE_BASE_ADDR_HI32
//GCVM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT1_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT1_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT2_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT2_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT3_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT3_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT4_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT4_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT5_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT5_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT6_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT6_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT7_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT7_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT8_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT8_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT9_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT9_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT10_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT10_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT11_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT11_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT12_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT12_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT13_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT13_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT14_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT14_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT15_PAGE_TABLE_START_ADDR_LO32
//GCVM_CONTEXT15_PAGE_TABLE_START_ADDR_HI32
//GCVM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT1_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT1_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT2_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT2_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT3_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT3_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT4_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT4_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT5_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT5_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT6_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT6_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT7_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT7_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT8_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT8_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT9_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT9_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT10_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT10_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT11_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT11_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT12_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT12_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT13_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT13_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT14_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT14_PAGE_TABLE_END_ADDR_HI32
//GCVM_CONTEXT15_PAGE_TABLE_END_ADDR_LO32
//GCVM_CONTEXT15_PAGE_TABLE_END_ADDR_HI32
//GCVM_L2_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT0_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT1_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT2_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT3_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT4_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT5_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT6_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT7_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT8_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT9_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT10_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT11_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT12_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT13_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT14_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES
//GCVM_L2_CONTEXT15_PER_PFVF_PTE_CACHE_FRAGMENT_SIZES


// addressBlock: gc_gcvml2perfddec
//GCVML2_PERFCOUNTER2_0_LO
//GCVML2_PERFCOUNTER2_1_LO
//GCVML2_PERFCOUNTER2_0_HI
//GCVML2_PERFCOUNTER2_1_HI


// addressBlock: gc_gcvml2prdec
//GCMC_VM_L2_PERFCOUNTER_LO
//GCMC_VM_L2_PERFCOUNTER_HI
//GCUTCL2_PERFCOUNTER_LO
//GCUTCL2_PERFCOUNTER_HI


// addressBlock: gc_gcatcl2perfddec
//GC_ATC_L2_PERFCOUNTER2_LO
//GC_ATC_L2_PERFCOUNTER2_HI


// addressBlock: gc_gcatcl2pfcntrdec
//GC_ATC_L2_PERFCOUNTER_LO
//GC_ATC_L2_PERFCOUNTER_HI


// addressBlock: gc_gcl2tlbprdec
//GCL2TLB_PERFCOUNTER_LO
//GCL2TLB_PERFCOUNTER_HI


// addressBlock: gc_gcvml2perfsdec
//GCVML2_PERFCOUNTER2_0_SELECT
//GCVML2_PERFCOUNTER2_1_SELECT
//GCVML2_PERFCOUNTER2_0_SELECT1
//GCVML2_PERFCOUNTER2_1_SELECT1
//GCVML2_PERFCOUNTER2_0_MODE
//GCVML2_PERFCOUNTER2_1_MODE


// addressBlock: gc_gcvml2pldec
//GCMC_VM_L2_PERFCOUNTER0_CFG
//GCMC_VM_L2_PERFCOUNTER1_CFG
//GCMC_VM_L2_PERFCOUNTER2_CFG
//GCMC_VM_L2_PERFCOUNTER3_CFG
//GCMC_VM_L2_PERFCOUNTER4_CFG
//GCMC_VM_L2_PERFCOUNTER5_CFG
//GCMC_VM_L2_PERFCOUNTER6_CFG
//GCMC_VM_L2_PERFCOUNTER7_CFG
//GCMC_VM_L2_PERFCOUNTER_RSLT_CNTL
//GCUTCL2_PERFCOUNTER0_CFG
//GCUTCL2_PERFCOUNTER1_CFG
//GCUTCL2_PERFCOUNTER2_CFG
//GCUTCL2_PERFCOUNTER3_CFG
//GCUTCL2_PERFCOUNTER_RSLT_CNTL


// addressBlock: gc_gcatcl2perfsdec
//GC_ATC_L2_PERFCOUNTER2_SELECT
//GC_ATC_L2_PERFCOUNTER2_SELECT1
//GC_ATC_L2_PERFCOUNTER2_MODE


// addressBlock: gc_gcatcl2pfcntldec
//GC_ATC_L2_PERFCOUNTER0_CFG
//GC_ATC_L2_PERFCOUNTER1_CFG
//GC_ATC_L2_PERFCOUNTER_RSLT_CNTL


// addressBlock: gc_gcl2tlbpldec
//GCL2TLB_PERFCOUNTER0_CFG
//GCL2TLB_PERFCOUNTER1_CFG
//GCL2TLB_PERFCOUNTER2_CFG
//GCL2TLB_PERFCOUNTER3_CFG
//GCL2TLB_PERFCOUNTER_RSLT_CNTL


// addressBlock: gc_gcvmsharedhvdec
//GCVM_PCIE_ATS_CNTL


// addressBlock: gc_gcvml2pspdec
//GCUTCL2_TRANSLATION_BYPASS_BY_VMID
//GCVM_IOMMU_GPU_HOST_TRANSLATION_ENABLE
//GCVM_IOMMU_CONTROL_REGISTER
//GCVM_IOMMU_PERFORMANCE_OPTIMIZATION_CONTROL_REGISTER
//GCUTC_TRANSLATION_FAULT_CNTL0
//GCUTC_TRANSLATION_FAULT_CNTL1


// addressBlock: gc_gcl2tlbpspdec
//GCUTC_GPUVA_VMID_TRANSLATION_ASSIST_CNTL


// addressBlock: gc_shdec
//SPI_SHADER_PGM_RSRC4_PS
//SPI_SHADER_PGM_CHKSUM_PS
//SPI_SHADER_PGM_RSRC3_PS
//SPI_SHADER_PGM_LO_PS
//SPI_SHADER_PGM_HI_PS
//SPI_SHADER_PGM_RSRC1_PS
//SPI_SHADER_PGM_RSRC2_PS
//SPI_SHADER_USER_DATA_PS_0
//SPI_SHADER_USER_DATA_PS_1
//SPI_SHADER_USER_DATA_PS_2
//SPI_SHADER_USER_DATA_PS_3
//SPI_SHADER_USER_DATA_PS_4
//SPI_SHADER_USER_DATA_PS_5
//SPI_SHADER_USER_DATA_PS_6
//SPI_SHADER_USER_DATA_PS_7
//SPI_SHADER_USER_DATA_PS_8
//SPI_SHADER_USER_DATA_PS_9
//SPI_SHADER_USER_DATA_PS_10
//SPI_SHADER_USER_DATA_PS_11
//SPI_SHADER_USER_DATA_PS_12
//SPI_SHADER_USER_DATA_PS_13
//SPI_SHADER_USER_DATA_PS_14
//SPI_SHADER_USER_DATA_PS_15
//SPI_SHADER_USER_DATA_PS_16
//SPI_SHADER_USER_DATA_PS_17
//SPI_SHADER_USER_DATA_PS_18
//SPI_SHADER_USER_DATA_PS_19
//SPI_SHADER_USER_DATA_PS_20
//SPI_SHADER_USER_DATA_PS_21
//SPI_SHADER_USER_DATA_PS_22
//SPI_SHADER_USER_DATA_PS_23
//SPI_SHADER_USER_DATA_PS_24
//SPI_SHADER_USER_DATA_PS_25
//SPI_SHADER_USER_DATA_PS_26
//SPI_SHADER_USER_DATA_PS_27
//SPI_SHADER_USER_DATA_PS_28
//SPI_SHADER_USER_DATA_PS_29
//SPI_SHADER_USER_DATA_PS_30
//SPI_SHADER_USER_DATA_PS_31
//SPI_SHADER_REQ_CTRL_PS
//SPI_SHADER_USER_ACCUM_PS_0
//SPI_SHADER_USER_ACCUM_PS_1
//SPI_SHADER_USER_ACCUM_PS_2
//SPI_SHADER_USER_ACCUM_PS_3
//SPI_SHADER_PGM_CHKSUM_GS
//SPI_SHADER_PGM_RSRC4_GS
//SPI_SHADER_USER_DATA_ADDR_LO_GS
//SPI_SHADER_USER_DATA_ADDR_HI_GS
//SPI_SHADER_PGM_LO_ES_GS
//SPI_SHADER_PGM_HI_ES_GS
//SPI_SHADER_PGM_RSRC3_GS
//SPI_SHADER_PGM_LO_GS
//SPI_SHADER_PGM_HI_GS
//SPI_SHADER_PGM_RSRC1_GS
//SPI_SHADER_PGM_RSRC2_GS
//SPI_SHADER_USER_DATA_GS_0
//SPI_SHADER_USER_DATA_GS_1
//SPI_SHADER_USER_DATA_GS_2
//SPI_SHADER_USER_DATA_GS_3
//SPI_SHADER_USER_DATA_GS_4
//SPI_SHADER_USER_DATA_GS_5
//SPI_SHADER_USER_DATA_GS_6
//SPI_SHADER_USER_DATA_GS_7
//SPI_SHADER_USER_DATA_GS_8
//SPI_SHADER_USER_DATA_GS_9
//SPI_SHADER_USER_DATA_GS_10
//SPI_SHADER_USER_DATA_GS_11
//SPI_SHADER_USER_DATA_GS_12
//SPI_SHADER_USER_DATA_GS_13
//SPI_SHADER_USER_DATA_GS_14
//SPI_SHADER_USER_DATA_GS_15
//SPI_SHADER_USER_DATA_GS_16
//SPI_SHADER_USER_DATA_GS_17
//SPI_SHADER_USER_DATA_GS_18
//SPI_SHADER_USER_DATA_GS_19
//SPI_SHADER_USER_DATA_GS_20
//SPI_SHADER_USER_DATA_GS_21
//SPI_SHADER_USER_DATA_GS_22
//SPI_SHADER_USER_DATA_GS_23
//SPI_SHADER_USER_DATA_GS_24
//SPI_SHADER_USER_DATA_GS_25
//SPI_SHADER_USER_DATA_GS_26
//SPI_SHADER_USER_DATA_GS_27
//SPI_SHADER_USER_DATA_GS_28
//SPI_SHADER_USER_DATA_GS_29
//SPI_SHADER_USER_DATA_GS_30
//SPI_SHADER_USER_DATA_GS_31
//SPI_SHADER_GS_MESHLET_DIM
//SPI_SHADER_GS_MESHLET_EXP_ALLOC
//SPI_SHADER_REQ_CTRL_ESGS
//SPI_SHADER_USER_ACCUM_ESGS_0
//SPI_SHADER_USER_ACCUM_ESGS_1
//SPI_SHADER_USER_ACCUM_ESGS_2
//SPI_SHADER_USER_ACCUM_ESGS_3
//SPI_SHADER_PGM_LO_ES
//SPI_SHADER_PGM_HI_ES
//SPI_SHADER_PGM_CHKSUM_HS
//SPI_SHADER_PGM_RSRC4_HS
//SPI_SHADER_USER_DATA_ADDR_LO_HS
//SPI_SHADER_USER_DATA_ADDR_HI_HS
//SPI_SHADER_PGM_LO_LS_HS
//SPI_SHADER_PGM_HI_LS_HS
//SPI_SHADER_PGM_RSRC3_HS
//SPI_SHADER_PGM_LO_HS
//SPI_SHADER_PGM_HI_HS
//SPI_SHADER_PGM_RSRC1_HS
//SPI_SHADER_PGM_RSRC2_HS
//SPI_SHADER_USER_DATA_HS_0
//SPI_SHADER_USER_DATA_HS_1
//SPI_SHADER_USER_DATA_HS_2
//SPI_SHADER_USER_DATA_HS_3
//SPI_SHADER_USER_DATA_HS_4
//SPI_SHADER_USER_DATA_HS_5
//SPI_SHADER_USER_DATA_HS_6
//SPI_SHADER_USER_DATA_HS_7
//SPI_SHADER_USER_DATA_HS_8
//SPI_SHADER_USER_DATA_HS_9
//SPI_SHADER_USER_DATA_HS_10
//SPI_SHADER_USER_DATA_HS_11
//SPI_SHADER_USER_DATA_HS_12
//SPI_SHADER_USER_DATA_HS_13
//SPI_SHADER_USER_DATA_HS_14
//SPI_SHADER_USER_DATA_HS_15
//SPI_SHADER_USER_DATA_HS_16
//SPI_SHADER_USER_DATA_HS_17
//SPI_SHADER_USER_DATA_HS_18
//SPI_SHADER_USER_DATA_HS_19
//SPI_SHADER_USER_DATA_HS_20
//SPI_SHADER_USER_DATA_HS_21
//SPI_SHADER_USER_DATA_HS_22
//SPI_SHADER_USER_DATA_HS_23
//SPI_SHADER_USER_DATA_HS_24
//SPI_SHADER_USER_DATA_HS_25
//SPI_SHADER_USER_DATA_HS_26
//SPI_SHADER_USER_DATA_HS_27
//SPI_SHADER_USER_DATA_HS_28
//SPI_SHADER_USER_DATA_HS_29
//SPI_SHADER_USER_DATA_HS_30
//SPI_SHADER_USER_DATA_HS_31
//SPI_SHADER_REQ_CTRL_LSHS
//SPI_SHADER_USER_ACCUM_LSHS_0
//SPI_SHADER_USER_ACCUM_LSHS_1
//SPI_SHADER_USER_ACCUM_LSHS_2
//SPI_SHADER_USER_ACCUM_LSHS_3
//SPI_SHADER_PGM_LO_LS
//SPI_SHADER_PGM_HI_LS
//COMPUTE_DISPATCH_INITIATOR
#define COMPUTE_DISPATCH_INITIATOR__COMPUTE_SHADER_EN__SHIFT                                                  0x0
#define COMPUTE_DISPATCH_INITIATOR__COMPUTE_SHADER_EN_MASK                                                    0x00000001L
//COMPUTE_DIM_X
//COMPUTE_DIM_Y
//COMPUTE_DIM_Z
//COMPUTE_START_X
//COMPUTE_START_Y
//COMPUTE_START_Z
//COMPUTE_NUM_THREAD_X
//COMPUTE_NUM_THREAD_Y
//COMPUTE_NUM_THREAD_Z
//COMPUTE_PIPELINESTAT_ENABLE
//COMPUTE_PERFCOUNT_ENABLE
//COMPUTE_PGM_LO
//COMPUTE_PGM_HI
//COMPUTE_DISPATCH_PKT_ADDR_LO
//COMPUTE_DISPATCH_PKT_ADDR_HI
//COMPUTE_DISPATCH_SCRATCH_BASE_LO
//COMPUTE_DISPATCH_SCRATCH_BASE_HI
//COMPUTE_PGM_RSRC1
//COMPUTE_PGM_RSRC2
//COMPUTE_VMID
//COMPUTE_RESOURCE_LIMITS
//COMPUTE_DESTINATION_EN_SE0
//COMPUTE_STATIC_THREAD_MGMT_SE0
//COMPUTE_DESTINATION_EN_SE1
//COMPUTE_STATIC_THREAD_MGMT_SE1
//COMPUTE_TMPRING_SIZE
//COMPUTE_DESTINATION_EN_SE2
//COMPUTE_STATIC_THREAD_MGMT_SE2
//COMPUTE_DESTINATION_EN_SE3
//COMPUTE_STATIC_THREAD_MGMT_SE3
//COMPUTE_RESTART_X
//COMPUTE_RESTART_Y
//COMPUTE_RESTART_Z
//COMPUTE_THREAD_TRACE_ENABLE
//COMPUTE_MISC_RESERVED
//COMPUTE_DISPATCH_ID
//COMPUTE_THREADGROUP_ID
//COMPUTE_REQ_CTRL
//COMPUTE_USER_ACCUM_0
//COMPUTE_USER_ACCUM_1
//COMPUTE_USER_ACCUM_2
//COMPUTE_USER_ACCUM_3
//COMPUTE_PGM_RSRC3
//COMPUTE_DDID_INDEX
//COMPUTE_SHADER_CHKSUM
//COMPUTE_STATIC_THREAD_MGMT_SE4
//COMPUTE_STATIC_THREAD_MGMT_SE5
//COMPUTE_STATIC_THREAD_MGMT_SE6
//COMPUTE_STATIC_THREAD_MGMT_SE7
//COMPUTE_DISPATCH_INTERLEAVE
//COMPUTE_RELAUNCH
//COMPUTE_WAVE_RESTORE_ADDR_LO
//COMPUTE_WAVE_RESTORE_ADDR_HI
//COMPUTE_RELAUNCH2
//COMPUTE_USER_DATA_0
//COMPUTE_USER_DATA_1
//COMPUTE_USER_DATA_2
//COMPUTE_USER_DATA_3
//COMPUTE_USER_DATA_4
//COMPUTE_USER_DATA_5
//COMPUTE_USER_DATA_6
//COMPUTE_USER_DATA_7
//COMPUTE_USER_DATA_8
//COMPUTE_USER_DATA_9
//COMPUTE_USER_DATA_10
//COMPUTE_USER_DATA_11
//COMPUTE_USER_DATA_12
//COMPUTE_USER_DATA_13
//COMPUTE_USER_DATA_14
//COMPUTE_USER_DATA_15
//COMPUTE_DISPATCH_TUNNEL
//COMPUTE_DISPATCH_END
//COMPUTE_NOWHERE
//SH_RESERVED_REG0
//SH_RESERVED_REG1


// addressBlock: gc_cppdec
//CP_CU_MASK_ADDR_LO
//CP_CU_MASK_ADDR_HI
//CP_CU_MASK_CNTL
//CP_EOPQ_WAIT_TIME
//CP_CPC_MGCG_SYNC_CNTL
//CPC_INT_INFO
//CP_VIRT_STATUS
//CPC_INT_ADDR
//CPC_INT_PASID
//CP_GFX_ERROR
//CPG_UTCL1_CNTL
//CPC_UTCL1_CNTL
//CPF_UTCL1_CNTL
//CP_AQL_SMM_STATUS
//CP_RB0_BASE
//CP_RB_BASE
//CP_RB0_CNTL
#define CP_RB0_CNTL__RB_BUFSZ__SHIFT                                                                          0x0
#define CP_RB0_CNTL__RB_BLKSZ__SHIFT                                                                          0x8
#define CP_RB0_CNTL__MIN_IB_AVAILSZ__SHIFT                                                                    0x16
#define CP_RB0_CNTL__KMD_QUEUE__SHIFT                                                                         0x1d
#define CP_RB0_CNTL__RB_BUFSZ_MASK                                                                            0x0000003FL
#define CP_RB0_CNTL__RB_BLKSZ_MASK                                                                            0x00003F00L
#define CP_RB0_CNTL__MIN_IB_AVAILSZ_MASK                                                                      0x00C00000L
#define CP_RB0_CNTL__KMD_QUEUE_MASK                                                                           0x20000000L
#define CP_RB0_CNTL__RB_RPTR_WR_ENA_MASK                                                                      0x80000000L
//CP_RB_CNTL
//CP_RB_RPTR_WR
//CP_RB0_RPTR_ADDR
//CP_RB_RPTR_ADDR
//CP_RB0_RPTR_ADDR_HI
//CP_RB_RPTR_ADDR_HI
#define CP_RB_RPTR_ADDR_HI__RB_RPTR_ADDR_HI_MASK                                                              0x0000FFFFL
//CP_RB0_BUFSZ_MASK
//CP_RB_BUFSZ_MASK
//GC_PRIV_MODE
//CP_INT_CNTL
#define CP_INT_CNTL__CP_ECC_ERROR_INT_ENABLE__SHIFT                                                           0xe
#define CP_INT_CNTL__CMP_BUSY_INT_ENABLE__SHIFT                                                               0x12
#define CP_INT_CNTL__CNTX_BUSY_INT_ENABLE__SHIFT                                                              0x13
#define CP_INT_CNTL__CNTX_EMPTY_INT_ENABLE__SHIFT                                                             0x14
#define CP_INT_CNTL__GFX_IDLE_INT_ENABLE__SHIFT                                                               0x15
#define CP_INT_CNTL__CP_ECC_ERROR_INT_ENABLE_MASK                                                             0x00004000L
#define CP_INT_CNTL__CMP_BUSY_INT_ENABLE_MASK                                                                 0x00040000L
#define CP_INT_CNTL__CNTX_BUSY_INT_ENABLE_MASK                                                                0x00080000L
#define CP_INT_CNTL__CNTX_EMPTY_INT_ENABLE_MASK                                                               0x00100000L
#define CP_INT_CNTL__GFX_IDLE_INT_ENABLE_MASK                                                                 0x00200000L
//CP_INT_STATUS
//CP_DEVICE_ID
//CP_ME0_PIPE_PRIORITY_CNTS
//CP_RING_PRIORITY_CNTS
//CP_ME0_PIPE0_PRIORITY
//CP_RING0_PRIORITY
//CP_ME0_PIPE1_PRIORITY
//CP_RING1_PRIORITY
//CP_FATAL_ERROR
//CP_RB_VMID
//CP_ME0_PIPE0_VMID
//CP_ME0_PIPE1_VMID
//CP_RB0_WPTR
//CP_RB_WPTR
//CP_RB0_WPTR_HI
//CP_RB_WPTR_HI
//CP_RB1_WPTR
//CP_RB1_WPTR_HI
//CP_PROCESS_QUANTUM
//CP_RB_DOORBELL_RANGE_LOWER
#define CP_RB_DOORBELL_RANGE_LOWER__DOORBELL_RANGE_LOWER__SHIFT                                               0x2
#define CP_RB_DOORBELL_RANGE_LOWER__DOORBELL_RANGE_LOWER_MASK                                                 0x00000FFCL
//CP_RB_DOORBELL_RANGE_UPPER
#define CP_RB_DOORBELL_RANGE_UPPER__DOORBELL_RANGE_UPPER_MASK                                                 0x00000FFCL
//CP_MEC_DOORBELL_RANGE_LOWER
//CP_MEC_DOORBELL_RANGE_UPPER
//CPG_UTCL1_ERROR
//CPC_UTCL1_ERROR
//CP_RB1_BASE
//CP_RB1_CNTL
#define CP_RB1_CNTL__RB_BUFSZ__SHIFT                                                                          0x0
#define CP_RB1_CNTL__RB_BLKSZ__SHIFT                                                                          0x8
#define CP_RB1_CNTL__RB_BUFSZ_MASK                                                                            0x0000003FL
#define CP_RB1_CNTL__RB_BLKSZ_MASK                                                                            0x00003F00L
//CP_RB1_RPTR_ADDR
//CP_RB1_RPTR_ADDR_HI
#define CP_RB1_RPTR_ADDR_HI__RB_RPTR_ADDR_HI_MASK                                                             0x0000FFFFL
//CP_RB1_BUFSZ_MASK
//CP_INT_CNTL_RING0
#define CP_INT_CNTL_RING0__CP_ECC_ERROR_INT_ENABLE__SHIFT                                                     0xe
#define CP_INT_CNTL_RING0__CMP_BUSY_INT_ENABLE__SHIFT                                                         0x12
#define CP_INT_CNTL_RING0__CNTX_BUSY_INT_ENABLE__SHIFT                                                        0x13
#define CP_INT_CNTL_RING0__CNTX_EMPTY_INT_ENABLE__SHIFT                                                       0x14
#define CP_INT_CNTL_RING0__GFX_IDLE_INT_ENABLE__SHIFT                                                         0x15
#define CP_INT_CNTL_RING0__PRIV_INSTR_INT_ENABLE__SHIFT                                                       0x16
#define CP_INT_CNTL_RING0__PRIV_REG_INT_ENABLE__SHIFT                                                         0x17
#define CP_INT_CNTL_RING0__OPCODE_ERROR_INT_ENABLE__SHIFT                                                     0x18
#define CP_INT_CNTL_RING0__TIME_STAMP_INT_ENABLE__SHIFT                                                       0x1a
#define CP_INT_CNTL_RING0__GENERIC0_INT_ENABLE__SHIFT                                                         0x1f
#define CP_INT_CNTL_RING0__CP_ECC_ERROR_INT_ENABLE_MASK                                                       0x00004000L
#define CP_INT_CNTL_RING0__CMP_BUSY_INT_ENABLE_MASK                                                           0x00040000L
#define CP_INT_CNTL_RING0__CNTX_BUSY_INT_ENABLE_MASK                                                          0x00080000L
#define CP_INT_CNTL_RING0__CNTX_EMPTY_INT_ENABLE_MASK                                                         0x00100000L
#define CP_INT_CNTL_RING0__GFX_IDLE_INT_ENABLE_MASK                                                           0x00200000L
#define CP_INT_CNTL_RING0__PRIV_INSTR_INT_ENABLE_MASK                                                         0x00400000L
#define CP_INT_CNTL_RING0__PRIV_REG_INT_ENABLE_MASK                                                           0x00800000L
#define CP_INT_CNTL_RING0__OPCODE_ERROR_INT_ENABLE_MASK                                                       0x01000000L
#define CP_INT_CNTL_RING0__TIME_STAMP_INT_ENABLE_MASK                                                         0x04000000L
#define CP_INT_CNTL_RING0__GENERIC0_INT_ENABLE_MASK                                                           0x80000000L
//CP_INT_CNTL_RING1
#define CP_INT_CNTL_RING1__CP_ECC_ERROR_INT_ENABLE__SHIFT                                                     0xe
#define CP_INT_CNTL_RING1__CP_ECC_ERROR_INT_ENABLE_MASK                                                       0x00004000L
//CP_INT_STATUS_RING0
//CP_INT_STATUS_RING1
//CP_PWR_CNTL
//CP_ECC_FIRSTOCCURRENCE
//CP_ECC_FIRSTOCCURRENCE_RING0
//CP_ECC_FIRSTOCCURRENCE_RING1
//GB_EDC_MODE
#define GB_EDC_MODE__DED_MODE__SHIFT                                                                          0x14
#define GB_EDC_MODE__PROP_FED__SHIFT                                                                          0x1d
#define GB_EDC_MODE__DED_MODE_MASK                                                                            0x00300000L
#define GB_EDC_MODE__PROP_FED_MASK                                                                            0x20000000L
#define CP_DEBUG__CPG_UTCL1_ERROR_HALT_DISABLE__SHIFT                                                         0xf
#define CP_DEBUG__CPG_UTCL1_ERROR_HALT_DISABLE_MASK                                                           0x00008000L
//CP_CPC_DEBUG
//CP_PQ_WPTR_POLL_CNTL
#define CP_PQ_WPTR_POLL_CNTL__EN__SHIFT                                                                       0x1f
#define CP_PQ_WPTR_POLL_CNTL__EN_MASK                                                                         0x80000000L
//CP_PQ_WPTR_POLL_CNTL1
//CP_ME1_PIPE0_INT_CNTL
#define CP_ME1_PIPE0_INT_CNTL__CP_ECC_ERROR_INT_ENABLE__SHIFT                                                 0xe
#define CP_ME1_PIPE0_INT_CNTL__PRIV_REG_INT_ENABLE__SHIFT                                                     0x17
#define CP_ME1_PIPE0_INT_CNTL__OPCODE_ERROR_INT_ENABLE__SHIFT                                                 0x18
#define CP_ME1_PIPE0_INT_CNTL__TIME_STAMP_INT_ENABLE__SHIFT                                                   0x1a
#define CP_ME1_PIPE0_INT_CNTL__GENERIC0_INT_ENABLE__SHIFT                                                     0x1f
#define CP_ME1_PIPE0_INT_CNTL__CP_ECC_ERROR_INT_ENABLE_MASK                                                   0x00004000L
#define CP_ME1_PIPE0_INT_CNTL__PRIV_REG_INT_ENABLE_MASK                                                       0x00800000L
#define CP_ME1_PIPE0_INT_CNTL__OPCODE_ERROR_INT_ENABLE_MASK                                                   0x01000000L
#define CP_ME1_PIPE0_INT_CNTL__TIME_STAMP_INT_ENABLE_MASK                                                     0x04000000L
#define CP_ME1_PIPE0_INT_CNTL__GENERIC0_INT_ENABLE_MASK                                                       0x80000000L
//CP_ME1_PIPE1_INT_CNTL
#define CP_ME1_PIPE1_INT_CNTL__CP_ECC_ERROR_INT_ENABLE__SHIFT                                                 0xe
#define CP_ME1_PIPE1_INT_CNTL__CP_ECC_ERROR_INT_ENABLE_MASK                                                   0x00004000L
//CP_ME1_PIPE2_INT_CNTL
#define CP_ME1_PIPE2_INT_CNTL__CP_ECC_ERROR_INT_ENABLE__SHIFT                                                 0xe
#define CP_ME1_PIPE2_INT_CNTL__CP_ECC_ERROR_INT_ENABLE_MASK                                                   0x00004000L
//CP_ME1_PIPE3_INT_CNTL
#define CP_ME1_PIPE3_INT_CNTL__CP_ECC_ERROR_INT_ENABLE__SHIFT                                                 0xe
#define CP_ME1_PIPE3_INT_CNTL__CP_ECC_ERROR_INT_ENABLE_MASK                                                   0x00004000L
//CP_ME2_PIPE0_INT_CNTL
#define CP_ME2_PIPE0_INT_CNTL__CP_ECC_ERROR_INT_ENABLE__SHIFT                                                 0xe
#define CP_ME2_PIPE0_INT_CNTL__GENERIC2_INT_ENABLE__SHIFT                                                     0x1d
#define CP_ME2_PIPE0_INT_CNTL__CP_ECC_ERROR_INT_ENABLE_MASK                                                   0x00004000L
#define CP_ME2_PIPE0_INT_CNTL__GENERIC2_INT_ENABLE_MASK                                                       0x20000000L
//CP_ME2_PIPE1_INT_CNTL
#define CP_ME2_PIPE1_INT_CNTL__CP_ECC_ERROR_INT_ENABLE__SHIFT                                                 0xe
#define CP_ME2_PIPE1_INT_CNTL__CP_ECC_ERROR_INT_ENABLE_MASK                                                   0x00004000L
//CP_ME2_PIPE2_INT_CNTL
#define CP_ME2_PIPE2_INT_CNTL__CP_ECC_ERROR_INT_ENABLE__SHIFT                                                 0xe
#define CP_ME2_PIPE2_INT_CNTL__CP_ECC_ERROR_INT_ENABLE_MASK                                                   0x00004000L
//CP_ME2_PIPE3_INT_CNTL
#define CP_ME2_PIPE3_INT_CNTL__CP_ECC_ERROR_INT_ENABLE__SHIFT                                                 0xe
#define CP_ME2_PIPE3_INT_CNTL__CP_ECC_ERROR_INT_ENABLE_MASK                                                   0x00004000L
//CP_ME1_PIPE0_INT_STATUS
//CP_ME1_PIPE1_INT_STATUS
//CP_ME1_PIPE2_INT_STATUS
//CP_ME1_PIPE3_INT_STATUS
//CP_ME2_PIPE0_INT_STATUS
//CP_ME2_PIPE1_INT_STATUS
//CP_ME2_PIPE2_INT_STATUS
//CP_ME2_PIPE3_INT_STATUS
//CP_GFX_QUEUE_INDEX
//CC_GC_EDC_CONFIG
#define CC_GC_EDC_CONFIG__DIS_EDC__SHIFT                                                                      0x1
#define CC_GC_EDC_CONFIG__DIS_EDC_MASK                                                                        0x00000002L
//CP_ME1_PIPE_PRIORITY_CNTS
//CP_ME1_PIPE0_PRIORITY
//CP_ME1_PIPE1_PRIORITY
//CP_ME1_PIPE2_PRIORITY
//CP_ME1_PIPE3_PRIORITY
//CP_ME2_PIPE_PRIORITY_CNTS
//CP_ME2_PIPE0_PRIORITY
//CP_ME2_PIPE1_PRIORITY
//CP_ME2_PIPE2_PRIORITY
//CP_ME2_PIPE3_PRIORITY
//CP_PFP_PRGRM_CNTR_START
//CP_ME_PRGRM_CNTR_START
//CP_MEC1_PRGRM_CNTR_START
//CP_MEC2_PRGRM_CNTR_START
//CP_PFP_INTR_ROUTINE_START
//CP_ME_INTR_ROUTINE_START
//CP_MEC1_INTR_ROUTINE_START
//CP_MEC2_INTR_ROUTINE_START
//CP_CONTEXT_CNTL
//CP_MAX_CONTEXT
//CP_IQ_WAIT_TIME1
//CP_IQ_WAIT_TIME2
//CP_RB0_BASE_HI
//CP_RB1_BASE_HI
//CP_VMID_RESET
#define CP_VMID_RESET__RESET_REQUEST__SHIFT                                                                   0x0
#define CP_VMID_RESET__PIPE0_QUEUES__SHIFT                                                                    0x10
#define CP_VMID_RESET__PIPE1_QUEUES__SHIFT                                                                    0x18
#define CP_VMID_RESET__RESET_REQUEST_MASK                                                                     0x0000FFFFL
#define CP_VMID_RESET__PIPE0_QUEUES_MASK                                                                      0x00FF0000L
#define CP_VMID_RESET__PIPE1_QUEUES_MASK                                                                      0xFF000000L
//CPC_INT_CNTL
#define CPC_INT_CNTL__CP_ECC_ERROR_INT_ENABLE__SHIFT                                                          0xe
#define CPC_INT_CNTL__GENERIC2_INT_ENABLE__SHIFT                                                              0x1d
#define CPC_INT_CNTL__CP_ECC_ERROR_INT_ENABLE_MASK                                                            0x00004000L
#define CPC_INT_CNTL__GENERIC2_INT_ENABLE_MASK                                                                0x20000000L
//CPC_INT_STATUS
//CP_VMID_PREEMPT
//CPC_INT_CNTX_ID
//CP_PQ_STATUS
#define CP_PQ_STATUS__DOORBELL_ENABLE__SHIFT                                                                  0x1
#define CP_PQ_STATUS__DOORBELL_ENABLE_MASK                                                                    0x00000002L
//CP_PFP_PRGRM_CNTR_START_HI
//CP_MAX_DRAW_COUNT
//CP_MEC1_F32_INT_DIS
//CP_MEC2_F32_INT_DIS
//CP_VMID_STATUS
//CPC_SUSPEND_CTX_SAVE_BASE_ADDR_LO
//CPC_SUSPEND_CTX_SAVE_BASE_ADDR_HI
//CPC_SUSPEND_CTX_SAVE_CONTROL
//CPC_SUSPEND_CNTL_STACK_OFFSET
//CPC_SUSPEND_CNTL_STACK_SIZE
//CPC_SUSPEND_WG_STATE_OFFSET
//CPC_SUSPEND_CTX_SAVE_SIZE
//CPC_OS_PIPES
//CP_SUSPEND_RESUME_REQ
//CP_SUSPEND_CNTL
//CP_IQ_WAIT_TIME3
//CPC_DDID_BASE_ADDR_LO
//CP_DDID_BASE_ADDR_LO
//CPC_DDID_BASE_ADDR_HI
//CP_DDID_BASE_ADDR_HI
//CPC_DDID_CNTL
//CP_DDID_CNTL
//CP_GFX_DDID_INFLIGHT_COUNT
//CP_GFX_DDID_WPTR
//CP_GFX_DDID_RPTR
//CP_GFX_DDID_DELTA_RPT_COUNT
//CP_GFX_HPD_STATUS0
//CP_GFX_HPD_CONTROL0
//CP_GFX_HPD_OSPRE_FENCE_ADDR_LO
//CP_GFX_HPD_OSPRE_FENCE_ADDR_HI
//CP_GFX_HPD_OSPRE_FENCE_DATA_LO
//CP_GFX_HPD_OSPRE_FENCE_DATA_HI
//CP_GFX_INDEX_MUTEX
#define CP_GFX_INDEX_MUTEX__REQUEST__SHIFT                                                                    0x0
#define CP_GFX_INDEX_MUTEX__CLIENTID__SHIFT                                                                   0x1
#define CP_GFX_INDEX_MUTEX__REQUEST_MASK                                                                      0x00000001L
#define CP_GFX_INDEX_MUTEX__CLIENTID_MASK                                                                     0x0000000EL
//CP_ME_PRGRM_CNTR_START_HI
//CP_PFP_INTR_ROUTINE_START_HI
//CP_ME_INTR_ROUTINE_START_HI
//CP_GFX_MQD_BASE_ADDR
//CP_GFX_MQD_BASE_ADDR_HI
//CP_GFX_HQD_ACTIVE
//CP_GFX_HQD_VMID
#define CP_GFX_HQD_VMID__VMID__SHIFT                                                                          0x0
#define CP_GFX_HQD_VMID__VMID_MASK                                                                            0x0000000FL
//CP_GFX_HQD_QUEUE_PRIORITY
#define CP_GFX_HQD_QUEUE_PRIORITY__PRIORITY_LEVEL__SHIFT                                                      0x0
#define CP_GFX_HQD_QUEUE_PRIORITY__PRIORITY_LEVEL_MASK                                                        0x0000000FL
//CP_GFX_HQD_QUANTUM
#define CP_GFX_HQD_QUANTUM__QUANTUM_EN__SHIFT                                                                 0x0
#define CP_GFX_HQD_QUANTUM__QUANTUM_EN_MASK                                                                   0x00000001L
//CP_GFX_HQD_BASE
//CP_GFX_HQD_BASE_HI
//CP_GFX_HQD_RPTR
//CP_GFX_HQD_RPTR_ADDR
//CP_GFX_HQD_RPTR_ADDR_HI
//CP_RB_WPTR_POLL_ADDR_LO
//CP_RB_WPTR_POLL_ADDR_HI
//CP_RB_DOORBELL_CONTROL
#define CP_RB_DOORBELL_CONTROL__DOORBELL_OFFSET__SHIFT                                                        0x2
#define CP_RB_DOORBELL_CONTROL__DOORBELL_EN__SHIFT                                                            0x1e
#define CP_RB_DOORBELL_CONTROL__DOORBELL_HIT__SHIFT                                                           0x1f
#define CP_RB_DOORBELL_CONTROL__DOORBELL_OFFSET_MASK                                                          0x0FFFFFFCL
#define CP_RB_DOORBELL_CONTROL__DOORBELL_EN_MASK                                                              0x40000000L
#define CP_RB_DOORBELL_CONTROL__DOORBELL_HIT_MASK                                                             0x80000000L
//CP_GFX_HQD_OFFSET
//CP_GFX_HQD_CNTL
#define CP_GFX_HQD_CNTL__RB_BUFSZ__SHIFT                                                                      0x0
#define CP_GFX_HQD_CNTL__TMZ_MATCH__SHIFT                                                                     0x7
#define CP_GFX_HQD_CNTL__RB_BLKSZ__SHIFT                                                                      0x8
#define CP_GFX_HQD_CNTL__RB_NON_PRIV__SHIFT                                                                   0xf
#define CP_GFX_HQD_CNTL__KMD_QUEUE__SHIFT                                                                     0x1d
#define CP_GFX_HQD_CNTL__RB_BUFSZ_MASK                                                                        0x0000003FL
#define CP_GFX_HQD_CNTL__TMZ_MATCH_MASK                                                                       0x00000080L
#define CP_GFX_HQD_CNTL__RB_BLKSZ_MASK                                                                        0x00003F00L
#define CP_GFX_HQD_CNTL__RB_NON_PRIV_MASK                                                                     0x00008000L
#define CP_GFX_HQD_CNTL__KMD_QUEUE_MASK                                                                       0x20000000L
//CP_GFX_HQD_CSMD_RPTR
//CP_GFX_HQD_WPTR
//CP_GFX_HQD_WPTR_HI
//CP_GFX_HQD_DEQUEUE_REQUEST
//CP_GFX_HQD_MAPPED
//CP_GFX_HQD_QUE_MGR_CONTROL
//CP_GFX_HQD_IQ_TIMER
//CP_GFX_HQD_HQ_STATUS0
//CP_GFX_HQD_HQ_CONTROL0
//CP_GFX_MQD_CONTROL
#define CP_GFX_MQD_CONTROL__VMID__SHIFT                                                                       0x0
#define CP_GFX_MQD_CONTROL__PRIV_STATE__SHIFT                                                                 0x8
#define CP_GFX_MQD_CONTROL__CACHE_POLICY__SHIFT                                                               0x18
#define CP_GFX_MQD_CONTROL__VMID_MASK                                                                         0x0000000FL
#define CP_GFX_MQD_CONTROL__PRIV_STATE_MASK                                                                   0x00000100L
#define CP_GFX_MQD_CONTROL__CACHE_POLICY_MASK                                                                 0x03000000L
//CP_HQD_GFX_CONTROL
#define CP_HQD_GFX_CONTROL__DB_UPDATED_MSG_EN__SHIFT                                                          0xf
//CP_HQD_GFX_STATUS
//CP_DMA_WATCH0_ADDR_LO
//CP_DMA_WATCH0_ADDR_HI
//CP_DMA_WATCH0_MASK
//CP_DMA_WATCH0_CNTL
//CP_DMA_WATCH1_ADDR_LO
//CP_DMA_WATCH1_ADDR_HI
//CP_DMA_WATCH1_MASK
//CP_DMA_WATCH1_CNTL
//CP_DMA_WATCH2_ADDR_LO
//CP_DMA_WATCH2_ADDR_HI
//CP_DMA_WATCH2_MASK
//CP_DMA_WATCH2_CNTL
//CP_DMA_WATCH3_ADDR_LO
//CP_DMA_WATCH3_ADDR_HI
//CP_DMA_WATCH3_MASK
//CP_DMA_WATCH3_CNTL
//CP_DMA_WATCH_STAT_ADDR_LO
//CP_DMA_WATCH_STAT_ADDR_HI
//CP_DMA_WATCH_STAT
//CP_PFP_JT_STAT
//CP_MEC_JT_STAT
//CP_CPC_BUSY_HYSTERESIS
//CP_CPF_BUSY_HYSTERESIS1
//CP_CPF_BUSY_HYSTERESIS2
//CP_CPG_BUSY_HYSTERESIS1
//CP_CPG_BUSY_HYSTERESIS2
//CP_RB_DOORBELL_CLEAR
//CP_RB0_ACTIVE
//CP_RB_ACTIVE
//CP_RB1_ACTIVE
//CP_RB_STATUS
//CPG_RCIU_CAM_INDEX
//CPG_RCIU_CAM_DATA
//CPG_RCIU_CAM_DATA_PHASE0
//CPG_RCIU_CAM_DATA_PHASE1
//CPG_RCIU_CAM_DATA_PHASE2
//CP_GPU_TIMESTAMP_OFFSET_LO
//CP_GPU_TIMESTAMP_OFFSET_HI
//CP_SDMA_DMA_DONE
//CP_PFP_SDMA_CS
//CP_ME_SDMA_CS
//CPF_GCR_CNTL
//CPG_UTCL1_STATUS
//CPC_UTCL1_STATUS
//CPF_UTCL1_STATUS
//CP_SD_CNTL
//CP_SOFT_RESET_CNTL
#define CP_SOFT_RESET_CNTL__CMP_HQD_REG_RESET__SHIFT                                                          0x2
#define CP_SOFT_RESET_CNTL__CMP_HQD_REG_RESET_MASK                                                            0x00000004L
//CP_CPC_GFX_CNTL


// addressBlock: gc_spipdec
//SPI_ARB_PRIORITY
#define SPI_ARB_PRIORITY__PIPE_ORDER_TS0__SHIFT                                                               0x0
#define SPI_ARB_PRIORITY__PIPE_ORDER_TS1__SHIFT                                                               0x3
#define SPI_ARB_PRIORITY__PIPE_ORDER_TS2__SHIFT                                                               0x6
#define SPI_ARB_PRIORITY__PIPE_ORDER_TS3__SHIFT                                                               0x9
#define SPI_ARB_PRIORITY__PIPE_ORDER_TS0_MASK                                                                 0x00000007L
#define SPI_ARB_PRIORITY__PIPE_ORDER_TS1_MASK                                                                 0x00000038L
#define SPI_ARB_PRIORITY__PIPE_ORDER_TS2_MASK                                                                 0x000001C0L
#define SPI_ARB_PRIORITY__PIPE_ORDER_TS3_MASK                                                                 0x00000E00L
//SPI_ARB_CYCLES_0
//SPI_ARB_CYCLES_1
//SPI_WCL_PIPE_PERCENT_GFX
//SPI_WCL_PIPE_PERCENT_HP3D
//SPI_WCL_PIPE_PERCENT_CS0
//SPI_WCL_PIPE_PERCENT_CS1
//SPI_WCL_PIPE_PERCENT_CS2
//SPI_WCL_PIPE_PERCENT_CS3
//SPI_WCL_PIPE_PERCENT_CS4
//SPI_WCL_PIPE_PERCENT_CS5
//SPI_WCL_PIPE_PERCENT_CS6
//SPI_WCL_PIPE_PERCENT_CS7
//SPI_USER_ACCUM_VMID_CNTL
//SPI_GDBG_PER_VMID_CNTL
#define SPI_GDBG_PER_VMID_CNTL__TRAP_EN__SHIFT                                                                0x3
#define SPI_GDBG_PER_VMID_CNTL__EXCP_EN__SHIFT                                                                0x4
#define SPI_GDBG_PER_VMID_CNTL__EXCP_REPLACE__SHIFT                                                           0xd
#define SPI_GDBG_PER_VMID_CNTL__TRAP_EN_MASK                                                                  0x00000008L
#define SPI_GDBG_PER_VMID_CNTL__EXCP_EN_MASK                                                                  0x00001FF0L
#define SPI_GDBG_PER_VMID_CNTL__EXCP_REPLACE_MASK                                                             0x00002000L
//SPI_COMPUTE_QUEUE_RESET
//SPI_COMPUTE_WF_CTX_SAVE


// addressBlock: gc_cpphqddec
//CP_HPD_UTCL1_CNTL
//CP_HPD_UTCL1_ERROR
//CP_HPD_UTCL1_ERROR_ADDR
//CP_MQD_BASE_ADDR
//CP_MQD_BASE_ADDR_HI
//CP_HQD_ACTIVE
#define CP_HQD_ACTIVE__ACTIVE_MASK                                                                            0x00000001L
//CP_HQD_VMID
#define CP_HQD_VMID__VMID__SHIFT                                                                              0x0
#define CP_HQD_VMID__VMID_MASK                                                                                0x0000000FL
//CP_HQD_PERSISTENT_STATE
#define CP_HQD_PERSISTENT_STATE__PRELOAD_SIZE__SHIFT                                                          0x8
#define CP_HQD_PERSISTENT_STATE__PRELOAD_SIZE_MASK                                                            0x0003FF00L
//CP_HQD_PIPE_PRIORITY
//CP_HQD_QUEUE_PRIORITY
//CP_HQD_QUANTUM
//CP_HQD_PQ_BASE
//CP_HQD_PQ_BASE_HI
//CP_HQD_PQ_RPTR
//CP_HQD_PQ_RPTR_REPORT_ADDR
//CP_HQD_PQ_RPTR_REPORT_ADDR_HI
//CP_HQD_PQ_WPTR_POLL_ADDR
//CP_HQD_PQ_WPTR_POLL_ADDR_HI
//CP_HQD_PQ_DOORBELL_CONTROL
#define CP_HQD_PQ_DOORBELL_CONTROL__DOORBELL_MODE__SHIFT                                                      0x0
#define CP_HQD_PQ_DOORBELL_CONTROL__DOORBELL_OFFSET__SHIFT                                                    0x2
#define CP_HQD_PQ_DOORBELL_CONTROL__DOORBELL_SOURCE__SHIFT                                                    0x1c
#define CP_HQD_PQ_DOORBELL_CONTROL__DOORBELL_EN__SHIFT                                                        0x1e
#define CP_HQD_PQ_DOORBELL_CONTROL__DOORBELL_HIT__SHIFT                                                       0x1f
#define CP_HQD_PQ_DOORBELL_CONTROL__DOORBELL_MODE_MASK                                                        0x00000001L
#define CP_HQD_PQ_DOORBELL_CONTROL__DOORBELL_OFFSET_MASK                                                      0x0FFFFFFCL
#define CP_HQD_PQ_DOORBELL_CONTROL__DOORBELL_SOURCE_MASK                                                      0x10000000L
#define CP_HQD_PQ_DOORBELL_CONTROL__DOORBELL_EN_MASK                                                          0x40000000L
#define CP_HQD_PQ_DOORBELL_CONTROL__DOORBELL_HIT_MASK                                                         0x80000000L
//CP_HQD_PQ_CONTROL
#define CP_HQD_PQ_CONTROL__QUEUE_SIZE__SHIFT                                                                  0x0
#define CP_HQD_PQ_CONTROL__RPTR_BLOCK_SIZE__SHIFT                                                             0x8
#define CP_HQD_PQ_CONTROL__TMZ__SHIFT                                                                         0x16
#define CP_HQD_PQ_CONTROL__NO_UPDATE_RPTR__SHIFT                                                              0x1b
#define CP_HQD_PQ_CONTROL__UNORD_DISPATCH__SHIFT                                                              0x1c
#define CP_HQD_PQ_CONTROL__TUNNEL_DISPATCH__SHIFT                                                             0x1d
#define CP_HQD_PQ_CONTROL__PRIV_STATE__SHIFT                                                                  0x1e
#define CP_HQD_PQ_CONTROL__KMD_QUEUE__SHIFT                                                                   0x1f
#define CP_HQD_PQ_CONTROL__QUEUE_SIZE_MASK                                                                    0x0000003FL
#define CP_HQD_PQ_CONTROL__RPTR_BLOCK_SIZE_MASK                                                               0x00003F00L
#define CP_HQD_PQ_CONTROL__TMZ_MASK                                                                           0x00400000L
#define CP_HQD_PQ_CONTROL__NO_UPDATE_RPTR_MASK                                                                0x08000000L
#define CP_HQD_PQ_CONTROL__UNORD_DISPATCH_MASK                                                                0x10000000L
#define CP_HQD_PQ_CONTROL__TUNNEL_DISPATCH_MASK                                                               0x20000000L
#define CP_HQD_PQ_CONTROL__PRIV_STATE_MASK                                                                    0x40000000L
#define CP_HQD_PQ_CONTROL__KMD_QUEUE_MASK                                                                     0x80000000L
//CP_HQD_IB_BASE_ADDR
//CP_HQD_IB_BASE_ADDR_HI
//CP_HQD_IB_RPTR
//CP_HQD_IB_CONTROL
#define CP_HQD_IB_CONTROL__MIN_IB_AVAIL_SIZE__SHIFT                                                           0x14
#define CP_HQD_IB_CONTROL__MIN_IB_AVAIL_SIZE_MASK                                                             0x00300000L
//CP_HQD_IQ_TIMER
//CP_HQD_IQ_RPTR
//CP_HQD_DEQUEUE_REQUEST
#define CP_HQD_DEQUEUE_REQUEST__DEQUEUE_REQ__SHIFT                                                            0x0
#define CP_HQD_DEQUEUE_REQUEST__DEQUEUE_REQ_MASK                                                              0x0000000FL
//CP_HQD_DMA_OFFLOAD
//CP_HQD_OFFLOAD
//CP_HQD_SEMA_CMD
//CP_HQD_MSG_TYPE
//CP_HQD_ATOMIC0_PREOP_LO
//CP_HQD_ATOMIC0_PREOP_HI
//CP_HQD_ATOMIC1_PREOP_LO
//CP_HQD_ATOMIC1_PREOP_HI
//CP_HQD_HQ_SCHEDULER0
//CP_HQD_HQ_STATUS0
//CP_HQD_HQ_CONTROL0
//CP_HQD_HQ_SCHEDULER1
//CP_MQD_CONTROL
#define CP_MQD_CONTROL__VMID__SHIFT                                                                           0x0
#define CP_MQD_CONTROL__VMID_MASK                                                                             0x0000000FL
//CP_HQD_HQ_STATUS1
//CP_HQD_HQ_CONTROL1
//CP_HQD_EOP_BASE_ADDR
//CP_HQD_EOP_BASE_ADDR_HI
//CP_HQD_EOP_CONTROL
#define CP_HQD_EOP_CONTROL__EOP_SIZE__SHIFT                                                                   0x0
#define CP_HQD_EOP_CONTROL__EOP_SIZE_MASK                                                                     0x0000003FL
//CP_HQD_EOP_RPTR
//CP_HQD_EOP_WPTR
//CP_HQD_EOP_EVENTS
//CP_HQD_CTX_SAVE_BASE_ADDR_LO
//CP_HQD_CTX_SAVE_BASE_ADDR_HI
//CP_HQD_CTX_SAVE_CONTROL
//CP_HQD_CNTL_STACK_OFFSET
//CP_HQD_CNTL_STACK_SIZE
//CP_HQD_WG_STATE_OFFSET
//CP_HQD_CTX_SAVE_SIZE
//CP_HQD_GDS_RESOURCE_STATE
//CP_HQD_ERROR
//CP_HQD_EOP_WPTR_MEM
//CP_HQD_AQL_CONTROL
//CP_HQD_PQ_WPTR_LO
//CP_HQD_PQ_WPTR_HI
//CP_HQD_SUSPEND_CNTL_STACK_OFFSET
//CP_HQD_SUSPEND_CNTL_STACK_DW_CNT
//CP_HQD_SUSPEND_WG_STATE_OFFSET
//CP_HQD_DDID_RPTR
//CP_HQD_DDID_WPTR
//CP_HQD_DDID_INFLIGHT_COUNT
//CP_HQD_DDID_DELTA_RPT_COUNT
//CP_HQD_DEQUEUE_STATUS


// addressBlock: gc_tcpdec
//TCP_WATCH0_ADDR_H
//TCP_WATCH0_ADDR_L
//TCP_WATCH0_CNTL
//TCP_WATCH1_ADDR_H
//TCP_WATCH1_ADDR_L
//TCP_WATCH1_CNTL
//TCP_WATCH2_ADDR_H
//TCP_WATCH2_ADDR_L
//TCP_WATCH2_CNTL
//TCP_WATCH3_ADDR_H
//TCP_WATCH3_ADDR_L
//TCP_WATCH3_CNTL


// addressBlock: gc_gdspdec
//GDS_VMID0_BASE
//GDS_VMID0_SIZE
//GDS_VMID1_BASE
//GDS_VMID1_SIZE
//GDS_VMID2_BASE
//GDS_VMID2_SIZE
//GDS_VMID3_BASE
//GDS_VMID3_SIZE
//GDS_VMID4_BASE
//GDS_VMID4_SIZE
//GDS_VMID5_BASE
//GDS_VMID5_SIZE
//GDS_VMID6_BASE
//GDS_VMID6_SIZE
//GDS_VMID7_BASE
//GDS_VMID7_SIZE
//GDS_VMID8_BASE
//GDS_VMID8_SIZE
//GDS_VMID9_BASE
//GDS_VMID9_SIZE
//GDS_VMID10_BASE
//GDS_VMID10_SIZE
//GDS_VMID11_BASE
//GDS_VMID11_SIZE
//GDS_VMID12_BASE
//GDS_VMID12_SIZE
//GDS_VMID13_BASE
//GDS_VMID13_SIZE
//GDS_VMID14_BASE
//GDS_VMID14_SIZE
//GDS_VMID15_BASE
//GDS_VMID15_SIZE
//GDS_GWS_VMID0
#define GDS_GWS_VMID0__SIZE__SHIFT                                                                            0x10
//GDS_GWS_VMID1
//GDS_GWS_VMID2
//GDS_GWS_VMID3
//GDS_GWS_VMID4
//GDS_GWS_VMID5
//GDS_GWS_VMID6
//GDS_GWS_VMID7
//GDS_GWS_VMID8
//GDS_GWS_VMID9
//GDS_GWS_VMID10
//GDS_GWS_VMID11
//GDS_GWS_VMID12
//GDS_GWS_VMID13
//GDS_GWS_VMID14
//GDS_GWS_VMID15
//GDS_OA_VMID0
//GDS_OA_VMID1
//GDS_OA_VMID2
//GDS_OA_VMID3
//GDS_OA_VMID4
//GDS_OA_VMID5
//GDS_OA_VMID6
//GDS_OA_VMID7
//GDS_OA_VMID8
//GDS_OA_VMID9
//GDS_OA_VMID10
//GDS_OA_VMID11
//GDS_OA_VMID12
//GDS_OA_VMID13
//GDS_OA_VMID14
//GDS_OA_VMID15
//GDS_GWS_RESET0
//GDS_GWS_RESET1
//GDS_GWS_RESOURCE_RESET
//GDS_COMPUTE_MAX_WAVE_ID
//GDS_OA_RESET_MASK
//GDS_OA_RESET
//GDS_CS_CTXSW_STATUS
//GDS_CS_CTXSW_CNT0
//GDS_CS_CTXSW_CNT1
//GDS_CS_CTXSW_CNT2
//GDS_CS_CTXSW_CNT3
//GDS_GFX_CTXSW_STATUS
//GDS_PS_CTXSW_CNT0
//GDS_PS_CTXSW_CNT1
//GDS_PS_CTXSW_CNT2
//GDS_PS_CTXSW_CNT3
//GDS_PS_CTXSW_IDX
//GDS_GS_CTXSW_CNT0
//GDS_GS_CTXSW_CNT1
//GDS_GS_CTXSW_CNT2
//GDS_GS_CTXSW_CNT3
//GDS_MEMORY_CLEAN


// addressBlock: gc_rasdec
//RAS_SIGNATURE_CONTROL
//RAS_SIGNATURE_MASK
//RAS_SX_SIGNATURE0
//RAS_SX_SIGNATURE1
//RAS_SX_SIGNATURE2
//RAS_SX_SIGNATURE3
//RAS_DB_SIGNATURE0
//RAS_PA_SIGNATURE0
//RAS_SC_SIGNATURE0
//RAS_SC_SIGNATURE1
//RAS_SC_SIGNATURE2
//RAS_SC_SIGNATURE3
//RAS_SC_SIGNATURE4
//RAS_SC_SIGNATURE5
//RAS_SC_SIGNATURE6
//RAS_SC_SIGNATURE7
//RAS_SPI_SIGNATURE0
//RAS_SPI_SIGNATURE1
//RAS_CB_SIGNATURE0
//RAS_BCI_SIGNATURE0
//RAS_BCI_SIGNATURE1


// addressBlock: gc_gfxdec0
//DB_RENDER_CONTROL
//DB_COUNT_CONTROL
//DB_DEPTH_VIEW
//DB_RENDER_OVERRIDE
//DB_RENDER_OVERRIDE2
//DB_HTILE_DATA_BASE
//DB_DEPTH_SIZE_XY
//DB_DEPTH_BOUNDS_MIN
//DB_DEPTH_BOUNDS_MAX
//DB_STENCIL_CLEAR
//DB_DEPTH_CLEAR
//PA_SC_SCREEN_SCISSOR_TL
//PA_SC_SCREEN_SCISSOR_BR
//DB_RESERVED_REG_2
//DB_Z_INFO
//DB_STENCIL_INFO
//DB_Z_READ_BASE
//DB_STENCIL_READ_BASE
//DB_Z_WRITE_BASE
//DB_STENCIL_WRITE_BASE
//DB_RESERVED_REG_1
//DB_RESERVED_REG_3
//DB_SPI_VRS_CENTER_LOCATION
//DB_Z_READ_BASE_HI
//DB_STENCIL_READ_BASE_HI
//DB_Z_WRITE_BASE_HI
//DB_STENCIL_WRITE_BASE_HI
//DB_HTILE_DATA_BASE_HI
//DB_RMI_L2_CACHE_CONTROL
//TA_BC_BASE_ADDR
//TA_BC_BASE_ADDR_HI
//COHER_DEST_BASE_HI_0
//COHER_DEST_BASE_HI_1
//COHER_DEST_BASE_HI_2
//COHER_DEST_BASE_HI_3
//COHER_DEST_BASE_2
//COHER_DEST_BASE_3
//PA_SC_WINDOW_OFFSET
//PA_SC_WINDOW_SCISSOR_TL
//PA_SC_WINDOW_SCISSOR_BR
//PA_SC_CLIPRECT_RULE
//PA_SC_CLIPRECT_0_TL
//PA_SC_CLIPRECT_0_BR
//PA_SC_CLIPRECT_1_TL
//PA_SC_CLIPRECT_1_BR
//PA_SC_CLIPRECT_2_TL
//PA_SC_CLIPRECT_2_BR
//PA_SC_CLIPRECT_3_TL
//PA_SC_CLIPRECT_3_BR
//PA_SC_EDGERULE
//PA_SU_HARDWARE_SCREEN_OFFSET
//CB_TARGET_MASK
//CB_SHADER_MASK
//PA_SC_GENERIC_SCISSOR_TL
//PA_SC_GENERIC_SCISSOR_BR
//COHER_DEST_BASE_0
//COHER_DEST_BASE_1
//PA_SC_VPORT_SCISSOR_0_TL
//PA_SC_VPORT_SCISSOR_0_BR
//PA_SC_VPORT_SCISSOR_1_TL
//PA_SC_VPORT_SCISSOR_1_BR
//PA_SC_VPORT_SCISSOR_2_TL
//PA_SC_VPORT_SCISSOR_2_BR
//PA_SC_VPORT_SCISSOR_3_TL
//PA_SC_VPORT_SCISSOR_3_BR
//PA_SC_VPORT_SCISSOR_4_TL
//PA_SC_VPORT_SCISSOR_4_BR
//PA_SC_VPORT_SCISSOR_5_TL
//PA_SC_VPORT_SCISSOR_5_BR
//PA_SC_VPORT_SCISSOR_6_TL
//PA_SC_VPORT_SCISSOR_6_BR
//PA_SC_VPORT_SCISSOR_7_TL
//PA_SC_VPORT_SCISSOR_7_BR
//PA_SC_VPORT_SCISSOR_8_TL
//PA_SC_VPORT_SCISSOR_8_BR
//PA_SC_VPORT_SCISSOR_9_TL
//PA_SC_VPORT_SCISSOR_9_BR
//PA_SC_VPORT_SCISSOR_10_TL
//PA_SC_VPORT_SCISSOR_10_BR
//PA_SC_VPORT_SCISSOR_11_TL
//PA_SC_VPORT_SCISSOR_11_BR
//PA_SC_VPORT_SCISSOR_12_TL
//PA_SC_VPORT_SCISSOR_12_BR
//PA_SC_VPORT_SCISSOR_13_TL
//PA_SC_VPORT_SCISSOR_13_BR
//PA_SC_VPORT_SCISSOR_14_TL
//PA_SC_VPORT_SCISSOR_14_BR
//PA_SC_VPORT_SCISSOR_15_TL
//PA_SC_VPORT_SCISSOR_15_BR
//PA_SC_VPORT_ZMIN_0
//PA_SC_VPORT_ZMAX_0
//PA_SC_VPORT_ZMIN_1
//PA_SC_VPORT_ZMAX_1
//PA_SC_VPORT_ZMIN_2
//PA_SC_VPORT_ZMAX_2
//PA_SC_VPORT_ZMIN_3
//PA_SC_VPORT_ZMAX_3
//PA_SC_VPORT_ZMIN_4
//PA_SC_VPORT_ZMAX_4
//PA_SC_VPORT_ZMIN_5
//PA_SC_VPORT_ZMAX_5
//PA_SC_VPORT_ZMIN_6
//PA_SC_VPORT_ZMAX_6
//PA_SC_VPORT_ZMIN_7
//PA_SC_VPORT_ZMAX_7
//PA_SC_VPORT_ZMIN_8
//PA_SC_VPORT_ZMAX_8
//PA_SC_VPORT_ZMIN_9
//PA_SC_VPORT_ZMAX_9
//PA_SC_VPORT_ZMIN_10
//PA_SC_VPORT_ZMAX_10
//PA_SC_VPORT_ZMIN_11
//PA_SC_VPORT_ZMAX_11
//PA_SC_VPORT_ZMIN_12
//PA_SC_VPORT_ZMAX_12
//PA_SC_VPORT_ZMIN_13
//PA_SC_VPORT_ZMAX_13
//PA_SC_VPORT_ZMIN_14
//PA_SC_VPORT_ZMAX_14
//PA_SC_VPORT_ZMIN_15
//PA_SC_VPORT_ZMAX_15
//PA_SC_RASTER_CONFIG
//PA_SC_RASTER_CONFIG_1
//PA_SC_SCREEN_EXTENT_CONTROL
//PA_SC_TILE_STEERING_OVERRIDE
#define PA_SC_TILE_STEERING_OVERRIDE__NUM_SC__SHIFT                                                           0xc
#define PA_SC_TILE_STEERING_OVERRIDE__NUM_RB_PER_SC__SHIFT                                                    0x10
#define PA_SC_TILE_STEERING_OVERRIDE__NUM_PACKER_PER_SC__SHIFT                                                0x14
#define PA_SC_TILE_STEERING_OVERRIDE__NUM_SC_MASK                                                             0x00003000L
#define PA_SC_TILE_STEERING_OVERRIDE__NUM_RB_PER_SC_MASK                                                      0x00030000L
#define PA_SC_TILE_STEERING_OVERRIDE__NUM_PACKER_PER_SC_MASK                                                  0x00300000L
//CP_PERFMON_CNTX_CNTL
//CP_PIPEID
//CP_RINGID
//CP_VMID
//CONTEXT_RESERVED_REG0
//CONTEXT_RESERVED_REG1
//PA_SC_VRS_OVERRIDE_CNTL
//PA_SC_VRS_RATE_FEEDBACK_BASE
//PA_SC_VRS_RATE_FEEDBACK_BASE_EXT
//PA_SC_VRS_RATE_FEEDBACK_SIZE_XY
//PA_SC_VRS_RATE_CACHE_CNTL
//PA_SC_VRS_RATE_BASE
//PA_SC_VRS_RATE_BASE_EXT
//PA_SC_VRS_RATE_SIZE_XY
//VGT_MULTI_PRIM_IB_RESET_INDX
//CB_RMI_GL2_CACHE_CONTROL
//CB_BLEND_RED
//CB_BLEND_GREEN
//CB_BLEND_BLUE
//CB_BLEND_ALPHA
//CB_FDCC_CONTROL
//CB_COVERAGE_OUT_CONTROL
//DB_STENCIL_CONTROL
//DB_STENCILREFMASK
//DB_STENCILREFMASK_BF
//PA_CL_VPORT_XSCALE
//PA_CL_VPORT_XOFFSET
//PA_CL_VPORT_YSCALE
//PA_CL_VPORT_YOFFSET
//PA_CL_VPORT_ZSCALE
//PA_CL_VPORT_ZOFFSET
//PA_CL_VPORT_XSCALE_1
//PA_CL_VPORT_XOFFSET_1
//PA_CL_VPORT_YSCALE_1
//PA_CL_VPORT_YOFFSET_1
//PA_CL_VPORT_ZSCALE_1
//PA_CL_VPORT_ZOFFSET_1
//PA_CL_VPORT_XSCALE_2
//PA_CL_VPORT_XOFFSET_2
//PA_CL_VPORT_YSCALE_2
//PA_CL_VPORT_YOFFSET_2
//PA_CL_VPORT_ZSCALE_2
//PA_CL_VPORT_ZOFFSET_2
//PA_CL_VPORT_XSCALE_3
//PA_CL_VPORT_XOFFSET_3
//PA_CL_VPORT_YSCALE_3
//PA_CL_VPORT_YOFFSET_3
//PA_CL_VPORT_ZSCALE_3
//PA_CL_VPORT_ZOFFSET_3
//PA_CL_VPORT_XSCALE_4
//PA_CL_VPORT_XOFFSET_4
//PA_CL_VPORT_YSCALE_4
//PA_CL_VPORT_YOFFSET_4
//PA_CL_VPORT_ZSCALE_4
//PA_CL_VPORT_ZOFFSET_4
//PA_CL_VPORT_XSCALE_5
//PA_CL_VPORT_XOFFSET_5
//PA_CL_VPORT_YSCALE_5
//PA_CL_VPORT_YOFFSET_5
//PA_CL_VPORT_ZSCALE_5
//PA_CL_VPORT_ZOFFSET_5
//PA_CL_VPORT_XSCALE_6
//PA_CL_VPORT_XOFFSET_6
//PA_CL_VPORT_YSCALE_6
//PA_CL_VPORT_YOFFSET_6
//PA_CL_VPORT_ZSCALE_6
//PA_CL_VPORT_ZOFFSET_6
//PA_CL_VPORT_XSCALE_7
//PA_CL_VPORT_XOFFSET_7
//PA_CL_VPORT_YSCALE_7
//PA_CL_VPORT_YOFFSET_7
//PA_CL_VPORT_ZSCALE_7
//PA_CL_VPORT_ZOFFSET_7
//PA_CL_VPORT_XSCALE_8
//PA_CL_VPORT_XOFFSET_8
//PA_CL_VPORT_YSCALE_8
//PA_CL_VPORT_YOFFSET_8
//PA_CL_VPORT_ZSCALE_8
//PA_CL_VPORT_ZOFFSET_8
//PA_CL_VPORT_XSCALE_9
//PA_CL_VPORT_XOFFSET_9
//PA_CL_VPORT_YSCALE_9
//PA_CL_VPORT_YOFFSET_9
//PA_CL_VPORT_ZSCALE_9
//PA_CL_VPORT_ZOFFSET_9
//PA_CL_VPORT_XSCALE_10
//PA_CL_VPORT_XOFFSET_10
//PA_CL_VPORT_YSCALE_10
//PA_CL_VPORT_YOFFSET_10
//PA_CL_VPORT_ZSCALE_10
//PA_CL_VPORT_ZOFFSET_10
//PA_CL_VPORT_XSCALE_11
//PA_CL_VPORT_XOFFSET_11
//PA_CL_VPORT_YSCALE_11
//PA_CL_VPORT_YOFFSET_11
//PA_CL_VPORT_ZSCALE_11
//PA_CL_VPORT_ZOFFSET_11
//PA_CL_VPORT_XSCALE_12
//PA_CL_VPORT_XOFFSET_12
//PA_CL_VPORT_YSCALE_12
//PA_CL_VPORT_YOFFSET_12
//PA_CL_VPORT_ZSCALE_12
//PA_CL_VPORT_ZOFFSET_12
//PA_CL_VPORT_XSCALE_13
//PA_CL_VPORT_XOFFSET_13
//PA_CL_VPORT_YSCALE_13
//PA_CL_VPORT_YOFFSET_13
//PA_CL_VPORT_ZSCALE_13
//PA_CL_VPORT_ZOFFSET_13
//PA_CL_VPORT_XSCALE_14
//PA_CL_VPORT_XOFFSET_14
//PA_CL_VPORT_YSCALE_14
//PA_CL_VPORT_YOFFSET_14
//PA_CL_VPORT_ZSCALE_14
//PA_CL_VPORT_ZOFFSET_14
//PA_CL_VPORT_XSCALE_15
//PA_CL_VPORT_XOFFSET_15
//PA_CL_VPORT_YSCALE_15
//PA_CL_VPORT_YOFFSET_15
//PA_CL_VPORT_ZSCALE_15
//PA_CL_VPORT_ZOFFSET_15
//PA_CL_UCP_0_X
//PA_CL_UCP_0_Y
//PA_CL_UCP_0_Z
//PA_CL_UCP_0_W
//PA_CL_UCP_1_X
//PA_CL_UCP_1_Y
//PA_CL_UCP_1_Z
//PA_CL_UCP_1_W
//PA_CL_UCP_2_X
//PA_CL_UCP_2_Y
//PA_CL_UCP_2_Z
//PA_CL_UCP_2_W
//PA_CL_UCP_3_X
//PA_CL_UCP_3_Y
//PA_CL_UCP_3_Z
//PA_CL_UCP_3_W
//PA_CL_UCP_4_X
//PA_CL_UCP_4_Y
//PA_CL_UCP_4_Z
//PA_CL_UCP_4_W
//PA_CL_UCP_5_X
//PA_CL_UCP_5_Y
//PA_CL_UCP_5_Z
//PA_CL_UCP_5_W
//PA_CL_PROG_NEAR_CLIP_Z
//PA_RATE_CNTL
//SPI_PS_INPUT_CNTL_0
//SPI_PS_INPUT_CNTL_1
//SPI_PS_INPUT_CNTL_2
//SPI_PS_INPUT_CNTL_3
//SPI_PS_INPUT_CNTL_4
//SPI_PS_INPUT_CNTL_5
//SPI_PS_INPUT_CNTL_6
//SPI_PS_INPUT_CNTL_7
//SPI_PS_INPUT_CNTL_8
//SPI_PS_INPUT_CNTL_9
//SPI_PS_INPUT_CNTL_10
//SPI_PS_INPUT_CNTL_11
//SPI_PS_INPUT_CNTL_12
//SPI_PS_INPUT_CNTL_13
//SPI_PS_INPUT_CNTL_14
//SPI_PS_INPUT_CNTL_15
//SPI_PS_INPUT_CNTL_16
//SPI_PS_INPUT_CNTL_17
//SPI_PS_INPUT_CNTL_18
//SPI_PS_INPUT_CNTL_19
//SPI_PS_INPUT_CNTL_20
//SPI_PS_INPUT_CNTL_21
//SPI_PS_INPUT_CNTL_22
//SPI_PS_INPUT_CNTL_23
//SPI_PS_INPUT_CNTL_24
//SPI_PS_INPUT_CNTL_25
//SPI_PS_INPUT_CNTL_26
//SPI_PS_INPUT_CNTL_27
//SPI_PS_INPUT_CNTL_28
//SPI_PS_INPUT_CNTL_29
//SPI_PS_INPUT_CNTL_30
//SPI_PS_INPUT_CNTL_31
//SPI_VS_OUT_CONFIG
//SPI_PS_INPUT_ENA
//SPI_PS_INPUT_ADDR
//SPI_INTERP_CONTROL_0
//SPI_PS_IN_CONTROL
//SPI_BARYC_SSAA_CNTL
//SPI_BARYC_CNTL
//SPI_TMPRING_SIZE
//SPI_GFX_SCRATCH_BASE_LO
//SPI_GFX_SCRATCH_BASE_HI
//SPI_SHADER_IDX_FORMAT
//SPI_SHADER_POS_FORMAT
//SPI_SHADER_Z_FORMAT
//SPI_SHADER_COL_FORMAT
//SX_PS_DOWNCONVERT_CONTROL
//SX_PS_DOWNCONVERT
//SX_BLEND_OPT_EPSILON
//SX_BLEND_OPT_CONTROL
//SX_MRT0_BLEND_OPT
//SX_MRT1_BLEND_OPT
//SX_MRT2_BLEND_OPT
//SX_MRT3_BLEND_OPT
//SX_MRT4_BLEND_OPT
//SX_MRT5_BLEND_OPT
//SX_MRT6_BLEND_OPT
//SX_MRT7_BLEND_OPT
//CB_BLEND0_CONTROL
//CB_BLEND1_CONTROL
//CB_BLEND2_CONTROL
//CB_BLEND3_CONTROL
//CB_BLEND4_CONTROL
//CB_BLEND5_CONTROL
//CB_BLEND6_CONTROL
//CB_BLEND7_CONTROL
//GFX_COPY_STATE
//PA_CL_POINT_X_RAD
//PA_CL_POINT_Y_RAD
//PA_CL_POINT_SIZE
//PA_CL_POINT_CULL_RAD
//VGT_DMA_BASE_HI
//VGT_DMA_BASE
//VGT_DRAW_INITIATOR
//VGT_EVENT_ADDRESS_REG
//GE_MAX_OUTPUT_PER_SUBGROUP
//DB_DEPTH_CONTROL
//DB_EQAA
//CB_COLOR_CONTROL
//DB_SHADER_CONTROL
//PA_CL_CLIP_CNTL
//PA_SU_SC_MODE_CNTL
//PA_CL_VTE_CNTL
//PA_CL_VS_OUT_CNTL
//PA_CL_NANINF_CNTL
//PA_SU_LINE_STIPPLE_CNTL
//PA_SU_LINE_STIPPLE_SCALE
//PA_SU_PRIM_FILTER_CNTL
//PA_SU_SMALL_PRIM_FILTER_CNTL
//PA_CL_NGG_CNTL
//PA_SU_OVER_RASTERIZATION_CNTL
//PA_STEREO_CNTL
//PA_STATE_STEREO_X
//PA_CL_VRS_CNTL
//PA_SU_POINT_SIZE
//PA_SU_POINT_MINMAX
//PA_SU_LINE_CNTL
//PA_SC_LINE_STIPPLE
//VGT_HOS_MAX_TESS_LEVEL
//VGT_HOS_MIN_TESS_LEVEL
//PA_SC_MODE_CNTL_0
//PA_SC_MODE_CNTL_1
//VGT_ENHANCE
//IA_ENHANCE
//VGT_DMA_SIZE
//VGT_DMA_MAX_SIZE
//VGT_DMA_INDEX_TYPE
//WD_ENHANCE
//VGT_PRIMITIVEID_EN
//VGT_DMA_NUM_INSTANCES
//VGT_PRIMITIVEID_RESET
//VGT_EVENT_INITIATOR
//VGT_DRAW_PAYLOAD_CNTL
//VGT_ESGS_RING_ITEMSIZE
//VGT_REUSE_OFF
//DB_HTILE_SURFACE
//DB_SRESULTS_COMPARE_STATE0
//DB_SRESULTS_COMPARE_STATE1
//DB_PRELOAD_CONTROL
//VGT_STRMOUT_DRAW_OPAQUE_OFFSET
//VGT_STRMOUT_DRAW_OPAQUE_BUFFER_FILLED_SIZE
//VGT_STRMOUT_DRAW_OPAQUE_VERTEX_STRIDE
//VGT_GS_MAX_VERT_OUT
//GE_NGG_SUBGRP_CNTL
//VGT_TESS_DISTRIBUTION
//VGT_SHADER_STAGES_EN
//VGT_LS_HS_CONFIG
//VGT_TF_PARAM
//DB_ALPHA_TO_MASK
//PA_SU_POLY_OFFSET_DB_FMT_CNTL
//PA_SU_POLY_OFFSET_CLAMP
//PA_SU_POLY_OFFSET_FRONT_SCALE
//PA_SU_POLY_OFFSET_FRONT_OFFSET
//PA_SU_POLY_OFFSET_BACK_SCALE
//PA_SU_POLY_OFFSET_BACK_OFFSET
//VGT_GS_INSTANCE_CNT
//PA_SC_CENTROID_PRIORITY_0
//PA_SC_CENTROID_PRIORITY_1
//PA_SC_LINE_CNTL
//PA_SC_AA_CONFIG
//PA_SU_VTX_CNTL
//PA_CL_GB_VERT_CLIP_ADJ
//PA_CL_GB_VERT_DISC_ADJ
//PA_CL_GB_HORZ_CLIP_ADJ
//PA_CL_GB_HORZ_DISC_ADJ
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y0_0
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y0_1
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y0_2
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y0_3
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X1Y0_0
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X1Y0_1
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X1Y0_2
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X1Y0_3
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y1_0
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y1_1
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y1_2
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X0Y1_3
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X1Y1_0
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X1Y1_1
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X1Y1_2
//PA_SC_AA_SAMPLE_LOCS_PIXEL_X1Y1_3
//PA_SC_AA_MASK_X0Y0_X1Y0
//PA_SC_AA_MASK_X0Y1_X1Y1
//PA_SC_SHADER_CONTROL
//PA_SC_BINNER_CNTL_0
//PA_SC_BINNER_CNTL_1
//PA_SC_CONSERVATIVE_RASTERIZATION_CNTL
//PA_SC_NGG_MODE_CNTL
//PA_SC_BINNER_CNTL_2
//PA_SC_BINNER_OUTPUT_TIMEOUT_CNTL
//CB_COLOR0_BASE
//CB_COLOR0_VIEW
//CB_COLOR0_INFO
//CB_COLOR0_ATTRIB
//CB_COLOR0_FDCC_CONTROL
//CB_COLOR0_DCC_BASE
//CB_COLOR1_BASE
//CB_COLOR1_VIEW
//CB_COLOR1_INFO
//CB_COLOR1_ATTRIB
//CB_COLOR1_FDCC_CONTROL
//CB_COLOR1_DCC_BASE
//CB_COLOR2_BASE
//CB_COLOR2_VIEW
//CB_COLOR2_INFO
//CB_COLOR2_ATTRIB
//CB_COLOR2_FDCC_CONTROL
//CB_COLOR2_DCC_BASE
//CB_COLOR3_BASE
//CB_COLOR3_VIEW
//CB_COLOR3_INFO
//CB_COLOR3_ATTRIB
//CB_COLOR3_FDCC_CONTROL
//CB_COLOR3_DCC_BASE
//CB_COLOR4_BASE
//CB_COLOR4_VIEW
//CB_COLOR4_INFO
//CB_COLOR4_ATTRIB
//CB_COLOR4_FDCC_CONTROL
//CB_COLOR4_DCC_BASE
//CB_COLOR5_BASE
//CB_COLOR5_VIEW
//CB_COLOR5_INFO
//CB_COLOR5_ATTRIB
//CB_COLOR5_FDCC_CONTROL
//CB_COLOR5_DCC_BASE
//CB_COLOR6_BASE
//CB_COLOR6_VIEW
//CB_COLOR6_INFO
//CB_COLOR6_ATTRIB
//CB_COLOR6_FDCC_CONTROL
//CB_COLOR6_DCC_BASE
//CB_COLOR7_BASE
//CB_COLOR7_VIEW
//CB_COLOR7_INFO
//CB_COLOR7_ATTRIB
//CB_COLOR7_FDCC_CONTROL
//CB_COLOR7_DCC_BASE
//CB_COLOR0_BASE_EXT
//CB_COLOR1_BASE_EXT
//CB_COLOR2_BASE_EXT
//CB_COLOR3_BASE_EXT
//CB_COLOR4_BASE_EXT
//CB_COLOR5_BASE_EXT
//CB_COLOR6_BASE_EXT
//CB_COLOR7_BASE_EXT
//CB_COLOR0_DCC_BASE_EXT
//CB_COLOR1_DCC_BASE_EXT
//CB_COLOR2_DCC_BASE_EXT
//CB_COLOR3_DCC_BASE_EXT
//CB_COLOR4_DCC_BASE_EXT
//CB_COLOR5_DCC_BASE_EXT
//CB_COLOR6_DCC_BASE_EXT
//CB_COLOR7_DCC_BASE_EXT
//CB_COLOR0_ATTRIB2
//CB_COLOR1_ATTRIB2
//CB_COLOR2_ATTRIB2
//CB_COLOR3_ATTRIB2
//CB_COLOR4_ATTRIB2
//CB_COLOR5_ATTRIB2
//CB_COLOR6_ATTRIB2
//CB_COLOR7_ATTRIB2
//CB_COLOR0_ATTRIB3
//CB_COLOR1_ATTRIB3
//CB_COLOR2_ATTRIB3
//CB_COLOR3_ATTRIB3
//CB_COLOR4_ATTRIB3
//CB_COLOR5_ATTRIB3
//CB_COLOR6_ATTRIB3
//CB_COLOR7_ATTRIB3


// addressBlock: gc_pfvf_cpdec
//CONFIG_RESERVED_REG0
//CONFIG_RESERVED_REG1
//CP_MEC_CNTL
#define CP_MEC_CNTL__MEC_ME1_PIPE0_RESET__SHIFT                                                               0x10
#define CP_MEC_CNTL__MEC_ME1_PIPE1_RESET__SHIFT                                                               0x11
#define CP_MEC_CNTL__MEC_ME1_PIPE2_RESET__SHIFT                                                               0x12
#define CP_MEC_CNTL__MEC_ME1_PIPE3_RESET__SHIFT                                                               0x13
#define CP_MEC_CNTL__MEC_ME2_PIPE0_RESET__SHIFT                                                               0x14
#define CP_MEC_CNTL__MEC_ME2_PIPE1_RESET__SHIFT                                                               0x15
#define CP_MEC_CNTL__MEC_ME2_PIPE2_RESET__SHIFT                                                               0x16
#define CP_MEC_CNTL__MEC_ME2_PIPE3_RESET__SHIFT                                                               0x17
#define CP_MEC_CNTL__MEC_ME2_HALT__SHIFT                                                                      0x1c
#define CP_MEC_CNTL__MEC_ME1_HALT__SHIFT                                                                      0x1e
#define CP_MEC_CNTL__MEC_ME1_PIPE0_RESET_MASK                                                                 0x00010000L
#define CP_MEC_CNTL__MEC_ME1_PIPE1_RESET_MASK                                                                 0x00020000L
#define CP_MEC_CNTL__MEC_ME1_PIPE2_RESET_MASK                                                                 0x00040000L
#define CP_MEC_CNTL__MEC_ME1_PIPE3_RESET_MASK                                                                 0x00080000L
#define CP_MEC_CNTL__MEC_ME2_PIPE0_RESET_MASK                                                                 0x00100000L
#define CP_MEC_CNTL__MEC_ME2_PIPE1_RESET_MASK                                                                 0x00200000L
#define CP_MEC_CNTL__MEC_ME2_PIPE2_RESET_MASK                                                                 0x00400000L
#define CP_MEC_CNTL__MEC_ME2_PIPE3_RESET_MASK                                                                 0x00800000L
#define CP_MEC_CNTL__MEC_INVALIDATE_ICACHE_MASK                                                               0x08000000L
#define CP_MEC_CNTL__MEC_ME2_HALT_MASK                                                                        0x10000000L
#define CP_MEC_CNTL__MEC_ME1_HALT_MASK                                                                        0x40000000L
//CP_ME_CNTL
#define CP_ME_CNTL__CE_INVALIDATE_ICACHE__SHIFT                                                               0x4
#define CP_ME_CNTL__PFP_INVALIDATE_ICACHE__SHIFT                                                              0x6
#define CP_ME_CNTL__ME_INVALIDATE_ICACHE__SHIFT                                                               0x8
#define CP_ME_CNTL__CE_PIPE0_RESET__SHIFT                                                                     0x10
#define CP_ME_CNTL__CE_PIPE1_RESET__SHIFT                                                                     0x11
#define CP_ME_CNTL__PFP_PIPE0_RESET__SHIFT                                                                    0x12
#define CP_ME_CNTL__PFP_PIPE1_RESET__SHIFT                                                                    0x13
#define CP_ME_CNTL__ME_PIPE0_RESET__SHIFT                                                                     0x14
#define CP_ME_CNTL__ME_PIPE1_RESET__SHIFT                                                                     0x15
#define CP_ME_CNTL__CE_HALT__SHIFT                                                                            0x18
#define CP_ME_CNTL__PFP_HALT__SHIFT                                                                           0x1a
#define CP_ME_CNTL__ME_HALT__SHIFT                                                                            0x1c
#define CP_ME_CNTL__CE_INVALIDATE_ICACHE_MASK                                                                 0x00000010L
#define CP_ME_CNTL__PFP_INVALIDATE_ICACHE_MASK                                                                0x00000040L
#define CP_ME_CNTL__ME_INVALIDATE_ICACHE_MASK                                                                 0x00000100L
#define CP_ME_CNTL__CE_PIPE0_RESET_MASK                                                                       0x00010000L
#define CP_ME_CNTL__CE_PIPE1_RESET_MASK                                                                       0x00020000L
#define CP_ME_CNTL__PFP_PIPE0_RESET_MASK                                                                      0x00040000L
#define CP_ME_CNTL__PFP_PIPE1_RESET_MASK                                                                      0x00080000L
#define CP_ME_CNTL__ME_PIPE0_RESET_MASK                                                                       0x00100000L
#define CP_ME_CNTL__ME_PIPE1_RESET_MASK                                                                       0x00200000L
#define CP_ME_CNTL__CE_HALT_MASK                                                                              0x01000000L
#define CP_ME_CNTL__PFP_HALT_MASK                                                                             0x04000000L
#define CP_ME_CNTL__ME_HALT_MASK                                                                              0x10000000L


// addressBlock: gc_pfvf_grbmdec
//GRBM_GFX_CNTL
#define GRBM_GFX_CNTL__PIPEID__SHIFT                                                                          0x0
#define GRBM_GFX_CNTL__MEID__SHIFT                                                                            0x2
#define GRBM_GFX_CNTL__VMID__SHIFT                                                                            0x4
#define GRBM_GFX_CNTL__QUEUEID__SHIFT                                                                         0x8
#define GRBM_GFX_CNTL__PIPEID_MASK                                                                            0x00000003L
#define GRBM_GFX_CNTL__MEID_MASK                                                                              0x0000000CL
#define GRBM_GFX_CNTL__VMID_MASK                                                                              0x000000F0L
#define GRBM_GFX_CNTL__QUEUEID_MASK                                                                           0x00000700L
//GRBM_NOWHERE


// addressBlock: gc_pfvf_padec
//PA_SC_VRS_SURFACE_CNTL
//PA_SC_ENHANCE
//PA_SC_ENHANCE_1
//PA_SC_ENHANCE_2
//PA_SC_ENHANCE_3
#define PA_SC_ENHANCE_3__FORCE_PBB_WORKLOAD_MODE_TO_ZERO__SHIFT                                               0x3
#define PA_SC_ENHANCE_3__FORCE_PBB_WORKLOAD_MODE_TO_ZERO_MASK                                                 0x00000008L
//PA_SC_ENHANCE_4
//PA_SC_BINNER_CNTL_OVERRIDE
//PA_SC_PBB_OVERRIDE_FLAG
//PA_SC_TILE_STEERING_CREST_OVERRIDE
//PA_SC_FIFO_SIZE
#define PA_SC_FIFO_SIZE__SC_FRONTEND_PRIM_FIFO_SIZE__SHIFT                                                    0x0
#define PA_SC_FIFO_SIZE__SC_BACKEND_PRIM_FIFO_SIZE__SHIFT                                                     0x6
#define PA_SC_FIFO_SIZE__SC_HIZ_TILE_FIFO_SIZE__SHIFT                                                         0xf
#define PA_SC_FIFO_SIZE__SC_EARLYZ_TILE_FIFO_SIZE__SHIFT                                                      0x15
//PA_SC_IF_FIFO_SIZE
//PA_SC_PACKER_WAVE_ID_CNTL
//PA_SC_ATM_CNTL
//PA_SC_PKR_WAVE_TABLE_CNTL
//PA_SC_FORCE_EOV_MAX_CNTS
//PA_SC_BINNER_EVENT_CNTL_0
//PA_SC_BINNER_EVENT_CNTL_1
//PA_SC_BINNER_EVENT_CNTL_2
//PA_SC_BINNER_EVENT_CNTL_3
//PA_SC_BINNER_TIMEOUT_COUNTER
//PA_SC_BINNER_PERF_CNTL_0
//PA_SC_BINNER_PERF_CNTL_1
//PA_SC_BINNER_PERF_CNTL_2
//PA_SC_BINNER_PERF_CNTL_3
//PA_SC_P3D_TRAP_SCREEN_HV_LOCK
//PA_SC_HP3D_TRAP_SCREEN_HV_LOCK
//PA_SC_TRAP_SCREEN_HV_LOCK
//PA_PH_INTERFACE_FIFO_SIZE
//PA_PH_ENHANCE
//PA_SC_VRS_SURFACE_CNTL_1
//PA_SC_LIGHT_SHAFT_EVENT_CONFIG_0
//PA_SC_LIGHT_SHAFT_EVENT_CONFIG_1
//PA_SC_BINNER_DYNAMIC_BATCH_LIMIT
//PA_SC_BINNER_OUTPUT_TIMEOUT_COUNTER


// addressBlock: gc_pfvf_sqdec
//SQ_RUNTIME_CONFIG
//SQ_DEBUG_STS_GLOBAL
//SQ_DEBUG_STS_GLOBAL2
//SH_MEM_BASES
#define SH_MEM_BASES__PRIVATE_BASE__SHIFT                                                                     0x0
#define SH_MEM_BASES__SHARED_BASE__SHIFT                                                                      0x10
#define SH_MEM_BASES__PRIVATE_BASE_MASK                                                                       0x0000FFFFL
#define SH_MEM_BASES__SHARED_BASE_MASK                                                                        0xFFFF0000L
//SH_MEM_CONFIG
#define SH_MEM_CONFIG__ADDRESS_MODE__SHIFT                                                                    0x0
#define SH_MEM_CONFIG__ALIGNMENT_MODE__SHIFT                                                                  0x2
#define SH_MEM_CONFIG__INITIAL_INST_PREFETCH__SHIFT                                                           0xe
#define SH_MEM_CONFIG__ALIGNMENT_MODE_MASK                                                                    0x0000000CL
//SQ_DEBUG
//SQ_SHADER_TBA_LO
//SQ_SHADER_TBA_HI
//SQ_SHADER_TMA_LO
//SQ_SHADER_TMA_HI


// addressBlock: gc_pfonly_cpdec
//CP_FETCHER_SOURCE


// addressBlock: gc_pfonly_cpphqddec
//CP_HPD_MES_ROQ_OFFSETS
//CP_HPD_ROQ_OFFSETS
//CP_HPD_STATUS0


// addressBlock: gc_pfonly_didtdec
//DIDT_INDEX_AUTO_INCR_EN
//DIDT_EDC_CTRL
//DIDT_EDC_THROTTLE_CTRL
//DIDT_EDC_THRESHOLD
//DIDT_EDC_STALL_PATTERN_1_2
//DIDT_EDC_STALL_PATTERN_3_4
//DIDT_EDC_STALL_PATTERN_5_6
//DIDT_EDC_STALL_PATTERN_7
//DIDT_EDC_STATUS
//DIDT_EDC_DYNAMIC_THRESHOLD_RO
//DIDT_EDC_OVERFLOW
//DIDT_EDC_ROLLING_POWER_DELTA
//DIDT_IND_INDEX
//DIDT_IND_DATA


// addressBlock: gc_pfonly_spidec
//SPI_GDBG_WAVE_CNTL
//SPI_GDBG_TRAP_CONFIG
//SPI_GDBG_WAVE_CNTL3
//SPI_ARB_CNTL_0
//SPI_FEATURE_CTRL
//SPI_SHADER_RSRC_LIMIT_CTRL
//PC_CONFIG_CNTL_0
//PC_CONFIG_CNTL_1
//SPI_COMPUTE_WF_CTX_SAVE_STATUS


// addressBlock: gc_pfonly_tcpdec
//TCP_INVALIDATE
//TCP_STATUS
//TCP_CNTL
//TCP_CNTL2


// addressBlock: gc_pfonly_gdsdec
//GDS_ENHANCE2
//GDS_OA_CGPG_RESTORE


// addressBlock: gc_pfonly_utcl1dec
//UTCL1_CTRL_0
//UTCL1_UTCL0_INVREQ_DISABLE
//UTCL1_CTRL_2
//UTCL1_FIFO_SIZING
//GCRD_SA0_TARGETS_DISABLE
//GCRD_SA1_TARGETS_DISABLE
//GCRD_CREDIT_SAFE


// addressBlock: gc_pfonly_pmmdec
//GCR_GENERAL_CNTL
//GCR_TARGET_DISABLE
//GCR_CMD_STATUS
//GCR_SPARE


// addressBlock: gc_pfonly_gccacdec
//GC_CAC_CTRL_1
//GC_CAC_CTRL_2
//GC_CAC_AGGR_LOWER
//GC_CAC_AGGR_UPPER
//SE0_CAC_AGGR_LOWER
//SE0_CAC_AGGR_UPPER
//GC_CAC_AGGR_GFXCLK_CYCLE
//SE0_CAC_AGGR_GFXCLK_CYCLE
//GC_EDC_CTRL
#define GC_EDC_CTRL__EDC_EN__SHIFT                                                                            0x0
#define GC_EDC_CTRL__EDC_SW_RST__SHIFT                                                                        0x1
#define GC_EDC_CTRL__EDC_CLK_EN_OVERRIDE__SHIFT                                                               0x2
#define GC_EDC_CTRL__EDC_FORCE_STALL__SHIFT                                                                   0x3
#define GC_EDC_CTRL__EDC_ALLOW_WRITE_PWRDELTA__SHIFT                                                          0xa
#define GC_EDC_CTRL__EDC_EN_MASK                                                                              0x00000001L
#define GC_EDC_CTRL__EDC_SW_RST_MASK                                                                          0x00000002L
#define GC_EDC_CTRL__EDC_CLK_EN_OVERRIDE_MASK                                                                 0x00000004L
#define GC_EDC_CTRL__EDC_FORCE_STALL_MASK                                                                     0x00000008L
#define GC_EDC_CTRL__EDC_ALLOW_WRITE_PWRDELTA_MASK                                                            0x00000400L
//GC_EDC_THRESHOLD
//GC_EDC_STRETCH_CTRL
//GC_EDC_STRETCH_THRESHOLD
//EDC_HYSTERESIS_CNTL
//GC_THROTTLE_CTRL
#define GC_THROTTLE_CTRL__PWRBRK_STALL_EN__SHIFT                                                              0x2
#define GC_THROTTLE_CTRL__PATTERN_MODE__SHIFT                                                                 0x5
#define GC_THROTTLE_CTRL__RELEASE_STEP_INTERVAL__SHIFT                                                        0xd
#define GC_THROTTLE_CTRL__PATTERN_MODE_MASK                                                                   0x00000020L
//GC_THROTTLE_CTRL1
//PCC_STALL_PATTERN_CTRL
//PWRBRK_STALL_PATTERN_CTRL
#define PWRBRK_STALL_PATTERN_CTRL__PWRBRK_STEP_INTERVAL__SHIFT                                                0x0
#define PWRBRK_STALL_PATTERN_CTRL__PWRBRK_BEGIN_STEP__SHIFT                                                   0xa
#define PWRBRK_STALL_PATTERN_CTRL__PWRBRK_END_STEP__SHIFT                                                     0xf
#define PWRBRK_STALL_PATTERN_CTRL__PWRBRK_THROTTLE_PATTERN_BIT_NUMS__SHIFT                                    0x14
#define PWRBRK_STALL_PATTERN_CTRL__PWRBRK_END_STEP_MASK                                                       0x000F8000L
//PCC_STALL_PATTERN_1_2
//PCC_STALL_PATTERN_3_4
//PCC_STALL_PATTERN_5_6
//PCC_STALL_PATTERN_7
//PWRBRK_STALL_PATTERN_1_2
//PWRBRK_STALL_PATTERN_3_4
//PWRBRK_STALL_PATTERN_5_6
//PWRBRK_STALL_PATTERN_7
//DIDT_STALL_PATTERN_CTRL
//DIDT_STALL_PATTERN_1_2
//DIDT_STALL_PATTERN_3_4
//DIDT_STALL_PATTERN_5_6
//DIDT_STALL_PATTERN_7
//PCC_PWRBRK_HYSTERESIS_CTRL
//EDC_STRETCH_PERF_COUNTER
//EDC_UNSTRETCH_PERF_COUNTER
//EDC_STRETCH_NUM_PERF_COUNTER
//GC_EDC_STATUS
//GC_EDC_OVERFLOW
//GC_EDC_ROLLING_POWER_DELTA
//GC_THROTTLE_STATUS
//EDC_PERF_COUNTER
//PCC_PERF_COUNTER
//PWRBRK_PERF_COUNTER
//EDC_HYSTERESIS_STAT
//GC_CAC_WEIGHT_CP_0
//GC_CAC_WEIGHT_CP_1
//GC_CAC_WEIGHT_EA_0
//GC_CAC_WEIGHT_EA_1
//GC_CAC_WEIGHT_EA_2
//GC_CAC_WEIGHT_UTCL2_ROUTER_0
//GC_CAC_WEIGHT_UTCL2_ROUTER_1
//GC_CAC_WEIGHT_UTCL2_ROUTER_2
//GC_CAC_WEIGHT_UTCL2_ROUTER_3
//GC_CAC_WEIGHT_UTCL2_ROUTER_4
//GC_CAC_WEIGHT_UTCL2_VML2_0
//GC_CAC_WEIGHT_UTCL2_VML2_1
//GC_CAC_WEIGHT_UTCL2_VML2_2
//GC_CAC_WEIGHT_UTCL2_WALKER_0
//GC_CAC_WEIGHT_UTCL2_WALKER_1
//GC_CAC_WEIGHT_UTCL2_WALKER_2
//GC_CAC_WEIGHT_GDS_0
//GC_CAC_WEIGHT_GDS_1
//GC_CAC_WEIGHT_GDS_2
//GC_CAC_WEIGHT_GE_0
//GC_CAC_WEIGHT_GE_1
//GC_CAC_WEIGHT_PMM_0
//GC_CAC_WEIGHT_GL2C_0
//GC_CAC_WEIGHT_GL2C_1
//GC_CAC_WEIGHT_GL2C_2
//GC_CAC_WEIGHT_PH_0
//GC_CAC_WEIGHT_PH_1
//GC_CAC_WEIGHT_PH_2
//GC_CAC_WEIGHT_PH_3
//GC_CAC_WEIGHT_SDMA_0
//GC_CAC_WEIGHT_SDMA_1
//GC_CAC_WEIGHT_SDMA_2
//GC_CAC_WEIGHT_SDMA_3
//GC_CAC_WEIGHT_SDMA_4
//GC_CAC_WEIGHT_SDMA_5
//GC_CAC_WEIGHT_CHC_0
//GC_CAC_WEIGHT_CHC_1
//GC_CAC_WEIGHT_RLC_0
//GC_CAC_WEIGHT_UTCL2_ATCL2_0
//GC_CAC_WEIGHT_UTCL2_ATCL2_1
//GC_CAC_WEIGHT_UTCL2_ATCL2_2
//GC_CAC_WEIGHT_GRBM_0
//GC_EDC_CLK_MONITOR_CTRL
//GC_CAC_IND_INDEX
//GC_CAC_IND_DATA
//SE_CAC_CTRL_1
//SE_CAC_CTRL_2
//SE_CAC_WEIGHT_TA_0
//SE_CAC_WEIGHT_TCP_0
//SE_CAC_WEIGHT_TCP_1
//SE_CAC_WEIGHT_TCP_2
//SE_CAC_WEIGHT_TCP_3
//SE_CAC_WEIGHT_SQ_0
//SE_CAC_WEIGHT_SQ_1
//SE_CAC_WEIGHT_SQ_2
//SE_CAC_WEIGHT_SP_0
//SE_CAC_WEIGHT_SP_1
//SE_CAC_WEIGHT_LDS_0
//SE_CAC_WEIGHT_LDS_1
//SE_CAC_WEIGHT_LDS_2
//SE_CAC_WEIGHT_LDS_3
//SE_CAC_WEIGHT_SQC_0
//SE_CAC_WEIGHT_SQC_1
//SE_CAC_WEIGHT_CU_0
//SE_CAC_WEIGHT_BCI_0
//SE_CAC_WEIGHT_CB_0
//SE_CAC_WEIGHT_CB_1
//SE_CAC_WEIGHT_CB_2
//SE_CAC_WEIGHT_CB_3
//SE_CAC_WEIGHT_CB_4
//SE_CAC_WEIGHT_CB_5
//SE_CAC_WEIGHT_CB_6
//SE_CAC_WEIGHT_CB_7
//SE_CAC_WEIGHT_CB_8
//SE_CAC_WEIGHT_CB_9
//SE_CAC_WEIGHT_CB_10
//SE_CAC_WEIGHT_CB_11
//SE_CAC_WEIGHT_DB_0
//SE_CAC_WEIGHT_DB_1
//SE_CAC_WEIGHT_DB_2
//SE_CAC_WEIGHT_DB_3
//SE_CAC_WEIGHT_DB_4
//SE_CAC_WEIGHT_RMI_0
//SE_CAC_WEIGHT_RMI_1
//SE_CAC_WEIGHT_SX_0
//SE_CAC_WEIGHT_SXRB_0
//SE_CAC_WEIGHT_UTCL1_0
//SE_CAC_WEIGHT_GL1C_0
//SE_CAC_WEIGHT_GL1C_1
//SE_CAC_WEIGHT_GL1C_2
//SE_CAC_WEIGHT_SPI_0
//SE_CAC_WEIGHT_SPI_1
//SE_CAC_WEIGHT_SPI_2
//SE_CAC_WEIGHT_PC_0
//SE_CAC_WEIGHT_PA_0
//SE_CAC_WEIGHT_PA_1
//SE_CAC_WEIGHT_PA_2
//SE_CAC_WEIGHT_PA_3
//SE_CAC_WEIGHT_SC_0
//SE_CAC_WEIGHT_SC_1
//SE_CAC_WEIGHT_SC_2
//SE_CAC_WEIGHT_SC_3
//SE_CAC_WINDOW_AGGR_VALUE
//SE_CAC_WINDOW_GFXCLK_CYCLE
//SE_CAC_IND_INDEX
//SE_CAC_IND_DATA


// addressBlock: gc_pfonly2_spidec
//SPI_RESOURCE_RESERVE_CU_0
//SPI_RESOURCE_RESERVE_CU_1
//SPI_RESOURCE_RESERVE_CU_2
//SPI_RESOURCE_RESERVE_CU_3
//SPI_RESOURCE_RESERVE_CU_4
//SPI_RESOURCE_RESERVE_CU_5
//SPI_RESOURCE_RESERVE_CU_6
//SPI_RESOURCE_RESERVE_CU_7
//SPI_RESOURCE_RESERVE_CU_8
//SPI_RESOURCE_RESERVE_CU_9
//SPI_RESOURCE_RESERVE_CU_10
//SPI_RESOURCE_RESERVE_CU_11
//SPI_RESOURCE_RESERVE_CU_12
//SPI_RESOURCE_RESERVE_CU_13
//SPI_RESOURCE_RESERVE_CU_14
//SPI_RESOURCE_RESERVE_CU_15
//SPI_RESOURCE_RESERVE_EN_CU_0
//SPI_RESOURCE_RESERVE_EN_CU_1
//SPI_RESOURCE_RESERVE_EN_CU_2
//SPI_RESOURCE_RESERVE_EN_CU_3
//SPI_RESOURCE_RESERVE_EN_CU_4
//SPI_RESOURCE_RESERVE_EN_CU_5
//SPI_RESOURCE_RESERVE_EN_CU_6
//SPI_RESOURCE_RESERVE_EN_CU_7
//SPI_RESOURCE_RESERVE_EN_CU_8
//SPI_RESOURCE_RESERVE_EN_CU_9
//SPI_RESOURCE_RESERVE_EN_CU_10
//SPI_RESOURCE_RESERVE_EN_CU_11
//SPI_RESOURCE_RESERVE_EN_CU_12
//SPI_RESOURCE_RESERVE_EN_CU_13
//SPI_RESOURCE_RESERVE_EN_CU_14
//SPI_RESOURCE_RESERVE_EN_CU_15


// addressBlock: gc_gfxudec
//CP_EOP_DONE_ADDR_LO
//CP_EOP_DONE_ADDR_HI
//CP_EOP_DONE_DATA_LO
//CP_EOP_DONE_DATA_HI
//CP_EOP_LAST_FENCE_LO
//CP_EOP_LAST_FENCE_HI
//CP_PIPE_STATS_ADDR_LO
//CP_PIPE_STATS_ADDR_HI
//CP_VGT_IAVERT_COUNT_LO
//CP_VGT_IAVERT_COUNT_HI
//CP_VGT_IAPRIM_COUNT_LO
//CP_VGT_IAPRIM_COUNT_HI
//CP_VGT_GSPRIM_COUNT_LO
//CP_VGT_GSPRIM_COUNT_HI
//CP_VGT_VSINVOC_COUNT_LO
//CP_VGT_VSINVOC_COUNT_HI
//CP_VGT_GSINVOC_COUNT_LO
//CP_VGT_GSINVOC_COUNT_HI
//CP_VGT_HSINVOC_COUNT_LO
//CP_VGT_HSINVOC_COUNT_HI
//CP_VGT_DSINVOC_COUNT_LO
//CP_VGT_DSINVOC_COUNT_HI
//CP_PA_CINVOC_COUNT_LO
//CP_PA_CINVOC_COUNT_HI
//CP_PA_CPRIM_COUNT_LO
//CP_PA_CPRIM_COUNT_HI
//CP_SC_PSINVOC_COUNT0_LO
//CP_SC_PSINVOC_COUNT0_HI
//CP_SC_PSINVOC_COUNT1_LO
//CP_SC_PSINVOC_COUNT1_HI
//CP_VGT_CSINVOC_COUNT_LO
//CP_VGT_CSINVOC_COUNT_HI
//CP_VGT_ASINVOC_COUNT_LO
//CP_VGT_ASINVOC_COUNT_HI
//CP_PIPE_STATS_CONTROL
//SCRATCH_REG0
//SCRATCH_REG1
//SCRATCH_REG2
//SCRATCH_REG3
//SCRATCH_REG4
//SCRATCH_REG5
//SCRATCH_REG6
//SCRATCH_REG7
//SCRATCH_REG_ATOMIC
//SCRATCH_REG_CMPSWAP_ATOMIC
//CP_APPEND_DDID_CNT
//CP_APPEND_DATA_HI
//CP_APPEND_LAST_CS_FENCE_HI
//CP_APPEND_LAST_PS_FENCE_HI
//CP_PFP_ATOMIC_PREOP_LO
//CP_PFP_ATOMIC_PREOP_HI
//CP_PFP_GDS_ATOMIC0_PREOP_LO
//CP_PFP_GDS_ATOMIC0_PREOP_HI
//CP_PFP_GDS_ATOMIC1_PREOP_LO
//CP_PFP_GDS_ATOMIC1_PREOP_HI
//CP_APPEND_ADDR_LO
//CP_APPEND_ADDR_HI
//CP_APPEND_DATA
//CP_APPEND_DATA_LO
//CP_APPEND_LAST_CS_FENCE
//CP_APPEND_LAST_CS_FENCE_LO
//CP_APPEND_LAST_PS_FENCE
//CP_APPEND_LAST_PS_FENCE_LO
//CP_ATOMIC_PREOP_LO
//CP_ME_ATOMIC_PREOP_LO
//CP_ATOMIC_PREOP_HI
//CP_ME_ATOMIC_PREOP_HI
//CP_GDS_ATOMIC0_PREOP_LO
//CP_ME_GDS_ATOMIC0_PREOP_LO
//CP_GDS_ATOMIC0_PREOP_HI
//CP_ME_GDS_ATOMIC0_PREOP_HI
//CP_GDS_ATOMIC1_PREOP_LO
//CP_ME_GDS_ATOMIC1_PREOP_LO
//CP_GDS_ATOMIC1_PREOP_HI
//CP_ME_GDS_ATOMIC1_PREOP_HI
//CP_ME_MC_WADDR_LO
//CP_ME_MC_WADDR_HI
//CP_ME_MC_WDATA_LO
//CP_ME_MC_WDATA_HI
//CP_ME_MC_RADDR_LO
//CP_ME_MC_RADDR_HI
//CP_SEM_WAIT_TIMER
//CP_SIG_SEM_ADDR_LO
//CP_SIG_SEM_ADDR_HI
//CP_WAIT_REG_MEM_TIMEOUT
//CP_WAIT_SEM_ADDR_LO
//CP_WAIT_SEM_ADDR_HI
//CP_DMA_PFP_CONTROL
//CP_DMA_ME_CONTROL
//CP_DMA_ME_SRC_ADDR
//CP_DMA_ME_SRC_ADDR_HI
//CP_DMA_ME_DST_ADDR
//CP_DMA_ME_DST_ADDR_HI
//CP_DMA_ME_COMMAND
//CP_DMA_PFP_SRC_ADDR
//CP_DMA_PFP_SRC_ADDR_HI
//CP_DMA_PFP_DST_ADDR
//CP_DMA_PFP_DST_ADDR_HI
//CP_DMA_PFP_COMMAND
//CP_DMA_CNTL
//CP_DMA_READ_TAGS
//CP_PFP_IB_CONTROL
//CP_PFP_LOAD_CONTROL
//CP_SCRATCH_INDEX
//CP_SCRATCH_DATA
//CP_RB_OFFSET
//CP_IB1_OFFSET
//CP_IB2_OFFSET
//CP_IB1_PREAMBLE_BEGIN
//CP_IB1_PREAMBLE_END
//CP_IB2_PREAMBLE_BEGIN
//CP_IB2_PREAMBLE_END
//CP_DMA_ME_CMD_ADDR_LO
//CP_DMA_ME_CMD_ADDR_HI
//CP_DMA_PFP_CMD_ADDR_LO
//CP_DMA_PFP_CMD_ADDR_HI
//CP_APPEND_CMD_ADDR_LO
//CP_APPEND_CMD_ADDR_HI
//UCONFIG_RESERVED_REG0
//UCONFIG_RESERVED_REG1
//CP_PA_MSPRIM_COUNT_LO
//CP_PA_MSPRIM_COUNT_HI
//CP_GE_MSINVOC_COUNT_LO
//CP_GE_MSINVOC_COUNT_HI
//CP_IB1_CMD_BUFSZ
//CP_IB2_CMD_BUFSZ
//CP_ST_CMD_BUFSZ
//CP_IB1_BASE_LO
//CP_IB1_BASE_HI
//CP_IB1_BUFSZ
//CP_IB2_BASE_LO
//CP_IB2_BASE_HI
//CP_IB2_BUFSZ
//CP_ST_BASE_LO
//CP_ST_BASE_HI
//CP_ST_BUFSZ
//CP_EOP_DONE_EVENT_CNTL
//CP_EOP_DONE_DATA_CNTL
//CP_EOP_DONE_CNTX_ID
//CP_DB_BASE_LO
//CP_DB_BASE_HI
//CP_DB_BUFSZ
//CP_DB_CMD_BUFSZ
//CP_PFP_COMPLETION_STATUS
//CP_PRED_NOT_VISIBLE
//CP_PFP_METADATA_BASE_ADDR
//CP_PFP_METADATA_BASE_ADDR_HI
//CP_DRAW_INDX_INDR_ADDR
//CP_DRAW_INDX_INDR_ADDR_HI
//CP_DISPATCH_INDR_ADDR
//CP_DISPATCH_INDR_ADDR_HI
//CP_INDEX_BASE_ADDR
//CP_INDEX_BASE_ADDR_HI
//CP_INDEX_TYPE
//CP_GDS_BKUP_ADDR
//CP_GDS_BKUP_ADDR_HI
//CP_SAMPLE_STATUS
//CP_ME_COHER_CNTL
//CP_ME_COHER_SIZE
//CP_ME_COHER_SIZE_HI
//CP_ME_COHER_BASE
//CP_ME_COHER_BASE_HI
//CP_ME_COHER_STATUS
//RLC_GPM_PERF_COUNT_0
//RLC_GPM_PERF_COUNT_1
//GRBM_GFX_INDEX
#define GRBM_GFX_INDEX__INSTANCE_INDEX__SHIFT                                                                 0x0
#define GRBM_GFX_INDEX__SA_INDEX__SHIFT                                                                       0x8
#define GRBM_GFX_INDEX__SE_INDEX__SHIFT                                                                       0x10
#define GRBM_GFX_INDEX__SA_BROADCAST_WRITES__SHIFT                                                            0x1d
#define GRBM_GFX_INDEX__INSTANCE_BROADCAST_WRITES__SHIFT                                                      0x1e
#define GRBM_GFX_INDEX__SE_BROADCAST_WRITES__SHIFT                                                            0x1f
#define GRBM_GFX_INDEX__INSTANCE_INDEX_MASK                                                                   0x0000007FL
#define GRBM_GFX_INDEX__SA_INDEX_MASK                                                                         0x0000FF00L
#define GRBM_GFX_INDEX__SE_INDEX_MASK                                                                         0x00FF0000L
#define GRBM_GFX_INDEX__SA_BROADCAST_WRITES_MASK                                                              0x20000000L
#define GRBM_GFX_INDEX__INSTANCE_BROADCAST_WRITES_MASK                                                        0x40000000L
#define GRBM_GFX_INDEX__SE_BROADCAST_WRITES_MASK                                                              0x80000000L
//VGT_PRIMITIVE_TYPE
//VGT_INDEX_TYPE
//GE_MIN_VTX_INDX
//GE_INDX_OFFSET
//GE_MULTI_PRIM_IB_RESET_EN
//VGT_NUM_INDICES
//VGT_NUM_INSTANCES
//VGT_TF_RING_SIZE
//VGT_HS_OFFCHIP_PARAM
//VGT_TF_MEMORY_BASE
//GE_MAX_VTX_INDX
//VGT_INSTANCE_BASE_ID
//GE_CNTL
//GE_USER_VGPR1
//GE_USER_VGPR2
//GE_USER_VGPR3
//GE_STEREO_CNTL
//GE_PC_ALLOC
//VGT_TF_MEMORY_BASE_HI
//GE_USER_VGPR_EN
//GE_VRS_RATE
//GE_GS_FAST_LAUNCH_WG_DIM
//GE_GS_FAST_LAUNCH_WG_DIM_1
//VGT_GS_OUT_PRIM_TYPE
//PA_SU_LINE_STIPPLE_VALUE
//PA_SC_LINE_STIPPLE_STATE
//PA_SC_SCREEN_EXTENT_MIN_0
//PA_SC_SCREEN_EXTENT_MAX_0
//PA_SC_SCREEN_EXTENT_MIN_1
//PA_SC_SCREEN_EXTENT_MAX_1
//PA_SC_P3D_TRAP_SCREEN_HV_EN
//PA_SC_P3D_TRAP_SCREEN_H
//PA_SC_P3D_TRAP_SCREEN_V
//PA_SC_P3D_TRAP_SCREEN_OCCURRENCE
//PA_SC_P3D_TRAP_SCREEN_COUNT
//PA_SC_HP3D_TRAP_SCREEN_HV_EN
//PA_SC_HP3D_TRAP_SCREEN_H
//PA_SC_HP3D_TRAP_SCREEN_V
//PA_SC_HP3D_TRAP_SCREEN_OCCURRENCE
//PA_SC_HP3D_TRAP_SCREEN_COUNT
//PA_SC_TRAP_SCREEN_HV_EN
//PA_SC_TRAP_SCREEN_H
//PA_SC_TRAP_SCREEN_V
//PA_SC_TRAP_SCREEN_OCCURRENCE
//PA_SC_TRAP_SCREEN_COUNT
//SQ_THREAD_TRACE_USERDATA_0
//SQ_THREAD_TRACE_USERDATA_1
//SQ_THREAD_TRACE_USERDATA_2
//SQ_THREAD_TRACE_USERDATA_3
//SQ_THREAD_TRACE_USERDATA_4
//SQ_THREAD_TRACE_USERDATA_5
//SQ_THREAD_TRACE_USERDATA_6
//SQ_THREAD_TRACE_USERDATA_7
//SQC_CACHES
//TA_CS_BC_BASE_ADDR
//TA_CS_BC_BASE_ADDR_HI
//DB_OCCLUSION_COUNT0_LOW
//DB_OCCLUSION_COUNT0_HI
//DB_OCCLUSION_COUNT1_LOW
//DB_OCCLUSION_COUNT1_HI
//DB_OCCLUSION_COUNT2_LOW
//DB_OCCLUSION_COUNT2_HI
//DB_OCCLUSION_COUNT3_LOW
//DB_OCCLUSION_COUNT3_HI
//GDS_RD_ADDR
//GDS_RD_DATA
//GDS_RD_BURST_ADDR
//GDS_RD_BURST_COUNT
//GDS_RD_BURST_DATA
//GDS_WR_ADDR
//GDS_WR_DATA
//GDS_WR_BURST_ADDR
//GDS_WR_BURST_DATA
//GDS_WRITE_COMPLETE
//GDS_ATOM_CNTL
//GDS_ATOM_COMPLETE
//GDS_ATOM_BASE
//GDS_ATOM_SIZE
//GDS_ATOM_OFFSET0
//GDS_ATOM_OFFSET1
//GDS_ATOM_DST
//GDS_ATOM_OP
//GDS_ATOM_SRC0
//GDS_ATOM_SRC0_U
//GDS_ATOM_SRC1
//GDS_ATOM_SRC1_U
//GDS_ATOM_READ0
//GDS_ATOM_READ0_U
//GDS_ATOM_READ1
//GDS_ATOM_READ1_U
//GDS_GWS_RESOURCE_CNTL
//GDS_GWS_RESOURCE
//GDS_GWS_RESOURCE_CNT
//GDS_OA_CNTL
//GDS_OA_COUNTER
//GDS_OA_ADDRESS
//GDS_OA_INCDEC
//GDS_OA_RING_SIZE
//GDS_STRMOUT_DWORDS_WRITTEN_0
//GDS_STRMOUT_DWORDS_WRITTEN_1
//GDS_STRMOUT_DWORDS_WRITTEN_2
//GDS_STRMOUT_DWORDS_WRITTEN_3
//GDS_GS_0
//GDS_GS_1
//GDS_GS_2
//GDS_GS_3
//GDS_STRMOUT_PRIMS_NEEDED_0_LO
//GDS_STRMOUT_PRIMS_NEEDED_0_HI
//GDS_STRMOUT_PRIMS_WRITTEN_0_LO
//GDS_STRMOUT_PRIMS_WRITTEN_0_HI
//GDS_STRMOUT_PRIMS_NEEDED_1_LO
//GDS_STRMOUT_PRIMS_NEEDED_1_HI
//GDS_STRMOUT_PRIMS_WRITTEN_1_LO
//GDS_STRMOUT_PRIMS_WRITTEN_1_HI
//GDS_STRMOUT_PRIMS_NEEDED_2_LO
//GDS_STRMOUT_PRIMS_NEEDED_2_HI
//GDS_STRMOUT_PRIMS_WRITTEN_2_LO
//GDS_STRMOUT_PRIMS_WRITTEN_2_HI
//GDS_STRMOUT_PRIMS_NEEDED_3_LO
//GDS_STRMOUT_PRIMS_NEEDED_3_HI
//GDS_STRMOUT_PRIMS_WRITTEN_3_LO
//GDS_STRMOUT_PRIMS_WRITTEN_3_HI
//SPI_CONFIG_CNTL
//SPI_CONFIG_CNTL_1
//SPI_CONFIG_CNTL_2
//SPI_WAVE_LIMIT_CNTL
//SPI_GS_THROTTLE_CNTL1
//SPI_GS_THROTTLE_CNTL2
//SPI_ATTRIBUTE_RING_BASE
//SPI_ATTRIBUTE_RING_SIZE


// addressBlock: gc_cprs64dec
//CP_MES_PRGRM_CNTR_START
//CP_MES_INTR_ROUTINE_START
//CP_MES_MTVEC_LO
//CP_MES_INTR_ROUTINE_START_HI
//CP_MES_MTVEC_HI
//CP_MES_CNTL
#define CP_MES_CNTL__MES_INVALIDATE_ICACHE__SHIFT                                                             0x4
#define CP_MES_CNTL__MES_PIPE0_RESET__SHIFT                                                                   0x10
#define CP_MES_CNTL__MES_PIPE1_RESET__SHIFT                                                                   0x11
#define CP_MES_CNTL__MES_PIPE0_ACTIVE__SHIFT                                                                  0x1a
#define CP_MES_CNTL__MES_PIPE1_ACTIVE__SHIFT                                                                  0x1b
#define CP_MES_CNTL__MES_HALT__SHIFT                                                                          0x1e
#define CP_MES_CNTL__MES_INVALIDATE_ICACHE_MASK                                                               0x00000010L
#define CP_MES_CNTL__MES_PIPE0_RESET_MASK                                                                     0x00010000L
#define CP_MES_CNTL__MES_PIPE1_RESET_MASK                                                                     0x00020000L
#define CP_MES_CNTL__MES_PIPE0_ACTIVE_MASK                                                                    0x04000000L
#define CP_MES_CNTL__MES_PIPE1_ACTIVE_MASK                                                                    0x08000000L
#define CP_MES_CNTL__MES_HALT_MASK                                                                            0x40000000L
//CP_MES_PIPE_PRIORITY_CNTS
//CP_MES_PIPE0_PRIORITY
//CP_MES_PIPE1_PRIORITY
//CP_MES_PIPE2_PRIORITY
//CP_MES_PIPE3_PRIORITY
//CP_MES_HEADER_DUMP
//CP_MES_MIE_LO
//CP_MES_MIE_HI
//CP_MES_INTERRUPT
//CP_MES_SCRATCH_INDEX
//CP_MES_SCRATCH_DATA
//CP_MES_INSTR_PNTR
//CP_MES_MSCRATCH_HI
//CP_MES_MSCRATCH_LO
//CP_MES_MSTATUS_LO
//CP_MES_MSTATUS_HI
//CP_MES_MEPC_LO
//CP_MES_MEPC_HI
//CP_MES_MCAUSE_LO
//CP_MES_MCAUSE_HI
//CP_MES_MBADADDR_LO
//CP_MES_MBADADDR_HI
//CP_MES_MIP_LO
//CP_MES_MIP_HI
//CP_MES_IC_OP_CNTL
#define CP_MES_IC_OP_CNTL__INVALIDATE_CACHE__SHIFT                                                            0x0
#define CP_MES_IC_OP_CNTL__PRIME_ICACHE__SHIFT                                                                0x4
#define CP_MES_IC_OP_CNTL__INVALIDATE_CACHE_MASK                                                              0x00000001L
#define CP_MES_IC_OP_CNTL__PRIME_ICACHE_MASK                                                                  0x00000010L
//CP_MES_MCYCLE_LO
//CP_MES_MCYCLE_HI
//CP_MES_MTIME_LO
//CP_MES_MTIME_HI
//CP_MES_MINSTRET_LO
//CP_MES_MINSTRET_HI
//CP_MES_MISA_LO
//CP_MES_MISA_HI
//CP_MES_MVENDORID_LO
//CP_MES_MVENDORID_HI
//CP_MES_MARCHID_LO
//CP_MES_MARCHID_HI
//CP_MES_MIMPID_LO
//CP_MES_MIMPID_HI
//CP_MES_MHARTID_LO
//CP_MES_MHARTID_HI
//CP_MES_DC_BASE_CNTL
//CP_MES_DC_OP_CNTL
//CP_MES_MTIMECMP_LO
//CP_MES_MTIMECMP_HI
//CP_MES_PROCESS_QUANTUM_PIPE0
//CP_MES_PROCESS_QUANTUM_PIPE1
//CP_MES_DOORBELL_CONTROL1
#define CP_MES_DOORBELL_CONTROL1__DOORBELL_OFFSET__SHIFT                                                      0x2
#define CP_MES_DOORBELL_CONTROL1__DOORBELL_EN__SHIFT                                                          0x1e
#define CP_MES_DOORBELL_CONTROL1__DOORBELL_OFFSET_MASK                                                        0x0FFFFFFCL
#define CP_MES_DOORBELL_CONTROL1__DOORBELL_EN_MASK                                                            0x40000000L
#define CP_MES_DOORBELL_CONTROL1__DOORBELL_HIT_MASK                                                           0x80000000L
//CP_MES_DOORBELL_CONTROL2
#define CP_MES_DOORBELL_CONTROL2__DOORBELL_OFFSET__SHIFT                                                      0x2
#define CP_MES_DOORBELL_CONTROL2__DOORBELL_EN__SHIFT                                                          0x1e
#define CP_MES_DOORBELL_CONTROL2__DOORBELL_OFFSET_MASK                                                        0x0FFFFFFCL
#define CP_MES_DOORBELL_CONTROL2__DOORBELL_EN_MASK                                                            0x40000000L
#define CP_MES_DOORBELL_CONTROL2__DOORBELL_HIT_MASK                                                           0x80000000L
//CP_MES_DOORBELL_CONTROL3
#define CP_MES_DOORBELL_CONTROL3__DOORBELL_OFFSET__SHIFT                                                      0x2
#define CP_MES_DOORBELL_CONTROL3__DOORBELL_EN__SHIFT                                                          0x1e
#define CP_MES_DOORBELL_CONTROL3__DOORBELL_OFFSET_MASK                                                        0x0FFFFFFCL
#define CP_MES_DOORBELL_CONTROL3__DOORBELL_EN_MASK                                                            0x40000000L
#define CP_MES_DOORBELL_CONTROL3__DOORBELL_HIT_MASK                                                           0x80000000L
//CP_MES_DOORBELL_CONTROL4
#define CP_MES_DOORBELL_CONTROL4__DOORBELL_OFFSET__SHIFT                                                      0x2
#define CP_MES_DOORBELL_CONTROL4__DOORBELL_EN__SHIFT                                                          0x1e
#define CP_MES_DOORBELL_CONTROL4__DOORBELL_OFFSET_MASK                                                        0x0FFFFFFCL
#define CP_MES_DOORBELL_CONTROL4__DOORBELL_EN_MASK                                                            0x40000000L
#define CP_MES_DOORBELL_CONTROL4__DOORBELL_HIT_MASK                                                           0x80000000L
//CP_MES_DOORBELL_CONTROL5
#define CP_MES_DOORBELL_CONTROL5__DOORBELL_OFFSET__SHIFT                                                      0x2
#define CP_MES_DOORBELL_CONTROL5__DOORBELL_EN__SHIFT                                                          0x1e
#define CP_MES_DOORBELL_CONTROL5__DOORBELL_OFFSET_MASK                                                        0x0FFFFFFCL
#define CP_MES_DOORBELL_CONTROL5__DOORBELL_EN_MASK                                                            0x40000000L
#define CP_MES_DOORBELL_CONTROL5__DOORBELL_HIT_MASK                                                           0x80000000L
//CP_MES_DOORBELL_CONTROL6
//CP_MES_GP0_LO
//CP_MES_GP0_HI
//CP_MES_GP1_LO
//CP_MES_GP1_HI
//CP_MES_GP2_LO
//CP_MES_GP2_HI
//CP_MES_GP3_LO
//CP_MES_GP3_HI
//CP_MES_GP4_LO
//CP_MES_GP4_HI
//CP_MES_GP5_LO
//CP_MES_GP5_HI
//CP_MES_GP6_LO
//CP_MES_GP6_HI
//CP_MES_GP7_LO
//CP_MES_GP7_HI
//CP_MES_GP8_LO
//CP_MES_GP8_HI
//CP_MES_GP9_LO
//CP_MES_GP9_HI
//CP_MES_LOCAL_BASE0_LO
//CP_MES_LOCAL_BASE0_HI
//CP_MES_LOCAL_MASK0_LO
//CP_MES_LOCAL_MASK0_HI
//CP_MES_LOCAL_APERTURE
//CP_MES_LOCAL_INSTR_BASE_LO
//CP_MES_LOCAL_INSTR_BASE_HI
//CP_MES_LOCAL_INSTR_MASK_LO
//CP_MES_LOCAL_INSTR_MASK_HI
//CP_MES_LOCAL_INSTR_APERTURE
//CP_MES_LOCAL_SCRATCH_APERTURE
//CP_MES_LOCAL_SCRATCH_BASE_LO
//CP_MES_LOCAL_SCRATCH_BASE_HI
//CP_MES_PERFCOUNT_CNTL
//CP_MES_PENDING_INTERRUPT
//CP_MES_PRGRM_CNTR_START_HI
//CP_MES_INTERRUPT_DATA_16
//CP_MES_INTERRUPT_DATA_17
//CP_MES_INTERRUPT_DATA_18
//CP_MES_INTERRUPT_DATA_19
//CP_MES_INTERRUPT_DATA_20
//CP_MES_INTERRUPT_DATA_21
//CP_MES_INTERRUPT_DATA_22
//CP_MES_INTERRUPT_DATA_23
//CP_MES_INTERRUPT_DATA_24
//CP_MES_INTERRUPT_DATA_25
//CP_MES_INTERRUPT_DATA_26
//CP_MES_INTERRUPT_DATA_27
//CP_MES_INTERRUPT_DATA_28
//CP_MES_INTERRUPT_DATA_29
//CP_MES_INTERRUPT_DATA_30
//CP_MES_INTERRUPT_DATA_31
//CP_MES_DC_APERTURE0_BASE
//CP_MES_DC_APERTURE0_MASK
//CP_MES_DC_APERTURE0_CNTL
//CP_MES_DC_APERTURE1_BASE
//CP_MES_DC_APERTURE1_MASK
//CP_MES_DC_APERTURE1_CNTL
//CP_MES_DC_APERTURE2_BASE
//CP_MES_DC_APERTURE2_MASK
//CP_MES_DC_APERTURE2_CNTL
//CP_MES_DC_APERTURE3_BASE
//CP_MES_DC_APERTURE3_MASK
//CP_MES_DC_APERTURE3_CNTL
//CP_MES_DC_APERTURE4_BASE
//CP_MES_DC_APERTURE4_MASK
//CP_MES_DC_APERTURE4_CNTL
//CP_MES_DC_APERTURE5_BASE
//CP_MES_DC_APERTURE5_MASK
//CP_MES_DC_APERTURE5_CNTL
//CP_MES_DC_APERTURE6_BASE
//CP_MES_DC_APERTURE6_MASK
//CP_MES_DC_APERTURE6_CNTL
//CP_MES_DC_APERTURE7_BASE
//CP_MES_DC_APERTURE7_MASK
//CP_MES_DC_APERTURE7_CNTL
//CP_MES_DC_APERTURE8_BASE
//CP_MES_DC_APERTURE8_MASK
//CP_MES_DC_APERTURE8_CNTL
//CP_MES_DC_APERTURE9_BASE
//CP_MES_DC_APERTURE9_MASK
//CP_MES_DC_APERTURE9_CNTL
//CP_MES_DC_APERTURE10_BASE
//CP_MES_DC_APERTURE10_MASK
//CP_MES_DC_APERTURE10_CNTL
//CP_MES_DC_APERTURE11_BASE
//CP_MES_DC_APERTURE11_MASK
//CP_MES_DC_APERTURE11_CNTL
//CP_MES_DC_APERTURE12_BASE
//CP_MES_DC_APERTURE12_MASK
//CP_MES_DC_APERTURE12_CNTL
//CP_MES_DC_APERTURE13_BASE
//CP_MES_DC_APERTURE13_MASK
//CP_MES_DC_APERTURE13_CNTL
//CP_MES_DC_APERTURE14_BASE
//CP_MES_DC_APERTURE14_MASK
//CP_MES_DC_APERTURE14_CNTL
//CP_MES_DC_APERTURE15_BASE
//CP_MES_DC_APERTURE15_MASK
//CP_MES_DC_APERTURE15_CNTL
//CP_MEC_RS64_PRGRM_CNTR_START
//CP_MEC_MTVEC_LO
//CP_MEC_MTVEC_HI
//CP_MEC_ISA_CNTL
#define CP_MEC_ISA_CNTL__ISA_MODE__SHIFT                                                                      0x0
#define CP_MEC_ISA_CNTL__ISA_MODE_MASK                                                                        0x00000001L
//CP_MEC_RS64_CNTL
#define CP_MEC_RS64_CNTL__MEC_INVALIDATE_ICACHE__SHIFT                                                        0x4
#define CP_MEC_RS64_CNTL__MEC_PIPE0_RESET__SHIFT                                                              0x10
#define CP_MEC_RS64_CNTL__MEC_PIPE1_RESET__SHIFT                                                              0x11
#define CP_MEC_RS64_CNTL__MEC_PIPE2_RESET__SHIFT                                                              0x12
#define CP_MEC_RS64_CNTL__MEC_PIPE3_RESET__SHIFT                                                              0x13
#define CP_MEC_RS64_CNTL__MEC_PIPE0_ACTIVE__SHIFT                                                             0x1a
#define CP_MEC_RS64_CNTL__MEC_PIPE1_ACTIVE__SHIFT                                                             0x1b
#define CP_MEC_RS64_CNTL__MEC_PIPE2_ACTIVE__SHIFT                                                             0x1c
#define CP_MEC_RS64_CNTL__MEC_PIPE3_ACTIVE__SHIFT                                                             0x1d
#define CP_MEC_RS64_CNTL__MEC_HALT__SHIFT                                                                     0x1e
#define CP_MEC_RS64_CNTL__MEC_INVALIDATE_ICACHE_MASK                                                          0x00000010L
#define CP_MEC_RS64_CNTL__MEC_PIPE0_RESET_MASK                                                                0x00010000L
#define CP_MEC_RS64_CNTL__MEC_PIPE1_RESET_MASK                                                                0x00020000L
#define CP_MEC_RS64_CNTL__MEC_PIPE2_RESET_MASK                                                                0x00040000L
#define CP_MEC_RS64_CNTL__MEC_PIPE3_RESET_MASK                                                                0x00080000L
#define CP_MEC_RS64_CNTL__MEC_PIPE0_ACTIVE_MASK                                                               0x04000000L
#define CP_MEC_RS64_CNTL__MEC_PIPE1_ACTIVE_MASK                                                               0x08000000L
#define CP_MEC_RS64_CNTL__MEC_PIPE2_ACTIVE_MASK                                                               0x10000000L
#define CP_MEC_RS64_CNTL__MEC_PIPE3_ACTIVE_MASK                                                               0x20000000L
#define CP_MEC_RS64_CNTL__MEC_HALT_MASK                                                                       0x40000000L
//CP_MEC_MIE_LO
//CP_MEC_MIE_HI
//CP_MEC_RS64_INTERRUPT
//CP_MEC_RS64_INSTR_PNTR
//CP_MEC_MIP_LO
//CP_MEC_MIP_HI
//CP_MEC_DC_BASE_CNTL
#define CP_MEC_DC_BASE_CNTL__VMID__SHIFT                                                                      0x0
#define CP_MEC_DC_BASE_CNTL__CACHE_POLICY__SHIFT                                                              0x18
#define CP_MEC_DC_BASE_CNTL__VMID_MASK                                                                        0x0000000FL
#define CP_MEC_DC_BASE_CNTL__CACHE_POLICY_MASK                                                                0x03000000L
//CP_MEC_DC_OP_CNTL
#define CP_MEC_DC_OP_CNTL__INVALIDATE_DCACHE__SHIFT                                                           0x0
#define CP_MEC_DC_OP_CNTL__INVALIDATE_DCACHE_COMPLETE__SHIFT                                                  0x1
#define CP_MEC_DC_OP_CNTL__INVALIDATE_DCACHE_MASK                                                             0x00000001L
#define CP_MEC_DC_OP_CNTL__INVALIDATE_DCACHE_COMPLETE_MASK                                                    0x00000002L
//CP_MEC_MTIMECMP_LO
//CP_MEC_MTIMECMP_HI
//CP_MEC_GP0_LO
//CP_MEC_GP0_HI
//CP_MEC_GP1_LO
//CP_MEC_GP1_HI
//CP_MEC_GP2_LO
//CP_MEC_GP2_HI
//CP_MEC_GP3_LO
//CP_MEC_GP3_HI
//CP_MEC_GP4_LO
//CP_MEC_GP4_HI
//CP_MEC_GP5_LO
//CP_MEC_GP5_HI
//CP_MEC_GP6_LO
//CP_MEC_GP6_HI
//CP_MEC_GP7_LO
//CP_MEC_GP7_HI
//CP_MEC_GP8_LO
//CP_MEC_GP8_HI
//CP_MEC_GP9_LO
//CP_MEC_GP9_HI
//CP_MEC_LOCAL_BASE0_LO
//CP_MEC_LOCAL_BASE0_HI
//CP_MEC_LOCAL_MASK0_LO
//CP_MEC_LOCAL_MASK0_HI
//CP_MEC_LOCAL_APERTURE
//CP_MEC_LOCAL_INSTR_BASE_LO
//CP_MEC_LOCAL_INSTR_BASE_HI
//CP_MEC_LOCAL_INSTR_MASK_LO
//CP_MEC_LOCAL_INSTR_MASK_HI
//CP_MEC_LOCAL_INSTR_APERTURE
//CP_MEC_LOCAL_SCRATCH_APERTURE
//CP_MEC_LOCAL_SCRATCH_BASE_LO
//CP_MEC_LOCAL_SCRATCH_BASE_HI
//CP_MEC_RS64_PERFCOUNT_CNTL
//CP_MEC_RS64_PENDING_INTERRUPT
//CP_MEC_RS64_PRGRM_CNTR_START_HI
//CP_MEC_RS64_INTERRUPT_DATA_16
//CP_MEC_RS64_INTERRUPT_DATA_17
//CP_MEC_RS64_INTERRUPT_DATA_18
//CP_MEC_RS64_INTERRUPT_DATA_19
//CP_MEC_RS64_INTERRUPT_DATA_20
//CP_MEC_RS64_INTERRUPT_DATA_21
//CP_MEC_RS64_INTERRUPT_DATA_22
//CP_MEC_RS64_INTERRUPT_DATA_23
//CP_MEC_RS64_INTERRUPT_DATA_24
//CP_MEC_RS64_INTERRUPT_DATA_25
//CP_MEC_RS64_INTERRUPT_DATA_26
//CP_MEC_RS64_INTERRUPT_DATA_27
//CP_MEC_RS64_INTERRUPT_DATA_28
//CP_MEC_RS64_INTERRUPT_DATA_29
//CP_MEC_RS64_INTERRUPT_DATA_30
//CP_MEC_RS64_INTERRUPT_DATA_31
//CP_MEC_DC_APERTURE0_BASE
//CP_MEC_DC_APERTURE0_MASK
//CP_MEC_DC_APERTURE0_CNTL
//CP_MEC_DC_APERTURE1_BASE
//CP_MEC_DC_APERTURE1_MASK
//CP_MEC_DC_APERTURE1_CNTL
//CP_MEC_DC_APERTURE2_BASE
//CP_MEC_DC_APERTURE2_MASK
//CP_MEC_DC_APERTURE2_CNTL
//CP_MEC_DC_APERTURE3_BASE
//CP_MEC_DC_APERTURE3_MASK
//CP_MEC_DC_APERTURE3_CNTL
//CP_MEC_DC_APERTURE4_BASE
//CP_MEC_DC_APERTURE4_MASK
//CP_MEC_DC_APERTURE4_CNTL
//CP_MEC_DC_APERTURE5_BASE
//CP_MEC_DC_APERTURE5_MASK
//CP_MEC_DC_APERTURE5_CNTL
//CP_MEC_DC_APERTURE6_BASE
//CP_MEC_DC_APERTURE6_MASK
//CP_MEC_DC_APERTURE6_CNTL
//CP_MEC_DC_APERTURE7_BASE
//CP_MEC_DC_APERTURE7_MASK
//CP_MEC_DC_APERTURE7_CNTL
//CP_MEC_DC_APERTURE8_BASE
//CP_MEC_DC_APERTURE8_MASK
//CP_MEC_DC_APERTURE8_CNTL
//CP_MEC_DC_APERTURE9_BASE
//CP_MEC_DC_APERTURE9_MASK
//CP_MEC_DC_APERTURE9_CNTL
//CP_MEC_DC_APERTURE10_BASE
//CP_MEC_DC_APERTURE10_MASK
//CP_MEC_DC_APERTURE10_CNTL
//CP_MEC_DC_APERTURE11_BASE
//CP_MEC_DC_APERTURE11_MASK
//CP_MEC_DC_APERTURE11_CNTL
//CP_MEC_DC_APERTURE12_BASE
//CP_MEC_DC_APERTURE12_MASK
//CP_MEC_DC_APERTURE12_CNTL
//CP_MEC_DC_APERTURE13_BASE
//CP_MEC_DC_APERTURE13_MASK
//CP_MEC_DC_APERTURE13_CNTL
//CP_MEC_DC_APERTURE14_BASE
//CP_MEC_DC_APERTURE14_MASK
//CP_MEC_DC_APERTURE14_CNTL
//CP_MEC_DC_APERTURE15_BASE
//CP_MEC_DC_APERTURE15_MASK
//CP_MEC_DC_APERTURE15_CNTL
//CP_CPC_IC_OP_CNTL
#define CP_CPC_IC_OP_CNTL__INVALIDATE_CACHE__SHIFT                                                            0x0
#define CP_CPC_IC_OP_CNTL__INVALIDATE_CACHE_COMPLETE__SHIFT                                                   0x1
#define CP_CPC_IC_OP_CNTL__INVALIDATE_CACHE_MASK                                                              0x00000001L
#define CP_CPC_IC_OP_CNTL__INVALIDATE_CACHE_COMPLETE_MASK                                                     0x00000002L
//CP_GFX_CNTL
#define CP_GFX_CNTL__ENGINE_SEL__SHIFT                                                                        0x0
#define CP_GFX_CNTL__ENGINE_SEL_MASK                                                                          0x00000001L
//CP_GFX_RS64_INTERRUPT0
//CP_GFX_RS64_INTR_EN0
//CP_GFX_RS64_INTR_EN1
//CP_GFX_RS64_DC_BASE_CNTL
#define CP_GFX_RS64_DC_BASE_CNTL__VMID__SHIFT                                                                 0x0
#define CP_GFX_RS64_DC_BASE_CNTL__CACHE_POLICY__SHIFT                                                         0x18
#define CP_GFX_RS64_DC_BASE_CNTL__VMID_MASK                                                                   0x0000000FL
#define CP_GFX_RS64_DC_BASE_CNTL__CACHE_POLICY_MASK                                                           0x03000000L
//CP_GFX_RS64_DC_OP_CNTL
#define CP_GFX_RS64_DC_OP_CNTL__INVALIDATE_DCACHE__SHIFT                                                      0x0
#define CP_GFX_RS64_DC_OP_CNTL__INVALIDATE_DCACHE_COMPLETE__SHIFT                                             0x1
#define CP_GFX_RS64_DC_OP_CNTL__INVALIDATE_DCACHE_MASK                                                        0x00000001L
#define CP_GFX_RS64_DC_OP_CNTL__INVALIDATE_DCACHE_COMPLETE_MASK                                               0x00000002L
//CP_GFX_RS64_LOCAL_BASE0_LO
//CP_GFX_RS64_LOCAL_BASE0_HI
//CP_GFX_RS64_LOCAL_MASK0_LO
//CP_GFX_RS64_LOCAL_MASK0_HI
//CP_GFX_RS64_LOCAL_APERTURE
//CP_GFX_RS64_LOCAL_INSTR_BASE_LO
//CP_GFX_RS64_LOCAL_INSTR_BASE_HI
//CP_GFX_RS64_LOCAL_INSTR_MASK_LO
//CP_GFX_RS64_LOCAL_INSTR_MASK_HI
//CP_GFX_RS64_LOCAL_INSTR_APERTURE
//CP_GFX_RS64_LOCAL_SCRATCH_APERTURE
//CP_GFX_RS64_LOCAL_SCRATCH_BASE_LO
//CP_GFX_RS64_LOCAL_SCRATCH_BASE_HI
//CP_GFX_RS64_PERFCOUNT_CNTL0
//CP_GFX_RS64_PERFCOUNT_CNTL1
//CP_GFX_RS64_MIP_LO0
//CP_GFX_RS64_MIP_LO1
//CP_GFX_RS64_MIP_HI0
//CP_GFX_RS64_MIP_HI1
//CP_GFX_RS64_MTIMECMP_LO0
//CP_GFX_RS64_MTIMECMP_LO1
//CP_GFX_RS64_MTIMECMP_HI0
//CP_GFX_RS64_MTIMECMP_HI1
//CP_GFX_RS64_GP0_LO0
//CP_GFX_RS64_GP0_LO1
//CP_GFX_RS64_GP0_HI0
//CP_GFX_RS64_GP0_HI1
//CP_GFX_RS64_GP1_LO0
//CP_GFX_RS64_GP1_LO1
//CP_GFX_RS64_GP1_HI0
//CP_GFX_RS64_GP1_HI1
//CP_GFX_RS64_GP2_LO0
//CP_GFX_RS64_GP2_LO1
//CP_GFX_RS64_GP2_HI0
//CP_GFX_RS64_GP2_HI1
//CP_GFX_RS64_GP3_LO0
//CP_GFX_RS64_GP3_LO1
//CP_GFX_RS64_GP3_HI0
//CP_GFX_RS64_GP3_HI1
//CP_GFX_RS64_GP4_LO0
//CP_GFX_RS64_GP4_LO1
//CP_GFX_RS64_GP4_HI0
//CP_GFX_RS64_GP4_HI1
//CP_GFX_RS64_GP5_LO0
//CP_GFX_RS64_GP5_LO1
//CP_GFX_RS64_GP5_HI0
//CP_GFX_RS64_GP5_HI1
//CP_GFX_RS64_GP6_LO
//CP_GFX_RS64_GP6_HI
//CP_GFX_RS64_GP7_LO
//CP_GFX_RS64_GP7_HI
//CP_GFX_RS64_GP8_LO
//CP_GFX_RS64_GP8_HI
//CP_GFX_RS64_GP9_LO
//CP_GFX_RS64_GP9_HI
//CP_GFX_RS64_INSTR_PNTR0
//CP_GFX_RS64_INSTR_PNTR1
//CP_GFX_RS64_PENDING_INTERRUPT0
//CP_GFX_RS64_PENDING_INTERRUPT1
//CP_GFX_RS64_DC_APERTURE0_BASE0
//CP_GFX_RS64_DC_APERTURE0_MASK0
//CP_GFX_RS64_DC_APERTURE0_CNTL0
//CP_GFX_RS64_DC_APERTURE1_BASE0
//CP_GFX_RS64_DC_APERTURE1_MASK0
//CP_GFX_RS64_DC_APERTURE1_CNTL0
//CP_GFX_RS64_DC_APERTURE2_BASE0
//CP_GFX_RS64_DC_APERTURE2_MASK0
//CP_GFX_RS64_DC_APERTURE2_CNTL0
//CP_GFX_RS64_DC_APERTURE3_BASE0
//CP_GFX_RS64_DC_APERTURE3_MASK0
//CP_GFX_RS64_DC_APERTURE3_CNTL0
//CP_GFX_RS64_DC_APERTURE4_BASE0
//CP_GFX_RS64_DC_APERTURE4_MASK0
//CP_GFX_RS64_DC_APERTURE4_CNTL0
//CP_GFX_RS64_DC_APERTURE5_BASE0
//CP_GFX_RS64_DC_APERTURE5_MASK0
//CP_GFX_RS64_DC_APERTURE5_CNTL0
//CP_GFX_RS64_DC_APERTURE6_BASE0
//CP_GFX_RS64_DC_APERTURE6_MASK0
//CP_GFX_RS64_DC_APERTURE6_CNTL0
//CP_GFX_RS64_DC_APERTURE7_BASE0
//CP_GFX_RS64_DC_APERTURE7_MASK0
//CP_GFX_RS64_DC_APERTURE7_CNTL0
//CP_GFX_RS64_DC_APERTURE8_BASE0
//CP_GFX_RS64_DC_APERTURE8_MASK0
//CP_GFX_RS64_DC_APERTURE8_CNTL0
//CP_GFX_RS64_DC_APERTURE9_BASE0
//CP_GFX_RS64_DC_APERTURE9_MASK0
//CP_GFX_RS64_DC_APERTURE9_CNTL0
//CP_GFX_RS64_DC_APERTURE10_BASE0
//CP_GFX_RS64_DC_APERTURE10_MASK0
//CP_GFX_RS64_DC_APERTURE10_CNTL0
//CP_GFX_RS64_DC_APERTURE11_BASE0
//CP_GFX_RS64_DC_APERTURE11_MASK0
//CP_GFX_RS64_DC_APERTURE11_CNTL0
//CP_GFX_RS64_DC_APERTURE12_BASE0
//CP_GFX_RS64_DC_APERTURE12_MASK0
//CP_GFX_RS64_DC_APERTURE12_CNTL0
//CP_GFX_RS64_DC_APERTURE13_BASE0
//CP_GFX_RS64_DC_APERTURE13_MASK0
//CP_GFX_RS64_DC_APERTURE13_CNTL0
//CP_GFX_RS64_DC_APERTURE14_BASE0
//CP_GFX_RS64_DC_APERTURE14_MASK0
//CP_GFX_RS64_DC_APERTURE14_CNTL0
//CP_GFX_RS64_DC_APERTURE15_BASE0
//CP_GFX_RS64_DC_APERTURE15_MASK0
//CP_GFX_RS64_DC_APERTURE15_CNTL0
//CP_GFX_RS64_DC_APERTURE0_BASE1
//CP_GFX_RS64_DC_APERTURE0_MASK1
//CP_GFX_RS64_DC_APERTURE0_CNTL1
//CP_GFX_RS64_DC_APERTURE1_BASE1
//CP_GFX_RS64_DC_APERTURE1_MASK1
//CP_GFX_RS64_DC_APERTURE1_CNTL1
//CP_GFX_RS64_DC_APERTURE2_BASE1
//CP_GFX_RS64_DC_APERTURE2_MASK1
//CP_GFX_RS64_DC_APERTURE2_CNTL1
//CP_GFX_RS64_DC_APERTURE3_BASE1
//CP_GFX_RS64_DC_APERTURE3_MASK1
//CP_GFX_RS64_DC_APERTURE3_CNTL1
//CP_GFX_RS64_DC_APERTURE4_BASE1
//CP_GFX_RS64_DC_APERTURE4_MASK1
//CP_GFX_RS64_DC_APERTURE4_CNTL1
//CP_GFX_RS64_DC_APERTURE5_BASE1
//CP_GFX_RS64_DC_APERTURE5_MASK1
//CP_GFX_RS64_DC_APERTURE5_CNTL1
//CP_GFX_RS64_DC_APERTURE6_BASE1
//CP_GFX_RS64_DC_APERTURE6_MASK1
//CP_GFX_RS64_DC_APERTURE6_CNTL1
//CP_GFX_RS64_DC_APERTURE7_BASE1
//CP_GFX_RS64_DC_APERTURE7_MASK1
//CP_GFX_RS64_DC_APERTURE7_CNTL1
//CP_GFX_RS64_DC_APERTURE8_BASE1
//CP_GFX_RS64_DC_APERTURE8_MASK1
//CP_GFX_RS64_DC_APERTURE8_CNTL1
//CP_GFX_RS64_DC_APERTURE9_BASE1
//CP_GFX_RS64_DC_APERTURE9_MASK1
//CP_GFX_RS64_DC_APERTURE9_CNTL1
//CP_GFX_RS64_DC_APERTURE10_BASE1
//CP_GFX_RS64_DC_APERTURE10_MASK1
//CP_GFX_RS64_DC_APERTURE10_CNTL1
//CP_GFX_RS64_DC_APERTURE11_BASE1
//CP_GFX_RS64_DC_APERTURE11_MASK1
//CP_GFX_RS64_DC_APERTURE11_CNTL1
//CP_GFX_RS64_DC_APERTURE12_BASE1
//CP_GFX_RS64_DC_APERTURE12_MASK1
//CP_GFX_RS64_DC_APERTURE12_CNTL1
//CP_GFX_RS64_DC_APERTURE13_BASE1
//CP_GFX_RS64_DC_APERTURE13_MASK1
//CP_GFX_RS64_DC_APERTURE13_CNTL1
//CP_GFX_RS64_DC_APERTURE14_BASE1
//CP_GFX_RS64_DC_APERTURE14_MASK1
//CP_GFX_RS64_DC_APERTURE14_CNTL1
//CP_GFX_RS64_DC_APERTURE15_BASE1
//CP_GFX_RS64_DC_APERTURE15_MASK1
//CP_GFX_RS64_DC_APERTURE15_CNTL1
//CP_GFX_RS64_INTERRUPT1


// addressBlock: gc_gl1dec
//GL1_ARB_CTRL
//GL1_DRAM_BURST_MASK
//GL1_ARB_STATUS
//GL1_DRAM_BURST_CTRL
//GL1I_GL1R_REP_FGCG_OVERRIDE
//GL1C_CTRL
//GL1C_STATUS
//GL1C_UTCL0_CNTL1
//GL1C_UTCL0_CNTL2
//GL1C_UTCL0_STATUS
//GL1C_UTCL0_RETRY
//GL1C_CTRL2


// addressBlock: gc_chdec
//CH_ARB_CTRL
//CH_DRAM_BURST_MASK
//CH_ARB_STATUS
//CH_DRAM_BURST_CTRL
//CHA_CLIENT_FREE_DELAY
//CHI_CHR_REP_FGCG_OVERRIDE
//CHC_CTRL
//CHC_STATUS


// addressBlock: gc_gl2dec
//GL2C_CTRL
//GL2C_CTRL2
//GL2C_STATUS
//GL2C_ADDR_MATCH_MASK
//GL2C_ADDR_MATCH_SIZE
//GL2C_WBINVL2
//GL2C_SOFT_RESET
//GL2C_CM_CTRL0
//GL2C_CM_CTRL1
//GL2C_CM_STALL
//GL2C_CM_CTRL2
//GL2C_CTRL3
//GL2C_LB_CTR_CTRL
//GL2C_LB_DATA0
//GL2C_LB_DATA1
//GL2C_LB_DATA2
//GL2C_LB_DATA3
//GL2C_LB_CTR_SEL0
//GL2C_LB_CTR_SEL1
//CC_GC_GL2C_CONFIG
//GL2C_CTRL4
//GL2C_DISCARD_STALL_CTRL
//GL2A_ADDR_MATCH_CTRL
//GL2A_ADDR_MATCH_MASK
//GL2A_ADDR_MATCH_SIZE
//GL2A_PRIORITY_CTRL
//GL2A_CTRL
//GL2A_DISABLE
//GL2A_RESP_THROTTLE_CTRL


// addressBlock: gc_gl1hdec
//GL1H_ARB_CTRL
//GL1H_BURST_MASK
//GL1H_BURST_CTRL
//GL1H_ARB_STATUS


// addressBlock: gc_perfddec
//CPG_PERFCOUNTER1_LO
//CPG_PERFCOUNTER1_HI
//CPG_PERFCOUNTER0_LO
//CPG_PERFCOUNTER0_HI
//CPC_PERFCOUNTER1_LO
//CPC_PERFCOUNTER1_HI
//CPC_PERFCOUNTER0_LO
//CPC_PERFCOUNTER0_HI
//CPF_PERFCOUNTER1_LO
//CPF_PERFCOUNTER1_HI
//CPF_PERFCOUNTER0_LO
//CPF_PERFCOUNTER0_HI
//CPF_LATENCY_STATS_DATA
//CPG_LATENCY_STATS_DATA
//CPC_LATENCY_STATS_DATA
//GRBM_PERFCOUNTER0_LO
//GRBM_PERFCOUNTER0_HI
//GRBM_PERFCOUNTER1_LO
//GRBM_PERFCOUNTER1_HI
//GRBM_SE0_PERFCOUNTER_LO
//GRBM_SE0_PERFCOUNTER_HI
//GRBM_SE1_PERFCOUNTER_LO
//GRBM_SE1_PERFCOUNTER_HI
//GE1_PERFCOUNTER0_LO
//GE1_PERFCOUNTER0_HI
//GE1_PERFCOUNTER1_LO
//GE1_PERFCOUNTER1_HI
//GE1_PERFCOUNTER2_LO
//GE1_PERFCOUNTER2_HI
//GE1_PERFCOUNTER3_LO
//GE1_PERFCOUNTER3_HI
//GE2_DIST_PERFCOUNTER0_LO
//GE2_DIST_PERFCOUNTER0_HI
//GE2_DIST_PERFCOUNTER1_LO
//GE2_DIST_PERFCOUNTER1_HI
//GE2_DIST_PERFCOUNTER2_LO
//GE2_DIST_PERFCOUNTER2_HI
//GE2_DIST_PERFCOUNTER3_LO
//GE2_DIST_PERFCOUNTER3_HI
//GE2_SE_PERFCOUNTER0_LO
//GE2_SE_PERFCOUNTER0_HI
//GE2_SE_PERFCOUNTER1_LO
//GE2_SE_PERFCOUNTER1_HI
//GE2_SE_PERFCOUNTER2_LO
//GE2_SE_PERFCOUNTER2_HI
//GE2_SE_PERFCOUNTER3_LO
//GE2_SE_PERFCOUNTER3_HI
//PA_SU_PERFCOUNTER0_LO
//PA_SU_PERFCOUNTER0_HI
//PA_SU_PERFCOUNTER1_LO
//PA_SU_PERFCOUNTER1_HI
//PA_SU_PERFCOUNTER2_LO
//PA_SU_PERFCOUNTER2_HI
//PA_SU_PERFCOUNTER3_LO
//PA_SU_PERFCOUNTER3_HI
//PA_SC_PERFCOUNTER0_LO
//PA_SC_PERFCOUNTER0_HI
//PA_SC_PERFCOUNTER1_LO
//PA_SC_PERFCOUNTER1_HI
//PA_SC_PERFCOUNTER2_LO
//PA_SC_PERFCOUNTER2_HI
//PA_SC_PERFCOUNTER3_LO
//PA_SC_PERFCOUNTER3_HI
//PA_SC_PERFCOUNTER4_LO
//PA_SC_PERFCOUNTER4_HI
//PA_SC_PERFCOUNTER5_LO
//PA_SC_PERFCOUNTER5_HI
//PA_SC_PERFCOUNTER6_LO
//PA_SC_PERFCOUNTER6_HI
//PA_SC_PERFCOUNTER7_LO
//PA_SC_PERFCOUNTER7_HI
//SPI_PERFCOUNTER0_HI
//SPI_PERFCOUNTER0_LO
//SPI_PERFCOUNTER1_HI
//SPI_PERFCOUNTER1_LO
//SPI_PERFCOUNTER2_HI
//SPI_PERFCOUNTER2_LO
//SPI_PERFCOUNTER3_HI
//SPI_PERFCOUNTER3_LO
//SPI_PERFCOUNTER4_HI
//SPI_PERFCOUNTER4_LO
//SPI_PERFCOUNTER5_HI
//SPI_PERFCOUNTER5_LO
//PC_PERFCOUNTER0_HI
//PC_PERFCOUNTER0_LO
//PC_PERFCOUNTER1_HI
//PC_PERFCOUNTER1_LO
//PC_PERFCOUNTER2_HI
//PC_PERFCOUNTER2_LO
//PC_PERFCOUNTER3_HI
//PC_PERFCOUNTER3_LO
//SQ_PERFCOUNTER0_LO
//SQ_PERFCOUNTER1_LO
//SQ_PERFCOUNTER2_LO
//SQ_PERFCOUNTER3_LO
//SQ_PERFCOUNTER4_LO
//SQ_PERFCOUNTER5_LO
//SQ_PERFCOUNTER6_LO
//SQ_PERFCOUNTER7_LO
//SQG_PERFCOUNTER0_LO
//SQG_PERFCOUNTER0_HI
//SQG_PERFCOUNTER1_LO
//SQG_PERFCOUNTER1_HI
//SQG_PERFCOUNTER2_LO
//SQG_PERFCOUNTER2_HI
//SQG_PERFCOUNTER3_LO
//SQG_PERFCOUNTER3_HI
//SQG_PERFCOUNTER4_LO
//SQG_PERFCOUNTER4_HI
//SQG_PERFCOUNTER5_LO
//SQG_PERFCOUNTER5_HI
//SQG_PERFCOUNTER6_LO
//SQG_PERFCOUNTER6_HI
//SQG_PERFCOUNTER7_LO
//SQG_PERFCOUNTER7_HI
//SX_PERFCOUNTER0_LO
//SX_PERFCOUNTER0_HI
//SX_PERFCOUNTER1_LO
//SX_PERFCOUNTER1_HI
//SX_PERFCOUNTER2_LO
//SX_PERFCOUNTER2_HI
//SX_PERFCOUNTER3_LO
//SX_PERFCOUNTER3_HI
//GCEA_PERFCOUNTER2_LO
//GCEA_PERFCOUNTER2_HI
//GCEA_PERFCOUNTER_LO
//GCEA_PERFCOUNTER_HI
//GDS_PERFCOUNTER0_LO
//GDS_PERFCOUNTER0_HI
//GDS_PERFCOUNTER1_LO
//GDS_PERFCOUNTER1_HI
//GDS_PERFCOUNTER2_LO
//GDS_PERFCOUNTER2_HI
//GDS_PERFCOUNTER3_LO
//GDS_PERFCOUNTER3_HI
//TA_PERFCOUNTER0_LO
//TA_PERFCOUNTER0_HI
//TA_PERFCOUNTER1_LO
//TA_PERFCOUNTER1_HI
//TD_PERFCOUNTER0_LO
//TD_PERFCOUNTER0_HI
//TD_PERFCOUNTER1_LO
//TD_PERFCOUNTER1_HI
//TCP_PERFCOUNTER0_LO
//TCP_PERFCOUNTER0_HI
//TCP_PERFCOUNTER1_LO
//TCP_PERFCOUNTER1_HI
//TCP_PERFCOUNTER2_LO
//TCP_PERFCOUNTER2_HI
//TCP_PERFCOUNTER3_LO
//TCP_PERFCOUNTER3_HI
//TCP_PERFCOUNTER_FILTER
//TCP_PERFCOUNTER_FILTER2
//TCP_PERFCOUNTER_FILTER_EN
//GL2C_PERFCOUNTER0_LO
//GL2C_PERFCOUNTER0_HI
//GL2C_PERFCOUNTER1_LO
//GL2C_PERFCOUNTER1_HI
//GL2C_PERFCOUNTER2_LO
//GL2C_PERFCOUNTER2_HI
//GL2C_PERFCOUNTER3_LO
//GL2C_PERFCOUNTER3_HI
//GL2A_PERFCOUNTER0_LO
//GL2A_PERFCOUNTER0_HI
//GL2A_PERFCOUNTER1_LO
//GL2A_PERFCOUNTER1_HI
//GL2A_PERFCOUNTER2_LO
//GL2A_PERFCOUNTER2_HI
//GL2A_PERFCOUNTER3_LO
//GL2A_PERFCOUNTER3_HI
//GL1C_PERFCOUNTER0_LO
//GL1C_PERFCOUNTER0_HI
//GL1C_PERFCOUNTER1_LO
//GL1C_PERFCOUNTER1_HI
//GL1C_PERFCOUNTER2_LO
//GL1C_PERFCOUNTER2_HI
//GL1C_PERFCOUNTER3_LO
//GL1C_PERFCOUNTER3_HI
//CHC_PERFCOUNTER0_LO
//CHC_PERFCOUNTER0_HI
//CHC_PERFCOUNTER1_LO
//CHC_PERFCOUNTER1_HI
//CHC_PERFCOUNTER2_LO
//CHC_PERFCOUNTER2_HI
//CHC_PERFCOUNTER3_LO
//CHC_PERFCOUNTER3_HI
//CB_PERFCOUNTER0_LO
//CB_PERFCOUNTER0_HI
//CB_PERFCOUNTER1_LO
//CB_PERFCOUNTER1_HI
//CB_PERFCOUNTER2_LO
//CB_PERFCOUNTER2_HI
//CB_PERFCOUNTER3_LO
//CB_PERFCOUNTER3_HI
//DB_PERFCOUNTER0_LO
//DB_PERFCOUNTER0_HI
//DB_PERFCOUNTER1_LO
//DB_PERFCOUNTER1_HI
//DB_PERFCOUNTER2_LO
//DB_PERFCOUNTER2_HI
//DB_PERFCOUNTER3_LO
//DB_PERFCOUNTER3_HI
//RLC_PERFCOUNTER0_LO
//RLC_PERFCOUNTER0_HI
//RLC_PERFCOUNTER1_LO
//RLC_PERFCOUNTER1_HI
//RMI_PERFCOUNTER0_LO
//RMI_PERFCOUNTER0_HI
//RMI_PERFCOUNTER1_LO
//RMI_PERFCOUNTER1_HI
//RMI_PERFCOUNTER2_LO
//RMI_PERFCOUNTER2_HI
//RMI_PERFCOUNTER3_LO
//RMI_PERFCOUNTER3_HI
//GCR_PERFCOUNTER0_LO
//GCR_PERFCOUNTER0_HI
//GCR_PERFCOUNTER1_LO
//GCR_PERFCOUNTER1_HI
//PA_PH_PERFCOUNTER0_LO
//PA_PH_PERFCOUNTER0_HI
//PA_PH_PERFCOUNTER1_LO
//PA_PH_PERFCOUNTER1_HI
//PA_PH_PERFCOUNTER2_LO
//PA_PH_PERFCOUNTER2_HI
//PA_PH_PERFCOUNTER3_LO
//PA_PH_PERFCOUNTER3_HI
//PA_PH_PERFCOUNTER4_LO
//PA_PH_PERFCOUNTER4_HI
//PA_PH_PERFCOUNTER5_LO
//PA_PH_PERFCOUNTER5_HI
//PA_PH_PERFCOUNTER6_LO
//PA_PH_PERFCOUNTER6_HI
//PA_PH_PERFCOUNTER7_LO
//PA_PH_PERFCOUNTER7_HI
//UTCL1_PERFCOUNTER0_LO
//UTCL1_PERFCOUNTER0_HI
//UTCL1_PERFCOUNTER1_LO
//UTCL1_PERFCOUNTER1_HI
//UTCL1_PERFCOUNTER2_LO
//UTCL1_PERFCOUNTER2_HI
//UTCL1_PERFCOUNTER3_LO
//UTCL1_PERFCOUNTER3_HI
//GL1A_PERFCOUNTER0_LO
//GL1A_PERFCOUNTER0_HI
//GL1A_PERFCOUNTER1_LO
//GL1A_PERFCOUNTER1_HI
//GL1A_PERFCOUNTER2_LO
//GL1A_PERFCOUNTER2_HI
//GL1A_PERFCOUNTER3_LO
//GL1A_PERFCOUNTER3_HI
//GL1H_PERFCOUNTER0_LO
//GL1H_PERFCOUNTER0_HI
//GL1H_PERFCOUNTER1_LO
//GL1H_PERFCOUNTER1_HI
//GL1H_PERFCOUNTER2_LO
//GL1H_PERFCOUNTER2_HI
//GL1H_PERFCOUNTER3_LO
//GL1H_PERFCOUNTER3_HI
//CHA_PERFCOUNTER0_LO
//CHA_PERFCOUNTER0_HI
//CHA_PERFCOUNTER1_LO
//CHA_PERFCOUNTER1_HI
//CHA_PERFCOUNTER2_LO
//CHA_PERFCOUNTER2_HI
//CHA_PERFCOUNTER3_LO
//CHA_PERFCOUNTER3_HI


// addressBlock: gc_perfsdec
//CPG_PERFCOUNTER1_SELECT
//CPG_PERFCOUNTER0_SELECT1
//CPG_PERFCOUNTER0_SELECT
//CPC_PERFCOUNTER1_SELECT
//CPC_PERFCOUNTER0_SELECT1
//CPF_PERFCOUNTER1_SELECT
//CPF_PERFCOUNTER0_SELECT1
//CPF_PERFCOUNTER0_SELECT
//CP_PERFMON_CNTL
//CPC_PERFCOUNTER0_SELECT
//CPF_TC_PERF_COUNTER_WINDOW_SELECT
//CPG_TC_PERF_COUNTER_WINDOW_SELECT
//CPF_LATENCY_STATS_SELECT
//CPG_LATENCY_STATS_SELECT
//CPC_LATENCY_STATS_SELECT
//CPC_TC_PERF_COUNTER_WINDOW_SELECT
//CP_DRAW_OBJECT
//CP_DRAW_OBJECT_COUNTER
//CP_DRAW_WINDOW_MASK_HI
//CP_DRAW_WINDOW_HI
//CP_DRAW_WINDOW_LO
//CP_DRAW_WINDOW_CNTL
//GRBM_PERFCOUNTER0_SELECT
//GRBM_PERFCOUNTER1_SELECT
//GRBM_SE0_PERFCOUNTER_SELECT
//GRBM_SE1_PERFCOUNTER_SELECT
//GRBM_PERFCOUNTER0_SELECT_HI
//GRBM_PERFCOUNTER1_SELECT_HI
//GE1_PERFCOUNTER0_SELECT
//GE1_PERFCOUNTER0_SELECT1
//GE1_PERFCOUNTER1_SELECT
//GE1_PERFCOUNTER1_SELECT1
//GE1_PERFCOUNTER2_SELECT
//GE1_PERFCOUNTER2_SELECT1
//GE1_PERFCOUNTER3_SELECT
//GE1_PERFCOUNTER3_SELECT1
//GE2_DIST_PERFCOUNTER0_SELECT
//GE2_DIST_PERFCOUNTER0_SELECT1
//GE2_DIST_PERFCOUNTER1_SELECT
//GE2_DIST_PERFCOUNTER1_SELECT1
//GE2_DIST_PERFCOUNTER2_SELECT
//GE2_DIST_PERFCOUNTER2_SELECT1
//GE2_DIST_PERFCOUNTER3_SELECT
//GE2_DIST_PERFCOUNTER3_SELECT1
//GE2_SE_PERFCOUNTER0_SELECT
//GE2_SE_PERFCOUNTER0_SELECT1
//GE2_SE_PERFCOUNTER1_SELECT
//GE2_SE_PERFCOUNTER1_SELECT1
//GE2_SE_PERFCOUNTER2_SELECT
//GE2_SE_PERFCOUNTER2_SELECT1
//GE2_SE_PERFCOUNTER3_SELECT
//GE2_SE_PERFCOUNTER3_SELECT1
//PA_SU_PERFCOUNTER0_SELECT
//PA_SU_PERFCOUNTER0_SELECT1
//PA_SU_PERFCOUNTER1_SELECT
//PA_SU_PERFCOUNTER1_SELECT1
//PA_SU_PERFCOUNTER2_SELECT
//PA_SU_PERFCOUNTER2_SELECT1
//PA_SU_PERFCOUNTER3_SELECT
//PA_SU_PERFCOUNTER3_SELECT1
//PA_SC_PERFCOUNTER0_SELECT
//PA_SC_PERFCOUNTER0_SELECT1
//PA_SC_PERFCOUNTER1_SELECT
//PA_SC_PERFCOUNTER2_SELECT
//PA_SC_PERFCOUNTER3_SELECT
//PA_SC_PERFCOUNTER4_SELECT
//PA_SC_PERFCOUNTER5_SELECT
//PA_SC_PERFCOUNTER6_SELECT
//PA_SC_PERFCOUNTER7_SELECT
//SPI_PERFCOUNTER0_SELECT
//SPI_PERFCOUNTER1_SELECT
//SPI_PERFCOUNTER2_SELECT
//SPI_PERFCOUNTER3_SELECT
//SPI_PERFCOUNTER0_SELECT1
//SPI_PERFCOUNTER1_SELECT1
//SPI_PERFCOUNTER2_SELECT1
//SPI_PERFCOUNTER3_SELECT1
//SPI_PERFCOUNTER4_SELECT
//SPI_PERFCOUNTER5_SELECT
//SPI_PERFCOUNTER_BINS
//PC_PERFCOUNTER0_SELECT
//PC_PERFCOUNTER1_SELECT
//PC_PERFCOUNTER2_SELECT
//PC_PERFCOUNTER3_SELECT
//PC_PERFCOUNTER0_SELECT1
//PC_PERFCOUNTER1_SELECT1
//PC_PERFCOUNTER2_SELECT1
//PC_PERFCOUNTER3_SELECT1
//SQ_PERFCOUNTER0_SELECT
//SQ_PERFCOUNTER1_SELECT
//SQ_PERFCOUNTER2_SELECT
//SQ_PERFCOUNTER3_SELECT
//SQ_PERFCOUNTER4_SELECT
//SQ_PERFCOUNTER5_SELECT
//SQ_PERFCOUNTER6_SELECT
//SQ_PERFCOUNTER7_SELECT
//SQ_PERFCOUNTER8_SELECT
//SQ_PERFCOUNTER9_SELECT
//SQ_PERFCOUNTER10_SELECT
//SQ_PERFCOUNTER11_SELECT
//SQ_PERFCOUNTER12_SELECT
//SQ_PERFCOUNTER13_SELECT
//SQ_PERFCOUNTER14_SELECT
//SQ_PERFCOUNTER15_SELECT
//SQG_PERFCOUNTER0_SELECT
//SQG_PERFCOUNTER1_SELECT
//SQG_PERFCOUNTER2_SELECT
//SQG_PERFCOUNTER3_SELECT
//SQG_PERFCOUNTER4_SELECT
//SQG_PERFCOUNTER5_SELECT
//SQG_PERFCOUNTER6_SELECT
//SQG_PERFCOUNTER7_SELECT
//SQG_PERFCOUNTER_CTRL
//SQG_PERFCOUNTER_CTRL2
//SQG_PERF_SAMPLE_FINISH
//SQ_PERFCOUNTER_CTRL
//SQ_PERFCOUNTER_CTRL2
//SQ_THREAD_TRACE_BUF0_BASE
//SQ_THREAD_TRACE_BUF0_SIZE
//SQ_THREAD_TRACE_BUF1_BASE
//SQ_THREAD_TRACE_BUF1_SIZE
//SQ_THREAD_TRACE_CTRL
//SQ_THREAD_TRACE_MASK
//SQ_THREAD_TRACE_TOKEN_MASK
//SQ_THREAD_TRACE_WPTR
//SQ_THREAD_TRACE_STATUS
//SQ_THREAD_TRACE_STATUS2
//SQ_THREAD_TRACE_GFX_DRAW_CNTR
//SQ_THREAD_TRACE_GFX_MARKER_CNTR
//SQ_THREAD_TRACE_HP3D_DRAW_CNTR
//SQ_THREAD_TRACE_HP3D_MARKER_CNTR
//SQ_THREAD_TRACE_DROPPED_CNTR
//GCEA_PERFCOUNTER2_SELECT
//GCEA_PERFCOUNTER2_SELECT1
//GCEA_PERFCOUNTER2_MODE
//GCEA_PERFCOUNTER0_CFG
//GCEA_PERFCOUNTER1_CFG
//GCEA_PERFCOUNTER_RSLT_CNTL
//SX_PERFCOUNTER0_SELECT
//SX_PERFCOUNTER1_SELECT
//SX_PERFCOUNTER2_SELECT
//SX_PERFCOUNTER3_SELECT
//SX_PERFCOUNTER0_SELECT1
//SX_PERFCOUNTER1_SELECT1
//GDS_PERFCOUNTER0_SELECT
//GDS_PERFCOUNTER1_SELECT
//GDS_PERFCOUNTER2_SELECT
//GDS_PERFCOUNTER3_SELECT
//GDS_PERFCOUNTER0_SELECT1
//GDS_PERFCOUNTER1_SELECT1
//GDS_PERFCOUNTER2_SELECT1
//GDS_PERFCOUNTER3_SELECT1
//TA_PERFCOUNTER0_SELECT
//TA_PERFCOUNTER0_SELECT1
//TA_PERFCOUNTER1_SELECT
//TD_PERFCOUNTER0_SELECT
//TD_PERFCOUNTER0_SELECT1
//TD_PERFCOUNTER1_SELECT
//TCP_PERFCOUNTER0_SELECT
//TCP_PERFCOUNTER0_SELECT1
//TCP_PERFCOUNTER1_SELECT
//TCP_PERFCOUNTER1_SELECT1
//TCP_PERFCOUNTER2_SELECT
//TCP_PERFCOUNTER3_SELECT
//GL2C_PERFCOUNTER0_SELECT
//GL2C_PERFCOUNTER0_SELECT1
//GL2C_PERFCOUNTER1_SELECT
//GL2C_PERFCOUNTER1_SELECT1
//GL2C_PERFCOUNTER2_SELECT
//GL2C_PERFCOUNTER3_SELECT
//GL2A_PERFCOUNTER0_SELECT
//GL2A_PERFCOUNTER0_SELECT1
//GL2A_PERFCOUNTER1_SELECT
//GL2A_PERFCOUNTER1_SELECT1
//GL2A_PERFCOUNTER2_SELECT
//GL2A_PERFCOUNTER3_SELECT
//GL1C_PERFCOUNTER0_SELECT
//GL1C_PERFCOUNTER0_SELECT1
//GL1C_PERFCOUNTER1_SELECT
//GL1C_PERFCOUNTER2_SELECT
//GL1C_PERFCOUNTER3_SELECT
//CHC_PERFCOUNTER0_SELECT
//CHC_PERFCOUNTER0_SELECT1
//CHC_PERFCOUNTER1_SELECT
//CHC_PERFCOUNTER2_SELECT
//CHC_PERFCOUNTER3_SELECT
//CB_PERFCOUNTER_FILTER
//CB_PERFCOUNTER0_SELECT
//CB_PERFCOUNTER0_SELECT1
//CB_PERFCOUNTER1_SELECT
//CB_PERFCOUNTER2_SELECT
//CB_PERFCOUNTER3_SELECT
//DB_PERFCOUNTER0_SELECT
//DB_PERFCOUNTER0_SELECT1
//DB_PERFCOUNTER1_SELECT
//DB_PERFCOUNTER1_SELECT1
//DB_PERFCOUNTER2_SELECT
//DB_PERFCOUNTER3_SELECT
//RLC_SPM_PERFMON_CNTL
//RLC_SPM_PERFMON_RING_BASE_LO
//RLC_SPM_PERFMON_RING_BASE_HI
//RLC_SPM_PERFMON_RING_SIZE
//RLC_SPM_RING_WRPTR
//RLC_SPM_RING_RDPTR
//RLC_SPM_SEGMENT_THRESHOLD
//RLC_SPM_PERFMON_SEGMENT_SIZE
//RLC_SPM_GLOBAL_MUXSEL_ADDR
//RLC_SPM_GLOBAL_MUXSEL_DATA
//RLC_SPM_SE_MUXSEL_ADDR
//RLC_SPM_SE_MUXSEL_DATA
//RLC_SPM_ACCUM_DATARAM_ADDR
//RLC_SPM_ACCUM_DATARAM_DATA
//RLC_SPM_ACCUM_SWA_DATARAM_ADDR
//RLC_SPM_ACCUM_SWA_DATARAM_DATA
//RLC_SPM_ACCUM_CTRLRAM_ADDR
//RLC_SPM_ACCUM_CTRLRAM_DATA
//RLC_SPM_ACCUM_CTRLRAM_ADDR_OFFSET
//RLC_SPM_ACCUM_STATUS
//RLC_SPM_ACCUM_CTRL
//RLC_SPM_ACCUM_MODE
//RLC_SPM_ACCUM_THRESHOLD
//RLC_SPM_ACCUM_SAMPLES_REQUESTED
//RLC_SPM_ACCUM_DATARAM_WRCOUNT
//RLC_SPM_ACCUM_DATARAM_32BITCNTRS_REGIONS
//RLC_SPM_PAUSE
//RLC_SPM_STATUS
//RLC_SPM_GFXCLOCK_LOWCOUNT
//RLC_SPM_GFXCLOCK_HIGHCOUNT
//RLC_SPM_MODE
//RLC_SPM_RSPM_REQ_DATA_LO
//RLC_SPM_RSPM_REQ_DATA_HI
//RLC_SPM_RSPM_REQ_OP
//RLC_SPM_RSPM_RET_DATA
//RLC_SPM_RSPM_RET_OP
//RLC_SPM_SE_RSPM_REQ_DATA_LO
//RLC_SPM_SE_RSPM_REQ_DATA_HI
//RLC_SPM_SE_RSPM_REQ_OP
//RLC_SPM_SE_RSPM_RET_DATA
//RLC_SPM_SE_RSPM_RET_OP
//RLC_SPM_RSPM_CMD
//RLC_SPM_RSPM_CMD_ACK
//RLC_SPM_SPARE
//RLC_PERFMON_CNTL
//RLC_PERFCOUNTER0_SELECT
//RLC_PERFCOUNTER1_SELECT
//RMI_PERFCOUNTER0_SELECT
//RMI_PERFCOUNTER0_SELECT1
//RMI_PERFCOUNTER1_SELECT
//RMI_PERFCOUNTER2_SELECT
//RMI_PERFCOUNTER2_SELECT1
//RMI_PERFCOUNTER3_SELECT
//RMI_PERF_COUNTER_CNTL
//GCR_PERFCOUNTER0_SELECT
//GCR_PERFCOUNTER0_SELECT1
//GCR_PERFCOUNTER1_SELECT
//PA_PH_PERFCOUNTER0_SELECT
//PA_PH_PERFCOUNTER0_SELECT1
//PA_PH_PERFCOUNTER1_SELECT
//PA_PH_PERFCOUNTER2_SELECT
//PA_PH_PERFCOUNTER3_SELECT
//PA_PH_PERFCOUNTER4_SELECT
//PA_PH_PERFCOUNTER5_SELECT
//PA_PH_PERFCOUNTER6_SELECT
//PA_PH_PERFCOUNTER7_SELECT
//PA_PH_PERFCOUNTER1_SELECT1
//PA_PH_PERFCOUNTER2_SELECT1
//PA_PH_PERFCOUNTER3_SELECT1
//UTCL1_PERFCOUNTER0_SELECT
//UTCL1_PERFCOUNTER1_SELECT
//UTCL1_PERFCOUNTER2_SELECT
//UTCL1_PERFCOUNTER3_SELECT
//GL1A_PERFCOUNTER0_SELECT
//GL1A_PERFCOUNTER0_SELECT1
//GL1A_PERFCOUNTER1_SELECT
//GL1A_PERFCOUNTER2_SELECT
//GL1A_PERFCOUNTER3_SELECT
//GL1H_PERFCOUNTER0_SELECT
//GL1H_PERFCOUNTER0_SELECT1
//GL1H_PERFCOUNTER1_SELECT
//GL1H_PERFCOUNTER2_SELECT
//GL1H_PERFCOUNTER3_SELECT
//CHA_PERFCOUNTER0_SELECT
//CHA_PERFCOUNTER0_SELECT1
//CHA_PERFCOUNTER1_SELECT
//CHA_PERFCOUNTER2_SELECT
//CHA_PERFCOUNTER3_SELECT


// addressBlock: gc_grtavfs_grtavfs_dec
//GRTAVFS_RTAVFS_REG_ADDR
//GRTAVFS_RTAVFS_WR_DATA
//GRTAVFS_GENERAL_0
//GRTAVFS_RTAVFS_RD_DATA
//GRTAVFS_RTAVFS_REG_CTRL
//GRTAVFS_RTAVFS_REG_STATUS
//GRTAVFS_TARG_FREQ
//GRTAVFS_TARG_VOLT
//GRTAVFS_SOFT_RESET
//GRTAVFS_PSM_CNTL
//GRTAVFS_CLK_CNTL
//GFX_ICG_GRTAVFS_CTRL


// addressBlock: gc_grtavfsdec
//RTAVFS_RTAVFS_REG_ADDR
//RTAVFS_RTAVFS_WR_DATA


// addressBlock: gc_cphypdec
//CP_HYP_PFP_UCODE_ADDR
//CP_PFP_UCODE_ADDR
//CP_HYP_PFP_UCODE_DATA
//CP_PFP_UCODE_DATA
//CP_HYP_ME_UCODE_ADDR
//CP_ME_RAM_RADDR
//CP_ME_RAM_WADDR
//CP_HYP_ME_UCODE_DATA
//CP_ME_RAM_DATA
//CP_HYP_MEC1_UCODE_ADDR
//CP_MEC_ME1_UCODE_ADDR
//CP_HYP_MEC1_UCODE_DATA
//CP_MEC_ME1_UCODE_DATA
//CP_HYP_MEC2_UCODE_ADDR
//CP_MEC_ME2_UCODE_ADDR
//CP_HYP_MEC2_UCODE_DATA
//CP_MEC_ME2_UCODE_DATA
//CP_PFP_IC_BASE_LO
//CP_PFP_IC_BASE_HI
//CP_PFP_IC_BASE_CNTL
#define CP_PFP_IC_BASE_CNTL__VMID__SHIFT                                                                      0x0
#define CP_PFP_IC_BASE_CNTL__ADDRESS_CLAMP__SHIFT                                                             0x4
#define CP_PFP_IC_BASE_CNTL__EXE_DISABLE__SHIFT                                                               0x17
#define CP_PFP_IC_BASE_CNTL__CACHE_POLICY__SHIFT                                                              0x18
#define CP_PFP_IC_BASE_CNTL__VMID_MASK                                                                        0x0000000FL
#define CP_PFP_IC_BASE_CNTL__ADDRESS_CLAMP_MASK                                                               0x00000010L
#define CP_PFP_IC_BASE_CNTL__EXE_DISABLE_MASK                                                                 0x00800000L
#define CP_PFP_IC_BASE_CNTL__CACHE_POLICY_MASK                                                                0x03000000L
//CP_PFP_IC_OP_CNTL
#define CP_PFP_IC_OP_CNTL__INVALIDATE_CACHE__SHIFT                                                            0x0
#define CP_PFP_IC_OP_CNTL__INVALIDATE_CACHE_COMPLETE__SHIFT                                                   0x1
#define CP_PFP_IC_OP_CNTL__PRIME_ICACHE__SHIFT                                                                0x4
#define CP_PFP_IC_OP_CNTL__ICACHE_PRIMED__SHIFT                                                               0x5
#define CP_PFP_IC_OP_CNTL__INVALIDATE_CACHE_MASK                                                              0x00000001L
#define CP_PFP_IC_OP_CNTL__INVALIDATE_CACHE_COMPLETE_MASK                                                     0x00000002L
#define CP_PFP_IC_OP_CNTL__PRIME_ICACHE_MASK                                                                  0x00000010L
#define CP_PFP_IC_OP_CNTL__ICACHE_PRIMED_MASK                                                                 0x00000020L
//CP_ME_IC_BASE_LO
//CP_ME_IC_BASE_HI
//CP_ME_IC_BASE_CNTL
#define CP_ME_IC_BASE_CNTL__VMID__SHIFT                                                                       0x0
#define CP_ME_IC_BASE_CNTL__ADDRESS_CLAMP__SHIFT                                                              0x4
#define CP_ME_IC_BASE_CNTL__EXE_DISABLE__SHIFT                                                                0x17
#define CP_ME_IC_BASE_CNTL__CACHE_POLICY__SHIFT                                                               0x18
#define CP_ME_IC_BASE_CNTL__VMID_MASK                                                                         0x0000000FL
#define CP_ME_IC_BASE_CNTL__ADDRESS_CLAMP_MASK                                                                0x00000010L
#define CP_ME_IC_BASE_CNTL__EXE_DISABLE_MASK                                                                  0x00800000L
#define CP_ME_IC_BASE_CNTL__CACHE_POLICY_MASK                                                                 0x03000000L
//CP_ME_IC_OP_CNTL
#define CP_ME_IC_OP_CNTL__INVALIDATE_CACHE__SHIFT                                                             0x0
#define CP_ME_IC_OP_CNTL__INVALIDATE_CACHE_COMPLETE__SHIFT                                                    0x1
#define CP_ME_IC_OP_CNTL__PRIME_ICACHE__SHIFT                                                                 0x4
#define CP_ME_IC_OP_CNTL__ICACHE_PRIMED__SHIFT                                                                0x5
#define CP_ME_IC_OP_CNTL__INVALIDATE_CACHE_MASK                                                               0x00000001L
#define CP_ME_IC_OP_CNTL__INVALIDATE_CACHE_COMPLETE_MASK                                                      0x00000002L
#define CP_ME_IC_OP_CNTL__PRIME_ICACHE_MASK                                                                   0x00000010L
#define CP_ME_IC_OP_CNTL__ICACHE_PRIMED_MASK                                                                  0x00000020L
//CP_CPC_IC_BASE_LO
#define CP_CPC_IC_BASE_LO__IC_BASE_LO_MASK                                                                    0xFFFFF000L
//CP_CPC_IC_BASE_HI
#define CP_CPC_IC_BASE_HI__IC_BASE_HI_MASK                                                                    0x0000FFFFL
//CP_CPC_IC_BASE_CNTL
#define CP_CPC_IC_BASE_CNTL__VMID__SHIFT                                                                      0x0
#define CP_CPC_IC_BASE_CNTL__ADDRESS_CLAMP__SHIFT                                                             0x4
#define CP_CPC_IC_BASE_CNTL__EXE_DISABLE__SHIFT                                                               0x17
#define CP_CPC_IC_BASE_CNTL__CACHE_POLICY__SHIFT                                                              0x18
#define CP_CPC_IC_BASE_CNTL__VMID_MASK                                                                        0x0000000FL
#define CP_CPC_IC_BASE_CNTL__ADDRESS_CLAMP_MASK                                                               0x00000010L
#define CP_CPC_IC_BASE_CNTL__EXE_DISABLE_MASK                                                                 0x00800000L
#define CP_CPC_IC_BASE_CNTL__CACHE_POLICY_MASK                                                                0x03000000L
//CP_MES_IC_BASE_LO
//CP_MES_MIBASE_LO
//CP_MES_IC_BASE_HI
//CP_MES_MIBASE_HI
//CP_MES_IC_BASE_CNTL
//CP_MES_DC_BASE_LO
//CP_MES_MDBASE_LO
//CP_MES_DC_BASE_HI
//CP_MES_MDBASE_HI
//CP_MES_MIBOUND_LO
//CP_MES_MIBOUND_HI
//CP_MES_MDBOUND_LO
//CP_MES_MDBOUND_HI
//CP_GFX_RS64_DC_BASE0_LO
//CP_GFX_RS64_DC_BASE1_LO
//CP_GFX_RS64_DC_BASE0_HI
//CP_GFX_RS64_DC_BASE1_HI
//CP_GFX_RS64_MIBOUND_LO
//CP_GFX_RS64_MIBOUND_HI
//CP_MEC_DC_BASE_LO
//CP_MEC_MDBASE_LO
//CP_MEC_DC_BASE_HI
//CP_MEC_MDBASE_HI
//CP_MEC_MIBOUND_LO
//CP_MEC_MIBOUND_HI
//CP_MEC_MDBOUND_LO
//CP_MEC_MDBOUND_HI


// addressBlock: gc_rlcdec
//RLC_CNTL
#define RLC_CNTL__RLC_ENABLE_F32__SHIFT                                                                       0x0
#define RLC_CNTL__RLC_ENABLE_F32_MASK                                                                         0x00000001L
//RLC_F32_UCODE_VERSION
//RLC_STAT
//RLC_REFCLOCK_TIMESTAMP_LSB
//RLC_REFCLOCK_TIMESTAMP_MSB
//RLC_GPM_TIMER_INT_0
//RLC_GPM_TIMER_INT_1
//RLC_GPM_TIMER_INT_2
//RLC_GPM_TIMER_INT_3
//RLC_GPM_TIMER_INT_4
//RLC_GPM_TIMER_CTRL
//RLC_GPM_TIMER_STAT
//RLC_GPM_LEGACY_INT_STAT
//RLC_GPM_LEGACY_INT_CLEAR
//RLC_INT_STAT
//RLC_MGCG_CTRL
//RLC_JUMP_TABLE_RESTORE
//RLC_PG_DELAY_2
#define RLC_PG_DELAY_2__SERDES_CMD_DELAY__SHIFT                                                               0x8
#define RLC_PG_DELAY_2__SERDES_CMD_DELAY_MASK                                                                 0x0000FF00L
//RLC_GPU_CLOCK_COUNT_LSB
//RLC_GPU_CLOCK_COUNT_MSB
//RLC_CAPTURE_GPU_CLOCK_COUNT
//RLC_UCODE_CNTL
//RLC_GPM_THREAD_RESET
//RLC_GPM_CP_DMA_COMPLETE_T0
//RLC_GPM_CP_DMA_COMPLETE_T1
//RLC_GPM_THREAD_INVALIDATE_CACHE
//RLC_CLK_COUNT_GFXCLK_LSB
//RLC_CLK_COUNT_GFXCLK_MSB
//RLC_CLK_COUNT_REFCLK_LSB
//RLC_CLK_COUNT_REFCLK_MSB
//RLC_CLK_COUNT_CTRL
//RLC_CLK_COUNT_STAT
//RLC_RLCG_DOORBELL_CNTL
//RLC_RLCG_DOORBELL_STAT
//RLC_RLCG_DOORBELL_0_DATA_LO
//RLC_RLCG_DOORBELL_0_DATA_HI
//RLC_RLCG_DOORBELL_1_DATA_LO
//RLC_RLCG_DOORBELL_1_DATA_HI
//RLC_RLCG_DOORBELL_2_DATA_LO
//RLC_RLCG_DOORBELL_2_DATA_HI
//RLC_RLCG_DOORBELL_3_DATA_LO
//RLC_RLCG_DOORBELL_3_DATA_HI
//RLC_GPU_CLOCK_32_RES_SEL
//RLC_GPU_CLOCK_32
//RLC_PG_CNTL
#define RLC_PG_CNTL__GFX_POWER_GATING_ENABLE__SHIFT                                                           0x0
#define RLC_PG_CNTL__GFX_PIPELINE_PG_ENABLE__SHIFT                                                            0x4
#define RLC_PG_CNTL__CP_PG_DISABLE__SHIFT                                                                     0xf
#define RLC_PG_CNTL__SMU_CLK_SLOWDOWN_ON_PU_ENABLE__SHIFT                                                     0x11
#define RLC_PG_CNTL__SMU_CLK_SLOWDOWN_ON_PD_ENABLE__SHIFT                                                     0x12
#define RLC_PG_CNTL__GFX_POWER_GATING_ENABLE_MASK                                                             0x00000001L
#define RLC_PG_CNTL__GFX_PIPELINE_PG_ENABLE_MASK                                                              0x00000010L
#define RLC_PG_CNTL__CP_PG_DISABLE_MASK                                                                       0x00008000L
#define RLC_PG_CNTL__SMU_CLK_SLOWDOWN_ON_PU_ENABLE_MASK                                                       0x00020000L
#define RLC_PG_CNTL__SMU_CLK_SLOWDOWN_ON_PD_ENABLE_MASK                                                       0x00040000L
#define RLC_PG_CNTL__SMU_HANDSHAKE_DISABLE_MASK                                                               0x00800000L
//RLC_GPM_THREAD_PRIORITY
//RLC_GPM_THREAD_ENABLE
#define RLC_GPM_THREAD_ENABLE__THREAD0_ENABLE__SHIFT                                                          0x0
#define RLC_GPM_THREAD_ENABLE__THREAD1_ENABLE__SHIFT                                                          0x1
#define RLC_GPM_THREAD_ENABLE__THREAD0_ENABLE_MASK                                                            0x00000001L
#define RLC_GPM_THREAD_ENABLE__THREAD1_ENABLE_MASK                                                            0x00000002L
//RLC_RLCG_DOORBELL_RANGE
//RLC_CGTT_MGCG_OVERRIDE
#define RLC_CGTT_MGCG_OVERRIDE__RLC_REPEATER_FGCG_OVERRIDE_MASK                                               0x00000001L
#define RLC_CGTT_MGCG_OVERRIDE__RLC_CGTT_SCLK_OVERRIDE_MASK                                                   0x00000002L
#define RLC_CGTT_MGCG_OVERRIDE__GFXIP_MGCG_OVERRIDE_MASK                                                      0x00000004L
#define RLC_CGTT_MGCG_OVERRIDE__GFXIP_CGCG_OVERRIDE_MASK                                                      0x00000008L
#define RLC_CGTT_MGCG_OVERRIDE__GFXIP_CGLS_OVERRIDE_MASK                                                      0x00000010L
#define RLC_CGTT_MGCG_OVERRIDE__GRBM_CGTT_SCLK_OVERRIDE_MASK                                                  0x00000020L
#define RLC_CGTT_MGCG_OVERRIDE__GFXIP_MGLS_OVERRIDE_MASK                                                      0x00000040L
#define RLC_CGTT_MGCG_OVERRIDE__GFXIP_GFX3D_CG_OVERRIDE_MASK                                                  0x00000080L
#define RLC_CGTT_MGCG_OVERRIDE__GFXIP_FGCG_OVERRIDE_MASK                                                      0x00000100L
#define RLC_CGTT_MGCG_OVERRIDE__GFXIP_REPEATER_FGCG_OVERRIDE_MASK                                             0x00000200L
#define RLC_CGTT_MGCG_OVERRIDE__PERFMON_CLOCK_STATE_MASK                                                      0x00000400L
//RLC_CGCG_CGLS_CTRL
#define RLC_CGCG_CGLS_CTRL__CGLS_REP_COMPANSAT_DELAY__SHIFT                                                   0x2
#define RLC_CGCG_CGLS_CTRL__CGCG_GFX_IDLE_THRESHOLD__SHIFT                                                    0x8
#define RLC_CGCG_CGLS_CTRL__CGCG_EN_MASK                                                                      0x00000001L
#define RLC_CGCG_CGLS_CTRL__CGLS_EN_MASK                                                                      0x00000002L
#define RLC_CGCG_CGLS_CTRL__CGLS_REP_COMPANSAT_DELAY_MASK                                                     0x000000FCL
#define RLC_CGCG_CGLS_CTRL__CGCG_GFX_IDLE_THRESHOLD_MASK                                                      0x07FFFF00L
//RLC_CGCG_RAMP_CTRL
//RLC_DYN_PG_STATUS
//RLC_DYN_PG_REQUEST
//RLC_PG_DELAY
#define RLC_PG_DELAY__POWER_UP_DELAY__SHIFT                                                                   0x0
#define RLC_PG_DELAY__POWER_DOWN_DELAY__SHIFT                                                                 0x8
#define RLC_PG_DELAY__CMD_PROPAGATE_DELAY__SHIFT                                                              0x10
#define RLC_PG_DELAY__MEM_SLEEP_DELAY__SHIFT                                                                  0x18
#define RLC_PG_DELAY__POWER_UP_DELAY_MASK                                                                     0x000000FFL
#define RLC_PG_DELAY__POWER_DOWN_DELAY_MASK                                                                   0x0000FF00L
#define RLC_PG_DELAY__CMD_PROPAGATE_DELAY_MASK                                                                0x00FF0000L
#define RLC_PG_DELAY__MEM_SLEEP_DELAY_MASK                                                                    0xFF000000L
//RLC_WGP_STATUS
//RLC_PG_ALWAYS_ON_WGP_MASK
#define RLC_PG_ALWAYS_ON_WGP_MASK__AON_WGP_MASK_MASK                                                          0xFFFFFFFFL
//RLC_MAX_PG_WGP
//RLC_AUTO_PG_CTRL
#define RLC_AUTO_PG_CTRL__GRBM_REG_SAVE_GFX_IDLE_THRESHOLD__SHIFT                                             0x3
#define RLC_AUTO_PG_CTRL__GRBM_REG_SAVE_GFX_IDLE_THRESHOLD_MASK                                               0x0007FFF8L
//RLC_SERDES_RD_INDEX
//RLC_SERDES_RD_DATA_0
//RLC_SERDES_RD_DATA_1
//RLC_SERDES_RD_DATA_2
//RLC_SERDES_RD_DATA_3
//RLC_SERDES_MASK
//RLC_SERDES_CTRL
//RLC_SERDES_DATA
//RLC_SERDES_BUSY
//RLC_GPM_GENERAL_0
//RLC_GPM_GENERAL_1
//RLC_GPM_GENERAL_2
//RLC_GPM_GENERAL_3
//RLC_GPM_GENERAL_4
//RLC_GPM_GENERAL_5
//RLC_GPM_GENERAL_6
//RLC_GPM_GENERAL_7
//RLC_STATIC_PG_STATUS
//RLC_GPM_GENERAL_16
//RLC_PG_DELAY_3
#define RLC_PG_DELAY_3__CGCG_ACTIVE_BEFORE_CGPG__SHIFT                                                        0x0
#define RLC_PG_DELAY_3__CGCG_ACTIVE_BEFORE_CGPG_MASK                                                          0x000000FFL
//RLC_GPR_REG1
//RLC_GPR_REG2
//RLC_GPM_INT_DISABLE_TH0
//RLC_GPM_LEGACY_INT_DISABLE
//RLC_GPM_INT_FORCE_TH0
//RLC_SRM_CNTL
#define RLC_SRM_CNTL__SRM_ENABLE__SHIFT                                                                       0x0
#define RLC_SRM_CNTL__AUTO_INCR_ADDR__SHIFT                                                                   0x1
#define RLC_SRM_CNTL__SRM_ENABLE_MASK                                                                         0x00000001L
#define RLC_SRM_CNTL__AUTO_INCR_ADDR_MASK                                                                     0x00000002L
//RLC_SRM_GPM_COMMAND_STATUS
//RLC_SRM_INDEX_CNTL_ADDR_0
//RLC_SRM_INDEX_CNTL_ADDR_1
//RLC_SRM_INDEX_CNTL_ADDR_2
//RLC_SRM_INDEX_CNTL_ADDR_3
//RLC_SRM_INDEX_CNTL_ADDR_4
//RLC_SRM_INDEX_CNTL_ADDR_5
//RLC_SRM_INDEX_CNTL_ADDR_6
//RLC_SRM_INDEX_CNTL_ADDR_7
//RLC_SRM_INDEX_CNTL_DATA_0
//RLC_SRM_INDEX_CNTL_DATA_1
//RLC_SRM_INDEX_CNTL_DATA_2
//RLC_SRM_INDEX_CNTL_DATA_3
//RLC_SRM_INDEX_CNTL_DATA_4
//RLC_SRM_INDEX_CNTL_DATA_5
//RLC_SRM_INDEX_CNTL_DATA_6
//RLC_SRM_INDEX_CNTL_DATA_7
//RLC_SRM_STAT
//RLC_GPM_GENERAL_8
//RLC_GPM_GENERAL_9
//RLC_GPM_GENERAL_10
//RLC_GPM_GENERAL_11
//RLC_GPM_GENERAL_12
//RLC_GPM_UTCL1_CNTL_0
//RLC_GPM_UTCL1_CNTL_1
//RLC_SPM_UTCL1_CNTL
//RLC_UTCL1_STATUS_2
//RLC_SPM_UTCL1_ERROR_1
//RLC_SPM_UTCL1_ERROR_2
//RLC_GPM_UTCL1_TH0_ERROR_1
//RLC_GPM_UTCL1_TH0_ERROR_2
//RLC_GPM_UTCL1_TH1_ERROR_1
//RLC_GPM_UTCL1_TH1_ERROR_2
//RLC_CGCG_CGLS_CTRL_3D
#define RLC_CGCG_CGLS_CTRL_3D__CGLS_REP_COMPANSAT_DELAY__SHIFT                                                0x2
#define RLC_CGCG_CGLS_CTRL_3D__CGCG_GFX_IDLE_THRESHOLD__SHIFT                                                 0x8
#define RLC_CGCG_CGLS_CTRL_3D__CGCG_EN_MASK                                                                   0x00000001L
#define RLC_CGCG_CGLS_CTRL_3D__CGLS_EN_MASK                                                                   0x00000002L
#define RLC_CGCG_CGLS_CTRL_3D__CGLS_REP_COMPANSAT_DELAY_MASK                                                  0x000000FCL
#define RLC_CGCG_CGLS_CTRL_3D__CGCG_GFX_IDLE_THRESHOLD_MASK                                                   0x07FFFF00L
//RLC_CGCG_RAMP_CTRL_3D
//RLC_SEMAPHORE_0
//RLC_SEMAPHORE_1
//RLC_SEMAPHORE_2
//RLC_SEMAPHORE_3
//RLC_PACE_INT_STAT
//RLC_UTCL1_STATUS
//RLC_R2I_CNTL_0
//RLC_R2I_CNTL_1
//RLC_R2I_CNTL_2
//RLC_R2I_CNTL_3
//RLC_GPM_INT_STAT_TH0
//RLC_GPM_GENERAL_13
//RLC_GPM_GENERAL_14
//RLC_GPM_GENERAL_15
//RLC_CAPTURE_GPU_CLOCK_COUNT_1
//RLC_GPU_CLOCK_COUNT_LSB_2
//RLC_GPU_CLOCK_COUNT_MSB_2
//RLC_PACE_INT_DISABLE
//RLC_CAPTURE_GPU_CLOCK_COUNT_2
//RLC_GPU_CLOCK_COUNT_LSB_1
//RLC_GPU_CLOCK_COUNT_MSB_1
//RLC_RLCV_SPARE_INT
//RLC_PACE_TIMER_INT_0
//RLC_PACE_TIMER_INT_1
//RLC_PACE_TIMER_CTRL
//RLC_SMU_CLK_REQ
//RLC_CP_STAT_INVAL_STAT
//RLC_CP_STAT_INVAL_CTRL
//RLC_SPARE
//RLC_SPP_CTRL
//RLC_SPP_SHADER_PROFILE_EN
//RLC_SPP_SSF_CAPTURE_EN
//RLC_SPP_SSF_THRESHOLD_0
//RLC_SPP_SSF_THRESHOLD_1
//RLC_SPP_SSF_THRESHOLD_2
//RLC_SPP_INFLIGHT_RD_ADDR
//RLC_SPP_INFLIGHT_RD_DATA
//RLC_SPP_PROF_INFO_1
//RLC_SPP_PROF_INFO_2
//RLC_SPP_GLOBAL_SH_ID
//RLC_SPP_GLOBAL_SH_ID_VALID
//RLC_SPP_STATUS
//RLC_SPP_PVT_STAT_0
//RLC_SPP_PVT_STAT_1
//RLC_SPP_PVT_STAT_2
//RLC_SPP_PVT_STAT_3
//RLC_SPP_PVT_LEVEL_MAX
//RLC_SPP_STALL_STATE_UPDATE
//RLC_SPP_PBB_INFO
//RLC_SPP_RESET
//RLC_RLCP_DOORBELL_RANGE
//RLC_RLCP_DOORBELL_CNTL
//RLC_RLCP_DOORBELL_STAT
//RLC_RLCP_DOORBELL_0_DATA_LO
//RLC_RLCP_DOORBELL_0_DATA_HI
//RLC_RLCP_DOORBELL_1_DATA_LO
//RLC_RLCP_DOORBELL_1_DATA_HI
//RLC_RLCP_DOORBELL_2_DATA_LO
//RLC_RLCP_DOORBELL_2_DATA_HI
//RLC_RLCP_DOORBELL_3_DATA_LO
//RLC_RLCP_DOORBELL_3_DATA_HI
//RLC_CAC_MASK_CNTL
//RLC_POWER_RESIDENCY_CNTR_CTRL
//RLC_CLK_RESIDENCY_CNTR_CTRL
//RLC_DS_RESIDENCY_CNTR_CTRL
//RLC_ULV_RESIDENCY_CNTR_CTRL
//RLC_PCC_RESIDENCY_CNTR_CTRL
//RLC_GENERAL_RESIDENCY_CNTR_CTRL
//RLC_POWER_RESIDENCY_EVENT_CNTR
//RLC_CLK_RESIDENCY_EVENT_CNTR
//RLC_DS_RESIDENCY_EVENT_CNTR
//RLC_ULV_RESIDENCY_EVENT_CNTR
//RLC_PCC_RESIDENCY_EVENT_CNTR
//RLC_GENERAL_RESIDENCY_EVENT_CNTR
//RLC_POWER_RESIDENCY_REF_CNTR
//RLC_CLK_RESIDENCY_REF_CNTR
//RLC_DS_RESIDENCY_REF_CNTR
//RLC_ULV_RESIDENCY_REF_CNTR
//RLC_PCC_RESIDENCY_REF_CNTR
//RLC_GENERAL_RESIDENCY_REF_CNTR
//RLC_GFX_IH_CLIENT_CTRL
//RLC_GFX_IH_ARBITER_STAT
//RLC_GFX_IH_CLIENT_SE_STAT_L
//RLC_GFX_IH_CLIENT_SE_STAT_H
//RLC_GFX_IH_CLIENT_SDMA_STAT
//RLC_GFX_IH_CLIENT_OTHER_STAT
//RLC_SPM_GLOBAL_DELAY_IND_ADDR
//RLC_SPM_GLOBAL_DELAY_IND_DATA
//RLC_SPM_SE_DELAY_IND_ADDR
//RLC_SPM_SE_DELAY_IND_DATA
//RLC_LX6_CNTL
#define RLC_LX6_CNTL__BRESET__SHIFT                                                                           0x0
#define RLC_LX6_CNTL__PDEBUG_ENABLE__SHIFT                                                                    0x2
#define RLC_LX6_CNTL__BRESET_MASK                                                                             0x00000001L
#define RLC_LX6_CNTL__PDEBUG_ENABLE_MASK                                                                      0x00000004L
//RLC_XT_CORE_STATUS
//RLC_XT_CORE_INTERRUPT
//RLC_XT_CORE_FAULT_INFO
//RLC_XT_CORE_ALT_RESET_VEC
//RLC_XT_CORE_RESERVED
//RLC_XT_INT_VEC_FORCE
//RLC_XT_INT_VEC_CLEAR
//RLC_XT_INT_VEC_MUX_SEL
//RLC_XT_INT_VEC_MUX_INT_SEL
//RLC_GPU_CLOCK_COUNT_SPM_LSB
//RLC_GPU_CLOCK_COUNT_SPM_MSB
//RLC_SPM_THREAD_TRACE_CTRL
//RLC_SPP_CAM_ADDR
//RLC_SPP_CAM_DATA
//RLC_SPP_CAM_EXT_ADDR
//RLC_SPP_CAM_EXT_DATA
//RLC_CPAXI_DOORBELL_MON_CTRL
//RLC_CPAXI_DOORBELL_MON_STAT
//RLC_CPAXI_DOORBELL_MON_DATA_LSB
//RLC_CPAXI_DOORBELL_MON_DATA_MSB
//RLC_XT_DOORBELL_RANGE
//RLC_XT_DOORBELL_CNTL
//RLC_XT_DOORBELL_STAT
//RLC_XT_DOORBELL_0_DATA_LO
//RLC_XT_DOORBELL_0_DATA_HI
//RLC_XT_DOORBELL_1_DATA_LO
//RLC_XT_DOORBELL_1_DATA_HI
//RLC_XT_DOORBELL_2_DATA_LO
//RLC_XT_DOORBELL_2_DATA_HI
//RLC_XT_DOORBELL_3_DATA_LO
//RLC_XT_DOORBELL_3_DATA_HI
//RLC_MEM_SLP_CNTL
#define RLC_MEM_SLP_CNTL__RLC_MEM_LS_EN__SHIFT                                                                0x0
#define RLC_MEM_SLP_CNTL__RLC_MEM_LS_EN_MASK                                                                  0x00000001L
//SMU_RLC_RESPONSE
//RLC_RLCV_SAFE_MODE
//RLC_SMU_SAFE_MODE
//RLC_RLCV_COMMAND
//RLC_SMU_MESSAGE
//RLC_SMU_MESSAGE_1
//RLC_SMU_MESSAGE_2
//RLC_SRM_GPM_COMMAND
//RLC_SRM_GPM_ABORT
//RLC_SMU_COMMAND
//RLC_SMU_ARGUMENT_1
//RLC_SMU_ARGUMENT_2
//RLC_SMU_ARGUMENT_3
//RLC_SMU_ARGUMENT_4
//RLC_SMU_ARGUMENT_5
//RLC_IMU_BOOTLOAD_ADDR_HI
//RLC_IMU_BOOTLOAD_ADDR_LO
//RLC_IMU_BOOTLOAD_SIZE
//RLC_IMU_MISC
//RLC_IMU_RESET_VECTOR


// addressBlock: gc_rlcsdec
//RLC_GPM_STAT
#define RLC_GPM_STAT__GFX_POWER_STATUS_MASK                                                                   0x00000002L
#define RLC_GPM_STAT__GFX_CLOCK_STATUS_MASK                                                                   0x00000004L


// addressBlock: gc_pfvfdec_rlc
//RLC_SAFE_MODE
#define RLC_SAFE_MODE__CMD__SHIFT                                                                             0x0
#define RLC_SAFE_MODE__MESSAGE__SHIFT                                                                         0x1
#define RLC_SAFE_MODE__CMD_MASK                                                                               0x00000001L
#define RLC_SAFE_MODE__MESSAGE_MASK                                                                           0x0000001EL
//RLC_SPM_SAMPLE_CNT
//RLC_SPM_MC_CNTL
#define RLC_SPM_MC_CNTL__RLC_SPM_VMID__SHIFT                                                                  0x0
#define RLC_SPM_MC_CNTL__RLC_SPM_VMID_MASK                                                                    0x0000000FL
//RLC_SPM_INT_CNTL
//RLC_SPM_INT_STATUS
//RLC_SPM_INT_INFO_1
//RLC_SPM_INT_INFO_2
//RLC_CSIB_ADDR_LO
//RLC_CSIB_ADDR_HI
//RLC_CSIB_LENGTH
//RLC_CP_SCHEDULERS
#define RLC_CP_SCHEDULERS__scheduler0_MASK                                                                    0x000000FFL
//RLC_CP_EOF_INT
//RLC_CP_EOF_INT_CNT
//RLC_SPARE_INT_0
//RLC_SPARE_INT_1
//RLC_SPARE_INT_2
//RLC_PACE_SPARE_INT
//RLC_PACE_SPARE_INT_1
//RLC_RLCV_SPARE_INT_1


// addressBlock: gc_pwrdec
//CGTS_TCC_DISABLE
#define CGTS_TCC_DISABLE__HI_TCC_DISABLE__SHIFT                                                               0x8
#define CGTS_TCC_DISABLE__TCC_DISABLE__SHIFT                                                                  0x10
#define CGTS_TCC_DISABLE__HI_TCC_DISABLE_MASK                                                                 0x0000FF00L
#define CGTS_TCC_DISABLE__TCC_DISABLE_MASK                                                                    0xFFFF0000L
//GFX_ICG_SPI_RA0_CLK_CTRL
//GFX_ICG_SPI_RA1_CLK_CTRL
//GFX_ICG_SPI_CS_CTRL
//GFX_ICG_SPI_PS_CTRL
//GFX_ICG_SPIS_CTRL
//GFX_ICG_SPI_CTRL
//GFX_ICG_PC_CLK_CTRL
//GFX_ICG_BCI_CTRL
//CGTT_VGT_CLK_CTRL
//CGTT_IA_CLK_CTRL
//CGTT_WD_CLK_CTRL
//CGTT_GS_NGG_CLK_CTRL
//CGTT_PA_CLK_CTRL
//CGTT_SC_CLK_CTRL0
//CGTT_SC_CLK_CTRL1
//CGTT_SC_CLK_CTRL2
//CGTT_SQ_CLK_CTRL
//CGTT_SQG_CLK_CTRL
//SQ_ALU_CLK_CTRL
//SQ_TEX_CLK_CTRL
//SQ_LDS_CLK_CTRL
//SQ_CLK_CTRL
//ICG_SQ_CLK_CTRL
//ICG_SP_CLK_CTRL
//GFX_ICG_SX_CLK_CTRL0
//GFX_ICG_SX_CLK_CTRL1
//GFX_ICG_SX_CLK_CTRL2
//GFX_ICG_SX_CLK_CTRL3
//GFX_ICG_SX_CLK_CTRL4
//TA_CGTT_CTRL
//GFX_ICG_TA_CTRL
//GFX_ICG_TD_CTRL
//GFX_ICG_GDS_CTRL
//DB_CGTT_CLK_CTRL_0
//GFX_ICG_CB_CTRL
//GFX_ICG_GL2A_CTRL
//CGTT_CP_CLK_CTRL
//CGTT_CPF_CLK_CTRL
//CGTT_CPC_CLK_CTRL
//CGTT_RLC_CLK_CTRL
//CGTT_SC_CLK_CTRL3
//CGTT_SC_CLK_CTRL4
//GFX_ICG_RMI_CTRL
//GFX_ICG_GCR_CTRL
//GCEA_ICG_CTRL
//GFX_ICG_SE_CAC_CLK_CTRL
//GFX_ICG_GC_CAC_CLK_CTRL
//GFX_ICG_GRBM_CTRL
//GL1I_GL1R_MGCG_OVERRIDE
//GL1H_ICG_CTRL
//CHI_CHR_MGCG_OVERRIDE
//ICG_GL1C_CLK_CTRL
//ICG_GL1A_CTRL
//ICG_CHA_CTRL
//CGTT_PH_CLK_CTRL0
//CGTT_PH_CLK_CTRL1
//CGTT_PH_CLK_CTRL2
//CGTT_PH_CLK_CTRL3
//GFX_ICG_GL2C_CTRL
//GFX_ICG_GL2C_CTRL1
//GFX_ICG_TCP_CTRL
//ICG_LDS_CLK_CTRL
//GFX_ICG_UTCL1_CTRL
//ICG_CHC_CLK_CTRL


// addressBlock: gc_hypdec
//GFX_PIPE_PRIORITY
//GRBM_GFX_INDEX_SR_SELECT
//GRBM_GFX_INDEX_SR_DATA
//GRBM_GFX_CNTL_SR_SELECT
//GRBM_GFX_CNTL_SR_DATA
//GC_IH_COOKIE_0_PTR
//GRBM_SE_REMAP_CNTL
//GRBM_SA_REMAP_CNTL
//GRBMH_WGP_REMAP_CNTL
//GRBMH_RB_REMAP_CNTL
//RLC_SDMA0_STATUS
//RLC_SDMA1_STATUS
//RLC_SDMA2_STATUS
//RLC_SDMA3_STATUS
//RLC_SDMA0_BUSY_STATUS
//RLC_SDMA1_BUSY_STATUS
//RLC_SDMA2_BUSY_STATUS
//RLC_SDMA3_BUSY_STATUS
//RLC_HYP_SEMAPHORE_0
//RLC_HYP_SEMAPHORE_1
//RLC_BUSY_CLK_CNTL
//RLC_CLK_CNTL
#define RLC_CLK_CNTL__RLC_SRAM_CLK_GATER_OVERRIDE_MASK                                                        0x00000100L
//RLC_PACE_TIMER_STAT
//RLC_PACE_INT_FORCE
//RLC_PACE_INT_CLEAR
//RLC_IH_COOKIE
//RLC_IH_COOKIE_CNTL
//RLC_HYP_RLCG_UCODE_CHKSUM
//RLC_HYP_RLCP_UCODE_CHKSUM
//RLC_HYP_SEMAPHORE_2
//RLC_HYP_SEMAPHORE_3
//RLC_GPM_UCODE_ADDR
//RLC_GPM_UCODE_DATA
//RLC_GPM_IRAM_ADDR
//RLC_GPM_IRAM_DATA
//RLC_RLCP_IRAM_ADDR
//RLC_RLCP_IRAM_DATA
//RLC_RLCV_IRAM_ADDR
//RLC_RLCV_IRAM_DATA
//RLC_LX6_DRAM_ADDR
//RLC_LX6_DRAM_DATA
//RLC_LX6_IRAM_ADDR
//RLC_LX6_IRAM_DATA
//RLC_PACE_UCODE_ADDR
//RLC_PACE_UCODE_DATA
//RLC_GPM_SCRATCH_ADDR
//RLC_GPM_SCRATCH_DATA
//RLC_SRM_DRAM_ADDR
//RLC_SRM_DRAM_DATA
//RLC_SRM_ARAM_ADDR
//RLC_SRM_ARAM_DATA
//RLC_PACE_SCRATCH_ADDR
//RLC_PACE_SCRATCH_DATA
//RLC_GTS_OFFSET_LSB
//RLC_GTS_OFFSET_MSB
//GL2_PIPE_STEER_0
//GL2_PIPE_STEER_1
//GL1_PIPE_STEER
//CH_PIPE_STEER
//GC_USER_SHADER_ARRAY_CONFIG
#define GC_USER_SHADER_ARRAY_CONFIG__INACTIVE_WGPS__SHIFT                                                     0x10
#define GC_USER_SHADER_ARRAY_CONFIG__INACTIVE_WGPS_MASK                                                       0xFFFF0000L
//GC_USER_PRIM_CONFIG
//GC_USER_SA_UNIT_DISABLE
#define GC_USER_SA_UNIT_DISABLE__SA_DISABLE__SHIFT                                                            0x8
#define GC_USER_SA_UNIT_DISABLE__SA_DISABLE_MASK                                                              0x00FFFF00L
//GC_USER_RB_REDUNDANCY
//GC_USER_RB_BACKEND_DISABLE
#define GC_USER_RB_BACKEND_DISABLE__BACKEND_DISABLE__SHIFT                                                    0x4
#define GC_USER_RB_BACKEND_DISABLE__BACKEND_DISABLE_MASK                                                      0xFFFFFFF0L
//GC_USER_RMI_REDUNDANCY
//CGTS_USER_TCC_DISABLE
//GC_USER_SHADER_RATE_CONFIG


// addressBlock: gc_pspdec
//CP_MES_DM_INDEX_ADDR
//CP_MES_DM_INDEX_DATA
//CP_MEC_DM_INDEX_ADDR
//CP_MEC_DM_INDEX_DATA
//CP_GFX_RS64_DM_INDEX_ADDR
//CP_GFX_RS64_DM_INDEX_DATA
//CPG_PSP_DEBUG
#define CPG_PSP_DEBUG__GPA_OVERRIDE_MASK                                                                      0x00000008L
//CPC_PSP_DEBUG
#define CPC_PSP_DEBUG__GPA_OVERRIDE_MASK                                                                      0x00000008L
//GRBM_SEC_CNTL
//GRBM_CAM_INDEX
//GRBM_HYP_CAM_INDEX
//GRBM_CAM_DATA
#define GRBM_CAM_DATA__CAM_ADDR__SHIFT                                                                        0x0
#define GRBM_CAM_DATA__CAM_REMAPADDR__SHIFT                                                                   0x10
//GRBM_HYP_CAM_DATA
//GRBM_CAM_DATA_UPPER
//GRBM_HYP_CAM_DATA_UPPER


// addressBlock: gc_gfx_imu_gfx_imudec
//GFX_IMU_C2PMSG_0
//GFX_IMU_C2PMSG_1
//GFX_IMU_C2PMSG_2
//GFX_IMU_C2PMSG_3
//GFX_IMU_C2PMSG_4
//GFX_IMU_C2PMSG_5
//GFX_IMU_C2PMSG_6
//GFX_IMU_C2PMSG_7
//GFX_IMU_C2PMSG_8
//GFX_IMU_C2PMSG_9
//GFX_IMU_C2PMSG_10
//GFX_IMU_C2PMSG_11
//GFX_IMU_C2PMSG_12
//GFX_IMU_C2PMSG_13
//GFX_IMU_C2PMSG_14
//GFX_IMU_C2PMSG_15
//GFX_IMU_C2PMSG_16
//GFX_IMU_C2PMSG_17
//GFX_IMU_C2PMSG_18
//GFX_IMU_C2PMSG_19
//GFX_IMU_C2PMSG_20
//GFX_IMU_C2PMSG_21
//GFX_IMU_C2PMSG_22
//GFX_IMU_C2PMSG_23
//GFX_IMU_C2PMSG_24
//GFX_IMU_C2PMSG_25
//GFX_IMU_C2PMSG_26
//GFX_IMU_C2PMSG_27
//GFX_IMU_C2PMSG_28
//GFX_IMU_C2PMSG_29
//GFX_IMU_C2PMSG_30
//GFX_IMU_C2PMSG_31
//GFX_IMU_C2PMSG_32
//GFX_IMU_C2PMSG_33
//GFX_IMU_C2PMSG_34
//GFX_IMU_C2PMSG_35
//GFX_IMU_C2PMSG_36
//GFX_IMU_C2PMSG_37
//GFX_IMU_C2PMSG_38
//GFX_IMU_C2PMSG_39
//GFX_IMU_C2PMSG_40
//GFX_IMU_C2PMSG_41
//GFX_IMU_C2PMSG_42
//GFX_IMU_C2PMSG_43
//GFX_IMU_C2PMSG_44
//GFX_IMU_C2PMSG_45
//GFX_IMU_C2PMSG_46
//GFX_IMU_C2PMSG_47
//GFX_IMU_MSG_FLAGS
//GFX_IMU_C2PMSG_ACCESS_CTRL0
//GFX_IMU_C2PMSG_ACCESS_CTRL1
//GFX_IMU_PWRMGT_IRQ_CTRL
//GFX_IMU_MP1_MUTEX
//GFX_IMU_RLC_DATA_4
//GFX_IMU_RLC_DATA_3
//GFX_IMU_RLC_DATA_2
//GFX_IMU_RLC_DATA_1
//GFX_IMU_RLC_DATA_0
//GFX_IMU_RLC_CMD
//GFX_IMU_RLC_MUTEX
//GFX_IMU_RLC_MSG_STATUS
//RLC_GFX_IMU_DATA_0
//RLC_GFX_IMU_CMD
//GFX_IMU_RLC_STATUS
//GFX_IMU_SOC_DATA
//GFX_IMU_SOC_ADDR
//GFX_IMU_SOC_REQ
//GFX_IMU_VF_CTRL
//GFX_IMU_SCRATCH_0
//GFX_IMU_SCRATCH_1
//GFX_IMU_SCRATCH_2
//GFX_IMU_SCRATCH_3
//GFX_IMU_SCRATCH_4
//GFX_IMU_SCRATCH_5
//GFX_IMU_SCRATCH_6
//GFX_IMU_SCRATCH_7
//GFX_IMU_SCRATCH_8
//GFX_IMU_SCRATCH_9
//GFX_IMU_SCRATCH_10
//GFX_IMU_SCRATCH_11
//GFX_IMU_SCRATCH_12
//GFX_IMU_SCRATCH_13
//GFX_IMU_SCRATCH_14
//GFX_IMU_SCRATCH_15
//GFX_IMU_FW_GTS_LO
//GFX_IMU_FW_GTS_HI
//GFX_IMU_GTS_OFFSET_LO
//GFX_IMU_GTS_OFFSET_HI
//GFX_IMU_RLC_GTS_OFFSET_LO
//GFX_IMU_RLC_GTS_OFFSET_HI
//GFX_IMU_CORE_INT_STATUS
//GFX_IMU_PIC_INT_MASK
//GFX_IMU_PIC_INT_LVL
//GFX_IMU_PIC_INT_EDGE
//GFX_IMU_PIC_INT_PRI_0
//GFX_IMU_PIC_INT_PRI_1
//GFX_IMU_PIC_INT_PRI_2
//GFX_IMU_PIC_INT_PRI_3
//GFX_IMU_PIC_INT_PRI_4
//GFX_IMU_PIC_INT_PRI_5
//GFX_IMU_PIC_INT_PRI_6
//GFX_IMU_PIC_INT_PRI_7
//GFX_IMU_PIC_INT_STATUS
//GFX_IMU_PIC_INTR
//GFX_IMU_PIC_INTR_ID
//GFX_IMU_IH_CTRL_1
//GFX_IMU_IH_CTRL_2
//GFX_IMU_IH_CTRL_3
//GFX_IMU_IH_STATUS
//GFX_IMU_GFXCLK_BYPASS_CTRL
//GFX_IMU_CLK_CTRL
//GFX_IMU_DOORBELL_CONTROL
//GFX_IMU_RLC_CG_CTRL
//GFX_IMU_RLC_THROTTLE_GFX
//GFX_IMU_RLC_OVERRIDE
//GFX_IMU_DPM_CONTROL
//GFX_IMU_DPM_ACC
//GFX_IMU_DPM_REF_COUNTER
//GFX_IMU_RLC_RAM_INDEX
#define GFX_IMU_RLC_RAM_INDEX__RAM_VALID_MASK                                                                 0x80000000L
//GFX_IMU_RLC_RAM_ADDR_HIGH
//GFX_IMU_RLC_RAM_ADDR_LOW
//GFX_IMU_RLC_RAM_DATA
//GFX_IMU_FENCE_CTRL
//GFX_IMU_PROGRAM_CTR
//GFX_IMU_CORE_CTRL
//GFX_IMU_PWROKRAW
//GFX_IMU_PWROK
//GFX_IMU_GAP_PWROK
//GFX_IMU_RESETn
//GFX_IMU_GFX_RESET_CTRL
//GFX_IMU_AEB_OVERRIDE
//GFX_IMU_D_RAM_ADDR
//GFX_IMU_D_RAM_DATA
//GFX_IMU_GFX_IH_GASKET_CTRL


// addressBlock: gc_gfx_imu_gfx_imu_pspdec
//GFX_IMU_I_RAM_ADDR
//GFX_IMU_I_RAM_DATA


// addressBlock: gccacind
//GC_CAC_ID
//GC_CAC_CNTL
//GC_CAC_ACC_CP0
//GC_CAC_ACC_CP1
//GC_CAC_ACC_CP2
//GC_CAC_ACC_EA0
//GC_CAC_ACC_EA1
//GC_CAC_ACC_EA2
//GC_CAC_ACC_EA3
//GC_CAC_ACC_EA4
//GC_CAC_ACC_EA5
//GC_CAC_ACC_UTCL2_ROUTER0
//GC_CAC_ACC_UTCL2_ROUTER1
//GC_CAC_ACC_UTCL2_ROUTER2
//GC_CAC_ACC_UTCL2_ROUTER3
//GC_CAC_ACC_UTCL2_ROUTER4
//GC_CAC_ACC_UTCL2_ROUTER5
//GC_CAC_ACC_UTCL2_ROUTER6
//GC_CAC_ACC_UTCL2_ROUTER7
//GC_CAC_ACC_UTCL2_ROUTER8
//GC_CAC_ACC_UTCL2_ROUTER9
//GC_CAC_ACC_UTCL2_VML20
//GC_CAC_ACC_UTCL2_VML21
//GC_CAC_ACC_UTCL2_VML22
//GC_CAC_ACC_UTCL2_VML23
//GC_CAC_ACC_UTCL2_VML24
//GC_CAC_ACC_UTCL2_WALKER0
//GC_CAC_ACC_UTCL2_WALKER1
//GC_CAC_ACC_UTCL2_WALKER2
//GC_CAC_ACC_UTCL2_WALKER3
//GC_CAC_ACC_UTCL2_WALKER4
//GC_CAC_ACC_GDS0
//GC_CAC_ACC_GDS1
//GC_CAC_ACC_GDS2
//GC_CAC_ACC_GDS3
//GC_CAC_ACC_GDS4
//GC_CAC_ACC_GE0
//GC_CAC_ACC_GE1
//GC_CAC_ACC_GE2
//GC_CAC_ACC_GE3
//GC_CAC_ACC_GE4
//GC_CAC_ACC_GE5
//GC_CAC_ACC_GE6
//GC_CAC_ACC_GE7
//GC_CAC_ACC_GE8
//GC_CAC_ACC_GE9
//GC_CAC_ACC_GE10
//GC_CAC_ACC_GE11
//GC_CAC_ACC_GE12
//GC_CAC_ACC_GE13
//GC_CAC_ACC_GE14
//GC_CAC_ACC_GE15
//GC_CAC_ACC_GE16
//GC_CAC_ACC_GE17
//GC_CAC_ACC_GE18
//GC_CAC_ACC_GE19
//GC_CAC_ACC_GE20
//GC_CAC_ACC_PMM0
//GC_CAC_ACC_GL2C0
//GC_CAC_ACC_GL2C1
//GC_CAC_ACC_GL2C2
//GC_CAC_ACC_GL2C3
//GC_CAC_ACC_GL2C4
//GC_CAC_ACC_PH0
//GC_CAC_ACC_PH1
//GC_CAC_ACC_PH2
//GC_CAC_ACC_PH3
//GC_CAC_ACC_PH4
//GC_CAC_ACC_PH5
//GC_CAC_ACC_PH6
//GC_CAC_ACC_PH7
//GC_CAC_ACC_SDMA0
//GC_CAC_ACC_SDMA1
//GC_CAC_ACC_SDMA2
//GC_CAC_ACC_SDMA3
//GC_CAC_ACC_SDMA4
//GC_CAC_ACC_SDMA5
//GC_CAC_ACC_SDMA6
//GC_CAC_ACC_SDMA7
//GC_CAC_ACC_SDMA8
//GC_CAC_ACC_SDMA9
//GC_CAC_ACC_SDMA10
//GC_CAC_ACC_SDMA11
//GC_CAC_ACC_CHC0
//GC_CAC_ACC_CHC1
//GC_CAC_ACC_CHC2
//GC_CAC_ACC_RLC0
//GC_CAC_ACC_UTCL2_ATCL20
//GC_CAC_ACC_UTCL2_ATCL21
//GC_CAC_ACC_UTCL2_ATCL22
//GC_CAC_ACC_UTCL2_ATCL23
//GC_CAC_ACC_UTCL2_ATCL24
//RELEASE_TO_STALL_LUT_1_8
//RELEASE_TO_STALL_LUT_9_16
//RELEASE_TO_STALL_LUT_17_20
//STALL_TO_RELEASE_LUT_1_4
//STALL_TO_RELEASE_LUT_5_7
//STALL_TO_PWRBRK_LUT_1_4
//STALL_TO_PWRBRK_LUT_5_7
//PWRBRK_STALL_TO_RELEASE_LUT_1_4
//PWRBRK_STALL_TO_RELEASE_LUT_5_7
//PWRBRK_RELEASE_TO_STALL_LUT_1_8
//PWRBRK_RELEASE_TO_STALL_LUT_9_16
//PWRBRK_RELEASE_TO_STALL_LUT_17_20
//FIXED_PATTERN_PERF_COUNTER_1
//FIXED_PATTERN_PERF_COUNTER_2
//FIXED_PATTERN_PERF_COUNTER_3
//FIXED_PATTERN_PERF_COUNTER_4
//FIXED_PATTERN_PERF_COUNTER_5
//FIXED_PATTERN_PERF_COUNTER_6
//FIXED_PATTERN_PERF_COUNTER_7
//FIXED_PATTERN_PERF_COUNTER_8
//FIXED_PATTERN_PERF_COUNTER_9
//FIXED_PATTERN_PERF_COUNTER_10
//HW_LUT_UPDATE_STATUS


// addressBlock: secacind
//SE_CAC_ID
//SE_CAC_CNTL


// addressBlock: grtavfsind
//RTAVFS_REG0
//RTAVFS_REG1
//RTAVFS_REG2
//RTAVFS_REG3
//RTAVFS_REG4
//RTAVFS_REG5
//RTAVFS_REG6
//RTAVFS_REG7
//RTAVFS_REG8
//RTAVFS_REG9
//RTAVFS_REG10
//RTAVFS_REG11
//RTAVFS_REG12
//RTAVFS_REG13
//RTAVFS_REG14
//RTAVFS_REG15
//RTAVFS_REG16
//RTAVFS_REG17
//RTAVFS_REG18
//RTAVFS_REG19
//RTAVFS_REG20
//RTAVFS_REG21
//RTAVFS_REG22
//RTAVFS_REG23
//RTAVFS_REG24
//RTAVFS_REG25
//RTAVFS_REG26
//RTAVFS_REG27
//RTAVFS_REG28
//RTAVFS_REG29
//RTAVFS_REG30
//RTAVFS_REG31
//RTAVFS_REG32
//RTAVFS_REG33
//RTAVFS_REG34
//RTAVFS_REG35
//RTAVFS_REG36
//RTAVFS_REG37
//RTAVFS_REG38
//RTAVFS_REG39
//RTAVFS_REG40
//RTAVFS_REG41
//RTAVFS_REG42
//RTAVFS_REG43
//RTAVFS_REG44
//RTAVFS_REG45
//RTAVFS_REG46
//RTAVFS_REG47
//RTAVFS_REG48
//RTAVFS_REG49
//RTAVFS_REG50
//RTAVFS_REG51
//RTAVFS_REG52
//RTAVFS_REG53
//RTAVFS_REG54
//RTAVFS_REG55
//RTAVFS_REG56
//RTAVFS_REG57
//RTAVFS_REG58
//RTAVFS_REG59
//RTAVFS_REG60
//RTAVFS_REG61
//RTAVFS_REG62
//RTAVFS_REG63
//RTAVFS_REG64
//RTAVFS_REG65
//RTAVFS_REG66
//RTAVFS_REG67
//RTAVFS_REG68
//RTAVFS_REG69
//RTAVFS_REG70
//RTAVFS_REG71
//RTAVFS_REG72
//RTAVFS_REG73
//RTAVFS_REG74
//RTAVFS_REG75
//RTAVFS_REG76
//RTAVFS_REG77
//RTAVFS_REG78
//RTAVFS_REG79
//RTAVFS_REG80
//RTAVFS_REG81
//RTAVFS_REG82
//RTAVFS_REG83
//RTAVFS_REG84
//RTAVFS_REG85
//RTAVFS_REG86
//RTAVFS_REG87
//RTAVFS_REG88
//RTAVFS_REG89
//RTAVFS_REG90
//RTAVFS_REG91
//RTAVFS_REG92
//RTAVFS_REG93
//RTAVFS_REG94
//RTAVFS_REG95
//RTAVFS_REG96
//RTAVFS_REG97
//RTAVFS_REG98
//RTAVFS_REG99
//RTAVFS_REG100
//RTAVFS_REG101
//RTAVFS_REG102
//RTAVFS_REG103
//RTAVFS_REG104
//RTAVFS_REG105
//RTAVFS_REG106
//RTAVFS_REG107
//RTAVFS_REG108
//RTAVFS_REG109
//RTAVFS_REG110
//RTAVFS_REG111
//RTAVFS_REG112
//RTAVFS_REG113
//RTAVFS_REG114
//RTAVFS_REG115
//RTAVFS_REG116
//RTAVFS_REG117
//RTAVFS_REG118
//RTAVFS_REG119
//RTAVFS_REG120
//RTAVFS_REG121
//RTAVFS_REG122
//RTAVFS_REG123
//RTAVFS_REG124
//RTAVFS_REG125
//RTAVFS_REG126
//RTAVFS_REG127
//RTAVFS_REG128
//RTAVFS_REG129
//RTAVFS_REG130
//RTAVFS_REG131
//RTAVFS_REG132
//RTAVFS_REG133
//RTAVFS_REG134
//RTAVFS_REG135
//RTAVFS_REG136
//RTAVFS_REG137
//RTAVFS_REG138
//RTAVFS_REG139
//RTAVFS_REG140
//RTAVFS_REG141
//RTAVFS_REG142
//RTAVFS_REG143
//RTAVFS_REG144
//RTAVFS_REG145
//RTAVFS_REG146
//RTAVFS_REG147
//RTAVFS_REG148
//RTAVFS_REG149
//RTAVFS_REG150
//RTAVFS_REG151
//RTAVFS_REG152
//RTAVFS_REG153
//RTAVFS_REG154
//RTAVFS_REG155
//RTAVFS_REG156
//RTAVFS_REG157
//RTAVFS_REG158
//RTAVFS_REG159
//RTAVFS_REG160
//RTAVFS_REG161
//RTAVFS_REG162
//RTAVFS_REG163
//RTAVFS_REG164
//RTAVFS_REG165
//RTAVFS_REG166
//RTAVFS_REG167
//RTAVFS_REG168
//RTAVFS_REG169
//RTAVFS_REG170
//RTAVFS_REG171
//RTAVFS_REG172
//RTAVFS_REG173
//RTAVFS_REG174
//RTAVFS_REG175
//RTAVFS_REG176
//RTAVFS_REG177
//RTAVFS_REG178
//RTAVFS_REG179
//RTAVFS_REG180
//RTAVFS_REG181
//RTAVFS_REG182
//RTAVFS_REG183
//RTAVFS_REG184
//RTAVFS_REG185
//RTAVFS_REG186
//RTAVFS_REG187
//RTAVFS_REG188
//RTAVFS_REG189
//RTAVFS_REG190
//RTAVFS_REG191
//RTAVFS_REG192
//RTAVFS_REG193
//RTAVFS_REG194


// addressBlock: sqind
//SQ_DEBUG_STS_LOCAL
//SQ_DEBUG_CTRL_LOCAL
//SQ_WAVE_ACTIVE
//SQ_WAVE_VALID_AND_IDLE
//SQ_WAVE_MODE
//SQ_WAVE_STATUS
//SQ_WAVE_TRAPSTS
//SQ_WAVE_GPR_ALLOC
//SQ_WAVE_LDS_ALLOC
//SQ_WAVE_IB_STS
//SQ_WAVE_PC_LO
//SQ_WAVE_PC_HI
//SQ_WAVE_IB_DBG1
//SQ_WAVE_FLUSH_IB
//SQ_WAVE_FLAT_SCRATCH_LO
//SQ_WAVE_FLAT_SCRATCH_HI
//SQ_WAVE_HW_ID1
//SQ_WAVE_HW_ID2
//SQ_WAVE_POPS_PACKER
//SQ_WAVE_SCHED_MODE
//SQ_WAVE_IB_STS2
//SQ_WAVE_SHADER_CYCLES
//SQ_WAVE_TTMP0
//SQ_WAVE_TTMP1
//SQ_WAVE_TTMP2
//SQ_WAVE_TTMP3
//SQ_WAVE_TTMP4
//SQ_WAVE_TTMP5
//SQ_WAVE_TTMP6
//SQ_WAVE_TTMP7
//SQ_WAVE_TTMP8
//SQ_WAVE_TTMP9
//SQ_WAVE_TTMP10
//SQ_WAVE_TTMP11
//SQ_WAVE_TTMP12
//SQ_WAVE_TTMP13
//SQ_WAVE_TTMP14
//SQ_WAVE_TTMP15
//SQ_WAVE_M0
//SQ_WAVE_EXEC_LO
//SQ_WAVE_EXEC_HI


#endif
