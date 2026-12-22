/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/vcn/vcn_4_0_3_sh_mask.h. */
/*
 * Copyright 2022 Advanced Micro Devices, Inc.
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
#ifndef _vcn_4_0_3_SH_MASK_HEADER


// addressBlock: aid_uvd0_uvddec
//UVD_TOP_CTRL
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
//UVD_VCPU_INT_STATUS
//UVD_VCPU_INT_ACK
//UVD_VCPU_INT_ROUTE
//UVD_DRV_FW_MSG
//UVD_FW_DRV_MSG_ACK
//UVD_SUVD_INT_EN
//UVD_SUVD_INT_STATUS
//UVD_SUVD_INT_ACK
//UVD_ENC_VCPU_INT_EN
//UVD_ENC_VCPU_INT_STATUS
//UVD_ENC_VCPU_INT_ACK
//UVD_MASTINT_EN
#define UVD_MASTINT_EN__VCPU_EN__SHIFT                                                                        0x1
#define UVD_MASTINT_EN__VCPU_EN_MASK                                                                          0x00000002L
#define UVD_MASTINT_EN__SYS_EN_MASK                                                                           0x00000004L
//UVD_SYS_INT_EN
#define UVD_SYS_INT_EN__RASCNTL_VCPU_VCODEC_EN_MASK                                                           0x04000000L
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
//UVD_VCPU_INT_STATUS2
//UVD_VCPU_INT_ACK2
//UVD_VCPU_INT_EN2
#define UVD_VCPU_INT_EN2__RASCNTL_VCPU_VCODEC_EN_MASK                                                         0x00000002L
//UVD_SUVD_CGC_STATUS2
//UVD_SUVD_INT_STATUS2
//UVD_SUVD_INT_EN2
//UVD_SUVD_INT_ACK2
//UVD_STATUS
#define UVD_STATUS__VCPU_REPORT__SHIFT                                                                        0x1
//UVD_ENC_PIPE_BUSY
//UVD_FW_POWER_STATUS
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


// addressBlock: aid_uvd0_ecpudec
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


// addressBlock: aid_uvd0_uvd_mpcdec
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


// addressBlock: aid_uvd0_uvd_rbcdec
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
//UVD_FW_SEMAPHORE_CNTL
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


// addressBlock: aid_uvd0_lmi_adpdec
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
//UVD_LMI_MPRD_DBW_64BIT_BAR_LOW
//UVD_LMI_MPRD_DBW_64BIT_BAR_HIGH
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
//UVD_ADP_ATOMIC_CONFIG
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
#define UVD_LMI_CTRL__DISABLE_ON_FWV_FAIL_MASK                                                                0x00100000L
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
//VCN_RAS_CNTL
#define VCN_RAS_CNTL__VCPU_VCODEC_IH_EN_MASK                                                                  0x00000001L
#define VCN_RAS_CNTL__VCPU_VCODEC_PMI_EN_MASK                                                                 0x00000010L
#define VCN_RAS_CNTL__VCPU_VCODEC_REARM_MASK                                                                  0x00000100L
#define VCN_RAS_CNTL__VCPU_VCODEC_STALL_EN_MASK                                                               0x00001000L


// addressBlock: aid_uvd0_uvd_jpeg0_jpegnpdec
//UVD_JPEG_CNTL
//UVD_JPEG_RB_BASE
//UVD_JPEG_RB_WPTR
//UVD_JPEG_RB_RPTR
//UVD_JPEG_RB_SIZE
//UVD_JPEG_DEC_CNT
//UVD_JPEG_SPS_INFO
//UVD_JPEG_SPS1_INFO
//UVD_JPEG_RE_TIMER
//UVD_JPEG_DEC_SCRATCH0
//UVD_JPEG_INT_EN
//UVD_JPEG_INT_STAT
//UVD_JPEG_TIER_CNTL0
//UVD_JPEG_TIER_CNTL1
//UVD_JPEG_TIER_CNTL2
//UVD_JPEG_TIER_STATUS


// addressBlock: aid_uvd0_uvd_jpeg_sclk0_jpegnpsclkdec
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
//UVD_JPEG_SCRATCH1
//UVD_JPEG_DEC_SOFT_RST

// addressBlock: aid_uvd0_vcn_edcc_dec
//VCN_UE_ERR_STATUS_LO_VIDD
//VCN_UE_ERR_STATUS_HI_VIDD
//VCN_UE_ERR_STATUS_LO_VIDV
//VCN_UE_ERR_STATUS_HI_VIDV
//VCN_CE_ERR_STATUS_LO_MMSCHD
//VCN_CE_ERR_STATUS_HI_MMSCHD
//VCN_UE_ERR_STATUS_LO_JPEG0S
//VCN_UE_ERR_STATUS_HI_JPEG0S
//VCN_UE_ERR_STATUS_LO_JPEG0D
//VCN_UE_ERR_STATUS_HI_JPEG0D
//VCN_UE_ERR_STATUS_LO_JPEG1S
//VCN_UE_ERR_STATUS_HI_JPEG1S
//VCN_UE_ERR_STATUS_LO_JPEG1D
//VCN_UE_ERR_STATUS_HI_JPEG1D
//VCN_UE_ERR_STATUS_LO_JPEG2S
//VCN_UE_ERR_STATUS_HI_JPEG2S
//VCN_UE_ERR_STATUS_LO_JPEG2D
//VCN_UE_ERR_STATUS_HI_JPEG2D
//VCN_UE_ERR_STATUS_LO_JPEG3S
//VCN_UE_ERR_STATUS_HI_JPEG3S
//VCN_UE_ERR_STATUS_LO_JPEG3D
//VCN_UE_ERR_STATUS_HI_JPEG3D
//VCN_UE_ERR_STATUS_LO_JPEG4S
//VCN_UE_ERR_STATUS_HI_JPEG4S
//VCN_UE_ERR_STATUS_LO_JPEG4D
//VCN_UE_ERR_STATUS_HI_JPEG4D
//VCN_UE_ERR_STATUS_LO_JPEG5S
//VCN_UE_ERR_STATUS_HI_JPEG5S
//VCN_UE_ERR_STATUS_LO_JPEG5D
//VCN_UE_ERR_STATUS_HI_JPEG5D
//VCN_UE_ERR_STATUS_LO_JPEG6S
//VCN_UE_ERR_STATUS_HI_JPEG6S
//VCN_UE_ERR_STATUS_LO_JPEG6D
//VCN_UE_ERR_STATUS_HI_JPEG6D
//VCN_UE_ERR_STATUS_LO_JPEG7S
//VCN_UE_ERR_STATUS_HI_JPEG7S
//VCN_UE_ERR_STATUS_LO_JPEG7D
//VCN_UE_ERR_STATUS_HI_JPEG7D

// addressBlock: aid_uvd0_uvd_jrbc0_uvd_jrbc_dec
//UVD_JRBC0_UVD_JRBC_RB_WPTR
//UVD_JRBC0_UVD_JRBC_RB_CNTL
//UVD_JRBC0_UVD_JRBC_IB_SIZE
//UVD_JRBC0_UVD_JRBC_URGENT_CNTL
//UVD_JRBC0_UVD_JRBC_RB_REF_DATA
//UVD_JRBC0_UVD_JRBC_RB_COND_RD_TIMER
//UVD_JRBC0_UVD_JRBC_SOFT_RESET
//UVD_JRBC0_UVD_JRBC_STATUS
#define UVD_JRBC0_UVD_JRBC_STATUS__RB_JOB_DONE_MASK                                                           0x00000001L
//UVD_JRBC0_UVD_JRBC_RB_RPTR
//UVD_JRBC0_UVD_JRBC_RB_BUF_STATUS
//UVD_JRBC0_UVD_JRBC_IB_BUF_STATUS
//UVD_JRBC0_UVD_JRBC_IB_SIZE_UPDATE
//UVD_JRBC0_UVD_JRBC_IB_COND_RD_TIMER
//UVD_JRBC0_UVD_JRBC_IB_REF_DATA
//UVD_JRBC0_UVD_JPEG_PREEMPT_CMD
//UVD_JRBC0_UVD_JPEG_PREEMPT_FENCE_DATA0
//UVD_JRBC0_UVD_JPEG_PREEMPT_FENCE_DATA1
//UVD_JRBC0_UVD_JRBC_RB_SIZE
//UVD_JRBC0_UVD_JRBC_SCRATCH0


// addressBlock: aid_uvd0_uvd_jmi0_uvd_jmi_dec
//UVD_JMI0_UVD_JPEG_DEC_PF_CTRL
//UVD_JMI0_UVD_LMI_JRBC_CTRL
//UVD_JMI0_UVD_LMI_JPEG_CTRL
//UVD_JMI0_JPEG_LMI_DROP
//UVD_JMI0_UVD_LMI_JRBC_IB_VMID
//UVD_JMI0_UVD_LMI_JRBC_RB_VMID
//UVD_JMI0_UVD_LMI_JPEG_VMID
//UVD_JMI0_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_LOW
//UVD_JMI0_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_HIGH
//UVD_JMI0_UVD_LMI_JRBC_RB_64BIT_BAR_LOW
//UVD_JMI0_UVD_LMI_JRBC_RB_64BIT_BAR_HIGH
//UVD_JMI0_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI0_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI0_UVD_LMI_JPEG_PREEMPT_VMID
//UVD_JMI0_UVD_JMI_DEC_SWAP_CNTL
//UVD_JMI0_UVD_JMI_ATOMIC_CNTL
//UVD_JMI0_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_LOW
//UVD_JMI0_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_HIGH
//UVD_JMI0_UVD_LMI_JPEG_READ_64BIT_BAR_LOW
//UVD_JMI0_UVD_LMI_JPEG_READ_64BIT_BAR_HIGH
//UVD_JMI0_UVD_LMI_JPEG_WRITE_64BIT_BAR_LOW
//UVD_JMI0_UVD_LMI_JPEG_WRITE_64BIT_BAR_HIGH
//UVD_JMI0_UVD_LMI_JRBC_IB_64BIT_BAR_LOW
//UVD_JMI0_UVD_LMI_JRBC_IB_64BIT_BAR_HIGH
//UVD_JMI0_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI0_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI0_UVD_JMI_ATOMIC_CNTL2


// addressBlock: aid_uvd0_uvd_jmi_common_dec
//UVD_JADP_MCIF_URGENT_CTRL
//UVD_JMI_URGENT_CTRL
//UVD_JMI_CTRL
//JPEG_MEMCHECK_CLAMPING_CNTL
//JPEG_MEMCHECK_SAFE_ADDR
//JPEG_MEMCHECK_SAFE_ADDR_64BIT
//UVD_JMI_LAT_CTRL
//UVD_JMI_LAT_CNTR
//UVD_JMI_AVG_LAT_CNTR
//UVD_JMI_PERFMON_CTRL
//UVD_JMI_PERFMON_COUNT_LO
//UVD_JMI_PERFMON_COUNT_HI
//UVD_JMI_CLEAN_STATUS
//UVD_JMI_CNTL
#define UVD_JMI_CNTL__SOFT_RESET_MASK                                                                         0x00000001L


// addressBlock: aid_uvd0_uvd_jpeg_common_dec
//JPEG_SOFT_RESET_STATUS
//JPEG_SYS_INT_EN
#define JPEG_SYS_INT_EN__DJRBC0_MASK                                                                          0x00000100L
//JPEG_SYS_INT_EN1
//JPEG_SYS_INT_STATUS
//JPEG_SYS_INT_STATUS1
//JPEG_SYS_INT_ACK
//JPEG_SYS_INT_ACK1
//JPEG_MEMCHECK_SYS_INT_EN
//JPEG_MEMCHECK_SYS_INT_EN1
//JPEG_MEMCHECK_SYS_INT_STAT
//JPEG_MEMCHECK_SYS_INT_STAT1
//JPEG_MEMCHECK_SYS_INT_STAT2
//JPEG_MEMCHECK_SYS_INT_ACK
//JPEG_MEMCHECK_SYS_INT_ACK1
//JPEG_MEMCHECK_SYS_INT_ACK2
//JPEG_MASTINT_EN
//JPEG_IH_CTRL
#define JPEG_IH_CTRL__IH_VMID__SHIFT                                                                          0x3
//JRBBM_ARB_CTRL


// addressBlock: aid_uvd0_uvd_jpeg_common_sclk_dec
//JPEG_CGC_GATE
#define JPEG_CGC_GATE__JPEG0_DEC_MASK                                                                         0x00000001L
#define JPEG_CGC_GATE__JPEG2_DEC_MASK                                                                         0x00000004L
#define JPEG_CGC_GATE__JPEG_ENC_MASK                                                                          0x00000100L
#define JPEG_CGC_GATE__JMCIF_MASK                                                                             0x00000200L
#define JPEG_CGC_GATE__JRBBM_MASK                                                                             0x00000400L
//JPEG_CGC_CTRL
#define JPEG_CGC_CTRL__DYN_CLOCK_MODE__SHIFT                                                                  0x0
#define JPEG_CGC_CTRL__CLK_GATE_DLY_TIMER__SHIFT                                                              0x1
#define JPEG_CGC_CTRL__CLK_OFF_DELAY__SHIFT                                                                   0x5
#define JPEG_CGC_CTRL__JPEG0_DEC_MODE__SHIFT                                                                  0x10
#define JPEG_CGC_CTRL__DYN_CLOCK_MODE_MASK                                                                    0x00000001L
#define JPEG_CGC_CTRL__JPEG0_DEC_MODE_MASK                                                                    0x00010000L
#define JPEG_CGC_CTRL__JPEG2_DEC_MODE_MASK                                                                    0x00040000L
#define JPEG_CGC_CTRL__JPEG_ENC_MODE_MASK                                                                     0x01000000L
#define JPEG_CGC_CTRL__JMCIF_MODE_MASK                                                                        0x02000000L
#define JPEG_CGC_CTRL__JRBBM_MODE_MASK                                                                        0x04000000L
//JPEG_CGC_STATUS
//JPEG_COMN_CGC_MEM_CTRL
//JPEG_DEC_CGC_MEM_CTRL
//JPEG_ENC_CGC_MEM_CTRL
//JPEG_PERF_BANK_CONF
//JPEG_PERF_BANK_EVENT_SEL
//JPEG_PERF_BANK_COUNT0
//JPEG_PERF_BANK_COUNT1
//JPEG_PERF_BANK_COUNT2
//JPEG_PERF_BANK_COUNT3


// addressBlock: aid_uvd0_uvd_pg_dec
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
//UVD_MC_EJPEG_RD_SPACE
//UVD_MC_EJPEG_WR_SPACE
//UVD_PG_IND_INDEX
//UVD_PG_IND_DATA
//CC_UVD_HARVESTING
#define CC_UVD_HARVESTING__UVD_DISABLE_MASK                                                                   0x00000002L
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
//UVD_REG_FILTER_EN
//UVD_SECURITY_REG_VIO_REPORT
//UVD_FW_VERSION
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
//UVD_RAS_VCPU_VCODEC_STATUS
#define UVD_RAS_VCPU_VCODEC_STATUS__POISONED_PF__SHIFT                                                        0x1f
#define UVD_RAS_VCPU_VCODEC_STATUS__POISONED_PF_MASK                                                          0x80000000L
//UVD_RAS_MMSCH_FATAL_ERROR
//UVD_RAS_JPEG0_STATUS
#define UVD_RAS_JPEG0_STATUS__POISONED_PF__SHIFT                                                              0x1f
#define UVD_RAS_JPEG0_STATUS__POISONED_PF_MASK                                                                0x80000000L
//UVD_RAS_JPEG1_STATUS
#define UVD_RAS_JPEG1_STATUS__POISONED_PF__SHIFT                                                              0x1f
#define UVD_RAS_JPEG1_STATUS__POISONED_PF_MASK                                                                0x80000000L
//UVD_RAS_CNTL_PMI_ARB
//UVD_SCRATCH15
//VCN_JPEG_DB_CTRL1
//VCN_JPEG_DB_CTRL2
//VCN_JPEG_DB_CTRL3
//VCN_JPEG_DB_CTRL4
//VCN_JPEG_DB_CTRL5
//VCN_JPEG_DB_CTRL6
//VCN_JPEG_DB_CTRL7
//UVD_SCRATCH32
//UVD_VERSION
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


// addressBlock: aid_uvd0_mmsch_dec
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


// addressBlock: aid_uvd0_slmi_adpdec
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
//VCN_RAS_CNTL_MMSCH


// addressBlock: aid_uvd0_uvd_jrbc1_uvd_jrbc_dec
//UVD_JRBC1_UVD_JRBC_RB_WPTR
//UVD_JRBC1_UVD_JRBC_RB_CNTL
//UVD_JRBC1_UVD_JRBC_IB_SIZE
//UVD_JRBC1_UVD_JRBC_URGENT_CNTL
//UVD_JRBC1_UVD_JRBC_RB_REF_DATA
//UVD_JRBC1_UVD_JRBC_RB_COND_RD_TIMER
//UVD_JRBC1_UVD_JRBC_SOFT_RESET
//UVD_JRBC1_UVD_JRBC_STATUS
//UVD_JRBC1_UVD_JRBC_RB_RPTR
//UVD_JRBC1_UVD_JRBC_RB_BUF_STATUS
//UVD_JRBC1_UVD_JRBC_IB_BUF_STATUS
//UVD_JRBC1_UVD_JRBC_IB_SIZE_UPDATE
//UVD_JRBC1_UVD_JRBC_IB_COND_RD_TIMER
//UVD_JRBC1_UVD_JRBC_IB_REF_DATA
//UVD_JRBC1_UVD_JPEG_PREEMPT_CMD
//UVD_JRBC1_UVD_JPEG_PREEMPT_FENCE_DATA0
//UVD_JRBC1_UVD_JPEG_PREEMPT_FENCE_DATA1
//UVD_JRBC1_UVD_JRBC_RB_SIZE
//UVD_JRBC1_UVD_JRBC_SCRATCH0


// addressBlock: aid_uvd0_uvd_jrbc2_uvd_jrbc_dec
//UVD_JRBC2_UVD_JRBC_RB_WPTR
//UVD_JRBC2_UVD_JRBC_RB_CNTL
//UVD_JRBC2_UVD_JRBC_IB_SIZE
//UVD_JRBC2_UVD_JRBC_URGENT_CNTL
//UVD_JRBC2_UVD_JRBC_RB_REF_DATA
//UVD_JRBC2_UVD_JRBC_RB_COND_RD_TIMER
//UVD_JRBC2_UVD_JRBC_SOFT_RESET
//UVD_JRBC2_UVD_JRBC_STATUS
//UVD_JRBC2_UVD_JRBC_RB_RPTR
//UVD_JRBC2_UVD_JRBC_RB_BUF_STATUS
//UVD_JRBC2_UVD_JRBC_IB_BUF_STATUS
//UVD_JRBC2_UVD_JRBC_IB_SIZE_UPDATE
//UVD_JRBC2_UVD_JRBC_IB_COND_RD_TIMER
//UVD_JRBC2_UVD_JRBC_IB_REF_DATA
//UVD_JRBC2_UVD_JPEG_PREEMPT_CMD
//UVD_JRBC2_UVD_JPEG_PREEMPT_FENCE_DATA0
//UVD_JRBC2_UVD_JPEG_PREEMPT_FENCE_DATA1
//UVD_JRBC2_UVD_JRBC_RB_SIZE
//UVD_JRBC2_UVD_JRBC_SCRATCH0


// addressBlock: aid_uvd0_uvd_jrbc3_uvd_jrbc_dec
//UVD_JRBC3_UVD_JRBC_RB_WPTR
//UVD_JRBC3_UVD_JRBC_RB_CNTL
//UVD_JRBC3_UVD_JRBC_IB_SIZE
//UVD_JRBC3_UVD_JRBC_URGENT_CNTL
//UVD_JRBC3_UVD_JRBC_RB_REF_DATA
//UVD_JRBC3_UVD_JRBC_RB_COND_RD_TIMER
//UVD_JRBC3_UVD_JRBC_SOFT_RESET
//UVD_JRBC3_UVD_JRBC_STATUS
//UVD_JRBC3_UVD_JRBC_RB_RPTR
//UVD_JRBC3_UVD_JRBC_RB_BUF_STATUS
//UVD_JRBC3_UVD_JRBC_IB_BUF_STATUS
//UVD_JRBC3_UVD_JRBC_IB_SIZE_UPDATE
//UVD_JRBC3_UVD_JRBC_IB_COND_RD_TIMER
//UVD_JRBC3_UVD_JRBC_IB_REF_DATA
//UVD_JRBC3_UVD_JPEG_PREEMPT_CMD
//UVD_JRBC3_UVD_JPEG_PREEMPT_FENCE_DATA0
//UVD_JRBC3_UVD_JPEG_PREEMPT_FENCE_DATA1
//UVD_JRBC3_UVD_JRBC_RB_SIZE
//UVD_JRBC3_UVD_JRBC_SCRATCH0


// addressBlock: aid_uvd0_uvd_jrbc4_uvd_jrbc_dec
//UVD_JRBC4_UVD_JRBC_RB_WPTR
//UVD_JRBC4_UVD_JRBC_RB_CNTL
//UVD_JRBC4_UVD_JRBC_IB_SIZE
//UVD_JRBC4_UVD_JRBC_URGENT_CNTL
//UVD_JRBC4_UVD_JRBC_RB_REF_DATA
//UVD_JRBC4_UVD_JRBC_RB_COND_RD_TIMER
//UVD_JRBC4_UVD_JRBC_SOFT_RESET
//UVD_JRBC4_UVD_JRBC_STATUS
//UVD_JRBC4_UVD_JRBC_RB_RPTR
//UVD_JRBC4_UVD_JRBC_RB_BUF_STATUS
//UVD_JRBC4_UVD_JRBC_IB_BUF_STATUS
//UVD_JRBC4_UVD_JRBC_IB_SIZE_UPDATE
//UVD_JRBC4_UVD_JRBC_IB_COND_RD_TIMER
//UVD_JRBC4_UVD_JRBC_IB_REF_DATA
//UVD_JRBC4_UVD_JPEG_PREEMPT_CMD
//UVD_JRBC4_UVD_JPEG_PREEMPT_FENCE_DATA0
//UVD_JRBC4_UVD_JPEG_PREEMPT_FENCE_DATA1
//UVD_JRBC4_UVD_JRBC_RB_SIZE
//UVD_JRBC4_UVD_JRBC_SCRATCH0


// addressBlock: aid_uvd0_uvd_jrbc5_uvd_jrbc_dec
//UVD_JRBC5_UVD_JRBC_RB_WPTR
//UVD_JRBC5_UVD_JRBC_RB_CNTL
//UVD_JRBC5_UVD_JRBC_IB_SIZE
//UVD_JRBC5_UVD_JRBC_URGENT_CNTL
//UVD_JRBC5_UVD_JRBC_RB_REF_DATA
//UVD_JRBC5_UVD_JRBC_RB_COND_RD_TIMER
//UVD_JRBC5_UVD_JRBC_SOFT_RESET
//UVD_JRBC5_UVD_JRBC_STATUS
//UVD_JRBC5_UVD_JRBC_RB_RPTR
//UVD_JRBC5_UVD_JRBC_RB_BUF_STATUS
//UVD_JRBC5_UVD_JRBC_IB_BUF_STATUS
//UVD_JRBC5_UVD_JRBC_IB_SIZE_UPDATE
//UVD_JRBC5_UVD_JRBC_IB_COND_RD_TIMER
//UVD_JRBC5_UVD_JRBC_IB_REF_DATA
//UVD_JRBC5_UVD_JPEG_PREEMPT_CMD
//UVD_JRBC5_UVD_JPEG_PREEMPT_FENCE_DATA0
//UVD_JRBC5_UVD_JPEG_PREEMPT_FENCE_DATA1
//UVD_JRBC5_UVD_JRBC_RB_SIZE
//UVD_JRBC5_UVD_JRBC_SCRATCH0


// addressBlock: aid_uvd0_uvd_jrbc6_uvd_jrbc_dec
//UVD_JRBC6_UVD_JRBC_RB_WPTR
//UVD_JRBC6_UVD_JRBC_RB_CNTL
//UVD_JRBC6_UVD_JRBC_IB_SIZE
//UVD_JRBC6_UVD_JRBC_URGENT_CNTL
//UVD_JRBC6_UVD_JRBC_RB_REF_DATA
//UVD_JRBC6_UVD_JRBC_RB_COND_RD_TIMER
//UVD_JRBC6_UVD_JRBC_SOFT_RESET
//UVD_JRBC6_UVD_JRBC_STATUS
//UVD_JRBC6_UVD_JRBC_RB_RPTR
//UVD_JRBC6_UVD_JRBC_RB_BUF_STATUS
//UVD_JRBC6_UVD_JRBC_IB_BUF_STATUS
//UVD_JRBC6_UVD_JRBC_IB_SIZE_UPDATE
//UVD_JRBC6_UVD_JRBC_IB_COND_RD_TIMER
//UVD_JRBC6_UVD_JRBC_IB_REF_DATA
//UVD_JRBC6_UVD_JPEG_PREEMPT_CMD
//UVD_JRBC6_UVD_JPEG_PREEMPT_FENCE_DATA0
//UVD_JRBC6_UVD_JPEG_PREEMPT_FENCE_DATA1
//UVD_JRBC6_UVD_JRBC_RB_SIZE
//UVD_JRBC6_UVD_JRBC_SCRATCH0


// addressBlock: aid_uvd0_uvd_jrbc7_uvd_jrbc_dec
//UVD_JRBC7_UVD_JRBC_RB_WPTR
//UVD_JRBC7_UVD_JRBC_RB_CNTL
//UVD_JRBC7_UVD_JRBC_IB_SIZE
//UVD_JRBC7_UVD_JRBC_URGENT_CNTL
//UVD_JRBC7_UVD_JRBC_RB_REF_DATA
//UVD_JRBC7_UVD_JRBC_RB_COND_RD_TIMER
//UVD_JRBC7_UVD_JRBC_SOFT_RESET
//UVD_JRBC7_UVD_JRBC_STATUS
//UVD_JRBC7_UVD_JRBC_RB_RPTR
//UVD_JRBC7_UVD_JRBC_RB_BUF_STATUS
//UVD_JRBC7_UVD_JRBC_IB_BUF_STATUS
//UVD_JRBC7_UVD_JRBC_IB_SIZE_UPDATE
//UVD_JRBC7_UVD_JRBC_IB_COND_RD_TIMER
//UVD_JRBC7_UVD_JRBC_IB_REF_DATA
//UVD_JRBC7_UVD_JPEG_PREEMPT_CMD
//UVD_JRBC7_UVD_JPEG_PREEMPT_FENCE_DATA0
//UVD_JRBC7_UVD_JPEG_PREEMPT_FENCE_DATA1
//UVD_JRBC7_UVD_JRBC_RB_SIZE
//UVD_JRBC7_UVD_JRBC_SCRATCH0


// addressBlock: aid_uvd0_uvd_jmi1_uvd_jmi_dec
//UVD_JMI1_UVD_JPEG_DEC_PF_CTRL
//UVD_JMI1_UVD_LMI_JRBC_CTRL
//UVD_JMI1_UVD_LMI_JPEG_CTRL
//UVD_JMI1_JPEG_LMI_DROP
//UVD_JMI1_UVD_LMI_JRBC_IB_VMID
//UVD_JMI1_UVD_LMI_JRBC_RB_VMID
//UVD_JMI1_UVD_LMI_JPEG_VMID
//UVD_JMI1_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_LOW
//UVD_JMI1_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_HIGH
//UVD_JMI1_UVD_LMI_JRBC_RB_64BIT_BAR_LOW
//UVD_JMI1_UVD_LMI_JRBC_RB_64BIT_BAR_HIGH
//UVD_JMI1_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI1_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI1_UVD_LMI_JPEG_PREEMPT_VMID
//UVD_JMI1_UVD_JMI_DEC_SWAP_CNTL
//UVD_JMI1_UVD_JMI_ATOMIC_CNTL
//UVD_JMI1_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_LOW
//UVD_JMI1_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_HIGH
//UVD_JMI1_UVD_LMI_JPEG_READ_64BIT_BAR_LOW
//UVD_JMI1_UVD_LMI_JPEG_READ_64BIT_BAR_HIGH
//UVD_JMI1_UVD_LMI_JPEG_WRITE_64BIT_BAR_LOW
//UVD_JMI1_UVD_LMI_JPEG_WRITE_64BIT_BAR_HIGH
//UVD_JMI1_UVD_LMI_JRBC_IB_64BIT_BAR_LOW
//UVD_JMI1_UVD_LMI_JRBC_IB_64BIT_BAR_HIGH
//UVD_JMI1_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI1_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI1_UVD_JMI_ATOMIC_CNTL2


// addressBlock: aid_uvd0_uvd_jmi2_uvd_jmi_dec
//UVD_JMI2_UVD_JPEG_DEC_PF_CTRL
//UVD_JMI2_UVD_LMI_JRBC_CTRL
//UVD_JMI2_UVD_LMI_JPEG_CTRL
//UVD_JMI2_JPEG_LMI_DROP
//UVD_JMI2_UVD_LMI_JRBC_IB_VMID
//UVD_JMI2_UVD_LMI_JRBC_RB_VMID
//UVD_JMI2_UVD_LMI_JPEG_VMID
//UVD_JMI2_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_LOW
//UVD_JMI2_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_HIGH
//UVD_JMI2_UVD_LMI_JRBC_RB_64BIT_BAR_LOW
//UVD_JMI2_UVD_LMI_JRBC_RB_64BIT_BAR_HIGH
//UVD_JMI2_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI2_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI2_UVD_LMI_JPEG_PREEMPT_VMID
//UVD_JMI2_UVD_JMI_DEC_SWAP_CNTL
//UVD_JMI2_UVD_JMI_ATOMIC_CNTL
//UVD_JMI2_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_LOW
//UVD_JMI2_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_HIGH
//UVD_JMI2_UVD_LMI_JPEG_READ_64BIT_BAR_LOW
//UVD_JMI2_UVD_LMI_JPEG_READ_64BIT_BAR_HIGH
//UVD_JMI2_UVD_LMI_JPEG_WRITE_64BIT_BAR_LOW
//UVD_JMI2_UVD_LMI_JPEG_WRITE_64BIT_BAR_HIGH
//UVD_JMI2_UVD_LMI_JRBC_IB_64BIT_BAR_LOW
//UVD_JMI2_UVD_LMI_JRBC_IB_64BIT_BAR_HIGH
//UVD_JMI2_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI2_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI2_UVD_JMI_ATOMIC_CNTL2


// addressBlock: aid_uvd0_uvd_jmi3_uvd_jmi_dec
//UVD_JMI3_UVD_JPEG_DEC_PF_CTRL
//UVD_JMI3_UVD_LMI_JRBC_CTRL
//UVD_JMI3_UVD_LMI_JPEG_CTRL
//UVD_JMI3_JPEG_LMI_DROP
//UVD_JMI3_UVD_LMI_JRBC_IB_VMID
//UVD_JMI3_UVD_LMI_JRBC_RB_VMID
//UVD_JMI3_UVD_LMI_JPEG_VMID
//UVD_JMI3_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_LOW
//UVD_JMI3_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_HIGH
//UVD_JMI3_UVD_LMI_JRBC_RB_64BIT_BAR_LOW
//UVD_JMI3_UVD_LMI_JRBC_RB_64BIT_BAR_HIGH
//UVD_JMI3_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI3_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI3_UVD_LMI_JPEG_PREEMPT_VMID
//UVD_JMI3_UVD_JMI_DEC_SWAP_CNTL
//UVD_JMI3_UVD_JMI_ATOMIC_CNTL
//UVD_JMI3_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_LOW
//UVD_JMI3_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_HIGH
//UVD_JMI3_UVD_LMI_JPEG_READ_64BIT_BAR_LOW
//UVD_JMI3_UVD_LMI_JPEG_READ_64BIT_BAR_HIGH
//UVD_JMI3_UVD_LMI_JPEG_WRITE_64BIT_BAR_LOW
//UVD_JMI3_UVD_LMI_JPEG_WRITE_64BIT_BAR_HIGH
//UVD_JMI3_UVD_LMI_JRBC_IB_64BIT_BAR_LOW
//UVD_JMI3_UVD_LMI_JRBC_IB_64BIT_BAR_HIGH
//UVD_JMI3_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI3_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI3_UVD_JMI_ATOMIC_CNTL2


// addressBlock: aid_uvd0_uvd_jmi4_uvd_jmi_dec
//UVD_JMI4_UVD_JPEG_DEC_PF_CTRL
//UVD_JMI4_UVD_LMI_JRBC_CTRL
//UVD_JMI4_UVD_LMI_JPEG_CTRL
//UVD_JMI4_JPEG_LMI_DROP
//UVD_JMI4_UVD_LMI_JRBC_IB_VMID
//UVD_JMI4_UVD_LMI_JRBC_RB_VMID
//UVD_JMI4_UVD_LMI_JPEG_VMID
//UVD_JMI4_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_LOW
//UVD_JMI4_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_HIGH
//UVD_JMI4_UVD_LMI_JRBC_RB_64BIT_BAR_LOW
//UVD_JMI4_UVD_LMI_JRBC_RB_64BIT_BAR_HIGH
//UVD_JMI4_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI4_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI4_UVD_LMI_JPEG_PREEMPT_VMID
//UVD_JMI4_UVD_JMI_DEC_SWAP_CNTL
//UVD_JMI4_UVD_JMI_ATOMIC_CNTL
//UVD_JMI4_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_LOW
//UVD_JMI4_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_HIGH
//UVD_JMI4_UVD_LMI_JPEG_READ_64BIT_BAR_LOW
//UVD_JMI4_UVD_LMI_JPEG_READ_64BIT_BAR_HIGH
//UVD_JMI4_UVD_LMI_JPEG_WRITE_64BIT_BAR_LOW
//UVD_JMI4_UVD_LMI_JPEG_WRITE_64BIT_BAR_HIGH
//UVD_JMI4_UVD_LMI_JRBC_IB_64BIT_BAR_LOW
//UVD_JMI4_UVD_LMI_JRBC_IB_64BIT_BAR_HIGH
//UVD_JMI4_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI4_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI4_UVD_JMI_ATOMIC_CNTL2


// addressBlock: aid_uvd0_uvd_jmi5_uvd_jmi_dec
//UVD_JMI5_UVD_JPEG_DEC_PF_CTRL
//UVD_JMI5_UVD_LMI_JRBC_CTRL
//UVD_JMI5_UVD_LMI_JPEG_CTRL
//UVD_JMI5_JPEG_LMI_DROP
//UVD_JMI5_UVD_LMI_JRBC_IB_VMID
//UVD_JMI5_UVD_LMI_JRBC_RB_VMID
//UVD_JMI5_UVD_LMI_JPEG_VMID
//UVD_JMI5_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_LOW
//UVD_JMI5_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_HIGH
//UVD_JMI5_UVD_LMI_JRBC_RB_64BIT_BAR_LOW
//UVD_JMI5_UVD_LMI_JRBC_RB_64BIT_BAR_HIGH
//UVD_JMI5_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI5_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI5_UVD_LMI_JPEG_PREEMPT_VMID
//UVD_JMI5_UVD_JMI_DEC_SWAP_CNTL
//UVD_JMI5_UVD_JMI_ATOMIC_CNTL
//UVD_JMI5_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_LOW
//UVD_JMI5_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_HIGH
//UVD_JMI5_UVD_LMI_JPEG_READ_64BIT_BAR_LOW
//UVD_JMI5_UVD_LMI_JPEG_READ_64BIT_BAR_HIGH
//UVD_JMI5_UVD_LMI_JPEG_WRITE_64BIT_BAR_LOW
//UVD_JMI5_UVD_LMI_JPEG_WRITE_64BIT_BAR_HIGH
//UVD_JMI5_UVD_LMI_JRBC_IB_64BIT_BAR_LOW
//UVD_JMI5_UVD_LMI_JRBC_IB_64BIT_BAR_HIGH
//UVD_JMI5_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI5_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI5_UVD_JMI_ATOMIC_CNTL2


// addressBlock: aid_uvd0_uvd_jmi6_uvd_jmi_dec
//UVD_JMI6_UVD_JPEG_DEC_PF_CTRL
//UVD_JMI6_UVD_LMI_JRBC_CTRL
//UVD_JMI6_UVD_LMI_JPEG_CTRL
//UVD_JMI6_JPEG_LMI_DROP
//UVD_JMI6_UVD_LMI_JRBC_IB_VMID
//UVD_JMI6_UVD_LMI_JRBC_RB_VMID
//UVD_JMI6_UVD_LMI_JPEG_VMID
//UVD_JMI6_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_LOW
//UVD_JMI6_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_HIGH
//UVD_JMI6_UVD_LMI_JRBC_RB_64BIT_BAR_LOW
//UVD_JMI6_UVD_LMI_JRBC_RB_64BIT_BAR_HIGH
//UVD_JMI6_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI6_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI6_UVD_LMI_JPEG_PREEMPT_VMID
//UVD_JMI6_UVD_JMI_DEC_SWAP_CNTL
//UVD_JMI6_UVD_JMI_ATOMIC_CNTL
//UVD_JMI6_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_LOW
//UVD_JMI6_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_HIGH
//UVD_JMI6_UVD_LMI_JPEG_READ_64BIT_BAR_LOW
//UVD_JMI6_UVD_LMI_JPEG_READ_64BIT_BAR_HIGH
//UVD_JMI6_UVD_LMI_JPEG_WRITE_64BIT_BAR_LOW
//UVD_JMI6_UVD_LMI_JPEG_WRITE_64BIT_BAR_HIGH
//UVD_JMI6_UVD_LMI_JRBC_IB_64BIT_BAR_LOW
//UVD_JMI6_UVD_LMI_JRBC_IB_64BIT_BAR_HIGH
//UVD_JMI6_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI6_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI6_UVD_JMI_ATOMIC_CNTL2


// addressBlock: aid_uvd0_uvd_jmi7_uvd_jmi_dec
//UVD_JMI7_UVD_JPEG_DEC_PF_CTRL
//UVD_JMI7_UVD_LMI_JRBC_CTRL
//UVD_JMI7_UVD_LMI_JPEG_CTRL
//UVD_JMI7_JPEG_LMI_DROP
//UVD_JMI7_UVD_LMI_JRBC_IB_VMID
//UVD_JMI7_UVD_LMI_JRBC_RB_VMID
//UVD_JMI7_UVD_LMI_JPEG_VMID
//UVD_JMI7_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_LOW
//UVD_JMI7_UVD_LMI_JPEG_PREEMPT_FENCE_64BIT_BAR_HIGH
//UVD_JMI7_UVD_LMI_JRBC_RB_64BIT_BAR_LOW
//UVD_JMI7_UVD_LMI_JRBC_RB_64BIT_BAR_HIGH
//UVD_JMI7_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI7_UVD_LMI_JRBC_RB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI7_UVD_LMI_JPEG_PREEMPT_VMID
//UVD_JMI7_UVD_JMI_DEC_SWAP_CNTL
//UVD_JMI7_UVD_JMI_ATOMIC_CNTL
//UVD_JMI7_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_LOW
//UVD_JMI7_UVD_JMI_ATOMIC_USER0_WRITE_64BIT_BAR_HIGH
//UVD_JMI7_UVD_LMI_JPEG_READ_64BIT_BAR_LOW
//UVD_JMI7_UVD_LMI_JPEG_READ_64BIT_BAR_HIGH
//UVD_JMI7_UVD_LMI_JPEG_WRITE_64BIT_BAR_LOW
//UVD_JMI7_UVD_LMI_JPEG_WRITE_64BIT_BAR_HIGH
//UVD_JMI7_UVD_LMI_JRBC_IB_64BIT_BAR_LOW
//UVD_JMI7_UVD_LMI_JRBC_IB_64BIT_BAR_HIGH
//UVD_JMI7_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_LOW
//UVD_JMI7_UVD_LMI_JRBC_IB_MEM_WR_64BIT_BAR_HIGH
//UVD_JMI7_UVD_JMI_ATOMIC_CNTL2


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


// addressBlock: lmi_adp_indirect
//UVD_LMI_CRC0
//UVD_LMI_CRC1
//UVD_LMI_CRC2
//UVD_LMI_CRC3
//UVD_LMI_CRC10
//UVD_LMI_CRC11
//UVD_LMI_CRC12
//UVD_LMI_CRC13
//UVD_LMI_CRC14
//UVD_LMI_CRC15
//UVD_LMI_SWAP_CNTL2
//UVD_MEMCHECK_SYS_INT_EN
//UVD_MEMCHECK_SYS_INT_STAT
//UVD_MEMCHECK_SYS_INT_ACK
//UVD_MEMCHECK_VCPU_INT_EN
//UVD_MEMCHECK_VCPU_INT_STAT
//UVD_MEMCHECK_VCPU_INT_ACK
//UVD_MEMCHECK2_SYS_INT_STAT
//UVD_MEMCHECK2_SYS_INT_ACK
//UVD_MEMCHECK2_VCPU_INT_STAT
//UVD_MEMCHECK2_VCPU_INT_ACK


#endif
