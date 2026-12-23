/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/vcn/vcn_4_0_5_sh_mask.h. */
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

#ifndef _vcn_4_0_5_SH_MASK_HEADER


// addressBlock: uvd_uvddec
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
//AVM_SUVD_CGC_GATE
//CDEFE_SUVD_CGC_GATE
//EFC_SUVD_CGC_GATE
//ENT_SUVD_CGC_GATE
//IME_SUVD_CGC_GATE
//PPU_SUVD_CGC_GATE
//SAOE_SUVD_CGC_GATE
//SCM_SUVD_CGC_GATE
//SDB_SUVD_CGC_GATE
//SIT0_NXT_SUVD_CGC_GATE
//SIT1_NXT_SUVD_CGC_GATE
//SIT2_NXT_SUVD_CGC_GATE
//SIT_SUVD_CGC_GATE
//SMPA_SUVD_CGC_GATE
//SMP_SUVD_CGC_GATE
//SRE_SUVD_CGC_GATE
//UVD_MPBE0_SUVD_CGC_GATE
//UVD_MPBE1_SUVD_CGC_GATE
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
#define UVD_SUVD_CGC_GATE__SAOE_MASK                                                                          0x04000000L
#define UVD_SUVD_CGC_GATE__SRE_AV1_MASK                                                                       0x08000000L
#define UVD_SUVD_CGC_GATE__FBC_PCLK_MASK                                                                      0x10000000L
#define UVD_SUVD_CGC_GATE__FBC_CCLK_MASK                                                                      0x20000000L
#define UVD_SUVD_CGC_GATE__SCM_AV1_MASK                                                                       0x40000000L
#define UVD_SUVD_CGC_GATE__SMPA_MASK                                                                          0x80000000L
//AVM_SUVD_CGC_GATE2
//CDEFE_SUVD_CGC_GATE2
//DBR_SUVD_CGC_GATE2
//ENT_SUVD_CGC_GATE2
//IME_SUVD_CGC_GATE2
//MPC1_SUVD_CGC_GATE2
//SAOE_SUVD_CGC_GATE2
//SDB_SUVD_CGC_GATE2
//SIT0_NXT_SUVD_CGC_GATE2
//SIT1_NXT_SUVD_CGC_GATE2
//SIT2_NXT_SUVD_CGC_GATE2
//SIT_SUVD_CGC_GATE2
//SMPA_SUVD_CGC_GATE2
//SMP_SUVD_CGC_GATE2
//SRE_SUVD_CGC_GATE2
//UVD_MPBE0_SUVD_CGC_GATE2
//UVD_MPBE1_SUVD_CGC_GATE2
//UVD_SUVD_CGC_GATE2
#define UVD_SUVD_CGC_GATE2__MPBE0_MASK                                                                        0x00000001L
#define UVD_SUVD_CGC_GATE2__MPBE1_MASK                                                                        0x00000002L
#define UVD_SUVD_CGC_GATE2__SIT_AV1_MASK                                                                      0x00000004L
#define UVD_SUVD_CGC_GATE2__SDB_AV1_MASK                                                                      0x00000008L
#define UVD_SUVD_CGC_GATE2__MPC1_MASK                                                                         0x00000010L
//AVM_SUVD_CGC_CTRL
//CDEFE_SUVD_CGC_CTRL
//DBR_SUVD_CGC_CTRL
//EFC_SUVD_CGC_CTRL
//ENT_SUVD_CGC_CTRL
//IME_SUVD_CGC_CTRL
//MPC1_SUVD_CGC_CTRL
//PPU_SUVD_CGC_CTRL
//SAOE_SUVD_CGC_CTRL
//SCM_SUVD_CGC_CTRL
//SDB_SUVD_CGC_CTRL
//SIT0_NXT_SUVD_CGC_CTRL
//SIT1_NXT_SUVD_CGC_CTRL
//SIT2_NXT_SUVD_CGC_CTRL
//SIT_SUVD_CGC_CTRL
//SMPA_SUVD_CGC_CTRL
//SMP_SUVD_CGC_CTRL
//SRE_SUVD_CGC_CTRL
//UVD_MPBE0_SUVD_CGC_CTRL
//UVD_MPBE1_SUVD_CGC_CTRL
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
#define UVD_SUVD_CGC_CTRL__SAOE_MODE_MASK                                                                     0x00000800L
#define UVD_SUVD_CGC_CTRL__SMPA_MODE_MASK                                                                     0x00001000L
#define UVD_SUVD_CGC_CTRL__MPBE0_MODE_MASK                                                                    0x00002000L
#define UVD_SUVD_CGC_CTRL__MPBE1_MODE_MASK                                                                    0x00004000L
#define UVD_SUVD_CGC_CTRL__SIT_AV1_MODE_MASK                                                                  0x00008000L
#define UVD_SUVD_CGC_CTRL__SDB_AV1_MODE_MASK                                                                  0x00010000L
#define UVD_SUVD_CGC_CTRL__MPC1_MODE_MASK                                                                     0x00020000L
#define UVD_SUVD_CGC_CTRL__FBC_PCLK_MASK                                                                      0x10000000L
#define UVD_SUVD_CGC_CTRL__FBC_CCLK_MASK                                                                      0x20000000L
//UVD_CGC_CTRL3
//UVD_GPCOM_VCPU_DATA0
//UVD_GPCOM_VCPU_DATA1
//UVD_GPCOM_SYS_CMD
//UVD_GPCOM_SYS_DATA0
//UVD_GPCOM_SYS_DATA1
//UVD_VCPU_INT_EN
//UVD_VCPU_INT_ACK
//UVD_VCPU_INT_ROUTE
//UVD_SUVD_INT_EN
//UVD_SUVD_INT_STATUS
//UVD_SUVD_INT_ACK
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
//UVD_RB_BASE_LO2
//UVD_RB_BASE_HI2
//UVD_RB_SIZE2
//UVD_RB_BASE_LO3
//UVD_RB_BASE_HI3
//UVD_RB_SIZE3
//UVD_RB_BASE_LO4
//UVD_RB_BASE_HI4
//UVD_RB_SIZE4
//UVD_OUT_RB_BASE_LO
//UVD_OUT_RB_BASE_HI
//UVD_OUT_RB_SIZE
//UVD_IOV_ACTIVE_FCN_ID
//UVD_IOV_MAILBOX
//UVD_IOV_MAILBOX_RESP
//UVD_RB_ARB_CTRL
#define UVD_RB_ARB_CTRL__VCPU_DIS_MASK                                                                        0x00000008L
//UVD_CTX_INDEX
//UVD_CTX_DATA
//UVD_CXW_WR
//UVD_CXW_WR_INT_ID
//UVD_CXW_WR_INT_CTX_ID
//UVD_CXW_INT_ID
//UVD_MPEG2_ERROR
//UVD_YBASE
//UVD_UVBASE
//UVD_PITCH
//UVD_WIDTH
//UVD_HEIGHT
//UVD_PICCOUNT
//UVD_MPRD_INITIAL_XY
//UVD_MPEG2_CTRL
//UVD_MB_CTL_BUF_BASE
//UVD_PIC_CTL_BUF_BASE
//UVD_DXVA_BUF_SIZE
//UVD_SCRATCH_NP
//UVD_CLK_SWT_HANDSHAKE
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
//UVD_AUDIO_RB_BASE_LO
//UVD_AUDIO_RB_BASE_HI
//UVD_AUDIO_RB_SIZE
//UVD_VCPU_INT_ACK2
//UVD_VCPU_INT_EN2
//UVD_SUVD_CGC_STATUS2
//UVD_SUVD_INT_STATUS2
//UVD_SUVD_INT_EN2
//UVD_SUVD_INT_ACK2
//UVD_STATUS
#define UVD_STATUS__VCPU_REPORT__SHIFT                                                                        0x1
//UVD_CNTL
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
//UVD_WIG_CTRL
//UVD_CGC_STATUS
//UVD_CGC_UDEC_STATUS
//UVD_SUVD_CGC_STATUS
//UVD_GPCOM_VCPU_CMD


// addressBlock: uvd_ecpudec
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
//UVD_VCPU_IND_INDEX
//UVD_VCPU_IND_DATA


// addressBlock: uvd_uvd_mpcdec
//UVD_MP_SWAP_CNTL
//UVD_MP_SWAP_CNTL2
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
//UVD_MPC_IND_INDEX
//UVD_MPC_IND_DATA


// addressBlock: uvd_uvd_rbcdec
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
//UVD_RBC_SWAP_CNTL


// addressBlock: uvd_lmi_adpdec
//UVD_LMI_RE_64BIT_BAR_LOW
//UVD_LMI_RE_64BIT_BAR_HIGH
//UVD_LMI_IT_64BIT_BAR_LOW
//UVD_LMI_IT_64BIT_BAR_HIGH
//UVD_LMI_MP_64BIT_BAR_LOW
//UVD_LMI_MP_64BIT_BAR_HIGH
//UVD_LMI_CM_64BIT_BAR_LOW
//UVD_LMI_CM_64BIT_BAR_HIGH
//UVD_LMI_DB_64BIT_BAR_LOW
//UVD_LMI_DB_64BIT_BAR_HIGH
//UVD_LMI_DBW_64BIT_BAR_LOW
//UVD_LMI_DBW_64BIT_BAR_HIGH
//UVD_LMI_IDCT_64BIT_BAR_LOW
//UVD_LMI_IDCT_64BIT_BAR_HIGH
//UVD_LMI_MPRD_S0_64BIT_BAR_LOW
//UVD_LMI_MPRD_S0_64BIT_BAR_HIGH
//UVD_LMI_MPRD_S1_64BIT_BAR_LOW
//UVD_LMI_MPRD_S1_64BIT_BAR_HIGH
//UVD_LMI_MPC_64BIT_BAR_LOW
//UVD_LMI_MPC_64BIT_BAR_HIGH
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
//UVD_LMI_CENC_64BIT_BAR_LOW
//UVD_LMI_CENC_64BIT_BAR_HIGH
//UVD_LMI_SRE_64BIT_BAR_LOW
//UVD_LMI_SRE_64BIT_BAR_HIGH
//UVD_LMI_MIF_GPGPU_64BIT_BAR_LOW
//UVD_LMI_MIF_GPGPU_64BIT_BAR_HIGH
//UVD_LMI_MIF_CURR_LUMA_64BIT_BAR_LOW
//UVD_LMI_MIF_CURR_LUMA_64BIT_BAR_HIGH
//UVD_LMI_MIF_CURR_CHROMA_64BIT_BAR_LOW
//UVD_LMI_MIF_CURR_CHROMA_64BIT_BAR_HIGH
//UVD_LMI_MIF_REF_64BIT_BAR_LOW
//UVD_LMI_MIF_REF_64BIT_BAR_HIGH
//UVD_LMI_MIF_DBW_64BIT_BAR_LOW
//UVD_LMI_MIF_DBW_64BIT_BAR_HIGH
//UVD_LMI_MIF_CM_COLOC_64BIT_BAR_LOW
//UVD_LMI_MIF_CM_COLOC_64BIT_BAR_HIGH
//UVD_LMI_MIF_BSP0_64BIT_BAR_LOW
//UVD_LMI_MIF_BSP0_64BIT_BAR_HIGH
//UVD_LMI_MIF_BSP1_64BIT_BAR_LOW
//UVD_LMI_MIF_BSP1_64BIT_BAR_HIGH
//UVD_LMI_MIF_BSP2_64BIT_BAR_LOW
//UVD_LMI_MIF_BSP2_64BIT_BAR_HIGH
//UVD_LMI_MIF_BSP3_64BIT_BAR_LOW
//UVD_LMI_MIF_BSP3_64BIT_BAR_HIGH
//UVD_LMI_MIF_BSD0_64BIT_BAR_LOW
//UVD_LMI_MIF_BSD0_64BIT_BAR_HIGH
//UVD_LMI_MIF_BSD1_64BIT_BAR_LOW
//UVD_LMI_MIF_BSD1_64BIT_BAR_HIGH
//UVD_LMI_MIF_BSD2_64BIT_BAR_LOW
//UVD_LMI_MIF_BSD2_64BIT_BAR_HIGH
//UVD_LMI_MIF_BSD3_64BIT_BAR_LOW
//UVD_LMI_MIF_BSD3_64BIT_BAR_HIGH
//UVD_LMI_MIF_BSD4_64BIT_BAR_LOW
//UVD_LMI_MIF_BSD4_64BIT_BAR_HIGH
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
//UVD_LMI_MIF_SCLR_64BIT_BAR_LOW
//UVD_LMI_MIF_SCLR_64BIT_BAR_HIGH
//UVD_LMI_MIF_SCLR2_64BIT_BAR_LOW
//UVD_LMI_MIF_SCLR2_64BIT_BAR_HIGH
//UVD_LMI_SPH_64BIT_BAR_HIGH
//UVD_LMI_MIF_IMAGEPASTE_LUMA_64BIT_BAR_LOW
//UVD_LMI_MIF_IMAGEPASTE_LUMA_64BIT_BAR_HIGH
//UVD_LMI_MIF_IMAGEPASTE_CHROMA_64BIT_BAR_LOW
//UVD_LMI_MIF_IMAGEPASTE_CHROMA_64BIT_BAR_HIGH
//UVD_LMI_MIF_PRIVACY_LUMA_64BIT_BAR_LOW
//UVD_LMI_MIF_PRIVACY_LUMA_64BIT_BAR_HIGH
//UVD_LMI_MIF_PRIVACY_CHROMA_64BIT_BAR_LOW
//UVD_LMI_MIF_PRIVACY_CHROMA_64BIT_BAR_HIGH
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
//UVD_LMI_ADP_SWAP_CNTL
//UVD_LMI_RBC_RB_VMID
//UVD_LMI_RBC_IB_VMID
//UVD_LMI_MC_CREDITS
//UVD_LMI_ADP_IND_INDEX
//UVD_LMI_ADP_IND_DATA
//UVD_LMI_ADP_PF_EN
//UVD_LMI_PREF_CTRL
//UVD_LMI_MIF_REF_LUMA_64BIT_BAR_LOW
//UVD_LMI_MIF_REF_LUMA_64BIT_BAR_HIGH


// addressBlock: uvd_jpegnpdec
//UVD_JPEG_CNTL
//UVD_JPEG_RB_BASE
//UVD_JPEG_RB_WPTR
//UVD_JPEG_RB_RPTR
//UVD_JPEG_RB_SIZE
//UVD_JPEG_SPS_INFO
//UVD_JPEG_SPS1_INFO
//UVD_JPEG_RE_TIMER
//UVD_JPEG_INT_EN
//UVD_JPEG_INT_STAT
//UVD_JPEG_TIER_CNTL0
//UVD_JPEG_TIER_CNTL1
//UVD_JPEG_TIER_CNTL2
//UVD_JPEG_TIER_STATUS
//UVD_JPEG_OUTBUF_CNTL
//UVD_JPEG_OUTBUF_WPTR
//UVD_JPEG_OUTBUF_RPTR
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
//UVD_JPEG_INDEX
//UVD_JPEG_DATA
//UVD_JPEG_SCRATCH1


// addressBlock: uvd_uvd_jrbc_dec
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


// addressBlock: uvd_uvd_jmi_dec
//UVD_JADP_MCIF_URGENT_CTRL
//UVD_JMI_URGENT_CTRL
//UVD_JPEG_ENC_PF_CTRL
//UVD_JMI_CTRL
//UVD_LMI_JRBC_CTRL
//UVD_LMI_JPEG_CTRL
//UVD_JMI_EJRBC_CTRL
//UVD_LMI_EJPEG_CTRL
//UVD_JMI_SCALER_CTRL
//JPEG_LMI_DROP
//UVD_JMI_EJPEG_DROP
//JPEG_MEMCHECK_CLAMPING
//UVD_JMI_EJPEG_MEMCHECK_CLAMPING
//UVD_LMI_JRBC_IB_VMID
//UVD_LMI_JRBC_RB_VMID
//UVD_LMI_JPEG_VMID
//UVD_JMI_ENC_JRBC_IB_VMID
//UVD_JMI_ENC_JRBC_RB_VMID
//UVD_JMI_ENC_JPEG_VMID
//JPEG_MEMCHECK_SAFE_ADDR
//JPEG_MEMCHECK_SAFE_ADDR_64BIT
//UVD_JMI_LAT_CTRL
//UVD_JMI_LAT_CNTR
//UVD_JMI_AVG_LAT_CNTR
//UVD_JMI_PERFMON_CTRL
//UVD_JMI_PERFMON_COUNT_LO
//UVD_JMI_PERFMON_COUNT_HI
//UVD_JMI_CLEAN_STATUS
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
//UVD_JMI_PEL_RD_64BIT_BAR_LOW
//UVD_JMI_PEL_RD_64BIT_BAR_HIGH
//UVD_JMI_BS_WR_64BIT_BAR_LOW
//UVD_JMI_BS_WR_64BIT_BAR_HIGH
//UVD_JMI_SCALAR_RD_64BIT_BAR_LOW
//UVD_JMI_SCALAR_RD_64BIT_BAR_HIGH
//UVD_JMI_SCALAR_WR_64BIT_BAR_LOW
//UVD_JMI_SCALAR_WR_64BIT_BAR_HIGH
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
//UVD_JMI_ATOMIC_CNTL
//UVD_JMI_ATOMIC_CNTL2
//UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_LOW
//UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_HIGH
//UVD_JMI_ATOMIC_USER1_WRITE_64BIT_BAR_LOW
//UVD_JMI_ATOMIC_USER1_WRITE_64BIT_BAR_HIGH
//JPEG2_LMI_DROP
//UVD_JMI_HUFF_FENCE_64BIT_BAR_LOW
//UVD_JMI_HUFF_FENCE_64BIT_BAR_HIGH
//UVD_JMI_DEC_SWAP_CNTL2
//UVD_JMI_DJPEG_RAS_CNTL
//UVD_JMI_EJPEG_RAS_CNTL
//UVD_JPEG_DEC2_PF_CTRL


// addressBlock: uvd_uvd_jpeg_common_dec
//JPEG_SOFT_RESET_STATUS
//JPEG_SYS_INT_EN
#define JPEG_SYS_INT_EN__DJRBC_MASK                                                                           0x00000002L
//JPEG_SYS_INT_STATUS
//JPEG_SYS_INT_ACK
//JPEG_MEMCHECK_SYS_INT_EN
//JPEG_MEMCHECK_SYS_INT_STAT
//JPEG_MEMCHECK_SYS_INT_ACK
//UVD_JPEG_IOV_ACTIVE_FCN_ID
//JPEG_MASTINT_EN
//JPEG_IH_CTRL
#define JPEG_IH_CTRL__IH_VMID__SHIFT                                                                          0x3
//JRBBM_ARB_CTRL


// addressBlock: uvd_uvd_jpeg_common_sclk_dec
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


// addressBlock: uvd_uvd_pg_dec
//UVD_PGFSM_CONFIG
#define UVD_PGFSM_CONFIG__UVDM_PWR_CONFIG__SHIFT                                                              0x0
#define UVD_PGFSM_CONFIG__UVDS_PWR_CONFIG__SHIFT                                                              0x2
#define UVD_PGFSM_CONFIG__UVDF_PWR_CONFIG__SHIFT                                                              0x4
#define UVD_PGFSM_CONFIG__UVDTC_PWR_CONFIG__SHIFT                                                             0x6
#define UVD_PGFSM_CONFIG__UVDB_PWR_CONFIG__SHIFT                                                              0x8
#define UVD_PGFSM_CONFIG__UVDTA_PWR_CONFIG__SHIFT                                                             0xa
#define UVD_PGFSM_CONFIG__UVDLM_PWR_CONFIG__SHIFT                                                             0xc
#define UVD_PGFSM_CONFIG__UVDTD_PWR_CONFIG__SHIFT                                                             0xe
#define UVD_PGFSM_CONFIG__UVDTE_PWR_CONFIG__SHIFT                                                             0x10
#define UVD_PGFSM_CONFIG__UVDE_PWR_CONFIG__SHIFT                                                              0x12
#define UVD_PGFSM_CONFIG__UVDAB_PWR_CONFIG__SHIFT                                                             0x14
#define UVD_PGFSM_CONFIG__UVDJ_PWR_CONFIG__SHIFT                                                              0x16
#define UVD_PGFSM_CONFIG__UVDTB_PWR_CONFIG__SHIFT                                                             0x18
#define UVD_PGFSM_CONFIG__UVDNA_PWR_CONFIG__SHIFT                                                             0x1a
#define UVD_PGFSM_CONFIG__UVDNB_PWR_CONFIG__SHIFT                                                             0x1c
//UVD_PGFSM_STATUS
#define UVD_PGFSM_STATUS__UVDM_PWR_STATUS__SHIFT                                                              0x0
#define UVD_PGFSM_STATUS__UVDS_PWR_STATUS__SHIFT                                                              0x2
#define UVD_PGFSM_STATUS__UVDF_PWR_STATUS__SHIFT                                                              0x4
#define UVD_PGFSM_STATUS__UVDTC_PWR_STATUS__SHIFT                                                             0x6
#define UVD_PGFSM_STATUS__UVDB_PWR_STATUS__SHIFT                                                              0x8
#define UVD_PGFSM_STATUS__UVDTA_PWR_STATUS__SHIFT                                                             0xa
#define UVD_PGFSM_STATUS__UVDLM_PWR_STATUS__SHIFT                                                             0xc
#define UVD_PGFSM_STATUS__UVDTD_PWR_STATUS__SHIFT                                                             0xe
#define UVD_PGFSM_STATUS__UVDTE_PWR_STATUS__SHIFT                                                             0x10
#define UVD_PGFSM_STATUS__UVDE_PWR_STATUS__SHIFT                                                              0x12
#define UVD_PGFSM_STATUS__UVDAB_PWR_STATUS__SHIFT                                                             0x14
#define UVD_PGFSM_STATUS__UVDJ_PWR_STATUS__SHIFT                                                              0x16
#define UVD_PGFSM_STATUS__UVDTB_PWR_STATUS__SHIFT                                                             0x18
#define UVD_PGFSM_STATUS__UVDNA_PWR_STATUS__SHIFT                                                             0x1a
#define UVD_PGFSM_STATUS__UVDNB_PWR_STATUS__SHIFT                                                             0x1c
#define UVD_PGFSM_STATUS__UVDJ_PWR_STATUS_MASK                                                                0x00C00000L
//UVD_POWER_STATUS
#define UVD_POWER_STATUS__UVD_POWER_STATUS_MASK                                                               0x00000003L
#define UVD_POWER_STATUS__UVD_PG_MODE_MASK                                                                    0x00000004L
#define UVD_POWER_STATUS__UVD_PG_EN_MASK                                                                      0x00000100L
#define UVD_POWER_STATUS__STALL_DPG_POWER_UP_MASK                                                             0x80000000L
//UVD_JPEG_POWER_STATUS
#define UVD_JPEG_POWER_STATUS__JPEG_POWER_STATUS_MASK                                                         0x00000001L
#define UVD_JPEG_POWER_STATUS__JPEG_PG_MODE_MASK                                                              0x00000010L
//UVD_MC_DJPEG_RD_SPACE
//UVD_MC_DJPEG_WR_SPACE
//UVD_PG_IND_INDEX
//UVD_PG_IND_DATA
//CC_UVD_HARVESTING
#define CC_UVD_HARVESTING__UVD_DISABLE_MASK                                                                   0x00000002L
//UVD_DPG_LMA_CTL
#define UVD_DPG_LMA_CTL__READ_WRITE__SHIFT                                                                    0x0
#define UVD_DPG_LMA_CTL__MASK_EN__SHIFT                                                                       0x1
#define UVD_DPG_LMA_CTL__SRAM_SEL__SHIFT                                                                      0x4
#define UVD_DPG_LMA_CTL__READ_WRITE_ADDR__SHIFT                                                               0xe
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
//UVD_REG_FILTER_EN
//UVD_PF_STATUS
//UVD_DPG_CLK_EN_VCPU_REPORT
//CC_UVD_VCPU_ERR_DETECT_BOT_LO
//CC_UVD_VCPU_ERR_DETECT_BOT_HI
//CC_UVD_VCPU_ERR_DETECT_TOP_LO
//CC_UVD_VCPU_ERR_DETECT_TOP_HI
//CC_UVD_VCPU_ERR
//CC_UVD_VCPU_ERR_INST_ADDR_LO
//CC_UVD_VCPU_ERR_INST_ADDR_HI
//UVD_LMI_MMSCH_NC_SPACE
//UVD_LMI_ATOMIC_SPACE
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
//UVD_VCLK_DS_CNTL
//UVD_DCLK_DS_CNTL
//UVD_TSC_LOWER
//UVD_TSC_UPPER
//VCN_FEATURES
//UVD_GPUIOV_STATUS
//UVD_SCRATCH15
//UVD_IPX_DLDO_CONFIG
#define UVD_IPX_DLDO_CONFIG__ONO0_PWR_CONFIG__SHIFT                                                           0x2
#define UVD_IPX_DLDO_CONFIG__ONO1_PWR_CONFIG__SHIFT                                                           0x4
#define UVD_IPX_DLDO_CONFIG__ONO2_PWR_CONFIG__SHIFT                                                           0x6
#define UVD_IPX_DLDO_CONFIG__ONO3_PWR_CONFIG__SHIFT                                                           0x8
#define UVD_IPX_DLDO_CONFIG__ONO4_PWR_CONFIG__SHIFT                                                           0xa
#define UVD_IPX_DLDO_CONFIG__ONO5_PWR_CONFIG__SHIFT                                                           0xc
#define UVD_IPX_DLDO_CONFIG__ONO0_PWR_CONFIG_MASK                                                             0x0000000CL
//UVD_IPX_DLDO_STATUS
#define UVD_IPX_DLDO_STATUS__ONO0_PWR_STATUS__SHIFT                                                           0x1
#define UVD_IPX_DLDO_STATUS__ONO1_PWR_STATUS__SHIFT                                                           0x2
#define UVD_IPX_DLDO_STATUS__ONO2_PWR_STATUS__SHIFT                                                           0x3
#define UVD_IPX_DLDO_STATUS__ONO3_PWR_STATUS__SHIFT                                                           0x4
#define UVD_IPX_DLDO_STATUS__ONO4_PWR_STATUS__SHIFT                                                           0x5
#define UVD_IPX_DLDO_STATUS__ONO5_PWR_STATUS__SHIFT                                                           0x6
#define UVD_IPX_DLDO_STATUS__ONO0_PWR_STATUS_MASK                                                             0x00000002L
#define UVD_IPX_DLDO_STATUS__ONO1_PWR_STATUS_MASK                                                             0x00000004L
#define UVD_IPX_DLDO_STATUS__ONO2_PWR_STATUS_MASK                                                             0x00000008L
#define UVD_IPX_DLDO_STATUS__ONO3_PWR_STATUS_MASK                                                             0x00000010L
#define UVD_IPX_DLDO_STATUS__ONO4_PWR_STATUS_MASK                                                             0x00000020L
#define UVD_IPX_DLDO_STATUS__ONO5_PWR_STATUS_MASK                                                             0x00000040L
//UVD_SCRATCH32
//UVD_VERSION
//VCN_UMSCH_CNTL
//VCN_RB_DB_CTRL
//VCN_JPEG_DB_CTRL
#define VCN_JPEG_DB_CTRL__OFFSET__SHIFT                                                                       0x2
#define VCN_JPEG_DB_CTRL__EN_MASK                                                                             0x40000000L
//VCN_RB1_DB_CTRL
#define VCN_RB1_DB_CTRL__OFFSET__SHIFT                                                                        0x2
#define VCN_RB1_DB_CTRL__EN_MASK                                                                              0x40000000L
//VCN_RB2_DB_CTRL
//VCN_RB3_DB_CTRL
//VCN_RB4_DB_CTRL
//VCN_UMSCH_RB_DB_CTRL
#define VCN_UMSCH_RB_DB_CTRL__OFFSET__SHIFT                                                                   0x2
#define VCN_UMSCH_RB_DB_CTRL__EN__SHIFT                                                                       0x1e
#define VCN_UMSCH_RB_DB_CTRL__OFFSET_MASK                                                                     0x0FFFFFFCL
#define VCN_UMSCH_RB_DB_CTRL__EN_MASK                                                                         0x40000000L
//VCN_AGDB_CTRL0
#define VCN_AGDB_CTRL0__OFFSET__SHIFT                                                                         0x2
#define VCN_AGDB_CTRL0__EN__SHIFT                                                                             0x1e
#define VCN_AGDB_CTRL0__OFFSET_MASK                                                                           0x0FFFFFFCL
#define VCN_AGDB_CTRL0__EN_MASK                                                                               0x40000000L
//VCN_AGDB_CTRL1
#define VCN_AGDB_CTRL1__OFFSET__SHIFT                                                                         0x2
#define VCN_AGDB_CTRL1__EN__SHIFT                                                                             0x1e
#define VCN_AGDB_CTRL1__OFFSET_MASK                                                                           0x0FFFFFFCL
#define VCN_AGDB_CTRL1__EN_MASK                                                                               0x40000000L
//VCN_AGDB_CTRL2
#define VCN_AGDB_CTRL2__OFFSET__SHIFT                                                                         0x2
#define VCN_AGDB_CTRL2__EN__SHIFT                                                                             0x1e
#define VCN_AGDB_CTRL2__OFFSET_MASK                                                                           0x0FFFFFFCL
#define VCN_AGDB_CTRL2__EN_MASK                                                                               0x40000000L
//VCN_AGDB_CTRL3
#define VCN_AGDB_CTRL3__OFFSET__SHIFT                                                                         0x2
#define VCN_AGDB_CTRL3__EN__SHIFT                                                                             0x1e
#define VCN_AGDB_CTRL3__OFFSET_MASK                                                                           0x0FFFFFFCL
#define VCN_AGDB_CTRL3__EN_MASK                                                                               0x40000000L
//VCN_AGDB_CTRL4
//VCN_AGDB_CTRL5
//VCN_AGDB_MASK0
//VCN_AGDB_MASK1
//VCN_AGDB_MASK2
//VCN_AGDB_MASK3
//VCN_AGDB_MASK4
//VCN_AGDB_MASK5
//VCN_RB_ENABLE
#define VCN_RB_ENABLE__UMSCH_RB_EN__SHIFT                                                                     0x6
#define VCN_RB_ENABLE__RB_EN_MASK                                                                             0x00000001L
#define VCN_RB_ENABLE__RB1_EN_MASK                                                                            0x00000004L
#define VCN_RB_ENABLE__UMSCH_RB_EN_MASK                                                                       0x00000040L
#define VCN_RB_ENABLE__AUDIO_RB_EN_MASK                                                                       0x00000100L
//VCN_RB_WPTR_CTRL
//UVD_RB_RPTR
//UVD_RB_WPTR
//UVD_RB_RPTR2
//UVD_RB_WPTR2
//UVD_RB_RPTR3
//UVD_RB_WPTR3
//UVD_RB_RPTR4
//UVD_RB_WPTR4
//UVD_OUT_RB_RPTR
//UVD_OUT_RB_WPTR
//UVD_AUDIO_RB_RPTR
//UVD_AUDIO_RB_WPTR
//UVD_RBC_RB_RPTR
//UVD_RBC_RB_WPTR
//UVD_DPG_LMA_CTL2


// addressBlock: uvd_vcn_umsch_dec
//VCN_UMSCH_MES_CNTL
//UMSCH_CTL
//UMSCH_CTL2
//VCN_UMSCH_AGDB_WPTR0
//VCN_UMSCH_AGDB_WPTR1
//VCN_UMSCH_AGDB_WPTR2
//VCN_UMSCH_AGDB_WPTR3
//VCN_UMSCH_AGDB_WPTR4
//VCN_UMSCH_AGDB_WPTR5
//VCN_UMSCH_MAILBOX0
//VCN_UMSCH_MAILBOX_RESP0
//VCN_UMSCH_MAILBOX1
//VCN_UMSCH_MAILBOX_RESP1
//VCN_UMSCH_MAILBOX2
//VCN_UMSCH_MAILBOX_RESP2
//VCN_UMSCH_MAILBOX3
//VCN_UMSCH_MAILBOX_RESP3
//VCN_UMSCH_SPARE_REGISTER0
//VCN_UMSCH_SPARE_REGISTER1
//VCN_UMSCH_SPARE_REGISTER2
//VCN_UMSCH_SPARE_REGISTER3
//VCN_UMSCH_SPARE_REGISTER4
//VCN_UMSCH_SPARE_REGISTER5
//VCN_UMSCH_SPARE_REGISTER6
//VCN_UMSCH_SPARE_REGISTER7
//VCN_UMSCH_MES_UTCL1_CNTL
//VCN_UMSCH_MES_BUSY
//VCN_UMSCH_RB_BASE_LO
//VCN_UMSCH_RB_BASE_HI
//VCN_UMSCH_RB_SIZE
//VCN_UMSCH_RB_RPTR
//VCN_UMSCH_RB_WPTR
//VCN_UMSCH_MASTINT_EN
//VCN_UMSCH_IH_CTRL
//VCN_UMSCH_SYS_INT_EN
//VCN_UMSCH_SYS_INT_STATUS
//VCN_UMSCH_SYS_INT_ACK
//VCN_UMSCH_SYS_INT_SRC
//VCN_UMSCH_IH_CTX_CTRL
//UVD_UMSCH_FORCE
#define UVD_UMSCH_FORCE__IC_FORCE_GPUVM__SHIFT                                                                0x0
#define UVD_UMSCH_FORCE__DC_FORCE_GPUVM__SHIFT                                                                0x1
#define UVD_UMSCH_FORCE__IC_FORCE_GPUVM_MASK                                                                  0x00000001L
#define UVD_UMSCH_FORCE__DC_FORCE_GPUVM_MASK                                                                  0x00000002L
//UMSCH_MES_RESET_CTRL
#define UMSCH_MES_RESET_CTRL__MES_CORE_SOFT_RESET__SHIFT                                                      0x0
#define UMSCH_MES_RESET_CTRL__MES_CORE_SOFT_RESET_MASK                                                        0x00000001L


// addressBlock: uvd_vcn_cprs64dec
//VCN_MES_PRGRM_CNTR_START
//VCN_MES_INTR_ROUTINE_START
//VCN_MES_MTVEC_LO
//VCN_MES_INTR_ROUTINE_START_HI
//VCN_MES_MTVEC_HI
//VCN_MES_CNTL
#define VCN_MES_CNTL__MES_INVALIDATE_ICACHE__SHIFT                                                            0x4
#define VCN_MES_CNTL__MES_PIPE0_RESET__SHIFT                                                                  0x10
#define VCN_MES_CNTL__MES_PIPE0_ACTIVE__SHIFT                                                                 0x1a
#define VCN_MES_CNTL__MES_HALT__SHIFT                                                                         0x1e
#define VCN_MES_CNTL__MES_INVALIDATE_ICACHE_MASK                                                              0x00000010L
#define VCN_MES_CNTL__MES_PIPE0_RESET_MASK                                                                    0x00010000L
#define VCN_MES_CNTL__MES_PIPE0_ACTIVE_MASK                                                                   0x04000000L
#define VCN_MES_CNTL__MES_HALT_MASK                                                                           0x40000000L
//VCN_MES_PIPE_PRIORITY_CNTS
//VCN_MES_PIPE0_PRIORITY
//VCN_MES_PIPE1_PRIORITY
//VCN_MES_PIPE2_PRIORITY
//VCN_MES_PIPE3_PRIORITY
//VCN_MES_HEADER_DUMP
//VCN_MES_MIE_LO
//VCN_MES_MIE_HI
//VCN_MES_INTERRUPT
//VCN_MES_SCRATCH_INDEX
//VCN_MES_SCRATCH_DATA
//VCN_MES_INSTR_PNTR
//VCN_MES_MSCRATCH_HI
//VCN_MES_MSCRATCH_LO
//VCN_MES_MSTATUS_LO
//VCN_MES_MSTATUS_HI
//VCN_MES_MEPC_LO
//VCN_MES_MEPC_HI
//VCN_MES_MCAUSE_LO
//VCN_MES_MCAUSE_HI
//VCN_MES_MBADADDR_LO
//VCN_MES_MBADADDR_HI
//VCN_MES_MIP_LO
//VCN_MES_MIP_HI
//VCN_MES_IC_OP_CNTL
#define VCN_MES_IC_OP_CNTL__INVALIDATE_CACHE__SHIFT                                                           0x0
#define VCN_MES_IC_OP_CNTL__PRIME_ICACHE__SHIFT                                                               0x4
#define VCN_MES_IC_OP_CNTL__INVALIDATE_CACHE_MASK                                                             0x00000001L
#define VCN_MES_IC_OP_CNTL__PRIME_ICACHE_MASK                                                                 0x00000010L
//VCN_MES_MCYCLE_LO
//VCN_MES_MCYCLE_HI
//VCN_MES_MTIME_LO
//VCN_MES_MTIME_HI
//VCN_MES_MINSTRET_LO
//VCN_MES_MINSTRET_HI
//VCN_MES_MISA_LO
//VCN_MES_MISA_HI
//VCN_MES_MVENDORID_LO
//VCN_MES_MVENDORID_HI
//VCN_MES_MARCHID_LO
//VCN_MES_MARCHID_HI
//VCN_MES_MIMPID_LO
//VCN_MES_MIMPID_HI
//VCN_MES_MHARTID_LO
//VCN_MES_MHARTID_HI
//VCN_MES_DC_BASE_CNTL
//VCN_MES_DC_OP_CNTL
//VCN_MES_MTIMECMP_LO
//VCN_MES_MTIMECMP_HI
//VCN_MES_GP0_LO
//VCN_MES_GP0_HI
//VCN_MES_GP1_LO
//VCN_MES_GP1_HI
//VCN_MES_GP2_LO
//VCN_MES_GP2_HI
//VCN_MES_GP3_LO
//VCN_MES_GP3_HI
//VCN_MES_GP4_LO
//VCN_MES_GP4_HI
//VCN_MES_GP5_LO
//VCN_MES_GP5_HI
//VCN_MES_GP6_LO
//VCN_MES_GP6_HI
//VCN_MES_GP7_LO
//VCN_MES_GP7_HI
//VCN_MES_GP8_LO
//VCN_MES_GP8_HI
//VCN_MES_GP9_LO
//VCN_MES_GP9_HI
//VCN_MES_DM_INDEX_ADDR
//VCN_MES_DM_INDEX_DATA
//VCN_MES_LOCAL_BASE0_LO
//VCN_MES_LOCAL_BASE0_HI
//VCN_MES_LOCAL_MASK0_LO
//VCN_MES_LOCAL_MASK0_HI
//VCN_MES_LOCAL_APERTURE
//VCN_MES_LOCAL_INSTR_BASE_LO
//VCN_MES_LOCAL_INSTR_BASE_HI
//VCN_MES_LOCAL_INSTR_MASK_LO
//VCN_MES_LOCAL_INSTR_MASK_HI
//VCN_MES_LOCAL_INSTR_APERTURE
//VCN_MES_LOCAL_SCRATCH_APERTURE
//VCN_MES_LOCAL_SCRATCH_BASE_LO
//VCN_MES_LOCAL_SCRATCH_BASE_HI
//VCN_MES_PERFCOUNT_CNTL
//VCN_MES_PENDING_INTERRUPT
//VCN_MES_PRGRM_CNTR_START_HI
//VCN_MES_INTERRUPT_DATA_16
//VCN_MES_INTERRUPT_DATA_17
//VCN_MES_INTERRUPT_DATA_18
//VCN_MES_INTERRUPT_DATA_19
//VCN_MES_INTERRUPT_DATA_20
//VCN_MES_INTERRUPT_DATA_21
//VCN_MES_INTERRUPT_DATA_22
//VCN_MES_INTERRUPT_DATA_23
//VCN_MES_INTERRUPT_DATA_24
//VCN_MES_INTERRUPT_DATA_25
//VCN_MES_INTERRUPT_DATA_26
//VCN_MES_INTERRUPT_DATA_27
//VCN_MES_INTERRUPT_DATA_28
//VCN_MES_INTERRUPT_DATA_29
//VCN_MES_INTERRUPT_DATA_30
//VCN_MES_INTERRUPT_DATA_31
//VCN_MES_DC_APERTURE0_BASE
//VCN_MES_DC_APERTURE0_MASK
//VCN_MES_DC_APERTURE0_CNTL
//VCN_MES_DC_APERTURE1_BASE
//VCN_MES_DC_APERTURE1_MASK
//VCN_MES_DC_APERTURE1_CNTL
//VCN_MES_DC_APERTURE2_BASE
//VCN_MES_DC_APERTURE2_MASK
//VCN_MES_DC_APERTURE2_CNTL
//VCN_MES_DC_APERTURE3_BASE
//VCN_MES_DC_APERTURE3_MASK
//VCN_MES_DC_APERTURE3_CNTL
//VCN_MES_DC_APERTURE4_BASE
//VCN_MES_DC_APERTURE4_MASK
//VCN_MES_DC_APERTURE4_CNTL
//VCN_MES_DC_APERTURE5_BASE
//VCN_MES_DC_APERTURE5_MASK
//VCN_MES_DC_APERTURE5_CNTL
//VCN_MES_DC_APERTURE6_BASE
//VCN_MES_DC_APERTURE6_MASK
//VCN_MES_DC_APERTURE6_CNTL
//VCN_MES_DC_APERTURE7_BASE
//VCN_MES_DC_APERTURE7_MASK
//VCN_MES_DC_APERTURE7_CNTL
//VCN_MES_DC_APERTURE8_BASE
//VCN_MES_DC_APERTURE8_MASK
//VCN_MES_DC_APERTURE8_CNTL
//VCN_MES_DC_APERTURE9_BASE
//VCN_MES_DC_APERTURE9_MASK
//VCN_MES_DC_APERTURE9_CNTL
//VCN_MES_DC_APERTURE10_BASE
//VCN_MES_DC_APERTURE10_MASK
//VCN_MES_DC_APERTURE10_CNTL
//VCN_MES_DC_APERTURE11_BASE
//VCN_MES_DC_APERTURE11_MASK
//VCN_MES_DC_APERTURE11_CNTL
//VCN_MES_DC_APERTURE12_BASE
//VCN_MES_DC_APERTURE12_MASK
//VCN_MES_DC_APERTURE12_CNTL
//VCN_MES_DC_APERTURE13_BASE
//VCN_MES_DC_APERTURE13_MASK
//VCN_MES_DC_APERTURE13_CNTL
//VCN_MES_DC_APERTURE14_BASE
//VCN_MES_DC_APERTURE14_MASK
//VCN_MES_DC_APERTURE14_CNTL
//VCN_MES_DC_APERTURE15_BASE
//VCN_MES_DC_APERTURE15_MASK
//VCN_MES_DC_APERTURE15_CNTL


// addressBlock: uvd_vcn_hypdec
//VCN_MES_IC_BASE_LO
//VCN_MES_MIBASE_LO
//VCN_MES_IC_BASE_HI
//VCN_MES_MIBASE_HI
//VCN_MES_IC_BASE_CNTL
#define VCN_MES_IC_BASE_CNTL__VMID__SHIFT                                                                     0x0
#define VCN_MES_IC_BASE_CNTL__EXE_DISABLE__SHIFT                                                              0x17
#define VCN_MES_IC_BASE_CNTL__CACHE_POLICY__SHIFT                                                             0x18
#define VCN_MES_IC_BASE_CNTL__VMID_MASK                                                                       0x0000000FL
#define VCN_MES_IC_BASE_CNTL__EXE_DISABLE_MASK                                                                0x00800000L
#define VCN_MES_IC_BASE_CNTL__CACHE_POLICY_MASK                                                               0x03000000L
//VCN_MES_DC_BASE_LO
//VCN_MES_MDBASE_LO
//VCN_MES_DC_BASE_HI
//VCN_MES_MDBASE_HI
//VCN_MES_MIBOUND_LO
//VCN_MES_MIBOUND_HI
//VCN_MES_MDBOUND_LO
//VCN_MES_MDBOUND_HI


// addressBlock: uvd_slmi_adpdec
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
//UVD_MMSCH_LMI_STATUS
//UMSCH_IOV_ACTIVE_FCN_ID
//UVD_UMSCH_LMI_STATUS


// addressBlock: uvdctxind
//UVD_CGC_MEM_CTRL
//UVD_CGC_CTRL2
//UVD_CGC_MEM_DS_CTRL
//UVD_CGC_MEM_SD_CTRL
//UVD_SW_SCRATCH_00
//UVD_SW_SCRATCH_01
//UVD_SW_SCRATCH_02
//UVD_SW_SCRATCH_03
//UVD_SW_SCRATCH_04
//UVD_SW_SCRATCH_05
//UVD_SW_SCRATCH_06
//UVD_SW_SCRATCH_07
//UVD_SW_SCRATCH_08
//UVD_SW_SCRATCH_09
//UVD_SW_SCRATCH_10
//UVD_SW_SCRATCH_11
//UVD_SW_SCRATCH_12
//UVD_SW_SCRATCH_13
//UVD_SW_SCRATCH_14
//UVD_SW_SCRATCH_15
//UVD_IH_SEM_CTRL
//UVD_MISC_FEATURE_CTL


// addressBlock: uvd_pg_indirect
//UVD_GPCNT0_CNTL
//UVD_GPCNT0_TARGET_LOWER
//UVD_GPCNT0_STATUS_LOWER
//UVD_GPCNT0_TARGET_UPPER
//UVD_GPCNT0_STATUS_UPPER
//UVD_GPCNT1_CNTL
//UVD_GPCNT1_TARGET_LOWER
//UVD_GPCNT1_STATUS_LOWER
//UVD_GPCNT1_TARGET_UPPER
//UVD_GPCNT1_STATUS_UPPER


// addressBlock: ecpu_indirect
//UVD_VCPU_CACHE_MISS_COUNTER_CTL
//UVD_VCPU_ICACHE_MISS_COUNTER
//UVD_VCPU_DCACHE_MISS_COUNTER
//UVD_VCPU_ICMISS_ADDR
//UVD_VCPU_DCMISS_ADDR
//UVD_VCPU_CACHE_MISS_CTRL1
//UVD_VCPU_CACHE_MISS_CTRL2
//UVD_VCPU_INSTR_CACHE_MISS_COUNT
//UVD_VCPU_CACHE_MISS1
//UVD_VCPU_CACHE_MISS2
//UVD_VCPU_CACHE_MISS3
//UVD_VCPU_DATA_CACHE_MISS_COUNT
//UVD_LMI_VCPU_EXT40_MODE


// addressBlock: lmi_adp_indirect
//UVD_LMI_CRC0
//UVD_LMI_CRC1
//UVD_LMI_CRC2
//UVD_LMI_CRC3
//UVD_LMI_CRC4
//UVD_LMI_CRC5
//UVD_LMI_CRC6
//UVD_LMI_CRC7
//UVD_LMI_CRC8
//UVD_LMI_CRC9
//UVD_LMI_CRC10
//UVD_LMI_CRC11
//UVD_LMI_CRC12
//UVD_LMI_CRC13
//UVD_LMI_CRC14
//UVD_LMI_CRC15
//UVD_LMI_UVD_SWAP_RD
//UVD_LMI_VMID_INTERNAL
//UVD_LMI_VMID_INTERNAL2
//UVD_LMI_CACHE_CTRL
//UVD_LMI_ARB_CTRL
//UVD_LMI_RD_BURST_CTRL
//UVD_LMI_WR_BURST_CTRL
//UVD_LMI_WR_COMB_CTRL
//UVD_LMI_ISOC_CTRL
//UVD_LMI_ISOC_PREF_BASE1
//UVD_LMI_ISOC_PREF_LIMIT1
//UVD_LMI_ISOC_PREF_BASE2
//UVD_LMI_ISOC_PREF_LIMIT2
//UVD_LMI_CLEAN_STATUS
//UVD_LMI_CLEAN_STATUS2
//UVD_LMI_WR_COMB_CTRL2
//UVD_LMI_UVD_SWAP_WR
//UVD_LMI_SCPU_VM0
//UVD_LMI_SCPU_VM1
//UVD_LMI_SWAP_CNTL2
//UVD_LMI_ADDR_EXT2
//UVD_LMI_MIF_BSP0_40BIT_BAR
//UVD_LMI_MIF_BSP1_40BIT_BAR
//UVD_LMI_MIF_BSP2_40BIT_BAR
//UVD_LMI_MIF_BSP3_40BIT_BAR
//UVD_LMI_MIF_BSP4_40BIT_BAR
//UVD_LMI_MIF_BSD0_40BIT_BAR
//UVD_LMI_MIF_BSD1_40BIT_BAR
//UVD_LMI_MIF_REF_40BIT_BAR
//UVD_LMI_MIF_GPGPU_40BIT_BAR
//UVD_LMI_MIF_RD_SWAP_CNTL
//UVD_LMI_MIF_RD_SWAP_CNTL2
//UVD_LMI_MIF_WR_SWAP_CNTL
//UVD_LMI_MIF_WR_SWAP_CNTL2
//UVD_LMI_VCPU_CACHE_40BIT_BAR
//UVD_LMI_MIF_CURR_LUMA_40BIT_BAR
//UVD_LMI_VCPU_NONCACHE_40BIT_BAR0
//UVD_LMI_VCPU_NONCACHE_40BIT_BAR1
//UVD_LMI_VCPU_NONCACHE_40BIT_BAR2
//UVD_LMI_VCPU_NONCACHE_40BIT_BAR3
//UVD_LMI_VCPU_NONCACHE_40BIT_BAR4
//UVD_LMI_VCPU_NONCACHE_40BIT_BAR5
//UVD_LMI_MIF_CURR_CHROMA_40BIT_BAR
//UVD_LMI_VCPU_NONCACHE_40BIT_BAR6
//UVD_LMI_VCPU_NONCACHE_40BIT_BAR7
//UVD_LMI_MIF_SWAP_WR
//UVD_LMI_MIF_SWAP_RD
//UVD_LMI_MIF_RD_COMB_EN
//UVD_LMI_MIF_DBW_40BIT_BAR
//UVD_LMI_DROP
//UVD_LMI_VMID_INTERNAL3
//UVD_LMI_MIF_RD_COHERENCY
//UVD_LMI_ISOC_PREF_BASE1_64BIT
//UVD_LMI_ISOC_PREF_LIMIT1_64BIT
//UVD_LMI_ISOC_PREF_BASE2_64BIT
//UVD_LMI_ISOC_PREF_LIMIT2_64BIT
//UVD_LMI_PREF_64BIT_BAR_LOW
//UVD_LMI_PREF_64BIT_BAR_HIGH
//UVD_LMI_RDCOMB
//UVD_LMI_MC_LAT_MON0
//UVD_LMI_MC_LAT_MON1
//UVD_LMI_MC_LAT_MON2
//UVD_LMI_MC_LAT_MON3
//UVD_LMI_MC_LAT_MON4
//UVD_LMI_MC_LAT_MON5
//UVD_LMI_MC_LAT_MON6
//UVD_LMI_MC_LAT_MON7
//UVD_LMI_MC_LAT_CFG0
//UVD_LMI_MC_LAT_CFG1
//UVD_LMI_MC_LAT_CFG2
//UVD_LMI_MC_LAT_CFG3
//UVD_LMI_VMID_INTERNAL4
//UVD_LMI_VCPU_NC2_64BIT_BAR_LOW
//UVD_LMI_VCPU_NC2_64BIT_BAR_HIGH
//UVD_LMI_VCPU_NC3_64BIT_BAR_LOW
//UVD_LMI_VCPU_NC3_64BIT_BAR_HIGH
//UVD_LMI_VCPU_NC4_64BIT_BAR_LOW
//UVD_LMI_VCPU_NC4_64BIT_BAR_HIGH
//UVD_LMI_VCPU_NC5_64BIT_BAR_LOW
//UVD_LMI_VCPU_NC5_64BIT_BAR_HIGH
//UVD_LMI_VCPU_NC6_64BIT_BAR_LOW
//UVD_LMI_VCPU_NC6_64BIT_BAR_HIGH
//UVD_LMI_VCPU_NC7_64BIT_BAR_LOW
//UVD_LMI_VCPU_NC7_64BIT_BAR_HIGH
//UVD_LMI_ATOMIC_USER0_WRITE_64BIT_BAR_LOW
//UVD_LMI_ATOMIC_USER0_WRITE_64BIT_BAR_HIGH
//UVD_LMI_ATOMIC_USER1_WRITE_64BIT_BAR_LOW
//UVD_LMI_ATOMIC_USER1_WRITE_64BIT_BAR_HIGH
//UVD_LMI_ATOMIC_USER2_WRITE_64BIT_BAR_LOW
//UVD_LMI_ATOMIC_USER2_WRITE_64BIT_BAR_HIGH
//UVD_LMI_ATOMIC_USER3_WRITE_64BIT_BAR_LOW
//UVD_LMI_ATOMIC_USER3_WRITE_64BIT_BAR_HIGH
//UVD_LMI_EXT40_MODE
//UVD_MEMCHECK2_SYS_INT_STAT
//UVD_MEMCHECK2_SYS_INT_ACK
//UVD_MEMCHECK2_VCPU_INT_STAT
//UVD_MEMCHECK2_VCPU_INT_ACK





#endif
