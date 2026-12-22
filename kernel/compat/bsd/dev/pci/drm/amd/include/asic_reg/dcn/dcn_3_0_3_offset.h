/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/dcn/dcn_3_0_3_offset.h. */
// SPDX-License-Identifier: MIT
/*
 * Copyright (C) 2021 Advanced Micro Devices, Inc.
 *
 * Authors: AMD
 */

#ifndef _dcn_3_0_3_OFFSET_HEADER

// addressBlock: dce_dc_mmhubbub_vga_dispdec
// base address: 0x0
#define mmVGA_RENDER_CONTROL                                                                           0x0000
#define mmVGA_RENDER_CONTROL_BASE_IDX                                                                  1
#define mmVGA_HDP_CONTROL                                                                              0x000a
#define mmVGA_HDP_CONTROL_BASE_IDX                                                                     1
#define mmD1VGA_CONTROL                                                                                0x000c
#define mmD1VGA_CONTROL_BASE_IDX                                                                       1
#define mmD2VGA_CONTROL                                                                                0x000e
#define mmD2VGA_CONTROL_BASE_IDX                                                                       1
#define mmVGA_TEST_CONTROL                                                                             0x0015
#define mmVGA_TEST_CONTROL_BASE_IDX                                                                    1
#define mmD3VGA_CONTROL                                                                                0x0038
#define mmD3VGA_CONTROL_BASE_IDX                                                                       1
#define mmD4VGA_CONTROL                                                                                0x0039
#define mmD4VGA_CONTROL_BASE_IDX                                                                       1
#define mmD5VGA_CONTROL                                                                                0x003a
#define mmD5VGA_CONTROL_BASE_IDX                                                                       1
#define mmD6VGA_CONTROL                                                                                0x003b
#define mmD6VGA_CONTROL_BASE_IDX                                                                       1


// addressBlock: dce_dc_dccg_dccg_dispdec
// base address: 0x0
#define mmPHYPLLA_PIXCLK_RESYNC_CNTL                                                                   0x0040
#define mmPHYPLLA_PIXCLK_RESYNC_CNTL_BASE_IDX                                                          1
#define mmPHYPLLB_PIXCLK_RESYNC_CNTL                                                                   0x0041
#define mmPHYPLLB_PIXCLK_RESYNC_CNTL_BASE_IDX                                                          1
#define mmREFCLK_CNTL                                                                                  0x0049
#define mmREFCLK_CNTL_BASE_IDX                                                                         1
#define mmDPREFCLK_CNTL                                                                                0x0058
#define mmMILLISECOND_TIME_BASE_DIV                                                                    0x0070
#define mmMILLISECOND_TIME_BASE_DIV_BASE_IDX                                                           1
#define mmDISPCLK_FREQ_CHANGE_CNTL                                                                     0x0071
#define mmDISPCLK_FREQ_CHANGE_CNTL_BASE_IDX                                                            1
#define mmDC_MEM_GLOBAL_PWR_REQ_CNTL                                                                   0x0072
#define mmDC_MEM_GLOBAL_PWR_REQ_CNTL_BASE_IDX                                                          1
#define mmDCCG_GATE_DISABLE_CNTL                                                                       0x0074
#define mmDCCG_GATE_DISABLE_CNTL_BASE_IDX                                                              1
#define mmMICROSECOND_TIME_BASE_DIV                                                                    0x007b
#define mmMICROSECOND_TIME_BASE_DIV_BASE_IDX                                                           1
#define mmDCCG_GATE_DISABLE_CNTL2                                                                      0x007c
#define mmDCCG_GATE_DISABLE_CNTL2_BASE_IDX                                                             1
#define mmOTG0_PIXEL_RATE_CNTL                                                                         0x0080
#define mmOTG0_PIXEL_RATE_CNTL_BASE_IDX                                                                1
#define mmDP_DTO0_PHASE                                                                                0x0081
#define mmDP_DTO0_PHASE_BASE_IDX                                                                       1
#define mmDP_DTO0_MODULO                                                                               0x0082
#define mmDP_DTO0_MODULO_BASE_IDX                                                                      1
#define mmOTG0_PHYPLL_PIXEL_RATE_CNTL                                                                  0x0083
#define mmOTG0_PHYPLL_PIXEL_RATE_CNTL_BASE_IDX                                                         1
#define mmOTG1_PIXEL_RATE_CNTL                                                                         0x0084
#define mmOTG1_PIXEL_RATE_CNTL_BASE_IDX                                                                1
#define mmDP_DTO1_PHASE                                                                                0x0085
#define mmDP_DTO1_PHASE_BASE_IDX                                                                       1
#define mmDP_DTO1_MODULO                                                                               0x0086
#define mmDP_DTO1_MODULO_BASE_IDX                                                                      1
#define mmOTG1_PHYPLL_PIXEL_RATE_CNTL                                                                  0x0087
#define mmOTG1_PHYPLL_PIXEL_RATE_CNTL_BASE_IDX                                                         1
#define mmDPPCLK0_DTO_PARAM                                                                            0x0099
#define mmDPPCLK0_DTO_PARAM_BASE_IDX                                                                   1
#define mmDPPCLK1_DTO_PARAM                                                                            0x009a
#define mmDPPCLK1_DTO_PARAM_BASE_IDX                                                                   1
#define mmSYMCLKA_CLOCK_ENABLE                                                                         0x00a0
#define mmSYMCLKA_CLOCK_ENABLE_BASE_IDX                                                                1
#define mmSYMCLKB_CLOCK_ENABLE                                                                         0x00a1
#define mmSYMCLKB_CLOCK_ENABLE_BASE_IDX                                                                1
#define mmDCCG_AUDIO_DTO_SOURCE                                                                        0x00ab
#define mmDCCG_AUDIO_DTO_SOURCE_BASE_IDX                                                               1
#define mmDCCG_AUDIO_DTO0_PHASE                                                                        0x00ac
#define mmDCCG_AUDIO_DTO0_PHASE_BASE_IDX                                                               1
#define mmDCCG_AUDIO_DTO0_MODULE                                                                       0x00ad
#define mmDCCG_AUDIO_DTO0_MODULE_BASE_IDX                                                              1
#define mmDCCG_AUDIO_DTO1_PHASE                                                                        0x00ae
#define mmDCCG_AUDIO_DTO1_PHASE_BASE_IDX                                                               1
#define mmDCCG_AUDIO_DTO1_MODULE                                                                       0x00af
#define mmDCCG_AUDIO_DTO1_MODULE_BASE_IDX                                                              1
#define mmDPPCLK_DTO_CTRL                                                                              0x00b6
#define mmDPPCLK_DTO_CTRL_BASE_IDX                                                                     1
#define mmPHYASYMCLK_CLOCK_CNTL                                                                        0x0052
#define mmPHYASYMCLK_CLOCK_CNTL_BASE_IDX                                                               2
#define mmPHYBSYMCLK_CLOCK_CNTL                                                                        0x0053
#define mmPHYBSYMCLK_CLOCK_CNTL_BASE_IDX                                                               2


// addressBlock: dce_dc_dccg_dccg_dfs_dispdec
// base address: 0x0
#define mmDENTIST_DISPCLK_CNTL                                                                         0x0064
#define mmDENTIST_DISPCLK_CNTL_BASE_IDX                                                                1


// addressBlock: dce_dc_dccg_dccg_dcperfmon0_dc_perfmon_dispdec
// base address: 0x0


// addressBlock: dce_dc_dmu_dmu_dcperfmon_dc_perfmon_dispdec
// base address: 0x2f8


// addressBlock: dce_dc_dmu_dmu_misc_dispdec
// base address: 0x0
#define mmCC_DC_PIPE_DIS                                                                               0x00ca
#define mmCC_DC_PIPE_DIS_BASE_IDX                                                                      2
#define mmDMU_MEM_PWR_CNTL                                                                             0x00cc
#define mmDMU_MEM_PWR_CNTL_BASE_IDX                                                                    2
#define mmSMU_INTERRUPT_CONTROL                                                                        0x00ce
#define mmSMU_INTERRUPT_CONTROL_BASE_IDX                                                               2


// addressBlock: dce_dc_dmu_dmcu_dispdec
// base address: 0x0
#define mmDMCU_CTRL                                                                                    0x00da
#define mmDMCU_CTRL_BASE_IDX                                                                           2
#define mmDMCU_STATUS                                                                                  0x00db
#define mmDMCU_STATUS_BASE_IDX                                                                         2
#define mmDMCU_RAM_ACCESS_CTRL                                                                         0x00e2
#define mmDMCU_RAM_ACCESS_CTRL_BASE_IDX                                                                2
#define mmDMCU_IRAM_WR_CTRL                                                                            0x00e7
#define mmDMCU_IRAM_WR_CTRL_BASE_IDX                                                                   2
#define mmDMCU_IRAM_WR_DATA                                                                            0x00e8
#define mmDMCU_IRAM_WR_DATA_BASE_IDX                                                                   2
#define mmDMCU_IRAM_RD_CTRL                                                                            0x00e9
#define mmDMCU_IRAM_RD_CTRL_BASE_IDX                                                                   2
#define mmDMCU_IRAM_RD_DATA                                                                            0x00ea
#define mmDMCU_IRAM_RD_DATA_BASE_IDX                                                                   2
#define mmDMCU_INTERRUPT_TO_UC_EN_MASK                                                                 0x00f1
#define mmDMCU_INTERRUPT_TO_UC_EN_MASK_BASE_IDX                                                        2
#define mmDC_DMCU_SCRATCH                                                                              0x00f5
#define mmDC_DMCU_SCRATCH_BASE_IDX                                                                     2
#define mmMASTER_COMM_DATA_REG1                                                                        0x00f9
#define mmMASTER_COMM_DATA_REG1_BASE_IDX                                                               2
#define mmMASTER_COMM_DATA_REG2                                                                        0x00fa
#define mmMASTER_COMM_DATA_REG2_BASE_IDX                                                               2
#define mmMASTER_COMM_DATA_REG3                                                                        0x00fb
#define mmMASTER_COMM_DATA_REG3_BASE_IDX                                                               2
#define mmMASTER_COMM_CMD_REG                                                                          0x00fc
#define mmMASTER_COMM_CMD_REG_BASE_IDX                                                                 2
#define mmMASTER_COMM_CNTL_REG                                                                         0x00fd
#define mmMASTER_COMM_CNTL_REG_BASE_IDX                                                                2
#define mmSLAVE_COMM_DATA_REG1                                                                         0x00fe
#define mmSLAVE_COMM_DATA_REG1_BASE_IDX                                                                2
#define mmSLAVE_COMM_DATA_REG2                                                                         0x00ff
#define mmSLAVE_COMM_DATA_REG2_BASE_IDX                                                                2
#define mmSLAVE_COMM_DATA_REG3                                                                         0x0100
#define mmSLAVE_COMM_DATA_REG3_BASE_IDX                                                                2
#define mmSLAVE_COMM_CMD_REG                                                                           0x0101
#define mmSLAVE_COMM_CMD_REG_BASE_IDX                                                                  2


// addressBlock: dce_dc_dmu_ihc_dispdec
// base address: 0x0
#define mmDISP_INTERRUPT_STATUS                                                                        0x012a
#define mmDISP_INTERRUPT_STATUS_CONTINUE                                                               0x012b
#define mmDISP_INTERRUPT_STATUS_CONTINUE2                                                              0x012c
#define mmDISP_INTERRUPT_STATUS_CONTINUE3                                                              0x012d
#define mmDISP_INTERRUPT_STATUS_CONTINUE4                                                              0x012e
#define mmDISP_INTERRUPT_STATUS_CONTINUE5                                                              0x012f


// addressBlock: dce_dc_dmu_fgsec_dispdec
// base address: 0x0


// addressBlock: dce_dc_dmu_rbbmif_dispdec
// base address: 0x0
#define mmRBBMIF_TIMEOUT                                                                               0x017f
#define mmRBBMIF_TIMEOUT_DIS                                                                           0x0183
#define mmRBBMIF_TIMEOUT_DIS_BASE_IDX                                                                  2
#define mmRBBMIF_TIMEOUT_DIS_2                                                                         0x0184
#define mmRBBMIF_TIMEOUT_DIS_2_BASE_IDX                                                                2


// addressBlock: dce_dc_dmu_dmcub_dispdec
// base address: 0x0
#define mmDMCUB_REGION4_OFFSET                                                                         0x0196
#define mmDMCUB_REGION4_OFFSET_BASE_IDX                                                                2
#define mmDMCUB_REGION4_OFFSET_HIGH                                                                    0x0197
#define mmDMCUB_REGION4_OFFSET_HIGH_BASE_IDX                                                           2
#define mmDMCUB_REGION5_OFFSET                                                                         0x0198
#define mmDMCUB_REGION5_OFFSET_BASE_IDX                                                                2
#define mmDMCUB_REGION5_OFFSET_HIGH                                                                    0x0199
#define mmDMCUB_REGION5_OFFSET_HIGH_BASE_IDX                                                           2
#define mmDMCUB_REGION4_TOP_ADDRESS                                                                    0x01a1
#define mmDMCUB_REGION4_TOP_ADDRESS_BASE_IDX                                                           2
#define mmDMCUB_REGION5_TOP_ADDRESS                                                                    0x01a2
#define mmDMCUB_REGION5_TOP_ADDRESS_BASE_IDX                                                           2
#define mmDMCUB_REGION3_CW0_BASE_ADDRESS                                                               0x01a5
#define mmDMCUB_REGION3_CW0_BASE_ADDRESS_BASE_IDX                                                      2
#define mmDMCUB_REGION3_CW1_BASE_ADDRESS                                                               0x01a6
#define mmDMCUB_REGION3_CW1_BASE_ADDRESS_BASE_IDX                                                      2
#define mmDMCUB_REGION3_CW2_BASE_ADDRESS                                                               0x01a7
#define mmDMCUB_REGION3_CW2_BASE_ADDRESS_BASE_IDX                                                      2
#define mmDMCUB_REGION3_CW3_BASE_ADDRESS                                                               0x01a8
#define mmDMCUB_REGION3_CW3_BASE_ADDRESS_BASE_IDX                                                      2
#define mmDMCUB_REGION3_CW4_BASE_ADDRESS                                                               0x01a9
#define mmDMCUB_REGION3_CW4_BASE_ADDRESS_BASE_IDX                                                      2
#define mmDMCUB_REGION3_CW5_BASE_ADDRESS                                                               0x01aa
#define mmDMCUB_REGION3_CW5_BASE_ADDRESS_BASE_IDX                                                      2
#define mmDMCUB_REGION3_CW6_BASE_ADDRESS                                                               0x01ab
#define mmDMCUB_REGION3_CW6_BASE_ADDRESS_BASE_IDX                                                      2
#define mmDMCUB_REGION3_CW7_BASE_ADDRESS                                                               0x01ac
#define mmDMCUB_REGION3_CW7_BASE_ADDRESS_BASE_IDX                                                      2
#define mmDMCUB_REGION3_CW0_TOP_ADDRESS                                                                0x01ad
#define mmDMCUB_REGION3_CW0_TOP_ADDRESS_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW1_TOP_ADDRESS                                                                0x01ae
#define mmDMCUB_REGION3_CW1_TOP_ADDRESS_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW2_TOP_ADDRESS                                                                0x01af
#define mmDMCUB_REGION3_CW2_TOP_ADDRESS_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW3_TOP_ADDRESS                                                                0x01b0
#define mmDMCUB_REGION3_CW3_TOP_ADDRESS_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW4_TOP_ADDRESS                                                                0x01b1
#define mmDMCUB_REGION3_CW4_TOP_ADDRESS_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW5_TOP_ADDRESS                                                                0x01b2
#define mmDMCUB_REGION3_CW5_TOP_ADDRESS_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW6_TOP_ADDRESS                                                                0x01b3
#define mmDMCUB_REGION3_CW6_TOP_ADDRESS_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW7_TOP_ADDRESS                                                                0x01b4
#define mmDMCUB_REGION3_CW7_TOP_ADDRESS_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW0_OFFSET                                                                     0x01b5
#define mmDMCUB_REGION3_CW0_OFFSET_BASE_IDX                                                            2
#define mmDMCUB_REGION3_CW0_OFFSET_HIGH                                                                0x01b6
#define mmDMCUB_REGION3_CW0_OFFSET_HIGH_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW1_OFFSET                                                                     0x01b7
#define mmDMCUB_REGION3_CW1_OFFSET_BASE_IDX                                                            2
#define mmDMCUB_REGION3_CW1_OFFSET_HIGH                                                                0x01b8
#define mmDMCUB_REGION3_CW1_OFFSET_HIGH_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW2_OFFSET                                                                     0x01b9
#define mmDMCUB_REGION3_CW2_OFFSET_BASE_IDX                                                            2
#define mmDMCUB_REGION3_CW2_OFFSET_HIGH                                                                0x01ba
#define mmDMCUB_REGION3_CW2_OFFSET_HIGH_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW3_OFFSET                                                                     0x01bb
#define mmDMCUB_REGION3_CW3_OFFSET_BASE_IDX                                                            2
#define mmDMCUB_REGION3_CW3_OFFSET_HIGH                                                                0x01bc
#define mmDMCUB_REGION3_CW3_OFFSET_HIGH_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW4_OFFSET                                                                     0x01bd
#define mmDMCUB_REGION3_CW4_OFFSET_BASE_IDX                                                            2
#define mmDMCUB_REGION3_CW4_OFFSET_HIGH                                                                0x01be
#define mmDMCUB_REGION3_CW4_OFFSET_HIGH_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW5_OFFSET                                                                     0x01bf
#define mmDMCUB_REGION3_CW5_OFFSET_BASE_IDX                                                            2
#define mmDMCUB_REGION3_CW5_OFFSET_HIGH                                                                0x01c0
#define mmDMCUB_REGION3_CW5_OFFSET_HIGH_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW6_OFFSET                                                                     0x01c1
#define mmDMCUB_REGION3_CW6_OFFSET_BASE_IDX                                                            2
#define mmDMCUB_REGION3_CW6_OFFSET_HIGH                                                                0x01c2
#define mmDMCUB_REGION3_CW6_OFFSET_HIGH_BASE_IDX                                                       2
#define mmDMCUB_REGION3_CW7_OFFSET                                                                     0x01c3
#define mmDMCUB_REGION3_CW7_OFFSET_BASE_IDX                                                            2
#define mmDMCUB_REGION3_CW7_OFFSET_HIGH                                                                0x01c4
#define mmDMCUB_REGION3_CW7_OFFSET_HIGH_BASE_IDX                                                       2
#define mmDMCUB_INTERRUPT_ENABLE                                                                       0x01c5
#define mmDMCUB_INTERRUPT_ENABLE_BASE_IDX                                                              2
#define mmDMCUB_INTERRUPT_ACK                                                                          0x01c6
#define mmDMCUB_INTERRUPT_ACK_BASE_IDX                                                                 2
#define mmDMCUB_INST_FETCH_FAULT_ADDR                                                                  0x01cc
#define mmDMCUB_INST_FETCH_FAULT_ADDR_BASE_IDX                                                         2
#define mmDMCUB_DATA_WRITE_FAULT_ADDR                                                                  0x01cd
#define mmDMCUB_DATA_WRITE_FAULT_ADDR_BASE_IDX                                                         2
#define mmDMCUB_SEC_CNTL                                                                               0x01ce
#define mmDMCUB_SEC_CNTL_BASE_IDX                                                                      2
#define mmDMCUB_MEM_CNTL                                                                               0x01cf
#define mmDMCUB_MEM_CNTL_BASE_IDX                                                                      2
#define mmDMCUB_INBOX0_SIZE                                                                            0x01d1
#define mmDMCUB_INBOX0_SIZE_BASE_IDX                                                                   2
#define mmDMCUB_INBOX0_WPTR                                                                            0x01d2
#define mmDMCUB_INBOX0_WPTR_BASE_IDX                                                                   2
#define mmDMCUB_INBOX0_RPTR                                                                            0x01d3
#define mmDMCUB_INBOX0_RPTR_BASE_IDX                                                                   2
#define mmDMCUB_INBOX1_BASE_ADDRESS                                                                    0x01d4
#define mmDMCUB_INBOX1_BASE_ADDRESS_BASE_IDX                                                           2
#define mmDMCUB_INBOX1_SIZE                                                                            0x01d5
#define mmDMCUB_INBOX1_SIZE_BASE_IDX                                                                   2
#define mmDMCUB_INBOX1_WPTR                                                                            0x01d6
#define mmDMCUB_INBOX1_WPTR_BASE_IDX                                                                   2
#define mmDMCUB_INBOX1_RPTR                                                                            0x01d7
#define mmDMCUB_INBOX1_RPTR_BASE_IDX                                                                   2
#define mmDMCUB_OUTBOX0_BASE_ADDRESS                                                                   0x01d8
#define mmDMCUB_OUTBOX0_BASE_ADDRESS_BASE_IDX                                                          2
#define mmDMCUB_OUTBOX0_SIZE                                                                           0x01d9
#define mmDMCUB_OUTBOX0_SIZE_BASE_IDX                                                                  2
#define mmDMCUB_OUTBOX0_WPTR                                                                           0x01da
#define mmDMCUB_OUTBOX0_WPTR_BASE_IDX                                                                  2
#define mmDMCUB_OUTBOX0_RPTR                                                                           0x01db
#define mmDMCUB_OUTBOX0_RPTR_BASE_IDX                                                                  2
#define mmDMCUB_OUTBOX1_BASE_ADDRESS                                                                   0x01dc
#define mmDMCUB_OUTBOX1_BASE_ADDRESS_BASE_IDX                                                          2
#define mmDMCUB_OUTBOX1_SIZE                                                                           0x01dd
#define mmDMCUB_OUTBOX1_SIZE_BASE_IDX                                                                  2
#define mmDMCUB_OUTBOX1_WPTR                                                                           0x01de
#define mmDMCUB_OUTBOX1_WPTR_BASE_IDX                                                                  2
#define mmDMCUB_OUTBOX1_RPTR                                                                           0x01df
#define mmDMCUB_OUTBOX1_RPTR_BASE_IDX                                                                  2
#define mmDMCUB_SCRATCH0                                                                               0x01e3
#define mmDMCUB_SCRATCH0_BASE_IDX                                                                      2
#define mmDMCUB_SCRATCH1                                                                               0x01e4
#define mmDMCUB_SCRATCH1_BASE_IDX                                                                      2
#define mmDMCUB_SCRATCH2                                                                               0x01e5
#define mmDMCUB_SCRATCH2_BASE_IDX                                                                      2
#define mmDMCUB_SCRATCH3                                                                               0x01e6
#define mmDMCUB_SCRATCH3_BASE_IDX                                                                      2
#define mmDMCUB_SCRATCH4                                                                               0x01e7
#define mmDMCUB_SCRATCH4_BASE_IDX                                                                      2
#define mmDMCUB_SCRATCH5                                                                               0x01e8
#define mmDMCUB_SCRATCH5_BASE_IDX                                                                      2
#define mmDMCUB_SCRATCH6                                                                               0x01e9
#define mmDMCUB_SCRATCH6_BASE_IDX                                                                      2
#define mmDMCUB_SCRATCH7                                                                               0x01ea
#define mmDMCUB_SCRATCH7_BASE_IDX                                                                      2
#define mmDMCUB_SCRATCH8                                                                               0x01eb
#define mmDMCUB_SCRATCH8_BASE_IDX                                                                      2
#define mmDMCUB_SCRATCH9                                                                               0x01ec
#define mmDMCUB_SCRATCH9_BASE_IDX                                                                      2
#define mmDMCUB_SCRATCH10                                                                              0x01ed
#define mmDMCUB_SCRATCH10_BASE_IDX                                                                     2
#define mmDMCUB_SCRATCH11                                                                              0x01ee
#define mmDMCUB_SCRATCH11_BASE_IDX                                                                     2
#define mmDMCUB_SCRATCH12                                                                              0x01ef
#define mmDMCUB_SCRATCH12_BASE_IDX                                                                     2
#define mmDMCUB_SCRATCH13                                                                              0x01f0
#define mmDMCUB_SCRATCH13_BASE_IDX                                                                     2
#define mmDMCUB_SCRATCH14                                                                              0x01f1
#define mmDMCUB_SCRATCH14_BASE_IDX                                                                     2
#define mmDMCUB_SCRATCH15                                                                              0x01f2
#define mmDMCUB_SCRATCH15_BASE_IDX                                                                     2
#define mmDMCUB_CNTL                                                                                   0x01f6
#define mmDMCUB_CNTL_BASE_IDX                                                                          2
#define mmDMCUB_GPINT_DATAIN1                                                                          0x01f8
#define mmDMCUB_GPINT_DATAIN1_BASE_IDX                                                                 2
#define mmDMCUB_UNDEFINED_ADDRESS_FAULT_ADDR                                                           0x01fa
#define mmDMCUB_UNDEFINED_ADDRESS_FAULT_ADDR_BASE_IDX                                                  2
#define mmDMCUB_TIMER_CURRENT                                                                          0x01fd
#define mmDMCUB_TIMER_CURRENT_BASE_IDX                                                                 2


// addressBlock: dce_dc_mmhubbub_mcif_wb0_dispdec
// base address: 0x0
#define mmMCIF_WB_BUFMGR_SW_CONTROL                                                                    0x0272
#define mmMCIF_WB_BUFMGR_SW_CONTROL_BASE_IDX                                                           2
#define mmMCIF_WB_BUFMGR_STATUS                                                                        0x0274
#define mmMCIF_WB_BUFMGR_STATUS_BASE_IDX                                                               2
#define mmMCIF_WB_BUF_PITCH                                                                            0x0275
#define mmMCIF_WB_BUF_PITCH_BASE_IDX                                                                   2
#define mmMCIF_WB_BUF_1_STATUS                                                                         0x0276
#define mmMCIF_WB_BUF_1_STATUS_BASE_IDX                                                                2
#define mmMCIF_WB_BUF_1_STATUS2                                                                        0x0277
#define mmMCIF_WB_BUF_1_STATUS2_BASE_IDX                                                               2
#define mmMCIF_WB_BUF_2_STATUS                                                                         0x0278
#define mmMCIF_WB_BUF_2_STATUS_BASE_IDX                                                                2
#define mmMCIF_WB_BUF_2_STATUS2                                                                        0x0279
#define mmMCIF_WB_BUF_2_STATUS2_BASE_IDX                                                               2
#define mmMCIF_WB_BUF_3_STATUS                                                                         0x027a
#define mmMCIF_WB_BUF_3_STATUS_BASE_IDX                                                                2
#define mmMCIF_WB_BUF_3_STATUS2                                                                        0x027b
#define mmMCIF_WB_BUF_3_STATUS2_BASE_IDX                                                               2
#define mmMCIF_WB_BUF_4_STATUS                                                                         0x027c
#define mmMCIF_WB_BUF_4_STATUS_BASE_IDX                                                                2
#define mmMCIF_WB_BUF_4_STATUS2                                                                        0x027d
#define mmMCIF_WB_BUF_4_STATUS2_BASE_IDX                                                               2
#define mmMCIF_WB_ARBITRATION_CONTROL                                                                  0x027e
#define mmMCIF_WB_ARBITRATION_CONTROL_BASE_IDX                                                         2
#define mmMCIF_WB_SCLK_CHANGE                                                                          0x027f
#define mmMCIF_WB_SCLK_CHANGE_BASE_IDX                                                                 2
#define mmMCIF_WB_BUF_1_ADDR_Y                                                                         0x0282
#define mmMCIF_WB_BUF_1_ADDR_Y_BASE_IDX                                                                2
#define mmMCIF_WB_BUF_1_ADDR_C                                                                         0x0284
#define mmMCIF_WB_BUF_1_ADDR_C_BASE_IDX                                                                2
#define mmMCIF_WB_BUF_2_ADDR_Y                                                                         0x0286
#define mmMCIF_WB_BUF_2_ADDR_Y_BASE_IDX                                                                2
#define mmMCIF_WB_BUF_2_ADDR_C                                                                         0x0288
#define mmMCIF_WB_BUF_2_ADDR_C_BASE_IDX                                                                2
#define mmMCIF_WB_BUF_3_ADDR_Y                                                                         0x028a
#define mmMCIF_WB_BUF_3_ADDR_Y_BASE_IDX                                                                2
#define mmMCIF_WB_BUF_3_ADDR_C                                                                         0x028c
#define mmMCIF_WB_BUF_3_ADDR_C_BASE_IDX                                                                2
#define mmMCIF_WB_BUF_4_ADDR_Y                                                                         0x028e
#define mmMCIF_WB_BUF_4_ADDR_Y_BASE_IDX                                                                2
#define mmMCIF_WB_BUF_4_ADDR_C                                                                         0x0290
#define mmMCIF_WB_BUF_4_ADDR_C_BASE_IDX                                                                2
#define mmMCIF_WB_BUFMGR_VCE_CONTROL                                                                   0x0292
#define mmMCIF_WB_BUFMGR_VCE_CONTROL_BASE_IDX                                                          2
#define mmMCIF_WB_NB_PSTATE_CONTROL                                                                    0x0293
#define mmMCIF_WB_NB_PSTATE_CONTROL_BASE_IDX                                                           2
#define mmMCIF_WB_CLOCK_GATER_CONTROL                                                                  0x0294
#define mmMCIF_WB_CLOCK_GATER_CONTROL_BASE_IDX                                                         2
#define mmMCIF_WB_SELF_REFRESH_CONTROL                                                                 0x0296
#define mmMCIF_WB_SELF_REFRESH_CONTROL_BASE_IDX                                                        2
#define mmMULTI_LEVEL_QOS_CTRL                                                                         0x0297
#define mmMULTI_LEVEL_QOS_CTRL_BASE_IDX                                                                2
#define mmMCIF_WB_BUF_LUMA_SIZE                                                                        0x0299
#define mmMCIF_WB_BUF_LUMA_SIZE_BASE_IDX                                                               2
#define mmMCIF_WB_BUF_CHROMA_SIZE                                                                      0x029a
#define mmMCIF_WB_BUF_CHROMA_SIZE_BASE_IDX                                                             2
#define mmMCIF_WB_BUF_1_ADDR_Y_HIGH                                                                    0x029b
#define mmMCIF_WB_BUF_1_ADDR_Y_HIGH_BASE_IDX                                                           2
#define mmMCIF_WB_BUF_1_ADDR_C_HIGH                                                                    0x029c
#define mmMCIF_WB_BUF_1_ADDR_C_HIGH_BASE_IDX                                                           2
#define mmMCIF_WB_BUF_2_ADDR_Y_HIGH                                                                    0x029d
#define mmMCIF_WB_BUF_2_ADDR_Y_HIGH_BASE_IDX                                                           2
#define mmMCIF_WB_BUF_2_ADDR_C_HIGH                                                                    0x029e
#define mmMCIF_WB_BUF_2_ADDR_C_HIGH_BASE_IDX                                                           2
#define mmMCIF_WB_BUF_3_ADDR_Y_HIGH                                                                    0x029f
#define mmMCIF_WB_BUF_3_ADDR_Y_HIGH_BASE_IDX                                                           2
#define mmMCIF_WB_BUF_3_ADDR_C_HIGH                                                                    0x02a0
#define mmMCIF_WB_BUF_3_ADDR_C_HIGH_BASE_IDX                                                           2
#define mmMCIF_WB_BUF_4_ADDR_Y_HIGH                                                                    0x02a1
#define mmMCIF_WB_BUF_4_ADDR_Y_HIGH_BASE_IDX                                                           2
#define mmMCIF_WB_BUF_4_ADDR_C_HIGH                                                                    0x02a2
#define mmMCIF_WB_BUF_4_ADDR_C_HIGH_BASE_IDX                                                           2
#define mmMCIF_WB_BUF_1_RESOLUTION                                                                     0x02a3
#define mmMCIF_WB_BUF_1_RESOLUTION_BASE_IDX                                                            2
#define mmMCIF_WB_BUF_2_RESOLUTION                                                                     0x02a4
#define mmMCIF_WB_BUF_2_RESOLUTION_BASE_IDX                                                            2
#define mmMCIF_WB_BUF_3_RESOLUTION                                                                     0x02a5
#define mmMCIF_WB_BUF_3_RESOLUTION_BASE_IDX                                                            2
#define mmMCIF_WB_BUF_4_RESOLUTION                                                                     0x02a6
#define mmMCIF_WB_BUF_4_RESOLUTION_BASE_IDX                                                            2
#define mmMCIF_WB_DRAM_SPEED_CHANGE_DURATION_VBI                                                       0x02a7
#define mmMCIF_WB_DRAM_SPEED_CHANGE_DURATION_VBI_BASE_IDX                                              2


// addressBlock: dce_dc_mmhubbub_mmhubbub_dispdec
// base address: 0x0
#define mmMCIF_WB_NB_PSTATE_LATENCY_WATERMARK                                                          0x02aa
#define mmMCIF_WB_NB_PSTATE_LATENCY_WATERMARK_BASE_IDX                                                 2
#define mmMCIF_WB_WATERMARK                                                                            0x02ab
#define mmMCIF_WB_WATERMARK_BASE_IDX                                                                   2
#define mmMMHUBBUB_WARMUP_CONTROL_STATUS                                                               0x02ad
#define mmMMHUBBUB_WARMUP_CONTROL_STATUS_BASE_IDX                                                      2
#define mmMMHUBBUB_WARMUP_BASE_ADDR_LOW                                                                0x02ae
#define mmMMHUBBUB_WARMUP_BASE_ADDR_LOW_BASE_IDX                                                       2
#define mmMMHUBBUB_WARMUP_BASE_ADDR_HIGH                                                               0x02af
#define mmMMHUBBUB_WARMUP_BASE_ADDR_HIGH_BASE_IDX                                                      2
#define mmMMHUBBUB_WARMUP_ADDR_REGION                                                                  0x02b0
#define mmMMHUBBUB_WARMUP_ADDR_REGION_BASE_IDX                                                         2
#define mmMMHUBBUB_MEM_PWR_CNTL                                                                        0x033f
#define mmMMHUBBUB_MEM_PWR_CNTL_BASE_IDX                                                               2
#define mmMMHUBBUB_SOFT_RESET                                                                          0x0341
#define mmMMHUBBUB_SOFT_RESET_BASE_IDX                                                                 2


// addressBlock: dce_dc_mmhubbub_vgaif_dispdec
// base address: 0x0


// addressBlock: dce_dc_mmhubbub_mmhubbub_dcperfmon_dc_perfmon_dispdec
// base address: 0xd48


// addressBlock: dce_dc_hda_azf0stream0_dispdec
// base address: 0x0


// addressBlock: dce_dc_hda_azf0stream1_dispdec
// base address: 0x8


// addressBlock: dce_dc_hda_azf0stream2_dispdec
// base address: 0x10


// addressBlock: dce_dc_hda_azf0stream3_dispdec
// base address: 0x18


// addressBlock: dce_dc_hda_azf0stream4_dispdec
// base address: 0x20


// addressBlock: dce_dc_hda_azf0stream5_dispdec
// base address: 0x28


// addressBlock: dce_dc_hda_azf0stream6_dispdec
// base address: 0x30


// addressBlock: dce_dc_hda_azf0stream7_dispdec
// base address: 0x38


// addressBlock: dce_dc_hda_az_misc_dispdec
// base address: 0x0


// addressBlock: dce_dc_hda_az_dcperfmon_dc_perfmon_dispdec
// base address: 0xde8


// addressBlock: dce_dc_hda_azf0endpoint0_dispdec
// base address: 0x0
#define mmAZF0ENDPOINT0_AZALIA_F0_CODEC_ENDPOINT_INDEX                                                 0x0386
#define mmAZF0ENDPOINT0_AZALIA_F0_CODEC_ENDPOINT_INDEX_BASE_IDX                                        2
#define mmAZF0ENDPOINT0_AZALIA_F0_CODEC_ENDPOINT_DATA                                                  0x0387
#define mmAZF0ENDPOINT0_AZALIA_F0_CODEC_ENDPOINT_DATA_BASE_IDX                                         2


// addressBlock: dce_dc_hda_azf0endpoint1_dispdec
// base address: 0x18
#define mmAZF0ENDPOINT1_AZALIA_F0_CODEC_ENDPOINT_INDEX                                                 0x038c
#define mmAZF0ENDPOINT1_AZALIA_F0_CODEC_ENDPOINT_INDEX_BASE_IDX                                        2
#define mmAZF0ENDPOINT1_AZALIA_F0_CODEC_ENDPOINT_DATA                                                  0x038d
#define mmAZF0ENDPOINT1_AZALIA_F0_CODEC_ENDPOINT_DATA_BASE_IDX                                         2


// addressBlock: dce_dc_hda_azf0endpoint2_dispdec
// base address: 0x30
#define mmAZF0ENDPOINT2_AZALIA_F0_CODEC_ENDPOINT_INDEX                                                 0x0392
#define mmAZF0ENDPOINT2_AZALIA_F0_CODEC_ENDPOINT_INDEX_BASE_IDX                                        2
#define mmAZF0ENDPOINT2_AZALIA_F0_CODEC_ENDPOINT_DATA                                                  0x0393
#define mmAZF0ENDPOINT2_AZALIA_F0_CODEC_ENDPOINT_DATA_BASE_IDX                                         2


// addressBlock: dce_dc_hda_azf0endpoint3_dispdec
// base address: 0x48
#define mmAZF0ENDPOINT3_AZALIA_F0_CODEC_ENDPOINT_INDEX                                                 0x0398
#define mmAZF0ENDPOINT3_AZALIA_F0_CODEC_ENDPOINT_INDEX_BASE_IDX                                        2
#define mmAZF0ENDPOINT3_AZALIA_F0_CODEC_ENDPOINT_DATA                                                  0x0399
#define mmAZF0ENDPOINT3_AZALIA_F0_CODEC_ENDPOINT_DATA_BASE_IDX                                         2


// addressBlock: dce_dc_hda_azf0endpoint4_dispdec
// base address: 0x60
#define mmAZF0ENDPOINT4_AZALIA_F0_CODEC_ENDPOINT_INDEX                                                 0x039e
#define mmAZF0ENDPOINT4_AZALIA_F0_CODEC_ENDPOINT_INDEX_BASE_IDX                                        2
#define mmAZF0ENDPOINT4_AZALIA_F0_CODEC_ENDPOINT_DATA                                                  0x039f
#define mmAZF0ENDPOINT4_AZALIA_F0_CODEC_ENDPOINT_DATA_BASE_IDX                                         2


// addressBlock: dce_dc_hda_azf0endpoint5_dispdec
// base address: 0x78
#define mmAZF0ENDPOINT5_AZALIA_F0_CODEC_ENDPOINT_INDEX                                                 0x03a4
#define mmAZF0ENDPOINT5_AZALIA_F0_CODEC_ENDPOINT_INDEX_BASE_IDX                                        2
#define mmAZF0ENDPOINT5_AZALIA_F0_CODEC_ENDPOINT_DATA                                                  0x03a5
#define mmAZF0ENDPOINT5_AZALIA_F0_CODEC_ENDPOINT_DATA_BASE_IDX                                         2


// addressBlock: dce_dc_hda_azf0endpoint6_dispdec
// base address: 0x90
#define mmAZF0ENDPOINT6_AZALIA_F0_CODEC_ENDPOINT_INDEX                                                 0x03aa
#define mmAZF0ENDPOINT6_AZALIA_F0_CODEC_ENDPOINT_INDEX_BASE_IDX                                        2
#define mmAZF0ENDPOINT6_AZALIA_F0_CODEC_ENDPOINT_DATA                                                  0x03ab
#define mmAZF0ENDPOINT6_AZALIA_F0_CODEC_ENDPOINT_DATA_BASE_IDX                                         2


// addressBlock: dce_dc_hda_azf0endpoint7_dispdec
// base address: 0xa8


// addressBlock: dce_dc_hda_azf0controller_dispdec
// base address: 0x0
#define mmAZALIA_CONTROLLER_CLOCK_GATING                                                               0x03c2
#define mmAZALIA_CONTROLLER_CLOCK_GATING_BASE_IDX                                                      2
#define mmAZALIA_AUDIO_DTO                                                                             0x03c3
#define mmAZALIA_AUDIO_DTO_BASE_IDX                                                                    2


// addressBlock: dce_dc_hda_azf0root_dispdec
// base address: 0x0
#define mmAZALIA_F0_CODEC_FUNCTION_PARAMETER_SUPPORTED_SIZE_RATES                                      0x040b
#define mmAZALIA_F0_CODEC_FUNCTION_PARAMETER_SUPPORTED_SIZE_RATES_BASE_IDX                             2
#define mmAZALIA_F0_CODEC_FUNCTION_PARAMETER_STREAM_FORMATS                                            0x040c
#define mmAZALIA_F0_CODEC_FUNCTION_PARAMETER_STREAM_FORMATS_BASE_IDX                                   2
#define mmAZALIA_F0_CODEC_FUNCTION_PARAMETER_POWER_STATES                                              0x040d
#define mmAZALIA_F0_CODEC_FUNCTION_PARAMETER_POWER_STATES_BASE_IDX                                     2


// addressBlock: dce_dc_hda_azf0stream8_dispdec
// base address: 0x320


// addressBlock: dce_dc_hda_azf0stream9_dispdec
// base address: 0x328


// addressBlock: dce_dc_hda_azf0stream10_dispdec
// base address: 0x330


// addressBlock: dce_dc_hda_azf0stream11_dispdec
// base address: 0x338


// addressBlock: dce_dc_hda_azf0stream12_dispdec
// base address: 0x340


// addressBlock: dce_dc_hda_azf0stream13_dispdec
// base address: 0x348


// addressBlock: dce_dc_hda_azf0stream14_dispdec
// base address: 0x350


// addressBlock: dce_dc_hda_azf0stream15_dispdec
// base address: 0x358


// addressBlock: dce_dc_hda_azf0inputendpoint0_dispdec
// base address: 0x0


// addressBlock: dce_dc_hda_azf0inputendpoint1_dispdec
// base address: 0x10


// addressBlock: dce_dc_hda_azf0inputendpoint2_dispdec
// base address: 0x20


// addressBlock: dce_dc_hda_azf0inputendpoint3_dispdec
// base address: 0x30


// addressBlock: dce_dc_hda_azf0inputendpoint4_dispdec
// base address: 0x40


// addressBlock: dce_dc_hda_azf0inputendpoint5_dispdec
// base address: 0x50


// addressBlock: dce_dc_hda_azf0inputendpoint6_dispdec
// base address: 0x60


// addressBlock: dce_dc_hda_azf0inputendpoint7_dispdec
// base address: 0x70


// addressBlock: dce_dc_dchubbub_hubbub_sdpif_dispdec
// base address: 0x0
#define mmDCN_VM_FB_LOCATION_BASE                                                                      0x0493
#define mmDCN_VM_FB_LOCATION_BASE_BASE_IDX                                                             2
#define mmDCN_VM_FB_LOCATION_TOP                                                                       0x0494
#define mmDCN_VM_FB_LOCATION_TOP_BASE_IDX                                                              2
#define mmDCN_VM_FB_OFFSET                                                                             0x0495
#define mmDCN_VM_FB_OFFSET_BASE_IDX                                                                    2
#define mmDCN_VM_AGP_BOT                                                                               0x0496
#define mmDCN_VM_AGP_BOT_BASE_IDX                                                                      2
#define mmDCN_VM_AGP_TOP                                                                               0x0497
#define mmDCN_VM_AGP_TOP_BASE_IDX                                                                      2
#define mmDCN_VM_AGP_BASE                                                                              0x0498
#define mmDCN_VM_AGP_BASE_BASE_IDX                                                                     2


// addressBlock: dce_dc_dchubbub_hubbub_ret_path_dispdec
// base address: 0x0
#define mmDCHUBBUB_CRC_CTRL                                                                            0x04f1
#define mmDCHUBBUB_CRC_CTRL_BASE_IDX                                                                   2


// addressBlock: dce_dc_dchubbub_hubbub_dispdec
// base address: 0x0
#define mmDCHUBBUB_ARB_DF_REQ_OUTSTAND                                                                 0x0505
#define mmDCHUBBUB_ARB_DF_REQ_OUTSTAND_BASE_IDX                                                        2
#define mmDCHUBBUB_ARB_SAT_LEVEL                                                                       0x0506
#define mmDCHUBBUB_ARB_SAT_LEVEL_BASE_IDX                                                              2
#define mmDCHUBBUB_ARB_DRAM_STATE_CNTL                                                                 0x0508
#define mmDCHUBBUB_ARB_DRAM_STATE_CNTL_BASE_IDX                                                        2
#define mmDCHUBBUB_ARB_DATA_URGENCY_WATERMARK_A                                                        0x0509
#define mmDCHUBBUB_ARB_DATA_URGENCY_WATERMARK_A_BASE_IDX                                               2
#define mmDCHUBBUB_ARB_REFCYC_PER_TRIP_TO_MEMORY_A                                                     0x050a
#define mmDCHUBBUB_ARB_REFCYC_PER_TRIP_TO_MEMORY_A_BASE_IDX                                            2
#define mmDCHUBBUB_ARB_ALLOW_SR_ENTER_WATERMARK_A                                                      0x050b
#define mmDCHUBBUB_ARB_ALLOW_SR_ENTER_WATERMARK_A_BASE_IDX                                             2
#define mmDCHUBBUB_ARB_ALLOW_SR_EXIT_WATERMARK_A                                                       0x050c
#define mmDCHUBBUB_ARB_ALLOW_SR_EXIT_WATERMARK_A_BASE_IDX                                              2
#define mmDCHUBBUB_ARB_ALLOW_DRAM_CLK_CHANGE_WATERMARK_A                                               0x050d
#define mmDCHUBBUB_ARB_ALLOW_DRAM_CLK_CHANGE_WATERMARK_A_BASE_IDX                                      2
#define mmDCHUBBUB_ARB_DATA_URGENCY_WATERMARK_B                                                        0x050e
#define mmDCHUBBUB_ARB_DATA_URGENCY_WATERMARK_B_BASE_IDX                                               2
#define mmDCHUBBUB_ARB_REFCYC_PER_TRIP_TO_MEMORY_B                                                     0x050f
#define mmDCHUBBUB_ARB_REFCYC_PER_TRIP_TO_MEMORY_B_BASE_IDX                                            2
#define mmDCHUBBUB_ARB_ALLOW_SR_ENTER_WATERMARK_B                                                      0x0510
#define mmDCHUBBUB_ARB_ALLOW_SR_ENTER_WATERMARK_B_BASE_IDX                                             2
#define mmDCHUBBUB_ARB_ALLOW_SR_EXIT_WATERMARK_B                                                       0x0511
#define mmDCHUBBUB_ARB_ALLOW_SR_EXIT_WATERMARK_B_BASE_IDX                                              2
#define mmDCHUBBUB_ARB_ALLOW_DRAM_CLK_CHANGE_WATERMARK_B                                               0x0512
#define mmDCHUBBUB_ARB_ALLOW_DRAM_CLK_CHANGE_WATERMARK_B_BASE_IDX                                      2
#define mmDCHUBBUB_ARB_DATA_URGENCY_WATERMARK_C                                                        0x0513
#define mmDCHUBBUB_ARB_DATA_URGENCY_WATERMARK_C_BASE_IDX                                               2
#define mmDCHUBBUB_ARB_REFCYC_PER_TRIP_TO_MEMORY_C                                                     0x0514
#define mmDCHUBBUB_ARB_REFCYC_PER_TRIP_TO_MEMORY_C_BASE_IDX                                            2
#define mmDCHUBBUB_ARB_ALLOW_SR_ENTER_WATERMARK_C                                                      0x0515
#define mmDCHUBBUB_ARB_ALLOW_SR_ENTER_WATERMARK_C_BASE_IDX                                             2
#define mmDCHUBBUB_ARB_ALLOW_SR_EXIT_WATERMARK_C                                                       0x0516
#define mmDCHUBBUB_ARB_ALLOW_SR_EXIT_WATERMARK_C_BASE_IDX                                              2
#define mmDCHUBBUB_ARB_ALLOW_DRAM_CLK_CHANGE_WATERMARK_C                                               0x0517
#define mmDCHUBBUB_ARB_ALLOW_DRAM_CLK_CHANGE_WATERMARK_C_BASE_IDX                                      2
#define mmDCHUBBUB_ARB_DATA_URGENCY_WATERMARK_D                                                        0x0518
#define mmDCHUBBUB_ARB_DATA_URGENCY_WATERMARK_D_BASE_IDX                                               2
#define mmDCHUBBUB_ARB_REFCYC_PER_TRIP_TO_MEMORY_D                                                     0x0519
#define mmDCHUBBUB_ARB_REFCYC_PER_TRIP_TO_MEMORY_D_BASE_IDX                                            2
#define mmDCHUBBUB_ARB_ALLOW_SR_ENTER_WATERMARK_D                                                      0x051a
#define mmDCHUBBUB_ARB_ALLOW_SR_ENTER_WATERMARK_D_BASE_IDX                                             2
#define mmDCHUBBUB_ARB_ALLOW_SR_EXIT_WATERMARK_D                                                       0x051b
#define mmDCHUBBUB_ARB_ALLOW_SR_EXIT_WATERMARK_D_BASE_IDX                                              2
#define mmDCHUBBUB_ARB_ALLOW_DRAM_CLK_CHANGE_WATERMARK_D                                               0x051c
#define mmDCHUBBUB_ARB_ALLOW_DRAM_CLK_CHANGE_WATERMARK_D_BASE_IDX                                      2
#define mmDCHUBBUB_ARB_WATERMARK_CHANGE_CNTL                                                           0x051d
#define mmDCHUBBUB_ARB_WATERMARK_CHANGE_CNTL_BASE_IDX                                                  2
#define mmDCHUBBUB_GLOBAL_TIMER_CNTL                                                                   0x051f
#define mmDCHUBBUB_GLOBAL_TIMER_CNTL_BASE_IDX                                                          2
#define mmVTG0_CONTROL                                                                                 0x0528
#define mmVTG0_CONTROL_BASE_IDX                                                                        2
#define mmVTG1_CONTROL                                                                                 0x0529
#define mmVTG1_CONTROL_BASE_IDX                                                                        2
#define mmDCHUBBUB_SOFT_RESET                                                                          0x052e
#define mmDCHUBBUB_SOFT_RESET_BASE_IDX                                                                 2
#define mmDCFCLK_CNTL                                                                                  0x0530
#define mmDCFCLK_CNTL_BASE_IDX                                                                         2
#define mmDCHUBBUB_TEST_DEBUG_INDEX                                                                    0x053d
#define mmDCHUBBUB_TEST_DEBUG_INDEX_BASE_IDX                                                           2
#define mmDCHUBBUB_TEST_DEBUG_DATA                                                                     0x053e
#define mmDCHUBBUB_TEST_DEBUG_DATA_BASE_IDX                                                            2
#define mmDCHUBBUB_ARB_FRAC_URG_BW_NOM_A                                                               0x053f
#define mmDCHUBBUB_ARB_FRAC_URG_BW_NOM_A_BASE_IDX                                                      2
#define mmDCHUBBUB_ARB_FRAC_URG_BW_FLIP_A                                                              0x0540
#define mmDCHUBBUB_ARB_FRAC_URG_BW_FLIP_A_BASE_IDX                                                     2
#define mmDCHUBBUB_ARB_FRAC_URG_BW_NOM_B                                                               0x0541
#define mmDCHUBBUB_ARB_FRAC_URG_BW_NOM_B_BASE_IDX                                                      2
#define mmDCHUBBUB_ARB_FRAC_URG_BW_FLIP_B                                                              0x0542
#define mmDCHUBBUB_ARB_FRAC_URG_BW_FLIP_B_BASE_IDX                                                     2
#define mmDCHUBBUB_ARB_FRAC_URG_BW_NOM_C                                                               0x0543
#define mmDCHUBBUB_ARB_FRAC_URG_BW_NOM_C_BASE_IDX                                                      2
#define mmDCHUBBUB_ARB_FRAC_URG_BW_FLIP_C                                                              0x0544
#define mmDCHUBBUB_ARB_FRAC_URG_BW_FLIP_C_BASE_IDX                                                     2
#define mmDCHUBBUB_ARB_FRAC_URG_BW_NOM_D                                                               0x0545
#define mmDCHUBBUB_ARB_FRAC_URG_BW_NOM_D_BASE_IDX                                                      2
#define mmDCHUBBUB_ARB_FRAC_URG_BW_FLIP_D                                                              0x0546
#define mmDCHUBBUB_ARB_FRAC_URG_BW_FLIP_D_BASE_IDX                                                     2


// addressBlock: dce_dc_dchubbub_dchubbub_dcperfmon_dc_perfmon_dispdec
// base address: 0x1534


// addressBlock: dce_dc_dchubbub_hubbub_vmrq_if_dispdec
// base address: 0x0
#define mmDCN_VM_CONTEXT0_CNTL                                                                         0x0559
#define mmDCN_VM_CONTEXT0_CNTL_BASE_IDX                                                                2
#define mmDCN_VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32                                                    0x055a
#define mmDCN_VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32                                                    0x055b
#define mmDCN_VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32                                                   0x055c
#define mmDCN_VM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32                                                   0x055d
#define mmDCN_VM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32                                                     0x055e
#define mmDCN_VM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32                                                     0x055f
#define mmDCN_VM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT1_CNTL                                                                         0x0560
#define mmDCN_VM_CONTEXT1_CNTL_BASE_IDX                                                                2
#define mmDCN_VM_CONTEXT1_PAGE_TABLE_BASE_ADDR_HI32                                                    0x0561
#define mmDCN_VM_CONTEXT1_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT1_PAGE_TABLE_BASE_ADDR_LO32                                                    0x0562
#define mmDCN_VM_CONTEXT1_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT1_PAGE_TABLE_START_ADDR_HI32                                                   0x0563
#define mmDCN_VM_CONTEXT1_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT1_PAGE_TABLE_START_ADDR_LO32                                                   0x0564
#define mmDCN_VM_CONTEXT1_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT1_PAGE_TABLE_END_ADDR_HI32                                                     0x0565
#define mmDCN_VM_CONTEXT1_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT1_PAGE_TABLE_END_ADDR_LO32                                                     0x0566
#define mmDCN_VM_CONTEXT1_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT2_CNTL                                                                         0x0567
#define mmDCN_VM_CONTEXT2_CNTL_BASE_IDX                                                                2
#define mmDCN_VM_CONTEXT2_PAGE_TABLE_BASE_ADDR_HI32                                                    0x0568
#define mmDCN_VM_CONTEXT2_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT2_PAGE_TABLE_BASE_ADDR_LO32                                                    0x0569
#define mmDCN_VM_CONTEXT2_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT2_PAGE_TABLE_START_ADDR_HI32                                                   0x056a
#define mmDCN_VM_CONTEXT2_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT2_PAGE_TABLE_START_ADDR_LO32                                                   0x056b
#define mmDCN_VM_CONTEXT2_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT2_PAGE_TABLE_END_ADDR_HI32                                                     0x056c
#define mmDCN_VM_CONTEXT2_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT2_PAGE_TABLE_END_ADDR_LO32                                                     0x056d
#define mmDCN_VM_CONTEXT2_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT3_CNTL                                                                         0x056e
#define mmDCN_VM_CONTEXT3_CNTL_BASE_IDX                                                                2
#define mmDCN_VM_CONTEXT3_PAGE_TABLE_BASE_ADDR_HI32                                                    0x056f
#define mmDCN_VM_CONTEXT3_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT3_PAGE_TABLE_BASE_ADDR_LO32                                                    0x0570
#define mmDCN_VM_CONTEXT3_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT3_PAGE_TABLE_START_ADDR_HI32                                                   0x0571
#define mmDCN_VM_CONTEXT3_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT3_PAGE_TABLE_START_ADDR_LO32                                                   0x0572
#define mmDCN_VM_CONTEXT3_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT3_PAGE_TABLE_END_ADDR_HI32                                                     0x0573
#define mmDCN_VM_CONTEXT3_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT3_PAGE_TABLE_END_ADDR_LO32                                                     0x0574
#define mmDCN_VM_CONTEXT3_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT4_CNTL                                                                         0x0575
#define mmDCN_VM_CONTEXT4_CNTL_BASE_IDX                                                                2
#define mmDCN_VM_CONTEXT4_PAGE_TABLE_BASE_ADDR_HI32                                                    0x0576
#define mmDCN_VM_CONTEXT4_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT4_PAGE_TABLE_BASE_ADDR_LO32                                                    0x0577
#define mmDCN_VM_CONTEXT4_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT4_PAGE_TABLE_START_ADDR_HI32                                                   0x0578
#define mmDCN_VM_CONTEXT4_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT4_PAGE_TABLE_START_ADDR_LO32                                                   0x0579
#define mmDCN_VM_CONTEXT4_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT4_PAGE_TABLE_END_ADDR_HI32                                                     0x057a
#define mmDCN_VM_CONTEXT4_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT4_PAGE_TABLE_END_ADDR_LO32                                                     0x057b
#define mmDCN_VM_CONTEXT4_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT5_CNTL                                                                         0x057c
#define mmDCN_VM_CONTEXT5_CNTL_BASE_IDX                                                                2
#define mmDCN_VM_CONTEXT5_PAGE_TABLE_BASE_ADDR_HI32                                                    0x057d
#define mmDCN_VM_CONTEXT5_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT5_PAGE_TABLE_BASE_ADDR_LO32                                                    0x057e
#define mmDCN_VM_CONTEXT5_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT5_PAGE_TABLE_START_ADDR_HI32                                                   0x057f
#define mmDCN_VM_CONTEXT5_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT5_PAGE_TABLE_START_ADDR_LO32                                                   0x0580
#define mmDCN_VM_CONTEXT5_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT5_PAGE_TABLE_END_ADDR_HI32                                                     0x0581
#define mmDCN_VM_CONTEXT5_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT5_PAGE_TABLE_END_ADDR_LO32                                                     0x0582
#define mmDCN_VM_CONTEXT5_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT6_CNTL                                                                         0x0583
#define mmDCN_VM_CONTEXT6_CNTL_BASE_IDX                                                                2
#define mmDCN_VM_CONTEXT6_PAGE_TABLE_BASE_ADDR_HI32                                                    0x0584
#define mmDCN_VM_CONTEXT6_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT6_PAGE_TABLE_BASE_ADDR_LO32                                                    0x0585
#define mmDCN_VM_CONTEXT6_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT6_PAGE_TABLE_START_ADDR_HI32                                                   0x0586
#define mmDCN_VM_CONTEXT6_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT6_PAGE_TABLE_START_ADDR_LO32                                                   0x0587
#define mmDCN_VM_CONTEXT6_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT6_PAGE_TABLE_END_ADDR_HI32                                                     0x0588
#define mmDCN_VM_CONTEXT6_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT6_PAGE_TABLE_END_ADDR_LO32                                                     0x0589
#define mmDCN_VM_CONTEXT6_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT7_CNTL                                                                         0x058a
#define mmDCN_VM_CONTEXT7_CNTL_BASE_IDX                                                                2
#define mmDCN_VM_CONTEXT7_PAGE_TABLE_BASE_ADDR_HI32                                                    0x058b
#define mmDCN_VM_CONTEXT7_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT7_PAGE_TABLE_BASE_ADDR_LO32                                                    0x058c
#define mmDCN_VM_CONTEXT7_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT7_PAGE_TABLE_START_ADDR_HI32                                                   0x058d
#define mmDCN_VM_CONTEXT7_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT7_PAGE_TABLE_START_ADDR_LO32                                                   0x058e
#define mmDCN_VM_CONTEXT7_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT7_PAGE_TABLE_END_ADDR_HI32                                                     0x058f
#define mmDCN_VM_CONTEXT7_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT7_PAGE_TABLE_END_ADDR_LO32                                                     0x0590
#define mmDCN_VM_CONTEXT7_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT8_CNTL                                                                         0x0591
#define mmDCN_VM_CONTEXT8_CNTL_BASE_IDX                                                                2
#define mmDCN_VM_CONTEXT8_PAGE_TABLE_BASE_ADDR_HI32                                                    0x0592
#define mmDCN_VM_CONTEXT8_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT8_PAGE_TABLE_BASE_ADDR_LO32                                                    0x0593
#define mmDCN_VM_CONTEXT8_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT8_PAGE_TABLE_START_ADDR_HI32                                                   0x0594
#define mmDCN_VM_CONTEXT8_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT8_PAGE_TABLE_START_ADDR_LO32                                                   0x0595
#define mmDCN_VM_CONTEXT8_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT8_PAGE_TABLE_END_ADDR_HI32                                                     0x0596
#define mmDCN_VM_CONTEXT8_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT8_PAGE_TABLE_END_ADDR_LO32                                                     0x0597
#define mmDCN_VM_CONTEXT8_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT9_CNTL                                                                         0x0598
#define mmDCN_VM_CONTEXT9_CNTL_BASE_IDX                                                                2
#define mmDCN_VM_CONTEXT9_PAGE_TABLE_BASE_ADDR_HI32                                                    0x0599
#define mmDCN_VM_CONTEXT9_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT9_PAGE_TABLE_BASE_ADDR_LO32                                                    0x059a
#define mmDCN_VM_CONTEXT9_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT9_PAGE_TABLE_START_ADDR_HI32                                                   0x059b
#define mmDCN_VM_CONTEXT9_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT9_PAGE_TABLE_START_ADDR_LO32                                                   0x059c
#define mmDCN_VM_CONTEXT9_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT9_PAGE_TABLE_END_ADDR_HI32                                                     0x059d
#define mmDCN_VM_CONTEXT9_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT9_PAGE_TABLE_END_ADDR_LO32                                                     0x059e
#define mmDCN_VM_CONTEXT9_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                            2
#define mmDCN_VM_CONTEXT10_CNTL                                                                        0x059f
#define mmDCN_VM_CONTEXT10_CNTL_BASE_IDX                                                               2
#define mmDCN_VM_CONTEXT10_PAGE_TABLE_BASE_ADDR_HI32                                                   0x05a0
#define mmDCN_VM_CONTEXT10_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT10_PAGE_TABLE_BASE_ADDR_LO32                                                   0x05a1
#define mmDCN_VM_CONTEXT10_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT10_PAGE_TABLE_START_ADDR_HI32                                                  0x05a2
#define mmDCN_VM_CONTEXT10_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                         2
#define mmDCN_VM_CONTEXT10_PAGE_TABLE_START_ADDR_LO32                                                  0x05a3
#define mmDCN_VM_CONTEXT10_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                         2
#define mmDCN_VM_CONTEXT10_PAGE_TABLE_END_ADDR_HI32                                                    0x05a4
#define mmDCN_VM_CONTEXT10_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT10_PAGE_TABLE_END_ADDR_LO32                                                    0x05a5
#define mmDCN_VM_CONTEXT10_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT11_CNTL                                                                        0x05a6
#define mmDCN_VM_CONTEXT11_CNTL_BASE_IDX                                                               2
#define mmDCN_VM_CONTEXT11_PAGE_TABLE_BASE_ADDR_HI32                                                   0x05a7
#define mmDCN_VM_CONTEXT11_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT11_PAGE_TABLE_BASE_ADDR_LO32                                                   0x05a8
#define mmDCN_VM_CONTEXT11_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT11_PAGE_TABLE_START_ADDR_HI32                                                  0x05a9
#define mmDCN_VM_CONTEXT11_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                         2
#define mmDCN_VM_CONTEXT11_PAGE_TABLE_START_ADDR_LO32                                                  0x05aa
#define mmDCN_VM_CONTEXT11_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                         2
#define mmDCN_VM_CONTEXT11_PAGE_TABLE_END_ADDR_HI32                                                    0x05ab
#define mmDCN_VM_CONTEXT11_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT11_PAGE_TABLE_END_ADDR_LO32                                                    0x05ac
#define mmDCN_VM_CONTEXT11_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT12_CNTL                                                                        0x05ad
#define mmDCN_VM_CONTEXT12_CNTL_BASE_IDX                                                               2
#define mmDCN_VM_CONTEXT12_PAGE_TABLE_BASE_ADDR_HI32                                                   0x05ae
#define mmDCN_VM_CONTEXT12_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT12_PAGE_TABLE_BASE_ADDR_LO32                                                   0x05af
#define mmDCN_VM_CONTEXT12_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT12_PAGE_TABLE_START_ADDR_HI32                                                  0x05b0
#define mmDCN_VM_CONTEXT12_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                         2
#define mmDCN_VM_CONTEXT12_PAGE_TABLE_START_ADDR_LO32                                                  0x05b1
#define mmDCN_VM_CONTEXT12_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                         2
#define mmDCN_VM_CONTEXT12_PAGE_TABLE_END_ADDR_HI32                                                    0x05b2
#define mmDCN_VM_CONTEXT12_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT12_PAGE_TABLE_END_ADDR_LO32                                                    0x05b3
#define mmDCN_VM_CONTEXT12_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT13_CNTL                                                                        0x05b4
#define mmDCN_VM_CONTEXT13_CNTL_BASE_IDX                                                               2
#define mmDCN_VM_CONTEXT13_PAGE_TABLE_BASE_ADDR_HI32                                                   0x05b5
#define mmDCN_VM_CONTEXT13_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT13_PAGE_TABLE_BASE_ADDR_LO32                                                   0x05b6
#define mmDCN_VM_CONTEXT13_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT13_PAGE_TABLE_START_ADDR_HI32                                                  0x05b7
#define mmDCN_VM_CONTEXT13_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                         2
#define mmDCN_VM_CONTEXT13_PAGE_TABLE_START_ADDR_LO32                                                  0x05b8
#define mmDCN_VM_CONTEXT13_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                         2
#define mmDCN_VM_CONTEXT13_PAGE_TABLE_END_ADDR_HI32                                                    0x05b9
#define mmDCN_VM_CONTEXT13_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT13_PAGE_TABLE_END_ADDR_LO32                                                    0x05ba
#define mmDCN_VM_CONTEXT13_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT14_CNTL                                                                        0x05bb
#define mmDCN_VM_CONTEXT14_CNTL_BASE_IDX                                                               2
#define mmDCN_VM_CONTEXT14_PAGE_TABLE_BASE_ADDR_HI32                                                   0x05bc
#define mmDCN_VM_CONTEXT14_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT14_PAGE_TABLE_BASE_ADDR_LO32                                                   0x05bd
#define mmDCN_VM_CONTEXT14_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT14_PAGE_TABLE_START_ADDR_HI32                                                  0x05be
#define mmDCN_VM_CONTEXT14_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                         2
#define mmDCN_VM_CONTEXT14_PAGE_TABLE_START_ADDR_LO32                                                  0x05bf
#define mmDCN_VM_CONTEXT14_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                         2
#define mmDCN_VM_CONTEXT14_PAGE_TABLE_END_ADDR_HI32                                                    0x05c0
#define mmDCN_VM_CONTEXT14_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT14_PAGE_TABLE_END_ADDR_LO32                                                    0x05c1
#define mmDCN_VM_CONTEXT14_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT15_CNTL                                                                        0x05c2
#define mmDCN_VM_CONTEXT15_CNTL_BASE_IDX                                                               2
#define mmDCN_VM_CONTEXT15_PAGE_TABLE_BASE_ADDR_HI32                                                   0x05c3
#define mmDCN_VM_CONTEXT15_PAGE_TABLE_BASE_ADDR_HI32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT15_PAGE_TABLE_BASE_ADDR_LO32                                                   0x05c4
#define mmDCN_VM_CONTEXT15_PAGE_TABLE_BASE_ADDR_LO32_BASE_IDX                                          2
#define mmDCN_VM_CONTEXT15_PAGE_TABLE_START_ADDR_HI32                                                  0x05c5
#define mmDCN_VM_CONTEXT15_PAGE_TABLE_START_ADDR_HI32_BASE_IDX                                         2
#define mmDCN_VM_CONTEXT15_PAGE_TABLE_START_ADDR_LO32                                                  0x05c6
#define mmDCN_VM_CONTEXT15_PAGE_TABLE_START_ADDR_LO32_BASE_IDX                                         2
#define mmDCN_VM_CONTEXT15_PAGE_TABLE_END_ADDR_HI32                                                    0x05c7
#define mmDCN_VM_CONTEXT15_PAGE_TABLE_END_ADDR_HI32_BASE_IDX                                           2
#define mmDCN_VM_CONTEXT15_PAGE_TABLE_END_ADDR_LO32                                                    0x05c8
#define mmDCN_VM_CONTEXT15_PAGE_TABLE_END_ADDR_LO32_BASE_IDX                                           2
#define mmDCN_VM_FAULT_CNTL                                                                            0x05cb
#define mmDCN_VM_FAULT_CNTL_BASE_IDX                                                                   2
#define mmDCN_VM_FAULT_STATUS                                                                          0x05cc
#define mmDCN_VM_FAULT_STATUS_BASE_IDX                                                                 2
#define mmDCN_VM_FAULT_ADDR_MSB                                                                        0x05cd
#define mmDCN_VM_FAULT_ADDR_MSB_BASE_IDX                                                               2
#define mmDCN_VM_FAULT_ADDR_LSB                                                                        0x05ce
#define mmDCN_VM_FAULT_ADDR_LSB_BASE_IDX                                                               2


// addressBlock: dce_dc_dcbubp0_dispdec_hubp_dispdec
// base address: 0x0
#define mmHUBP0_DCSURF_SURFACE_CONFIG                                                                  0x05e5
#define mmHUBP0_DCSURF_SURFACE_CONFIG_BASE_IDX                                                         2
#define mmHUBP0_DCSURF_ADDR_CONFIG                                                                     0x05e6
#define mmHUBP0_DCSURF_ADDR_CONFIG_BASE_IDX                                                            2
#define mmHUBP0_DCSURF_TILING_CONFIG                                                                   0x05e7
#define mmHUBP0_DCSURF_TILING_CONFIG_BASE_IDX                                                          2
#define mmHUBP0_DCSURF_PRI_VIEWPORT_START                                                              0x05e9
#define mmHUBP0_DCSURF_PRI_VIEWPORT_START_BASE_IDX                                                     2
#define mmHUBP0_DCSURF_PRI_VIEWPORT_DIMENSION                                                          0x05ea
#define mmHUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_BASE_IDX                                                 2
#define mmHUBP0_DCSURF_PRI_VIEWPORT_START_C                                                            0x05eb
#define mmHUBP0_DCSURF_PRI_VIEWPORT_START_C_BASE_IDX                                                   2
#define mmHUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_C                                                        0x05ec
#define mmHUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_C_BASE_IDX                                               2
#define mmHUBP0_DCSURF_SEC_VIEWPORT_START                                                              0x05ed
#define mmHUBP0_DCSURF_SEC_VIEWPORT_START_BASE_IDX                                                     2
#define mmHUBP0_DCSURF_SEC_VIEWPORT_DIMENSION                                                          0x05ee
#define mmHUBP0_DCSURF_SEC_VIEWPORT_DIMENSION_BASE_IDX                                                 2
#define mmHUBP0_DCSURF_SEC_VIEWPORT_START_C                                                            0x05ef
#define mmHUBP0_DCSURF_SEC_VIEWPORT_START_C_BASE_IDX                                                   2
#define mmHUBP0_DCSURF_SEC_VIEWPORT_DIMENSION_C                                                        0x05f0
#define mmHUBP0_DCSURF_SEC_VIEWPORT_DIMENSION_C_BASE_IDX                                               2
#define mmHUBP0_DCHUBP_REQ_SIZE_CONFIG                                                                 0x05f1
#define mmHUBP0_DCHUBP_REQ_SIZE_CONFIG_BASE_IDX                                                        2
#define mmHUBP0_DCHUBP_REQ_SIZE_CONFIG_C                                                               0x05f2
#define mmHUBP0_DCHUBP_REQ_SIZE_CONFIG_C_BASE_IDX                                                      2
#define mmHUBP0_DCHUBP_CNTL                                                                            0x05f3
#define mmHUBP0_DCHUBP_CNTL_BASE_IDX                                                                   2
#define mmHUBP0_HUBP_CLK_CNTL                                                                          0x05f4
#define mmHUBP0_HUBP_CLK_CNTL_BASE_IDX                                                                 2
#define mmHUBP0_HUBPREQ_DEBUG_DB 								       0x05f6
#define mmHUBP0_HUBPREQ_DEBUG_DB_BASE_IDX							       2
#define mmHUBP0_HUBPREQ_DEBUG 									       0x05f7
#define mmHUBP0_HUBPREQ_DEBUG_BASE_IDX								       2


// addressBlock: dce_dc_dcbubp0_dispdec_hubpreq_dispdec
// base address: 0x0
#define mmHUBPREQ0_DCSURF_SURFACE_PITCH                                                                0x0607
#define mmHUBPREQ0_DCSURF_SURFACE_PITCH_BASE_IDX                                                       2
#define mmHUBPREQ0_DCSURF_SURFACE_PITCH_C                                                              0x0608
#define mmHUBPREQ0_DCSURF_SURFACE_PITCH_C_BASE_IDX                                                     2
#define mmHUBPREQ0_VMID_SETTINGS_0                                                                     0x0609
#define mmHUBPREQ0_VMID_SETTINGS_0_BASE_IDX                                                            2
#define mmHUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS                                                      0x060a
#define mmHUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_BASE_IDX                                             2
#define mmHUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH                                                 0x060b
#define mmHUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_BASE_IDX                                        2
#define mmHUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_C                                                    0x060c
#define mmHUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_C_BASE_IDX                                           2
#define mmHUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_C                                               0x060d
#define mmHUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_C_BASE_IDX                                      2
#define mmHUBPREQ0_DCSURF_SECONDARY_SURFACE_ADDRESS                                                    0x060e
#define mmHUBPREQ0_DCSURF_SECONDARY_SURFACE_ADDRESS_BASE_IDX                                           2
#define mmHUBPREQ0_DCSURF_SECONDARY_SURFACE_ADDRESS_HIGH                                               0x060f
#define mmHUBPREQ0_DCSURF_SECONDARY_SURFACE_ADDRESS_HIGH_BASE_IDX                                      2
#define mmHUBPREQ0_DCSURF_SECONDARY_SURFACE_ADDRESS_C                                                  0x0610
#define mmHUBPREQ0_DCSURF_SECONDARY_SURFACE_ADDRESS_C_BASE_IDX                                         2
#define mmHUBPREQ0_DCSURF_SECONDARY_SURFACE_ADDRESS_HIGH_C                                             0x0611
#define mmHUBPREQ0_DCSURF_SECONDARY_SURFACE_ADDRESS_HIGH_C_BASE_IDX                                    2
#define mmHUBPREQ0_DCSURF_PRIMARY_META_SURFACE_ADDRESS                                                 0x0612
#define mmHUBPREQ0_DCSURF_PRIMARY_META_SURFACE_ADDRESS_BASE_IDX                                        2
#define mmHUBPREQ0_DCSURF_PRIMARY_META_SURFACE_ADDRESS_HIGH                                            0x0613
#define mmHUBPREQ0_DCSURF_PRIMARY_META_SURFACE_ADDRESS_HIGH_BASE_IDX                                   2
#define mmHUBPREQ0_DCSURF_PRIMARY_META_SURFACE_ADDRESS_C                                               0x0614
#define mmHUBPREQ0_DCSURF_PRIMARY_META_SURFACE_ADDRESS_C_BASE_IDX                                      2
#define mmHUBPREQ0_DCSURF_PRIMARY_META_SURFACE_ADDRESS_HIGH_C                                          0x0615
#define mmHUBPREQ0_DCSURF_PRIMARY_META_SURFACE_ADDRESS_HIGH_C_BASE_IDX                                 2
#define mmHUBPREQ0_DCSURF_SECONDARY_META_SURFACE_ADDRESS                                               0x0616
#define mmHUBPREQ0_DCSURF_SECONDARY_META_SURFACE_ADDRESS_BASE_IDX                                      2
#define mmHUBPREQ0_DCSURF_SECONDARY_META_SURFACE_ADDRESS_HIGH                                          0x0617
#define mmHUBPREQ0_DCSURF_SECONDARY_META_SURFACE_ADDRESS_HIGH_BASE_IDX                                 2
#define mmHUBPREQ0_DCSURF_SECONDARY_META_SURFACE_ADDRESS_C                                             0x0618
#define mmHUBPREQ0_DCSURF_SECONDARY_META_SURFACE_ADDRESS_C_BASE_IDX                                    2
#define mmHUBPREQ0_DCSURF_SECONDARY_META_SURFACE_ADDRESS_HIGH_C                                        0x0619
#define mmHUBPREQ0_DCSURF_SECONDARY_META_SURFACE_ADDRESS_HIGH_C_BASE_IDX                               2
#define mmHUBPREQ0_DCSURF_SURFACE_CONTROL                                                              0x061a
#define mmHUBPREQ0_DCSURF_SURFACE_CONTROL_BASE_IDX                                                     2
#define mmHUBPREQ0_DCSURF_FLIP_CONTROL                                                                 0x061b
#define mmHUBPREQ0_DCSURF_FLIP_CONTROL_BASE_IDX                                                        2
#define mmHUBPREQ0_DCSURF_FLIP_CONTROL2                                                                0x061c
#define mmHUBPREQ0_DCSURF_FLIP_CONTROL2_BASE_IDX                                                       2
#define mmHUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT                                                       0x0620
#define mmHUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_BASE_IDX                                              2
#define mmHUBPREQ0_DCSURF_SURFACE_INUSE                                                                0x0621
#define mmHUBPREQ0_DCSURF_SURFACE_INUSE_BASE_IDX                                                       2
#define mmHUBPREQ0_DCSURF_SURFACE_INUSE_HIGH                                                           0x0622
#define mmHUBPREQ0_DCSURF_SURFACE_INUSE_HIGH_BASE_IDX                                                  2
#define mmHUBPREQ0_DCSURF_SURFACE_INUSE_C                                                              0x0623
#define mmHUBPREQ0_DCSURF_SURFACE_INUSE_C_BASE_IDX                                                     2
#define mmHUBPREQ0_DCSURF_SURFACE_INUSE_HIGH_C                                                         0x0624
#define mmHUBPREQ0_DCSURF_SURFACE_INUSE_HIGH_C_BASE_IDX                                                2
#define mmHUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE                                                       0x0625
#define mmHUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_BASE_IDX                                              2
#define mmHUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH                                                  0x0626
#define mmHUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH_BASE_IDX                                         2
#define mmHUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_C                                                     0x0627
#define mmHUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_C_BASE_IDX                                            2
#define mmHUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH_C                                                0x0628
#define mmHUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH_C_BASE_IDX                                       2
#define mmHUBPREQ0_DCN_EXPANSION_MODE                                                                  0x0629
#define mmHUBPREQ0_DCN_EXPANSION_MODE_BASE_IDX                                                         2
#define mmHUBPREQ0_DCN_TTU_QOS_WM                                                                      0x062a
#define mmHUBPREQ0_DCN_TTU_QOS_WM_BASE_IDX                                                             2
#define mmHUBPREQ0_DCN_GLOBAL_TTU_CNTL                                                                 0x062b
#define mmHUBPREQ0_DCN_GLOBAL_TTU_CNTL_BASE_IDX                                                        2
#define mmHUBPREQ0_DCN_SURF0_TTU_CNTL0                                                                 0x062c
#define mmHUBPREQ0_DCN_SURF0_TTU_CNTL0_BASE_IDX                                                        2
#define mmHUBPREQ0_DCN_SURF0_TTU_CNTL1                                                                 0x062d
#define mmHUBPREQ0_DCN_SURF0_TTU_CNTL1_BASE_IDX                                                        2
#define mmHUBPREQ0_DCN_SURF1_TTU_CNTL0                                                                 0x062e
#define mmHUBPREQ0_DCN_SURF1_TTU_CNTL0_BASE_IDX                                                        2
#define mmHUBPREQ0_DCN_SURF1_TTU_CNTL1                                                                 0x062f
#define mmHUBPREQ0_DCN_SURF1_TTU_CNTL1_BASE_IDX                                                        2
#define mmHUBPREQ0_DCN_CUR0_TTU_CNTL0                                                                  0x0630
#define mmHUBPREQ0_DCN_CUR0_TTU_CNTL0_BASE_IDX                                                         2
#define mmHUBPREQ0_DCN_CUR0_TTU_CNTL1                                                                  0x0631
#define mmHUBPREQ0_DCN_CUR0_TTU_CNTL1_BASE_IDX                                                         2
#define mmHUBPREQ0_DCN_CUR1_TTU_CNTL0                                                                  0x0632
#define mmHUBPREQ0_DCN_CUR1_TTU_CNTL0_BASE_IDX                                                         2
#define mmHUBPREQ0_DCN_CUR1_TTU_CNTL1                                                                  0x0633
#define mmHUBPREQ0_DCN_CUR1_TTU_CNTL1_BASE_IDX                                                         2
#define mmHUBPREQ0_DCN_DMDATA_VM_CNTL                                                                  0x0634
#define mmHUBPREQ0_DCN_DMDATA_VM_CNTL_BASE_IDX                                                         2
#define mmHUBPREQ0_DCN_VM_SYSTEM_APERTURE_LOW_ADDR                                                     0x0635
#define mmHUBPREQ0_DCN_VM_SYSTEM_APERTURE_LOW_ADDR_BASE_IDX                                            2
#define mmHUBPREQ0_DCN_VM_SYSTEM_APERTURE_HIGH_ADDR                                                    0x0636
#define mmHUBPREQ0_DCN_VM_SYSTEM_APERTURE_HIGH_ADDR_BASE_IDX                                           2
#define mmHUBPREQ0_DCN_VM_MX_L1_TLB_CNTL                                                               0x0643
#define mmHUBPREQ0_DCN_VM_MX_L1_TLB_CNTL_BASE_IDX                                                      2
#define mmHUBPREQ0_BLANK_OFFSET_0                                                                      0x0644
#define mmHUBPREQ0_BLANK_OFFSET_0_BASE_IDX                                                             2
#define mmHUBPREQ0_BLANK_OFFSET_1                                                                      0x0645
#define mmHUBPREQ0_BLANK_OFFSET_1_BASE_IDX                                                             2
#define mmHUBPREQ0_DST_DIMENSIONS                                                                      0x0646
#define mmHUBPREQ0_DST_DIMENSIONS_BASE_IDX                                                             2
#define mmHUBPREQ0_DST_AFTER_SCALER                                                                    0x0647
#define mmHUBPREQ0_DST_AFTER_SCALER_BASE_IDX                                                           2
#define mmHUBPREQ0_PREFETCH_SETTINGS                                                                   0x0648
#define mmHUBPREQ0_PREFETCH_SETTINGS_BASE_IDX                                                          2
#define mmHUBPREQ0_PREFETCH_SETTINGS_C                                                                 0x0649
#define mmHUBPREQ0_PREFETCH_SETTINGS_C_BASE_IDX                                                        2
#define mmHUBPREQ0_VBLANK_PARAMETERS_0                                                                 0x064a
#define mmHUBPREQ0_VBLANK_PARAMETERS_0_BASE_IDX                                                        2
#define mmHUBPREQ0_VBLANK_PARAMETERS_1                                                                 0x064b
#define mmHUBPREQ0_VBLANK_PARAMETERS_1_BASE_IDX                                                        2
#define mmHUBPREQ0_VBLANK_PARAMETERS_2                                                                 0x064c
#define mmHUBPREQ0_VBLANK_PARAMETERS_2_BASE_IDX                                                        2
#define mmHUBPREQ0_VBLANK_PARAMETERS_3                                                                 0x064d
#define mmHUBPREQ0_VBLANK_PARAMETERS_3_BASE_IDX                                                        2
#define mmHUBPREQ0_VBLANK_PARAMETERS_4                                                                 0x064e
#define mmHUBPREQ0_VBLANK_PARAMETERS_4_BASE_IDX                                                        2
#define mmHUBPREQ0_FLIP_PARAMETERS_0                                                                   0x064f
#define mmHUBPREQ0_FLIP_PARAMETERS_0_BASE_IDX                                                          2
#define mmHUBPREQ0_FLIP_PARAMETERS_1                                                                   0x0650
#define mmHUBPREQ0_FLIP_PARAMETERS_1_BASE_IDX                                                          2
#define mmHUBPREQ0_FLIP_PARAMETERS_2                                                                   0x0651
#define mmHUBPREQ0_FLIP_PARAMETERS_2_BASE_IDX                                                          2
#define mmHUBPREQ0_NOM_PARAMETERS_0                                                                    0x0652
#define mmHUBPREQ0_NOM_PARAMETERS_0_BASE_IDX                                                           2
#define mmHUBPREQ0_NOM_PARAMETERS_1                                                                    0x0653
#define mmHUBPREQ0_NOM_PARAMETERS_1_BASE_IDX                                                           2
#define mmHUBPREQ0_NOM_PARAMETERS_2                                                                    0x0654
#define mmHUBPREQ0_NOM_PARAMETERS_2_BASE_IDX                                                           2
#define mmHUBPREQ0_NOM_PARAMETERS_3                                                                    0x0655
#define mmHUBPREQ0_NOM_PARAMETERS_3_BASE_IDX                                                           2
#define mmHUBPREQ0_NOM_PARAMETERS_4                                                                    0x0656
#define mmHUBPREQ0_NOM_PARAMETERS_4_BASE_IDX                                                           2
#define mmHUBPREQ0_NOM_PARAMETERS_5                                                                    0x0657
#define mmHUBPREQ0_NOM_PARAMETERS_5_BASE_IDX                                                           2
#define mmHUBPREQ0_NOM_PARAMETERS_6                                                                    0x0658
#define mmHUBPREQ0_NOM_PARAMETERS_6_BASE_IDX                                                           2
#define mmHUBPREQ0_NOM_PARAMETERS_7                                                                    0x0659
#define mmHUBPREQ0_NOM_PARAMETERS_7_BASE_IDX                                                           2
#define mmHUBPREQ0_PER_LINE_DELIVERY_PRE                                                               0x065a
#define mmHUBPREQ0_PER_LINE_DELIVERY_PRE_BASE_IDX                                                      2
#define mmHUBPREQ0_PER_LINE_DELIVERY                                                                   0x065b
#define mmHUBPREQ0_PER_LINE_DELIVERY_BASE_IDX                                                          2
#define mmHUBPREQ0_CURSOR_SETTINGS                                                                     0x065c
#define mmHUBPREQ0_CURSOR_SETTINGS_BASE_IDX                                                            2
#define mmHUBPREQ0_REF_FREQ_TO_PIX_FREQ                                                                0x065d
#define mmHUBPREQ0_REF_FREQ_TO_PIX_FREQ_BASE_IDX                                                       2
#define mmHUBPREQ0_VBLANK_PARAMETERS_5                                                                 0x0663
#define mmHUBPREQ0_VBLANK_PARAMETERS_5_BASE_IDX                                                        2
#define mmHUBPREQ0_VBLANK_PARAMETERS_6                                                                 0x0664
#define mmHUBPREQ0_VBLANK_PARAMETERS_6_BASE_IDX                                                        2
#define mmHUBPREQ0_FLIP_PARAMETERS_3                                                                   0x0665
#define mmHUBPREQ0_FLIP_PARAMETERS_3_BASE_IDX                                                          2
#define mmHUBPREQ0_FLIP_PARAMETERS_4                                                                   0x0666
#define mmHUBPREQ0_FLIP_PARAMETERS_4_BASE_IDX                                                          2
#define mmHUBPREQ0_FLIP_PARAMETERS_5                                                                   0x0667
#define mmHUBPREQ0_FLIP_PARAMETERS_5_BASE_IDX                                                          2
#define mmHUBPREQ0_FLIP_PARAMETERS_6                                                                   0x0668
#define mmHUBPREQ0_FLIP_PARAMETERS_6_BASE_IDX                                                          2


// addressBlock: dce_dc_dcbubp0_dispdec_hubpret_dispdec
// base address: 0x0
#define mmHUBPRET0_HUBPRET_CONTROL                                                                     0x066c
#define mmHUBPRET0_HUBPRET_CONTROL_BASE_IDX                                                            2
#define mmHUBPRET0_HUBPRET_READ_LINE_VALUE                                                             0x0674
#define mmHUBPRET0_HUBPRET_READ_LINE_VALUE_BASE_IDX                                                    2
#define mmHUBPRET0_HUBPRET_READ_LINE_STATUS                                                            0x0675
#define mmHUBPRET0_HUBPRET_READ_LINE_STATUS_BASE_IDX                                                   2


// addressBlock: dce_dc_dcbubp0_dispdec_cursor0_dispdec
// base address: 0x0
#define mmCURSOR0_0_CURSOR_CONTROL                                                                     0x0678
#define mmCURSOR0_0_CURSOR_CONTROL_BASE_IDX                                                            2
#define mmCURSOR0_0_CURSOR_SURFACE_ADDRESS                                                             0x0679
#define mmCURSOR0_0_CURSOR_SURFACE_ADDRESS_BASE_IDX                                                    2
#define mmCURSOR0_0_CURSOR_SURFACE_ADDRESS_HIGH                                                        0x067a
#define mmCURSOR0_0_CURSOR_SURFACE_ADDRESS_HIGH_BASE_IDX                                               2
#define mmCURSOR0_0_CURSOR_SIZE                                                                        0x067b
#define mmCURSOR0_0_CURSOR_SIZE_BASE_IDX                                                               2
#define mmCURSOR0_0_CURSOR_POSITION                                                                    0x067c
#define mmCURSOR0_0_CURSOR_POSITION_BASE_IDX                                                           2
#define mmCURSOR0_0_CURSOR_HOT_SPOT                                                                    0x067d
#define mmCURSOR0_0_CURSOR_HOT_SPOT_BASE_IDX                                                           2
#define mmCURSOR0_0_CURSOR_DST_OFFSET                                                                  0x067f
#define mmCURSOR0_0_CURSOR_DST_OFFSET_BASE_IDX                                                         2
#define mmCURSOR0_0_DMDATA_ADDRESS_HIGH                                                                0x0682
#define mmCURSOR0_0_DMDATA_ADDRESS_HIGH_BASE_IDX                                                       2
#define mmCURSOR0_0_DMDATA_ADDRESS_LOW                                                                 0x0683
#define mmCURSOR0_0_DMDATA_ADDRESS_LOW_BASE_IDX                                                        2
#define mmCURSOR0_0_DMDATA_CNTL                                                                        0x0684
#define mmCURSOR0_0_DMDATA_CNTL_BASE_IDX                                                               2
#define mmCURSOR0_0_DMDATA_QOS_CNTL                                                                    0x0685
#define mmCURSOR0_0_DMDATA_QOS_CNTL_BASE_IDX                                                           2
#define mmCURSOR0_0_DMDATA_STATUS                                                                      0x0686
#define mmCURSOR0_0_DMDATA_STATUS_BASE_IDX                                                             2
#define mmCURSOR0_0_DMDATA_SW_CNTL                                                                     0x0687
#define mmCURSOR0_0_DMDATA_SW_CNTL_BASE_IDX                                                            2
#define mmCURSOR0_0_DMDATA_SW_DATA                                                                     0x0688
#define mmCURSOR0_0_DMDATA_SW_DATA_BASE_IDX                                                            2


// addressBlock: dce_dc_dcbubp0_dispdec_hubp_dcperfmon_dc_perfmon_dispdec
// base address: 0x1a74


// addressBlock: dce_dc_dcbubp1_dispdec_hubp_dispdec
// base address: 0x370
#define mmHUBP1_DCSURF_SURFACE_CONFIG                                                                  0x06c1
#define mmHUBP1_DCSURF_SURFACE_CONFIG_BASE_IDX                                                         2
#define mmHUBP1_DCSURF_ADDR_CONFIG                                                                     0x06c2
#define mmHUBP1_DCSURF_ADDR_CONFIG_BASE_IDX                                                            2
#define mmHUBP1_DCSURF_TILING_CONFIG                                                                   0x06c3
#define mmHUBP1_DCSURF_TILING_CONFIG_BASE_IDX                                                          2
#define mmHUBP1_DCSURF_PRI_VIEWPORT_START                                                              0x06c5
#define mmHUBP1_DCSURF_PRI_VIEWPORT_START_BASE_IDX                                                     2
#define mmHUBP1_DCSURF_PRI_VIEWPORT_DIMENSION                                                          0x06c6
#define mmHUBP1_DCSURF_PRI_VIEWPORT_DIMENSION_BASE_IDX                                                 2
#define mmHUBP1_DCSURF_PRI_VIEWPORT_START_C                                                            0x06c7
#define mmHUBP1_DCSURF_PRI_VIEWPORT_START_C_BASE_IDX                                                   2
#define mmHUBP1_DCSURF_PRI_VIEWPORT_DIMENSION_C                                                        0x06c8
#define mmHUBP1_DCSURF_PRI_VIEWPORT_DIMENSION_C_BASE_IDX                                               2
#define mmHUBP1_DCSURF_SEC_VIEWPORT_START                                                              0x06c9
#define mmHUBP1_DCSURF_SEC_VIEWPORT_START_BASE_IDX                                                     2
#define mmHUBP1_DCSURF_SEC_VIEWPORT_DIMENSION                                                          0x06ca
#define mmHUBP1_DCSURF_SEC_VIEWPORT_DIMENSION_BASE_IDX                                                 2
#define mmHUBP1_DCSURF_SEC_VIEWPORT_START_C                                                            0x06cb
#define mmHUBP1_DCSURF_SEC_VIEWPORT_START_C_BASE_IDX                                                   2
#define mmHUBP1_DCSURF_SEC_VIEWPORT_DIMENSION_C                                                        0x06cc
#define mmHUBP1_DCSURF_SEC_VIEWPORT_DIMENSION_C_BASE_IDX                                               2
#define mmHUBP1_DCHUBP_REQ_SIZE_CONFIG                                                                 0x06cd
#define mmHUBP1_DCHUBP_REQ_SIZE_CONFIG_BASE_IDX                                                        2
#define mmHUBP1_DCHUBP_REQ_SIZE_CONFIG_C                                                               0x06ce
#define mmHUBP1_DCHUBP_REQ_SIZE_CONFIG_C_BASE_IDX                                                      2
#define mmHUBP1_DCHUBP_CNTL                                                                            0x06cf
#define mmHUBP1_DCHUBP_CNTL_BASE_IDX                                                                   2
#define mmHUBP1_HUBP_CLK_CNTL                                                                          0x06d0
#define mmHUBP1_HUBP_CLK_CNTL_BASE_IDX                                                                 2
#define mmHUBP1_HUBPREQ_DEBUG_DB                                                                       0x06d2
#define mmHUBP1_HUBPREQ_DEBUG_DB_BASE_IDX                                                              2
#define mmHUBP1_HUBPREQ_DEBUG                                                                          0x06d3
#define mmHUBP1_HUBPREQ_DEBUG_BASE_IDX                                                                 2


// addressBlock: dce_dc_dcbubp1_dispdec_hubpreq_dispdec
// base address: 0x370
#define mmHUBPREQ1_DCSURF_SURFACE_PITCH                                                                0x06e3
#define mmHUBPREQ1_DCSURF_SURFACE_PITCH_BASE_IDX                                                       2
#define mmHUBPREQ1_DCSURF_SURFACE_PITCH_C                                                              0x06e4
#define mmHUBPREQ1_DCSURF_SURFACE_PITCH_C_BASE_IDX                                                     2
#define mmHUBPREQ1_VMID_SETTINGS_0                                                                     0x06e5
#define mmHUBPREQ1_VMID_SETTINGS_0_BASE_IDX                                                            2
#define mmHUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS                                                      0x06e6
#define mmHUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS_BASE_IDX                                             2
#define mmHUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH                                                 0x06e7
#define mmHUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_BASE_IDX                                        2
#define mmHUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS_C                                                    0x06e8
#define mmHUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS_C_BASE_IDX                                           2
#define mmHUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_C                                               0x06e9
#define mmHUBPREQ1_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_C_BASE_IDX                                      2
#define mmHUBPREQ1_DCSURF_SECONDARY_SURFACE_ADDRESS                                                    0x06ea
#define mmHUBPREQ1_DCSURF_SECONDARY_SURFACE_ADDRESS_BASE_IDX                                           2
#define mmHUBPREQ1_DCSURF_SECONDARY_SURFACE_ADDRESS_HIGH                                               0x06eb
#define mmHUBPREQ1_DCSURF_SECONDARY_SURFACE_ADDRESS_HIGH_BASE_IDX                                      2
#define mmHUBPREQ1_DCSURF_SECONDARY_SURFACE_ADDRESS_C                                                  0x06ec
#define mmHUBPREQ1_DCSURF_SECONDARY_SURFACE_ADDRESS_C_BASE_IDX                                         2
#define mmHUBPREQ1_DCSURF_SECONDARY_SURFACE_ADDRESS_HIGH_C                                             0x06ed
#define mmHUBPREQ1_DCSURF_SECONDARY_SURFACE_ADDRESS_HIGH_C_BASE_IDX                                    2
#define mmHUBPREQ1_DCSURF_PRIMARY_META_SURFACE_ADDRESS                                                 0x06ee
#define mmHUBPREQ1_DCSURF_PRIMARY_META_SURFACE_ADDRESS_BASE_IDX                                        2
#define mmHUBPREQ1_DCSURF_PRIMARY_META_SURFACE_ADDRESS_HIGH                                            0x06ef
#define mmHUBPREQ1_DCSURF_PRIMARY_META_SURFACE_ADDRESS_HIGH_BASE_IDX                                   2
#define mmHUBPREQ1_DCSURF_PRIMARY_META_SURFACE_ADDRESS_C                                               0x06f0
#define mmHUBPREQ1_DCSURF_PRIMARY_META_SURFACE_ADDRESS_C_BASE_IDX                                      2
#define mmHUBPREQ1_DCSURF_PRIMARY_META_SURFACE_ADDRESS_HIGH_C                                          0x06f1
#define mmHUBPREQ1_DCSURF_PRIMARY_META_SURFACE_ADDRESS_HIGH_C_BASE_IDX                                 2
#define mmHUBPREQ1_DCSURF_SECONDARY_META_SURFACE_ADDRESS                                               0x06f2
#define mmHUBPREQ1_DCSURF_SECONDARY_META_SURFACE_ADDRESS_BASE_IDX                                      2
#define mmHUBPREQ1_DCSURF_SECONDARY_META_SURFACE_ADDRESS_HIGH                                          0x06f3
#define mmHUBPREQ1_DCSURF_SECONDARY_META_SURFACE_ADDRESS_HIGH_BASE_IDX                                 2
#define mmHUBPREQ1_DCSURF_SECONDARY_META_SURFACE_ADDRESS_C                                             0x06f4
#define mmHUBPREQ1_DCSURF_SECONDARY_META_SURFACE_ADDRESS_C_BASE_IDX                                    2
#define mmHUBPREQ1_DCSURF_SECONDARY_META_SURFACE_ADDRESS_HIGH_C                                        0x06f5
#define mmHUBPREQ1_DCSURF_SECONDARY_META_SURFACE_ADDRESS_HIGH_C_BASE_IDX                               2
#define mmHUBPREQ1_DCSURF_SURFACE_CONTROL                                                              0x06f6
#define mmHUBPREQ1_DCSURF_SURFACE_CONTROL_BASE_IDX                                                     2
#define mmHUBPREQ1_DCSURF_FLIP_CONTROL                                                                 0x06f7
#define mmHUBPREQ1_DCSURF_FLIP_CONTROL_BASE_IDX                                                        2
#define mmHUBPREQ1_DCSURF_FLIP_CONTROL2                                                                0x06f8
#define mmHUBPREQ1_DCSURF_FLIP_CONTROL2_BASE_IDX                                                       2
#define mmHUBPREQ1_DCSURF_SURFACE_FLIP_INTERRUPT                                                       0x06fc
#define mmHUBPREQ1_DCSURF_SURFACE_FLIP_INTERRUPT_BASE_IDX                                              2
#define mmHUBPREQ1_DCSURF_SURFACE_INUSE                                                                0x06fd
#define mmHUBPREQ1_DCSURF_SURFACE_INUSE_BASE_IDX                                                       2
#define mmHUBPREQ1_DCSURF_SURFACE_INUSE_HIGH                                                           0x06fe
#define mmHUBPREQ1_DCSURF_SURFACE_INUSE_HIGH_BASE_IDX                                                  2
#define mmHUBPREQ1_DCSURF_SURFACE_INUSE_C                                                              0x06ff
#define mmHUBPREQ1_DCSURF_SURFACE_INUSE_C_BASE_IDX                                                     2
#define mmHUBPREQ1_DCSURF_SURFACE_INUSE_HIGH_C                                                         0x0700
#define mmHUBPREQ1_DCSURF_SURFACE_INUSE_HIGH_C_BASE_IDX                                                2
#define mmHUBPREQ1_DCSURF_SURFACE_EARLIEST_INUSE                                                       0x0701
#define mmHUBPREQ1_DCSURF_SURFACE_EARLIEST_INUSE_BASE_IDX                                              2
#define mmHUBPREQ1_DCSURF_SURFACE_EARLIEST_INUSE_HIGH                                                  0x0702
#define mmHUBPREQ1_DCSURF_SURFACE_EARLIEST_INUSE_HIGH_BASE_IDX                                         2
#define mmHUBPREQ1_DCSURF_SURFACE_EARLIEST_INUSE_C                                                     0x0703
#define mmHUBPREQ1_DCSURF_SURFACE_EARLIEST_INUSE_C_BASE_IDX                                            2
#define mmHUBPREQ1_DCSURF_SURFACE_EARLIEST_INUSE_HIGH_C                                                0x0704
#define mmHUBPREQ1_DCSURF_SURFACE_EARLIEST_INUSE_HIGH_C_BASE_IDX                                       2
#define mmHUBPREQ1_DCN_EXPANSION_MODE                                                                  0x0705
#define mmHUBPREQ1_DCN_EXPANSION_MODE_BASE_IDX                                                         2
#define mmHUBPREQ1_DCN_TTU_QOS_WM                                                                      0x0706
#define mmHUBPREQ1_DCN_TTU_QOS_WM_BASE_IDX                                                             2
#define mmHUBPREQ1_DCN_GLOBAL_TTU_CNTL                                                                 0x0707
#define mmHUBPREQ1_DCN_GLOBAL_TTU_CNTL_BASE_IDX                                                        2
#define mmHUBPREQ1_DCN_SURF0_TTU_CNTL0                                                                 0x0708
#define mmHUBPREQ1_DCN_SURF0_TTU_CNTL0_BASE_IDX                                                        2
#define mmHUBPREQ1_DCN_SURF0_TTU_CNTL1                                                                 0x0709
#define mmHUBPREQ1_DCN_SURF0_TTU_CNTL1_BASE_IDX                                                        2
#define mmHUBPREQ1_DCN_SURF1_TTU_CNTL0                                                                 0x070a
#define mmHUBPREQ1_DCN_SURF1_TTU_CNTL0_BASE_IDX                                                        2
#define mmHUBPREQ1_DCN_SURF1_TTU_CNTL1                                                                 0x070b
#define mmHUBPREQ1_DCN_SURF1_TTU_CNTL1_BASE_IDX                                                        2
#define mmHUBPREQ1_DCN_CUR0_TTU_CNTL0                                                                  0x070c
#define mmHUBPREQ1_DCN_CUR0_TTU_CNTL0_BASE_IDX                                                         2
#define mmHUBPREQ1_DCN_CUR0_TTU_CNTL1                                                                  0x070d
#define mmHUBPREQ1_DCN_CUR0_TTU_CNTL1_BASE_IDX                                                         2
#define mmHUBPREQ1_DCN_CUR1_TTU_CNTL0                                                                  0x070e
#define mmHUBPREQ1_DCN_CUR1_TTU_CNTL0_BASE_IDX                                                         2
#define mmHUBPREQ1_DCN_CUR1_TTU_CNTL1                                                                  0x070f
#define mmHUBPREQ1_DCN_CUR1_TTU_CNTL1_BASE_IDX                                                         2
#define mmHUBPREQ1_DCN_DMDATA_VM_CNTL                                                                  0x0710
#define mmHUBPREQ1_DCN_DMDATA_VM_CNTL_BASE_IDX                                                         2
#define mmHUBPREQ1_DCN_VM_SYSTEM_APERTURE_LOW_ADDR                                                     0x0711
#define mmHUBPREQ1_DCN_VM_SYSTEM_APERTURE_LOW_ADDR_BASE_IDX                                            2
#define mmHUBPREQ1_DCN_VM_SYSTEM_APERTURE_HIGH_ADDR                                                    0x0712
#define mmHUBPREQ1_DCN_VM_SYSTEM_APERTURE_HIGH_ADDR_BASE_IDX                                           2
#define mmHUBPREQ1_DCN_VM_MX_L1_TLB_CNTL                                                               0x071f
#define mmHUBPREQ1_DCN_VM_MX_L1_TLB_CNTL_BASE_IDX                                                      2
#define mmHUBPREQ1_BLANK_OFFSET_0                                                                      0x0720
#define mmHUBPREQ1_BLANK_OFFSET_0_BASE_IDX                                                             2
#define mmHUBPREQ1_BLANK_OFFSET_1                                                                      0x0721
#define mmHUBPREQ1_BLANK_OFFSET_1_BASE_IDX                                                             2
#define mmHUBPREQ1_DST_DIMENSIONS                                                                      0x0722
#define mmHUBPREQ1_DST_DIMENSIONS_BASE_IDX                                                             2
#define mmHUBPREQ1_DST_AFTER_SCALER                                                                    0x0723
#define mmHUBPREQ1_DST_AFTER_SCALER_BASE_IDX                                                           2
#define mmHUBPREQ1_PREFETCH_SETTINGS                                                                   0x0724
#define mmHUBPREQ1_PREFETCH_SETTINGS_BASE_IDX                                                          2
#define mmHUBPREQ1_PREFETCH_SETTINGS_C                                                                 0x0725
#define mmHUBPREQ1_PREFETCH_SETTINGS_C_BASE_IDX                                                        2
#define mmHUBPREQ1_VBLANK_PARAMETERS_0                                                                 0x0726
#define mmHUBPREQ1_VBLANK_PARAMETERS_0_BASE_IDX                                                        2
#define mmHUBPREQ1_VBLANK_PARAMETERS_1                                                                 0x0727
#define mmHUBPREQ1_VBLANK_PARAMETERS_1_BASE_IDX                                                        2
#define mmHUBPREQ1_VBLANK_PARAMETERS_2                                                                 0x0728
#define mmHUBPREQ1_VBLANK_PARAMETERS_2_BASE_IDX                                                        2
#define mmHUBPREQ1_VBLANK_PARAMETERS_3                                                                 0x0729
#define mmHUBPREQ1_VBLANK_PARAMETERS_3_BASE_IDX                                                        2
#define mmHUBPREQ1_VBLANK_PARAMETERS_4                                                                 0x072a
#define mmHUBPREQ1_VBLANK_PARAMETERS_4_BASE_IDX                                                        2
#define mmHUBPREQ1_FLIP_PARAMETERS_0                                                                   0x072b
#define mmHUBPREQ1_FLIP_PARAMETERS_0_BASE_IDX                                                          2
#define mmHUBPREQ1_FLIP_PARAMETERS_1                                                                   0x072c
#define mmHUBPREQ1_FLIP_PARAMETERS_1_BASE_IDX                                                          2
#define mmHUBPREQ1_FLIP_PARAMETERS_2                                                                   0x072d
#define mmHUBPREQ1_FLIP_PARAMETERS_2_BASE_IDX                                                          2
#define mmHUBPREQ1_NOM_PARAMETERS_0                                                                    0x072e
#define mmHUBPREQ1_NOM_PARAMETERS_0_BASE_IDX                                                           2
#define mmHUBPREQ1_NOM_PARAMETERS_1                                                                    0x072f
#define mmHUBPREQ1_NOM_PARAMETERS_1_BASE_IDX                                                           2
#define mmHUBPREQ1_NOM_PARAMETERS_2                                                                    0x0730
#define mmHUBPREQ1_NOM_PARAMETERS_2_BASE_IDX                                                           2
#define mmHUBPREQ1_NOM_PARAMETERS_3                                                                    0x0731
#define mmHUBPREQ1_NOM_PARAMETERS_3_BASE_IDX                                                           2
#define mmHUBPREQ1_NOM_PARAMETERS_4                                                                    0x0732
#define mmHUBPREQ1_NOM_PARAMETERS_4_BASE_IDX                                                           2
#define mmHUBPREQ1_NOM_PARAMETERS_5                                                                    0x0733
#define mmHUBPREQ1_NOM_PARAMETERS_5_BASE_IDX                                                           2
#define mmHUBPREQ1_NOM_PARAMETERS_6                                                                    0x0734
#define mmHUBPREQ1_NOM_PARAMETERS_6_BASE_IDX                                                           2
#define mmHUBPREQ1_NOM_PARAMETERS_7                                                                    0x0735
#define mmHUBPREQ1_NOM_PARAMETERS_7_BASE_IDX                                                           2
#define mmHUBPREQ1_PER_LINE_DELIVERY_PRE                                                               0x0736
#define mmHUBPREQ1_PER_LINE_DELIVERY_PRE_BASE_IDX                                                      2
#define mmHUBPREQ1_PER_LINE_DELIVERY                                                                   0x0737
#define mmHUBPREQ1_PER_LINE_DELIVERY_BASE_IDX                                                          2
#define mmHUBPREQ1_CURSOR_SETTINGS                                                                     0x0738
#define mmHUBPREQ1_CURSOR_SETTINGS_BASE_IDX                                                            2
#define mmHUBPREQ1_REF_FREQ_TO_PIX_FREQ                                                                0x0739
#define mmHUBPREQ1_REF_FREQ_TO_PIX_FREQ_BASE_IDX                                                       2
#define mmHUBPREQ1_VBLANK_PARAMETERS_5                                                                 0x073f
#define mmHUBPREQ1_VBLANK_PARAMETERS_5_BASE_IDX                                                        2
#define mmHUBPREQ1_VBLANK_PARAMETERS_6                                                                 0x0740
#define mmHUBPREQ1_VBLANK_PARAMETERS_6_BASE_IDX                                                        2
#define mmHUBPREQ1_FLIP_PARAMETERS_3                                                                   0x0741
#define mmHUBPREQ1_FLIP_PARAMETERS_3_BASE_IDX                                                          2
#define mmHUBPREQ1_FLIP_PARAMETERS_4                                                                   0x0742
#define mmHUBPREQ1_FLIP_PARAMETERS_4_BASE_IDX                                                          2
#define mmHUBPREQ1_FLIP_PARAMETERS_5                                                                   0x0743
#define mmHUBPREQ1_FLIP_PARAMETERS_5_BASE_IDX                                                          2
#define mmHUBPREQ1_FLIP_PARAMETERS_6                                                                   0x0744
#define mmHUBPREQ1_FLIP_PARAMETERS_6_BASE_IDX                                                          2


// addressBlock: dce_dc_dcbubp1_dispdec_hubpret_dispdec
// base address: 0x370
#define mmHUBPRET1_HUBPRET_CONTROL                                                                     0x0748
#define mmHUBPRET1_HUBPRET_CONTROL_BASE_IDX                                                            2
#define mmHUBPRET1_HUBPRET_READ_LINE_VALUE                                                             0x0750
#define mmHUBPRET1_HUBPRET_READ_LINE_VALUE_BASE_IDX                                                    2
#define mmHUBPRET1_HUBPRET_READ_LINE_STATUS                                                            0x0751
#define mmHUBPRET1_HUBPRET_READ_LINE_STATUS_BASE_IDX                                                   2


// addressBlock: dce_dc_dcbubp1_dispdec_cursor0_dispdec
// base address: 0x370
#define mmCURSOR0_1_CURSOR_CONTROL                                                                     0x0754
#define mmCURSOR0_1_CURSOR_CONTROL_BASE_IDX                                                            2
#define mmCURSOR0_1_CURSOR_SURFACE_ADDRESS                                                             0x0755
#define mmCURSOR0_1_CURSOR_SURFACE_ADDRESS_BASE_IDX                                                    2
#define mmCURSOR0_1_CURSOR_SURFACE_ADDRESS_HIGH                                                        0x0756
#define mmCURSOR0_1_CURSOR_SURFACE_ADDRESS_HIGH_BASE_IDX                                               2
#define mmCURSOR0_1_CURSOR_SIZE                                                                        0x0757
#define mmCURSOR0_1_CURSOR_SIZE_BASE_IDX                                                               2
#define mmCURSOR0_1_CURSOR_POSITION                                                                    0x0758
#define mmCURSOR0_1_CURSOR_POSITION_BASE_IDX                                                           2
#define mmCURSOR0_1_CURSOR_HOT_SPOT                                                                    0x0759
#define mmCURSOR0_1_CURSOR_HOT_SPOT_BASE_IDX                                                           2
#define mmCURSOR0_1_CURSOR_DST_OFFSET                                                                  0x075b
#define mmCURSOR0_1_CURSOR_DST_OFFSET_BASE_IDX                                                         2
#define mmCURSOR0_1_DMDATA_ADDRESS_HIGH                                                                0x075e
#define mmCURSOR0_1_DMDATA_ADDRESS_HIGH_BASE_IDX                                                       2
#define mmCURSOR0_1_DMDATA_ADDRESS_LOW                                                                 0x075f
#define mmCURSOR0_1_DMDATA_ADDRESS_LOW_BASE_IDX                                                        2
#define mmCURSOR0_1_DMDATA_CNTL                                                                        0x0760
#define mmCURSOR0_1_DMDATA_CNTL_BASE_IDX                                                               2
#define mmCURSOR0_1_DMDATA_QOS_CNTL                                                                    0x0761
#define mmCURSOR0_1_DMDATA_QOS_CNTL_BASE_IDX                                                           2
#define mmCURSOR0_1_DMDATA_STATUS                                                                      0x0762
#define mmCURSOR0_1_DMDATA_STATUS_BASE_IDX                                                             2
#define mmCURSOR0_1_DMDATA_SW_CNTL                                                                     0x0763
#define mmCURSOR0_1_DMDATA_SW_CNTL_BASE_IDX                                                            2
#define mmCURSOR0_1_DMDATA_SW_DATA                                                                     0x0764
#define mmCURSOR0_1_DMDATA_SW_DATA_BASE_IDX                                                            2


// addressBlock: dce_dc_dcbubp1_dispdec_hubp_dcperfmon_dc_perfmon_dispdec
// base address: 0x1de4


// addressBlock: dce_dc_dpp0_dispdec_dpp_top_dispdec
// base address: 0x0
#define mmDPP_TOP0_DPP_CONTROL                                                                         0x0cc5
#define mmDPP_TOP0_DPP_CONTROL_BASE_IDX                                                                2
#define mmDPP_TOP0_DPP_CRC_VAL_R_G                                                                     0x0cc7
#define mmDPP_TOP0_DPP_CRC_VAL_R_G_BASE_IDX                                                            2
#define mmDPP_TOP0_DPP_CRC_VAL_B_A                                                                     0x0cc8
#define mmDPP_TOP0_DPP_CRC_VAL_B_A_BASE_IDX                                                            2
#define mmDPP_TOP0_DPP_CRC_CTRL                                                                        0x0cc9
#define mmDPP_TOP0_DPP_CRC_CTRL_BASE_IDX                                                               2


// addressBlock: dce_dc_dpp0_dispdec_cnvc_cfg_dispdec
// base address: 0x0
#define mmCNVC_CFG0_CNVC_SURFACE_PIXEL_FORMAT                                                          0x0ccf
#define mmCNVC_CFG0_CNVC_SURFACE_PIXEL_FORMAT_BASE_IDX                                                 2
#define mmCNVC_CFG0_FORMAT_CONTROL                                                                     0x0cd0
#define mmCNVC_CFG0_FORMAT_CONTROL_BASE_IDX                                                            2
#define mmCNVC_CFG0_FCNV_FP_BIAS_R                                                                     0x0cd1
#define mmCNVC_CFG0_FCNV_FP_BIAS_R_BASE_IDX                                                            2
#define mmCNVC_CFG0_FCNV_FP_BIAS_G                                                                     0x0cd2
#define mmCNVC_CFG0_FCNV_FP_BIAS_G_BASE_IDX                                                            2
#define mmCNVC_CFG0_FCNV_FP_BIAS_B                                                                     0x0cd3
#define mmCNVC_CFG0_FCNV_FP_BIAS_B_BASE_IDX                                                            2
#define mmCNVC_CFG0_FCNV_FP_SCALE_R                                                                    0x0cd4
#define mmCNVC_CFG0_FCNV_FP_SCALE_R_BASE_IDX                                                           2
#define mmCNVC_CFG0_FCNV_FP_SCALE_G                                                                    0x0cd5
#define mmCNVC_CFG0_FCNV_FP_SCALE_G_BASE_IDX                                                           2
#define mmCNVC_CFG0_FCNV_FP_SCALE_B                                                                    0x0cd6
#define mmCNVC_CFG0_FCNV_FP_SCALE_B_BASE_IDX                                                           2
#define mmCNVC_CFG0_COLOR_KEYER_CONTROL                                                                0x0cd7
#define mmCNVC_CFG0_COLOR_KEYER_CONTROL_BASE_IDX                                                       2
#define mmCNVC_CFG0_COLOR_KEYER_ALPHA                                                                  0x0cd8
#define mmCNVC_CFG0_COLOR_KEYER_ALPHA_BASE_IDX                                                         2
#define mmCNVC_CFG0_COLOR_KEYER_RED                                                                    0x0cd9
#define mmCNVC_CFG0_COLOR_KEYER_RED_BASE_IDX                                                           2
#define mmCNVC_CFG0_COLOR_KEYER_GREEN                                                                  0x0cda
#define mmCNVC_CFG0_COLOR_KEYER_GREEN_BASE_IDX                                                         2
#define mmCNVC_CFG0_COLOR_KEYER_BLUE                                                                   0x0cdb
#define mmCNVC_CFG0_COLOR_KEYER_BLUE_BASE_IDX                                                          2
#define mmCNVC_CFG0_ALPHA_2BIT_LUT                                                                     0x0cdd
#define mmCNVC_CFG0_ALPHA_2BIT_LUT_BASE_IDX                                                            2
#define mmCNVC_CFG0_PRE_DEALPHA                                                                        0x0cde
#define mmCNVC_CFG0_PRE_DEALPHA_BASE_IDX                                                               2
#define mmCNVC_CFG0_PRE_CSC_MODE                                                                       0x0cdf
#define mmCNVC_CFG0_PRE_CSC_MODE_BASE_IDX                                                              2
#define mmCNVC_CFG0_PRE_CSC_C11_C12                                                                    0x0ce0
#define mmCNVC_CFG0_PRE_CSC_C11_C12_BASE_IDX                                                           2
#define mmCNVC_CFG0_PRE_CSC_C33_C34                                                                    0x0ce5
#define mmCNVC_CFG0_PRE_CSC_C33_C34_BASE_IDX                                                           2
#define mmCNVC_CFG0_PRE_CSC_B_C11_C12                                                                  0x0ce6
#define mmCNVC_CFG0_PRE_CSC_B_C11_C12_BASE_IDX                                                         2
#define mmCNVC_CFG0_PRE_CSC_B_C33_C34                                                                  0x0ceb
#define mmCNVC_CFG0_PRE_CSC_B_C33_C34_BASE_IDX                                                         2
#define mmCNVC_CFG0_PRE_DEGAM                                                                          0x0ced
#define mmCNVC_CFG0_PRE_DEGAM_BASE_IDX                                                                 2
#define mmCNVC_CFG0_PRE_REALPHA                                                                        0x0cee
#define mmCNVC_CFG0_PRE_REALPHA_BASE_IDX                                                               2


// addressBlock: dce_dc_dpp0_dispdec_cnvc_cur_dispdec
// base address: 0x0
#define mmCNVC_CUR0_CURSOR0_CONTROL                                                                    0x0cf1
#define mmCNVC_CUR0_CURSOR0_CONTROL_BASE_IDX                                                           2
#define mmCNVC_CUR0_CURSOR0_COLOR0                                                                     0x0cf2
#define mmCNVC_CUR0_CURSOR0_COLOR0_BASE_IDX                                                            2
#define mmCNVC_CUR0_CURSOR0_COLOR1                                                                     0x0cf3
#define mmCNVC_CUR0_CURSOR0_COLOR1_BASE_IDX                                                            2
#define mmCNVC_CUR0_CURSOR0_FP_SCALE_BIAS                                                              0x0cf4
#define mmCNVC_CUR0_CURSOR0_FP_SCALE_BIAS_BASE_IDX                                                     2


// addressBlock: dce_dc_dpp0_dispdec_dscl_dispdec
// base address: 0x0
#define mmDSCL0_SCL_COEF_RAM_TAP_SELECT                                                                0x0cf9
#define mmDSCL0_SCL_COEF_RAM_TAP_SELECT_BASE_IDX                                                       2
#define mmDSCL0_SCL_COEF_RAM_TAP_DATA                                                                  0x0cfa
#define mmDSCL0_SCL_COEF_RAM_TAP_DATA_BASE_IDX                                                         2
#define mmDSCL0_SCL_MODE                                                                               0x0cfb
#define mmDSCL0_SCL_MODE_BASE_IDX                                                                      2
#define mmDSCL0_SCL_TAP_CONTROL                                                                        0x0cfc
#define mmDSCL0_SCL_TAP_CONTROL_BASE_IDX                                                               2
#define mmDSCL0_DSCL_CONTROL                                                                           0x0cfd
#define mmDSCL0_DSCL_CONTROL_BASE_IDX                                                                  2
#define mmDSCL0_DSCL_2TAP_CONTROL                                                                      0x0cfe
#define mmDSCL0_DSCL_2TAP_CONTROL_BASE_IDX                                                             2
#define mmDSCL0_SCL_HORZ_FILTER_SCALE_RATIO                                                            0x0d00
#define mmDSCL0_SCL_HORZ_FILTER_SCALE_RATIO_BASE_IDX                                                   2
#define mmDSCL0_SCL_HORZ_FILTER_INIT                                                                   0x0d01
#define mmDSCL0_SCL_HORZ_FILTER_INIT_BASE_IDX                                                          2
#define mmDSCL0_SCL_HORZ_FILTER_SCALE_RATIO_C                                                          0x0d02
#define mmDSCL0_SCL_HORZ_FILTER_SCALE_RATIO_C_BASE_IDX                                                 2
#define mmDSCL0_SCL_HORZ_FILTER_INIT_C                                                                 0x0d03
#define mmDSCL0_SCL_HORZ_FILTER_INIT_C_BASE_IDX                                                        2
#define mmDSCL0_SCL_VERT_FILTER_SCALE_RATIO                                                            0x0d04
#define mmDSCL0_SCL_VERT_FILTER_SCALE_RATIO_BASE_IDX                                                   2
#define mmDSCL0_SCL_VERT_FILTER_INIT                                                                   0x0d05
#define mmDSCL0_SCL_VERT_FILTER_INIT_BASE_IDX                                                          2
#define mmDSCL0_SCL_VERT_FILTER_INIT_BOT                                                               0x0d06
#define mmDSCL0_SCL_VERT_FILTER_INIT_BOT_BASE_IDX                                                      2
#define mmDSCL0_SCL_VERT_FILTER_SCALE_RATIO_C                                                          0x0d07
#define mmDSCL0_SCL_VERT_FILTER_SCALE_RATIO_C_BASE_IDX                                                 2
#define mmDSCL0_SCL_VERT_FILTER_INIT_C                                                                 0x0d08
#define mmDSCL0_SCL_VERT_FILTER_INIT_C_BASE_IDX                                                        2
#define mmDSCL0_SCL_VERT_FILTER_INIT_BOT_C                                                             0x0d09
#define mmDSCL0_SCL_VERT_FILTER_INIT_BOT_C_BASE_IDX                                                    2
#define mmDSCL0_DSCL_AUTOCAL                                                                           0x0d0c
#define mmDSCL0_DSCL_AUTOCAL_BASE_IDX                                                                  2
#define mmDSCL0_DSCL_EXT_OVERSCAN_LEFT_RIGHT                                                           0x0d0d
#define mmDSCL0_DSCL_EXT_OVERSCAN_LEFT_RIGHT_BASE_IDX                                                  2
#define mmDSCL0_DSCL_EXT_OVERSCAN_TOP_BOTTOM                                                           0x0d0e
#define mmDSCL0_DSCL_EXT_OVERSCAN_TOP_BOTTOM_BASE_IDX                                                  2
#define mmDSCL0_OTG_H_BLANK                                                                            0x0d0f
#define mmDSCL0_OTG_H_BLANK_BASE_IDX                                                                   2
#define mmDSCL0_OTG_V_BLANK                                                                            0x0d10
#define mmDSCL0_OTG_V_BLANK_BASE_IDX                                                                   2
#define mmDSCL0_RECOUT_START                                                                           0x0d11
#define mmDSCL0_RECOUT_START_BASE_IDX                                                                  2
#define mmDSCL0_RECOUT_SIZE                                                                            0x0d12
#define mmDSCL0_RECOUT_SIZE_BASE_IDX                                                                   2
#define mmDSCL0_MPC_SIZE                                                                               0x0d13
#define mmDSCL0_MPC_SIZE_BASE_IDX                                                                      2
#define mmDSCL0_LB_DATA_FORMAT                                                                         0x0d14
#define mmDSCL0_LB_DATA_FORMAT_BASE_IDX                                                                2
#define mmDSCL0_LB_MEMORY_CTRL                                                                         0x0d15
#define mmDSCL0_LB_MEMORY_CTRL_BASE_IDX                                                                2
#define mmDSCL0_DSCL_MEM_PWR_CTRL                                                                      0x0d17
#define mmDSCL0_DSCL_MEM_PWR_CTRL_BASE_IDX                                                             2
#define mmDSCL0_DSCL_MEM_PWR_STATUS                                                                    0x0d18
#define mmDSCL0_DSCL_MEM_PWR_STATUS_BASE_IDX                                                           2
#define mmDSCL0_OBUF_MEM_PWR_CTRL                                                                      0x0d1a
#define mmDSCL0_OBUF_MEM_PWR_CTRL_BASE_IDX                                                             2


// addressBlock: dce_dc_dpp0_dispdec_cm_dispdec
// base address: 0x0
#define mmCM0_CM_CONTROL                                                                               0x0d20
#define mmCM0_CM_CONTROL_BASE_IDX                                                                      2
#define mmCM0_CM_POST_CSC_CONTROL                                                                      0x0d21
#define mmCM0_CM_POST_CSC_CONTROL_BASE_IDX                                                             2
#define mmCM0_CM_POST_CSC_C11_C12                                                                      0x0d22
#define mmCM0_CM_POST_CSC_C11_C12_BASE_IDX                                                             2
#define mmCM0_CM_POST_CSC_C33_C34                                                                      0x0d27
#define mmCM0_CM_POST_CSC_C33_C34_BASE_IDX                                                             2
#define mmCM0_CM_POST_CSC_B_C11_C12                                                                    0x0d28
#define mmCM0_CM_POST_CSC_B_C11_C12_BASE_IDX                                                           2
#define mmCM0_CM_POST_CSC_B_C33_C34                                                                    0x0d2d
#define mmCM0_CM_POST_CSC_B_C33_C34_BASE_IDX                                                           2
#define mmCM0_CM_GAMUT_REMAP_CONTROL                                                                   0x0d2e
#define mmCM0_CM_GAMUT_REMAP_CONTROL_BASE_IDX                                                          2
#define mmCM0_CM_GAMUT_REMAP_C11_C12                                                                   0x0d2f
#define mmCM0_CM_GAMUT_REMAP_C11_C12_BASE_IDX                                                          2
#define mmCM0_CM_GAMUT_REMAP_C13_C14                                                                   0x0d30
#define mmCM0_CM_GAMUT_REMAP_C13_C14_BASE_IDX                                                          2
#define mmCM0_CM_GAMUT_REMAP_C21_C22                                                                   0x0d31
#define mmCM0_CM_GAMUT_REMAP_C21_C22_BASE_IDX                                                          2
#define mmCM0_CM_GAMUT_REMAP_C23_C24                                                                   0x0d32
#define mmCM0_CM_GAMUT_REMAP_C23_C24_BASE_IDX                                                          2
#define mmCM0_CM_GAMUT_REMAP_C31_C32                                                                   0x0d33
#define mmCM0_CM_GAMUT_REMAP_C31_C32_BASE_IDX                                                          2
#define mmCM0_CM_GAMUT_REMAP_C33_C34                                                                   0x0d34
#define mmCM0_CM_GAMUT_REMAP_C33_C34_BASE_IDX                                                          2
#define mmCM0_CM_GAMUT_REMAP_B_C11_C12                                                                 0x0d35
#define mmCM0_CM_GAMUT_REMAP_B_C11_C12_BASE_IDX                                                        2
#define mmCM0_CM_GAMUT_REMAP_B_C13_C14                                                                 0x0d36
#define mmCM0_CM_GAMUT_REMAP_B_C13_C14_BASE_IDX                                                        2
#define mmCM0_CM_GAMUT_REMAP_B_C21_C22                                                                 0x0d37
#define mmCM0_CM_GAMUT_REMAP_B_C21_C22_BASE_IDX                                                        2
#define mmCM0_CM_GAMUT_REMAP_B_C23_C24                                                                 0x0d38
#define mmCM0_CM_GAMUT_REMAP_B_C23_C24_BASE_IDX                                                        2
#define mmCM0_CM_GAMUT_REMAP_B_C31_C32                                                                 0x0d39
#define mmCM0_CM_GAMUT_REMAP_B_C31_C32_BASE_IDX                                                        2
#define mmCM0_CM_GAMUT_REMAP_B_C33_C34                                                                 0x0d3a
#define mmCM0_CM_GAMUT_REMAP_B_C33_C34_BASE_IDX                                                        2
#define mmCM0_CM_BIAS_CR_R                                                                             0x0d3b
#define mmCM0_CM_BIAS_CR_R_BASE_IDX                                                                    2
#define mmCM0_CM_BIAS_Y_G_CB_B                                                                         0x0d3c
#define mmCM0_CM_BIAS_Y_G_CB_B_BASE_IDX                                                                2
#define mmCM0_CM_GAMCOR_CONTROL                                                                        0x0d3d
#define mmCM0_CM_GAMCOR_CONTROL_BASE_IDX                                                               2
#define mmCM0_CM_GAMCOR_LUT_INDEX                                                                      0x0d3e
#define mmCM0_CM_GAMCOR_LUT_INDEX_BASE_IDX                                                             2
#define mmCM0_CM_GAMCOR_LUT_DATA                                                                       0x0d3f
#define mmCM0_CM_GAMCOR_LUT_DATA_BASE_IDX                                                              2
#define mmCM0_CM_GAMCOR_LUT_CONTROL                                                                    0x0d40
#define mmCM0_CM_GAMCOR_LUT_CONTROL_BASE_IDX                                                           2
#define mmCM0_CM_GAMCOR_RAMA_START_CNTL_B                                                              0x0d41
#define mmCM0_CM_GAMCOR_RAMA_START_CNTL_B_BASE_IDX                                                     2
#define mmCM0_CM_GAMCOR_RAMA_START_CNTL_G                                                              0x0d42
#define mmCM0_CM_GAMCOR_RAMA_START_CNTL_G_BASE_IDX                                                     2
#define mmCM0_CM_GAMCOR_RAMA_START_CNTL_R                                                              0x0d43
#define mmCM0_CM_GAMCOR_RAMA_START_CNTL_R_BASE_IDX                                                     2
#define mmCM0_CM_GAMCOR_RAMA_START_SLOPE_CNTL_B                                                        0x0d44
#define mmCM0_CM_GAMCOR_RAMA_START_SLOPE_CNTL_B_BASE_IDX                                               2
#define mmCM0_CM_GAMCOR_RAMA_START_SLOPE_CNTL_G                                                        0x0d45
#define mmCM0_CM_GAMCOR_RAMA_START_SLOPE_CNTL_G_BASE_IDX                                               2
#define mmCM0_CM_GAMCOR_RAMA_START_SLOPE_CNTL_R                                                        0x0d46
#define mmCM0_CM_GAMCOR_RAMA_START_SLOPE_CNTL_R_BASE_IDX                                               2
#define mmCM0_CM_GAMCOR_RAMA_START_BASE_CNTL_B                                                         0x0d47
#define mmCM0_CM_GAMCOR_RAMA_START_BASE_CNTL_B_BASE_IDX                                                2
#define mmCM0_CM_GAMCOR_RAMA_START_BASE_CNTL_G                                                         0x0d48
#define mmCM0_CM_GAMCOR_RAMA_START_BASE_CNTL_G_BASE_IDX                                                2
#define mmCM0_CM_GAMCOR_RAMA_START_BASE_CNTL_R                                                         0x0d49
#define mmCM0_CM_GAMCOR_RAMA_START_BASE_CNTL_R_BASE_IDX                                                2
#define mmCM0_CM_GAMCOR_RAMA_END_CNTL1_B                                                               0x0d4a
#define mmCM0_CM_GAMCOR_RAMA_END_CNTL1_B_BASE_IDX                                                      2
#define mmCM0_CM_GAMCOR_RAMA_END_CNTL2_B                                                               0x0d4b
#define mmCM0_CM_GAMCOR_RAMA_END_CNTL2_B_BASE_IDX                                                      2
#define mmCM0_CM_GAMCOR_RAMA_END_CNTL1_G                                                               0x0d4c
#define mmCM0_CM_GAMCOR_RAMA_END_CNTL1_G_BASE_IDX                                                      2
#define mmCM0_CM_GAMCOR_RAMA_END_CNTL2_G                                                               0x0d4d
#define mmCM0_CM_GAMCOR_RAMA_END_CNTL2_G_BASE_IDX                                                      2
#define mmCM0_CM_GAMCOR_RAMA_END_CNTL1_R                                                               0x0d4e
#define mmCM0_CM_GAMCOR_RAMA_END_CNTL1_R_BASE_IDX                                                      2
#define mmCM0_CM_GAMCOR_RAMA_END_CNTL2_R                                                               0x0d4f
#define mmCM0_CM_GAMCOR_RAMA_END_CNTL2_R_BASE_IDX                                                      2
#define mmCM0_CM_GAMCOR_RAMA_OFFSET_B                                                                  0x0d50
#define mmCM0_CM_GAMCOR_RAMA_OFFSET_B_BASE_IDX                                                         2
#define mmCM0_CM_GAMCOR_RAMA_OFFSET_G                                                                  0x0d51
#define mmCM0_CM_GAMCOR_RAMA_OFFSET_G_BASE_IDX                                                         2
#define mmCM0_CM_GAMCOR_RAMA_OFFSET_R                                                                  0x0d52
#define mmCM0_CM_GAMCOR_RAMA_OFFSET_R_BASE_IDX                                                         2
#define mmCM0_CM_GAMCOR_RAMA_REGION_0_1                                                                0x0d53
#define mmCM0_CM_GAMCOR_RAMA_REGION_0_1_BASE_IDX                                                       2
#define mmCM0_CM_GAMCOR_RAMA_REGION_32_33                                                              0x0d63
#define mmCM0_CM_GAMCOR_RAMA_REGION_32_33_BASE_IDX                                                     2
#define mmCM0_CM_GAMCOR_RAMB_START_CNTL_B                                                              0x0d64
#define mmCM0_CM_GAMCOR_RAMB_START_CNTL_B_BASE_IDX                                                     2
#define mmCM0_CM_GAMCOR_RAMB_START_CNTL_G                                                              0x0d65
#define mmCM0_CM_GAMCOR_RAMB_START_CNTL_G_BASE_IDX                                                     2
#define mmCM0_CM_GAMCOR_RAMB_START_CNTL_R                                                              0x0d66
#define mmCM0_CM_GAMCOR_RAMB_START_CNTL_R_BASE_IDX                                                     2
#define mmCM0_CM_GAMCOR_RAMB_START_SLOPE_CNTL_B                                                        0x0d67
#define mmCM0_CM_GAMCOR_RAMB_START_SLOPE_CNTL_B_BASE_IDX                                               2
#define mmCM0_CM_GAMCOR_RAMB_START_SLOPE_CNTL_G                                                        0x0d68
#define mmCM0_CM_GAMCOR_RAMB_START_SLOPE_CNTL_G_BASE_IDX                                               2
#define mmCM0_CM_GAMCOR_RAMB_START_SLOPE_CNTL_R                                                        0x0d69
#define mmCM0_CM_GAMCOR_RAMB_START_SLOPE_CNTL_R_BASE_IDX                                               2
#define mmCM0_CM_GAMCOR_RAMB_START_BASE_CNTL_B                                                         0x0d6a
#define mmCM0_CM_GAMCOR_RAMB_START_BASE_CNTL_B_BASE_IDX                                                2
#define mmCM0_CM_GAMCOR_RAMB_START_BASE_CNTL_G                                                         0x0d6b
#define mmCM0_CM_GAMCOR_RAMB_START_BASE_CNTL_G_BASE_IDX                                                2
#define mmCM0_CM_GAMCOR_RAMB_START_BASE_CNTL_R                                                         0x0d6c
#define mmCM0_CM_GAMCOR_RAMB_START_BASE_CNTL_R_BASE_IDX                                                2
#define mmCM0_CM_GAMCOR_RAMB_END_CNTL1_B                                                               0x0d6d
#define mmCM0_CM_GAMCOR_RAMB_END_CNTL1_B_BASE_IDX                                                      2
#define mmCM0_CM_GAMCOR_RAMB_END_CNTL2_B                                                               0x0d6e
#define mmCM0_CM_GAMCOR_RAMB_END_CNTL2_B_BASE_IDX                                                      2
#define mmCM0_CM_GAMCOR_RAMB_END_CNTL1_G                                                               0x0d6f
#define mmCM0_CM_GAMCOR_RAMB_END_CNTL1_G_BASE_IDX                                                      2
#define mmCM0_CM_GAMCOR_RAMB_END_CNTL2_G                                                               0x0d70
#define mmCM0_CM_GAMCOR_RAMB_END_CNTL2_G_BASE_IDX                                                      2
#define mmCM0_CM_GAMCOR_RAMB_END_CNTL1_R                                                               0x0d71
#define mmCM0_CM_GAMCOR_RAMB_END_CNTL1_R_BASE_IDX                                                      2
#define mmCM0_CM_GAMCOR_RAMB_END_CNTL2_R                                                               0x0d72
#define mmCM0_CM_GAMCOR_RAMB_END_CNTL2_R_BASE_IDX                                                      2
#define mmCM0_CM_GAMCOR_RAMB_OFFSET_B                                                                  0x0d73
#define mmCM0_CM_GAMCOR_RAMB_OFFSET_B_BASE_IDX                                                         2
#define mmCM0_CM_GAMCOR_RAMB_OFFSET_G                                                                  0x0d74
#define mmCM0_CM_GAMCOR_RAMB_OFFSET_G_BASE_IDX                                                         2
#define mmCM0_CM_GAMCOR_RAMB_OFFSET_R                                                                  0x0d75
#define mmCM0_CM_GAMCOR_RAMB_OFFSET_R_BASE_IDX                                                         2
#define mmCM0_CM_GAMCOR_RAMB_REGION_0_1                                                                0x0d76
#define mmCM0_CM_GAMCOR_RAMB_REGION_0_1_BASE_IDX                                                       2
#define mmCM0_CM_GAMCOR_RAMB_REGION_32_33                                                              0x0d86
#define mmCM0_CM_GAMCOR_RAMB_REGION_32_33_BASE_IDX                                                     2
#define mmCM0_CM_BLNDGAM_CONTROL                                                                       0x0d87
#define mmCM0_CM_BLNDGAM_CONTROL_BASE_IDX                                                              2
#define mmCM0_CM_BLNDGAM_LUT_INDEX                                                                     0x0d88
#define mmCM0_CM_BLNDGAM_LUT_INDEX_BASE_IDX                                                            2
#define mmCM0_CM_BLNDGAM_LUT_DATA                                                                      0x0d89
#define mmCM0_CM_BLNDGAM_LUT_DATA_BASE_IDX                                                             2
#define mmCM0_CM_BLNDGAM_LUT_CONTROL                                                                   0x0d8a
#define mmCM0_CM_BLNDGAM_LUT_CONTROL_BASE_IDX                                                          2
#define mmCM0_CM_BLNDGAM_RAMA_START_CNTL_B                                                             0x0d8b
#define mmCM0_CM_BLNDGAM_RAMA_START_CNTL_B_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMA_START_CNTL_G                                                             0x0d8c
#define mmCM0_CM_BLNDGAM_RAMA_START_CNTL_G_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMA_START_CNTL_R                                                             0x0d8d
#define mmCM0_CM_BLNDGAM_RAMA_START_CNTL_R_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMA_START_SLOPE_CNTL_B                                                       0x0d8e
#define mmCM0_CM_BLNDGAM_RAMA_START_SLOPE_CNTL_B_BASE_IDX                                              2
#define mmCM0_CM_BLNDGAM_RAMA_START_SLOPE_CNTL_G                                                       0x0d8f
#define mmCM0_CM_BLNDGAM_RAMA_START_SLOPE_CNTL_G_BASE_IDX                                              2
#define mmCM0_CM_BLNDGAM_RAMA_START_SLOPE_CNTL_R                                                       0x0d90
#define mmCM0_CM_BLNDGAM_RAMA_START_SLOPE_CNTL_R_BASE_IDX                                              2
#define mmCM0_CM_BLNDGAM_RAMA_END_CNTL1_B                                                              0x0d94
#define mmCM0_CM_BLNDGAM_RAMA_END_CNTL1_B_BASE_IDX                                                     2
#define mmCM0_CM_BLNDGAM_RAMA_END_CNTL2_B                                                              0x0d95
#define mmCM0_CM_BLNDGAM_RAMA_END_CNTL2_B_BASE_IDX                                                     2
#define mmCM0_CM_BLNDGAM_RAMA_END_CNTL1_G                                                              0x0d96
#define mmCM0_CM_BLNDGAM_RAMA_END_CNTL1_G_BASE_IDX                                                     2
#define mmCM0_CM_BLNDGAM_RAMA_END_CNTL2_G                                                              0x0d97
#define mmCM0_CM_BLNDGAM_RAMA_END_CNTL2_G_BASE_IDX                                                     2
#define mmCM0_CM_BLNDGAM_RAMA_END_CNTL1_R                                                              0x0d98
#define mmCM0_CM_BLNDGAM_RAMA_END_CNTL1_R_BASE_IDX                                                     2
#define mmCM0_CM_BLNDGAM_RAMA_END_CNTL2_R                                                              0x0d99
#define mmCM0_CM_BLNDGAM_RAMA_END_CNTL2_R_BASE_IDX                                                     2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_0_1                                                               0x0d9d
#define mmCM0_CM_BLNDGAM_RAMA_REGION_0_1_BASE_IDX                                                      2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_2_3                                                               0x0d9e
#define mmCM0_CM_BLNDGAM_RAMA_REGION_2_3_BASE_IDX                                                      2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_4_5                                                               0x0d9f
#define mmCM0_CM_BLNDGAM_RAMA_REGION_4_5_BASE_IDX                                                      2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_6_7                                                               0x0da0
#define mmCM0_CM_BLNDGAM_RAMA_REGION_6_7_BASE_IDX                                                      2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_8_9                                                               0x0da1
#define mmCM0_CM_BLNDGAM_RAMA_REGION_8_9_BASE_IDX                                                      2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_10_11                                                             0x0da2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_10_11_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_12_13                                                             0x0da3
#define mmCM0_CM_BLNDGAM_RAMA_REGION_12_13_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_14_15                                                             0x0da4
#define mmCM0_CM_BLNDGAM_RAMA_REGION_14_15_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_16_17                                                             0x0da5
#define mmCM0_CM_BLNDGAM_RAMA_REGION_16_17_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_18_19                                                             0x0da6
#define mmCM0_CM_BLNDGAM_RAMA_REGION_18_19_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_20_21                                                             0x0da7
#define mmCM0_CM_BLNDGAM_RAMA_REGION_20_21_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_22_23                                                             0x0da8
#define mmCM0_CM_BLNDGAM_RAMA_REGION_22_23_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_24_25                                                             0x0da9
#define mmCM0_CM_BLNDGAM_RAMA_REGION_24_25_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_26_27                                                             0x0daa
#define mmCM0_CM_BLNDGAM_RAMA_REGION_26_27_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_28_29                                                             0x0dab
#define mmCM0_CM_BLNDGAM_RAMA_REGION_28_29_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_30_31                                                             0x0dac
#define mmCM0_CM_BLNDGAM_RAMA_REGION_30_31_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMA_REGION_32_33                                                             0x0dad
#define mmCM0_CM_BLNDGAM_RAMA_REGION_32_33_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_START_CNTL_B                                                             0x0dae
#define mmCM0_CM_BLNDGAM_RAMB_START_CNTL_B_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_START_CNTL_G                                                             0x0daf
#define mmCM0_CM_BLNDGAM_RAMB_START_CNTL_G_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_START_CNTL_R                                                             0x0db0
#define mmCM0_CM_BLNDGAM_RAMB_START_CNTL_R_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_START_SLOPE_CNTL_B                                                       0x0db1
#define mmCM0_CM_BLNDGAM_RAMB_START_SLOPE_CNTL_B_BASE_IDX                                              2
#define mmCM0_CM_BLNDGAM_RAMB_START_SLOPE_CNTL_G                                                       0x0db2
#define mmCM0_CM_BLNDGAM_RAMB_START_SLOPE_CNTL_G_BASE_IDX                                              2
#define mmCM0_CM_BLNDGAM_RAMB_START_SLOPE_CNTL_R                                                       0x0db3
#define mmCM0_CM_BLNDGAM_RAMB_START_SLOPE_CNTL_R_BASE_IDX                                              2
#define mmCM0_CM_BLNDGAM_RAMB_END_CNTL1_B                                                              0x0db7
#define mmCM0_CM_BLNDGAM_RAMB_END_CNTL1_B_BASE_IDX                                                     2
#define mmCM0_CM_BLNDGAM_RAMB_END_CNTL2_B                                                              0x0db8
#define mmCM0_CM_BLNDGAM_RAMB_END_CNTL2_B_BASE_IDX                                                     2
#define mmCM0_CM_BLNDGAM_RAMB_END_CNTL1_G                                                              0x0db9
#define mmCM0_CM_BLNDGAM_RAMB_END_CNTL1_G_BASE_IDX                                                     2
#define mmCM0_CM_BLNDGAM_RAMB_END_CNTL2_G                                                              0x0dba
#define mmCM0_CM_BLNDGAM_RAMB_END_CNTL2_G_BASE_IDX                                                     2
#define mmCM0_CM_BLNDGAM_RAMB_END_CNTL1_R                                                              0x0dbb
#define mmCM0_CM_BLNDGAM_RAMB_END_CNTL1_R_BASE_IDX                                                     2
#define mmCM0_CM_BLNDGAM_RAMB_END_CNTL2_R                                                              0x0dbc
#define mmCM0_CM_BLNDGAM_RAMB_END_CNTL2_R_BASE_IDX                                                     2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_0_1                                                               0x0dc0
#define mmCM0_CM_BLNDGAM_RAMB_REGION_0_1_BASE_IDX                                                      2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_2_3                                                               0x0dc1
#define mmCM0_CM_BLNDGAM_RAMB_REGION_2_3_BASE_IDX                                                      2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_4_5                                                               0x0dc2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_4_5_BASE_IDX                                                      2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_6_7                                                               0x0dc3
#define mmCM0_CM_BLNDGAM_RAMB_REGION_6_7_BASE_IDX                                                      2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_8_9                                                               0x0dc4
#define mmCM0_CM_BLNDGAM_RAMB_REGION_8_9_BASE_IDX                                                      2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_10_11                                                             0x0dc5
#define mmCM0_CM_BLNDGAM_RAMB_REGION_10_11_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_12_13                                                             0x0dc6
#define mmCM0_CM_BLNDGAM_RAMB_REGION_12_13_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_14_15                                                             0x0dc7
#define mmCM0_CM_BLNDGAM_RAMB_REGION_14_15_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_16_17                                                             0x0dc8
#define mmCM0_CM_BLNDGAM_RAMB_REGION_16_17_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_18_19                                                             0x0dc9
#define mmCM0_CM_BLNDGAM_RAMB_REGION_18_19_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_20_21                                                             0x0dca
#define mmCM0_CM_BLNDGAM_RAMB_REGION_20_21_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_22_23                                                             0x0dcb
#define mmCM0_CM_BLNDGAM_RAMB_REGION_22_23_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_24_25                                                             0x0dcc
#define mmCM0_CM_BLNDGAM_RAMB_REGION_24_25_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_26_27                                                             0x0dcd
#define mmCM0_CM_BLNDGAM_RAMB_REGION_26_27_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_28_29                                                             0x0dce
#define mmCM0_CM_BLNDGAM_RAMB_REGION_28_29_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_30_31                                                             0x0dcf
#define mmCM0_CM_BLNDGAM_RAMB_REGION_30_31_BASE_IDX                                                    2
#define mmCM0_CM_BLNDGAM_RAMB_REGION_32_33                                                             0x0dd0
#define mmCM0_CM_BLNDGAM_RAMB_REGION_32_33_BASE_IDX                                                    2
#define mmCM0_CM_HDR_MULT_COEF                                                                         0x0dd1
#define mmCM0_CM_HDR_MULT_COEF_BASE_IDX                                                                2
#define mmCM0_CM_MEM_PWR_CTRL                                                                          0x0dd2
#define mmCM0_CM_MEM_PWR_CTRL_BASE_IDX                                                                 2
#define mmCM0_CM_MEM_PWR_STATUS                                                                        0x0dd3
#define mmCM0_CM_MEM_PWR_STATUS_BASE_IDX                                                               2
#define mmCM0_CM_DEALPHA                                                                               0x0dd5
#define mmCM0_CM_DEALPHA_BASE_IDX                                                                      2
#define mmCM0_CM_SHAPER_CONTROL                                                                        0x0dd7
#define mmCM0_CM_SHAPER_CONTROL_BASE_IDX                                                               2
#define mmCM0_CM_SHAPER_LUT_INDEX                                                                      0x0ddd
#define mmCM0_CM_SHAPER_LUT_INDEX_BASE_IDX                                                             2
#define mmCM0_CM_SHAPER_LUT_DATA                                                                       0x0dde
#define mmCM0_CM_SHAPER_LUT_DATA_BASE_IDX                                                              2
#define mmCM0_CM_SHAPER_LUT_WRITE_EN_MASK                                                              0x0ddf
#define mmCM0_CM_SHAPER_LUT_WRITE_EN_MASK_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_START_CNTL_B                                                              0x0de0
#define mmCM0_CM_SHAPER_RAMA_START_CNTL_B_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_START_CNTL_G                                                              0x0de1
#define mmCM0_CM_SHAPER_RAMA_START_CNTL_G_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_START_CNTL_R                                                              0x0de2
#define mmCM0_CM_SHAPER_RAMA_START_CNTL_R_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_END_CNTL_B                                                                0x0de3
#define mmCM0_CM_SHAPER_RAMA_END_CNTL_B_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMA_END_CNTL_G                                                                0x0de4
#define mmCM0_CM_SHAPER_RAMA_END_CNTL_G_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMA_END_CNTL_R                                                                0x0de5
#define mmCM0_CM_SHAPER_RAMA_END_CNTL_R_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMA_REGION_0_1                                                                0x0de6
#define mmCM0_CM_SHAPER_RAMA_REGION_0_1_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMA_REGION_2_3                                                                0x0de7
#define mmCM0_CM_SHAPER_RAMA_REGION_2_3_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMA_REGION_4_5                                                                0x0de8
#define mmCM0_CM_SHAPER_RAMA_REGION_4_5_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMA_REGION_6_7                                                                0x0de9
#define mmCM0_CM_SHAPER_RAMA_REGION_6_7_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMA_REGION_8_9                                                                0x0dea
#define mmCM0_CM_SHAPER_RAMA_REGION_8_9_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMA_REGION_10_11                                                              0x0deb
#define mmCM0_CM_SHAPER_RAMA_REGION_10_11_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_REGION_12_13                                                              0x0dec
#define mmCM0_CM_SHAPER_RAMA_REGION_12_13_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_REGION_14_15                                                              0x0ded
#define mmCM0_CM_SHAPER_RAMA_REGION_14_15_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_REGION_16_17                                                              0x0dee
#define mmCM0_CM_SHAPER_RAMA_REGION_16_17_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_REGION_18_19                                                              0x0def
#define mmCM0_CM_SHAPER_RAMA_REGION_18_19_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_REGION_20_21                                                              0x0df0
#define mmCM0_CM_SHAPER_RAMA_REGION_20_21_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_REGION_22_23                                                              0x0df1
#define mmCM0_CM_SHAPER_RAMA_REGION_22_23_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_REGION_24_25                                                              0x0df2
#define mmCM0_CM_SHAPER_RAMA_REGION_24_25_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_REGION_26_27                                                              0x0df3
#define mmCM0_CM_SHAPER_RAMA_REGION_26_27_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_REGION_28_29                                                              0x0df4
#define mmCM0_CM_SHAPER_RAMA_REGION_28_29_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_REGION_30_31                                                              0x0df5
#define mmCM0_CM_SHAPER_RAMA_REGION_30_31_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMA_REGION_32_33                                                              0x0df6
#define mmCM0_CM_SHAPER_RAMA_REGION_32_33_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_START_CNTL_B                                                              0x0df7
#define mmCM0_CM_SHAPER_RAMB_START_CNTL_B_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_START_CNTL_G                                                              0x0df8
#define mmCM0_CM_SHAPER_RAMB_START_CNTL_G_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_START_CNTL_R                                                              0x0df9
#define mmCM0_CM_SHAPER_RAMB_START_CNTL_R_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_END_CNTL_B                                                                0x0dfa
#define mmCM0_CM_SHAPER_RAMB_END_CNTL_B_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMB_END_CNTL_G                                                                0x0dfb
#define mmCM0_CM_SHAPER_RAMB_END_CNTL_G_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMB_END_CNTL_R                                                                0x0dfc
#define mmCM0_CM_SHAPER_RAMB_END_CNTL_R_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMB_REGION_0_1                                                                0x0dfd
#define mmCM0_CM_SHAPER_RAMB_REGION_0_1_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMB_REGION_2_3                                                                0x0dfe
#define mmCM0_CM_SHAPER_RAMB_REGION_2_3_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMB_REGION_4_5                                                                0x0dff
#define mmCM0_CM_SHAPER_RAMB_REGION_4_5_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMB_REGION_6_7                                                                0x0e00
#define mmCM0_CM_SHAPER_RAMB_REGION_6_7_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMB_REGION_8_9                                                                0x0e01
#define mmCM0_CM_SHAPER_RAMB_REGION_8_9_BASE_IDX                                                       2
#define mmCM0_CM_SHAPER_RAMB_REGION_10_11                                                              0x0e02
#define mmCM0_CM_SHAPER_RAMB_REGION_10_11_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_REGION_12_13                                                              0x0e03
#define mmCM0_CM_SHAPER_RAMB_REGION_12_13_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_REGION_14_15                                                              0x0e04
#define mmCM0_CM_SHAPER_RAMB_REGION_14_15_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_REGION_16_17                                                              0x0e05
#define mmCM0_CM_SHAPER_RAMB_REGION_16_17_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_REGION_18_19                                                              0x0e06
#define mmCM0_CM_SHAPER_RAMB_REGION_18_19_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_REGION_20_21                                                              0x0e07
#define mmCM0_CM_SHAPER_RAMB_REGION_20_21_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_REGION_22_23                                                              0x0e08
#define mmCM0_CM_SHAPER_RAMB_REGION_22_23_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_REGION_24_25                                                              0x0e09
#define mmCM0_CM_SHAPER_RAMB_REGION_24_25_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_REGION_26_27                                                              0x0e0a
#define mmCM0_CM_SHAPER_RAMB_REGION_26_27_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_REGION_28_29                                                              0x0e0b
#define mmCM0_CM_SHAPER_RAMB_REGION_28_29_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_REGION_30_31                                                              0x0e0c
#define mmCM0_CM_SHAPER_RAMB_REGION_30_31_BASE_IDX                                                     2
#define mmCM0_CM_SHAPER_RAMB_REGION_32_33                                                              0x0e0d
#define mmCM0_CM_SHAPER_RAMB_REGION_32_33_BASE_IDX                                                     2
#define mmCM0_CM_MEM_PWR_CTRL2                                                                         0x0e0e
#define mmCM0_CM_MEM_PWR_CTRL2_BASE_IDX                                                                2
#define mmCM0_CM_MEM_PWR_STATUS2                                                                       0x0e0f
#define mmCM0_CM_MEM_PWR_STATUS2_BASE_IDX                                                              2
#define mmCM0_CM_3DLUT_MODE                                                                            0x0e10
#define mmCM0_CM_3DLUT_MODE_BASE_IDX                                                                   2
#define mmCM0_CM_3DLUT_INDEX                                                                           0x0e11
#define mmCM0_CM_3DLUT_INDEX_BASE_IDX                                                                  2
#define mmCM0_CM_3DLUT_DATA                                                                            0x0e12
#define mmCM0_CM_3DLUT_DATA_BASE_IDX                                                                   2
#define mmCM0_CM_3DLUT_DATA_30BIT                                                                      0x0e13
#define mmCM0_CM_3DLUT_DATA_30BIT_BASE_IDX                                                             2
#define mmCM0_CM_3DLUT_READ_WRITE_CONTROL                                                              0x0e14
#define mmCM0_CM_3DLUT_READ_WRITE_CONTROL_BASE_IDX                                                     2
#define mmCM0_CM_TEST_DEBUG_INDEX                                                                      0x0e19
#define mmCM0_CM_TEST_DEBUG_INDEX_BASE_IDX                                                             2
#define mmCM0_CM_TEST_DEBUG_DATA                                                                       0x0e1a
#define mmCM0_CM_TEST_DEBUG_DATA_BASE_IDX                                                              2


// addressBlock: dce_dc_dpp0_dispdec_dpp_dcperfmon_dc_perfmon_dispdec
// base address: 0x3890


// addressBlock: dce_dc_dpp1_dispdec_dpp_top_dispdec
// base address: 0x5ac
#define mmDPP_TOP1_DPP_CONTROL                                                                         0x0e30
#define mmDPP_TOP1_DPP_CONTROL_BASE_IDX                                                                2


// addressBlock: dce_dc_dpp1_dispdec_cnvc_cfg_dispdec
// base address: 0x5ac
#define mmCNVC_CFG1_CNVC_SURFACE_PIXEL_FORMAT                                                          0x0e3a
#define mmCNVC_CFG1_CNVC_SURFACE_PIXEL_FORMAT_BASE_IDX                                                 2
#define mmCNVC_CFG1_FORMAT_CONTROL                                                                     0x0e3b
#define mmCNVC_CFG1_FORMAT_CONTROL_BASE_IDX                                                            2
#define mmCNVC_CFG1_FCNV_FP_BIAS_R                                                                     0x0e3c
#define mmCNVC_CFG1_FCNV_FP_BIAS_R_BASE_IDX                                                            2
#define mmCNVC_CFG1_FCNV_FP_BIAS_G                                                                     0x0e3d
#define mmCNVC_CFG1_FCNV_FP_BIAS_G_BASE_IDX                                                            2
#define mmCNVC_CFG1_FCNV_FP_BIAS_B                                                                     0x0e3e
#define mmCNVC_CFG1_FCNV_FP_BIAS_B_BASE_IDX                                                            2
#define mmCNVC_CFG1_FCNV_FP_SCALE_R                                                                    0x0e3f
#define mmCNVC_CFG1_FCNV_FP_SCALE_R_BASE_IDX                                                           2
#define mmCNVC_CFG1_FCNV_FP_SCALE_G                                                                    0x0e40
#define mmCNVC_CFG1_FCNV_FP_SCALE_G_BASE_IDX                                                           2
#define mmCNVC_CFG1_FCNV_FP_SCALE_B                                                                    0x0e41
#define mmCNVC_CFG1_FCNV_FP_SCALE_B_BASE_IDX                                                           2
#define mmCNVC_CFG1_COLOR_KEYER_CONTROL                                                                0x0e42
#define mmCNVC_CFG1_COLOR_KEYER_CONTROL_BASE_IDX                                                       2
#define mmCNVC_CFG1_COLOR_KEYER_ALPHA                                                                  0x0e43
#define mmCNVC_CFG1_COLOR_KEYER_ALPHA_BASE_IDX                                                         2
#define mmCNVC_CFG1_COLOR_KEYER_RED                                                                    0x0e44
#define mmCNVC_CFG1_COLOR_KEYER_RED_BASE_IDX                                                           2
#define mmCNVC_CFG1_COLOR_KEYER_GREEN                                                                  0x0e45
#define mmCNVC_CFG1_COLOR_KEYER_GREEN_BASE_IDX                                                         2
#define mmCNVC_CFG1_COLOR_KEYER_BLUE                                                                   0x0e46
#define mmCNVC_CFG1_COLOR_KEYER_BLUE_BASE_IDX                                                          2
#define mmCNVC_CFG1_ALPHA_2BIT_LUT                                                                     0x0e48
#define mmCNVC_CFG1_ALPHA_2BIT_LUT_BASE_IDX                                                            2
#define mmCNVC_CFG1_PRE_DEALPHA                                                                        0x0e49
#define mmCNVC_CFG1_PRE_DEALPHA_BASE_IDX                                                               2
#define mmCNVC_CFG1_PRE_CSC_MODE                                                                       0x0e4a
#define mmCNVC_CFG1_PRE_CSC_MODE_BASE_IDX                                                              2
#define mmCNVC_CFG1_PRE_CSC_C11_C12                                                                    0x0e4b
#define mmCNVC_CFG1_PRE_CSC_C11_C12_BASE_IDX                                                           2
#define mmCNVC_CFG1_PRE_CSC_C33_C34                                                                    0x0e50
#define mmCNVC_CFG1_PRE_CSC_C33_C34_BASE_IDX                                                           2
#define mmCNVC_CFG1_PRE_CSC_B_C11_C12                                                                  0x0e51
#define mmCNVC_CFG1_PRE_CSC_B_C11_C12_BASE_IDX                                                         2
#define mmCNVC_CFG1_PRE_CSC_B_C33_C34                                                                  0x0e56
#define mmCNVC_CFG1_PRE_CSC_B_C33_C34_BASE_IDX                                                         2
#define mmCNVC_CFG1_PRE_DEGAM                                                                          0x0e58
#define mmCNVC_CFG1_PRE_DEGAM_BASE_IDX                                                                 2
#define mmCNVC_CFG1_PRE_REALPHA                                                                        0x0e59
#define mmCNVC_CFG1_PRE_REALPHA_BASE_IDX                                                               2


// addressBlock: dce_dc_dpp1_dispdec_cnvc_cur_dispdec
// base address: 0x5ac
#define mmCNVC_CUR1_CURSOR0_CONTROL                                                                    0x0e5c
#define mmCNVC_CUR1_CURSOR0_CONTROL_BASE_IDX                                                           2
#define mmCNVC_CUR1_CURSOR0_COLOR0                                                                     0x0e5d
#define mmCNVC_CUR1_CURSOR0_COLOR0_BASE_IDX                                                            2
#define mmCNVC_CUR1_CURSOR0_COLOR1                                                                     0x0e5e
#define mmCNVC_CUR1_CURSOR0_COLOR1_BASE_IDX                                                            2
#define mmCNVC_CUR1_CURSOR0_FP_SCALE_BIAS                                                              0x0e5f
#define mmCNVC_CUR1_CURSOR0_FP_SCALE_BIAS_BASE_IDX                                                     2


// addressBlock: dce_dc_dpp1_dispdec_dscl_dispdec
// base address: 0x5ac
#define mmDSCL1_SCL_COEF_RAM_TAP_SELECT                                                                0x0e64
#define mmDSCL1_SCL_COEF_RAM_TAP_SELECT_BASE_IDX                                                       2
#define mmDSCL1_SCL_COEF_RAM_TAP_DATA                                                                  0x0e65
#define mmDSCL1_SCL_COEF_RAM_TAP_DATA_BASE_IDX                                                         2
#define mmDSCL1_SCL_MODE                                                                               0x0e66
#define mmDSCL1_SCL_MODE_BASE_IDX                                                                      2
#define mmDSCL1_SCL_TAP_CONTROL                                                                        0x0e67
#define mmDSCL1_SCL_TAP_CONTROL_BASE_IDX                                                               2
#define mmDSCL1_DSCL_CONTROL                                                                           0x0e68
#define mmDSCL1_DSCL_CONTROL_BASE_IDX                                                                  2
#define mmDSCL1_DSCL_2TAP_CONTROL                                                                      0x0e69
#define mmDSCL1_DSCL_2TAP_CONTROL_BASE_IDX                                                             2
#define mmDSCL1_SCL_HORZ_FILTER_SCALE_RATIO                                                            0x0e6b
#define mmDSCL1_SCL_HORZ_FILTER_SCALE_RATIO_BASE_IDX                                                   2
#define mmDSCL1_SCL_HORZ_FILTER_INIT                                                                   0x0e6c
#define mmDSCL1_SCL_HORZ_FILTER_INIT_BASE_IDX                                                          2
#define mmDSCL1_SCL_HORZ_FILTER_SCALE_RATIO_C                                                          0x0e6d
#define mmDSCL1_SCL_HORZ_FILTER_SCALE_RATIO_C_BASE_IDX                                                 2
#define mmDSCL1_SCL_HORZ_FILTER_INIT_C                                                                 0x0e6e
#define mmDSCL1_SCL_HORZ_FILTER_INIT_C_BASE_IDX                                                        2
#define mmDSCL1_SCL_VERT_FILTER_SCALE_RATIO                                                            0x0e6f
#define mmDSCL1_SCL_VERT_FILTER_SCALE_RATIO_BASE_IDX                                                   2
#define mmDSCL1_SCL_VERT_FILTER_INIT                                                                   0x0e70
#define mmDSCL1_SCL_VERT_FILTER_INIT_BASE_IDX                                                          2
#define mmDSCL1_SCL_VERT_FILTER_INIT_BOT                                                               0x0e71
#define mmDSCL1_SCL_VERT_FILTER_INIT_BOT_BASE_IDX                                                      2
#define mmDSCL1_SCL_VERT_FILTER_SCALE_RATIO_C                                                          0x0e72
#define mmDSCL1_SCL_VERT_FILTER_SCALE_RATIO_C_BASE_IDX                                                 2
#define mmDSCL1_SCL_VERT_FILTER_INIT_C                                                                 0x0e73
#define mmDSCL1_SCL_VERT_FILTER_INIT_C_BASE_IDX                                                        2
#define mmDSCL1_SCL_VERT_FILTER_INIT_BOT_C                                                             0x0e74
#define mmDSCL1_SCL_VERT_FILTER_INIT_BOT_C_BASE_IDX                                                    2
#define mmDSCL1_DSCL_AUTOCAL                                                                           0x0e77
#define mmDSCL1_DSCL_AUTOCAL_BASE_IDX                                                                  2
#define mmDSCL1_DSCL_EXT_OVERSCAN_LEFT_RIGHT                                                           0x0e78
#define mmDSCL1_DSCL_EXT_OVERSCAN_LEFT_RIGHT_BASE_IDX                                                  2
#define mmDSCL1_DSCL_EXT_OVERSCAN_TOP_BOTTOM                                                           0x0e79
#define mmDSCL1_DSCL_EXT_OVERSCAN_TOP_BOTTOM_BASE_IDX                                                  2
#define mmDSCL1_OTG_H_BLANK                                                                            0x0e7a
#define mmDSCL1_OTG_H_BLANK_BASE_IDX                                                                   2
#define mmDSCL1_OTG_V_BLANK                                                                            0x0e7b
#define mmDSCL1_OTG_V_BLANK_BASE_IDX                                                                   2
#define mmDSCL1_RECOUT_START                                                                           0x0e7c
#define mmDSCL1_RECOUT_START_BASE_IDX                                                                  2
#define mmDSCL1_RECOUT_SIZE                                                                            0x0e7d
#define mmDSCL1_RECOUT_SIZE_BASE_IDX                                                                   2
#define mmDSCL1_MPC_SIZE                                                                               0x0e7e
#define mmDSCL1_MPC_SIZE_BASE_IDX                                                                      2
#define mmDSCL1_LB_DATA_FORMAT                                                                         0x0e7f
#define mmDSCL1_LB_DATA_FORMAT_BASE_IDX                                                                2
#define mmDSCL1_LB_MEMORY_CTRL                                                                         0x0e80
#define mmDSCL1_LB_MEMORY_CTRL_BASE_IDX                                                                2
#define mmDSCL1_DSCL_MEM_PWR_CTRL                                                                      0x0e82
#define mmDSCL1_DSCL_MEM_PWR_CTRL_BASE_IDX                                                             2
#define mmDSCL1_DSCL_MEM_PWR_STATUS                                                                    0x0e83
#define mmDSCL1_DSCL_MEM_PWR_STATUS_BASE_IDX                                                           2
#define mmDSCL1_OBUF_MEM_PWR_CTRL                                                                      0x0e85
#define mmDSCL1_OBUF_MEM_PWR_CTRL_BASE_IDX                                                             2


// addressBlock: dce_dc_dpp1_dispdec_cm_dispdec
// base address: 0x5ac
#define mmCM1_CM_CONTROL                                                                               0x0e8b
#define mmCM1_CM_CONTROL_BASE_IDX                                                                      2
#define mmCM1_CM_POST_CSC_CONTROL                                                                      0x0e8c
#define mmCM1_CM_POST_CSC_CONTROL_BASE_IDX                                                             2
#define mmCM1_CM_POST_CSC_C11_C12                                                                      0x0e8d
#define mmCM1_CM_POST_CSC_C11_C12_BASE_IDX                                                             2
#define mmCM1_CM_POST_CSC_C33_C34                                                                      0x0e92
#define mmCM1_CM_POST_CSC_C33_C34_BASE_IDX                                                             2
#define mmCM1_CM_POST_CSC_B_C11_C12                                                                    0x0e93
#define mmCM1_CM_POST_CSC_B_C11_C12_BASE_IDX                                                           2
#define mmCM1_CM_POST_CSC_B_C33_C34                                                                    0x0e98
#define mmCM1_CM_POST_CSC_B_C33_C34_BASE_IDX                                                           2
#define mmCM1_CM_GAMUT_REMAP_CONTROL                                                                   0x0e99
#define mmCM1_CM_GAMUT_REMAP_CONTROL_BASE_IDX                                                          2
#define mmCM1_CM_GAMUT_REMAP_C11_C12                                                                   0x0e9a
#define mmCM1_CM_GAMUT_REMAP_C11_C12_BASE_IDX                                                          2
#define mmCM1_CM_GAMUT_REMAP_C13_C14                                                                   0x0e9b
#define mmCM1_CM_GAMUT_REMAP_C13_C14_BASE_IDX                                                          2
#define mmCM1_CM_GAMUT_REMAP_C21_C22                                                                   0x0e9c
#define mmCM1_CM_GAMUT_REMAP_C21_C22_BASE_IDX                                                          2
#define mmCM1_CM_GAMUT_REMAP_C23_C24                                                                   0x0e9d
#define mmCM1_CM_GAMUT_REMAP_C23_C24_BASE_IDX                                                          2
#define mmCM1_CM_GAMUT_REMAP_C31_C32                                                                   0x0e9e
#define mmCM1_CM_GAMUT_REMAP_C31_C32_BASE_IDX                                                          2
#define mmCM1_CM_GAMUT_REMAP_C33_C34                                                                   0x0e9f
#define mmCM1_CM_GAMUT_REMAP_C33_C34_BASE_IDX                                                          2
#define mmCM1_CM_GAMUT_REMAP_B_C11_C12                                                                 0x0ea0
#define mmCM1_CM_GAMUT_REMAP_B_C11_C12_BASE_IDX                                                        2
#define mmCM1_CM_GAMUT_REMAP_B_C13_C14                                                                 0x0ea1
#define mmCM1_CM_GAMUT_REMAP_B_C13_C14_BASE_IDX                                                        2
#define mmCM1_CM_GAMUT_REMAP_B_C21_C22                                                                 0x0ea2
#define mmCM1_CM_GAMUT_REMAP_B_C21_C22_BASE_IDX                                                        2
#define mmCM1_CM_GAMUT_REMAP_B_C23_C24                                                                 0x0ea3
#define mmCM1_CM_GAMUT_REMAP_B_C23_C24_BASE_IDX                                                        2
#define mmCM1_CM_GAMUT_REMAP_B_C31_C32                                                                 0x0ea4
#define mmCM1_CM_GAMUT_REMAP_B_C31_C32_BASE_IDX                                                        2
#define mmCM1_CM_GAMUT_REMAP_B_C33_C34                                                                 0x0ea5
#define mmCM1_CM_GAMUT_REMAP_B_C33_C34_BASE_IDX                                                        2
#define mmCM1_CM_BIAS_CR_R                                                                             0x0ea6
#define mmCM1_CM_BIAS_CR_R_BASE_IDX                                                                    2
#define mmCM1_CM_BIAS_Y_G_CB_B                                                                         0x0ea7
#define mmCM1_CM_BIAS_Y_G_CB_B_BASE_IDX                                                                2
#define mmCM1_CM_GAMCOR_CONTROL                                                                        0x0ea8
#define mmCM1_CM_GAMCOR_CONTROL_BASE_IDX                                                               2
#define mmCM1_CM_GAMCOR_LUT_INDEX                                                                      0x0ea9
#define mmCM1_CM_GAMCOR_LUT_INDEX_BASE_IDX                                                             2
#define mmCM1_CM_GAMCOR_LUT_DATA                                                                       0x0eaa
#define mmCM1_CM_GAMCOR_LUT_DATA_BASE_IDX                                                              2
#define mmCM1_CM_GAMCOR_LUT_CONTROL                                                                    0x0eab
#define mmCM1_CM_GAMCOR_LUT_CONTROL_BASE_IDX                                                           2
#define mmCM1_CM_GAMCOR_RAMA_START_CNTL_B                                                              0x0eac
#define mmCM1_CM_GAMCOR_RAMA_START_CNTL_B_BASE_IDX                                                     2
#define mmCM1_CM_GAMCOR_RAMA_START_CNTL_G                                                              0x0ead
#define mmCM1_CM_GAMCOR_RAMA_START_CNTL_G_BASE_IDX                                                     2
#define mmCM1_CM_GAMCOR_RAMA_START_CNTL_R                                                              0x0eae
#define mmCM1_CM_GAMCOR_RAMA_START_CNTL_R_BASE_IDX                                                     2
#define mmCM1_CM_GAMCOR_RAMA_START_SLOPE_CNTL_B                                                        0x0eaf
#define mmCM1_CM_GAMCOR_RAMA_START_SLOPE_CNTL_B_BASE_IDX                                               2
#define mmCM1_CM_GAMCOR_RAMA_START_SLOPE_CNTL_G                                                        0x0eb0
#define mmCM1_CM_GAMCOR_RAMA_START_SLOPE_CNTL_G_BASE_IDX                                               2
#define mmCM1_CM_GAMCOR_RAMA_START_SLOPE_CNTL_R                                                        0x0eb1
#define mmCM1_CM_GAMCOR_RAMA_START_SLOPE_CNTL_R_BASE_IDX                                               2
#define mmCM1_CM_GAMCOR_RAMA_START_BASE_CNTL_B                                                         0x0eb2
#define mmCM1_CM_GAMCOR_RAMA_START_BASE_CNTL_B_BASE_IDX                                                2
#define mmCM1_CM_GAMCOR_RAMA_START_BASE_CNTL_G                                                         0x0eb3
#define mmCM1_CM_GAMCOR_RAMA_START_BASE_CNTL_G_BASE_IDX                                                2
#define mmCM1_CM_GAMCOR_RAMA_START_BASE_CNTL_R                                                         0x0eb4
#define mmCM1_CM_GAMCOR_RAMA_START_BASE_CNTL_R_BASE_IDX                                                2
#define mmCM1_CM_GAMCOR_RAMA_END_CNTL1_B                                                               0x0eb5
#define mmCM1_CM_GAMCOR_RAMA_END_CNTL1_B_BASE_IDX                                                      2
#define mmCM1_CM_GAMCOR_RAMA_END_CNTL2_B                                                               0x0eb6
#define mmCM1_CM_GAMCOR_RAMA_END_CNTL2_B_BASE_IDX                                                      2
#define mmCM1_CM_GAMCOR_RAMA_END_CNTL1_G                                                               0x0eb7
#define mmCM1_CM_GAMCOR_RAMA_END_CNTL1_G_BASE_IDX                                                      2
#define mmCM1_CM_GAMCOR_RAMA_END_CNTL2_G                                                               0x0eb8
#define mmCM1_CM_GAMCOR_RAMA_END_CNTL2_G_BASE_IDX                                                      2
#define mmCM1_CM_GAMCOR_RAMA_END_CNTL1_R                                                               0x0eb9
#define mmCM1_CM_GAMCOR_RAMA_END_CNTL1_R_BASE_IDX                                                      2
#define mmCM1_CM_GAMCOR_RAMA_END_CNTL2_R                                                               0x0eba
#define mmCM1_CM_GAMCOR_RAMA_END_CNTL2_R_BASE_IDX                                                      2
#define mmCM1_CM_GAMCOR_RAMA_OFFSET_B                                                                  0x0ebb
#define mmCM1_CM_GAMCOR_RAMA_OFFSET_B_BASE_IDX                                                         2
#define mmCM1_CM_GAMCOR_RAMA_OFFSET_G                                                                  0x0ebc
#define mmCM1_CM_GAMCOR_RAMA_OFFSET_G_BASE_IDX                                                         2
#define mmCM1_CM_GAMCOR_RAMA_OFFSET_R                                                                  0x0ebd
#define mmCM1_CM_GAMCOR_RAMA_OFFSET_R_BASE_IDX                                                         2
#define mmCM1_CM_GAMCOR_RAMA_REGION_0_1                                                                0x0ebe
#define mmCM1_CM_GAMCOR_RAMA_REGION_0_1_BASE_IDX                                                       2
#define mmCM1_CM_GAMCOR_RAMA_REGION_32_33                                                              0x0ece
#define mmCM1_CM_GAMCOR_RAMA_REGION_32_33_BASE_IDX                                                     2
#define mmCM1_CM_GAMCOR_RAMB_START_CNTL_B                                                              0x0ecf
#define mmCM1_CM_GAMCOR_RAMB_START_CNTL_B_BASE_IDX                                                     2
#define mmCM1_CM_GAMCOR_RAMB_START_CNTL_G                                                              0x0ed0
#define mmCM1_CM_GAMCOR_RAMB_START_CNTL_G_BASE_IDX                                                     2
#define mmCM1_CM_GAMCOR_RAMB_START_CNTL_R                                                              0x0ed1
#define mmCM1_CM_GAMCOR_RAMB_START_CNTL_R_BASE_IDX                                                     2
#define mmCM1_CM_GAMCOR_RAMB_START_SLOPE_CNTL_B                                                        0x0ed2
#define mmCM1_CM_GAMCOR_RAMB_START_SLOPE_CNTL_B_BASE_IDX                                               2
#define mmCM1_CM_GAMCOR_RAMB_START_SLOPE_CNTL_G                                                        0x0ed3
#define mmCM1_CM_GAMCOR_RAMB_START_SLOPE_CNTL_G_BASE_IDX                                               2
#define mmCM1_CM_GAMCOR_RAMB_START_SLOPE_CNTL_R                                                        0x0ed4
#define mmCM1_CM_GAMCOR_RAMB_START_SLOPE_CNTL_R_BASE_IDX                                               2
#define mmCM1_CM_GAMCOR_RAMB_START_BASE_CNTL_B                                                         0x0ed5
#define mmCM1_CM_GAMCOR_RAMB_START_BASE_CNTL_B_BASE_IDX                                                2
#define mmCM1_CM_GAMCOR_RAMB_START_BASE_CNTL_G                                                         0x0ed6
#define mmCM1_CM_GAMCOR_RAMB_START_BASE_CNTL_G_BASE_IDX                                                2
#define mmCM1_CM_GAMCOR_RAMB_START_BASE_CNTL_R                                                         0x0ed7
#define mmCM1_CM_GAMCOR_RAMB_START_BASE_CNTL_R_BASE_IDX                                                2
#define mmCM1_CM_GAMCOR_RAMB_END_CNTL1_B                                                               0x0ed8
#define mmCM1_CM_GAMCOR_RAMB_END_CNTL1_B_BASE_IDX                                                      2
#define mmCM1_CM_GAMCOR_RAMB_END_CNTL2_B                                                               0x0ed9
#define mmCM1_CM_GAMCOR_RAMB_END_CNTL2_B_BASE_IDX                                                      2
#define mmCM1_CM_GAMCOR_RAMB_END_CNTL1_G                                                               0x0eda
#define mmCM1_CM_GAMCOR_RAMB_END_CNTL1_G_BASE_IDX                                                      2
#define mmCM1_CM_GAMCOR_RAMB_END_CNTL2_G                                                               0x0edb
#define mmCM1_CM_GAMCOR_RAMB_END_CNTL2_G_BASE_IDX                                                      2
#define mmCM1_CM_GAMCOR_RAMB_END_CNTL1_R                                                               0x0edc
#define mmCM1_CM_GAMCOR_RAMB_END_CNTL1_R_BASE_IDX                                                      2
#define mmCM1_CM_GAMCOR_RAMB_END_CNTL2_R                                                               0x0edd
#define mmCM1_CM_GAMCOR_RAMB_END_CNTL2_R_BASE_IDX                                                      2
#define mmCM1_CM_GAMCOR_RAMB_OFFSET_B                                                                  0x0ede
#define mmCM1_CM_GAMCOR_RAMB_OFFSET_B_BASE_IDX                                                         2
#define mmCM1_CM_GAMCOR_RAMB_OFFSET_G                                                                  0x0edf
#define mmCM1_CM_GAMCOR_RAMB_OFFSET_G_BASE_IDX                                                         2
#define mmCM1_CM_GAMCOR_RAMB_OFFSET_R                                                                  0x0ee0
#define mmCM1_CM_GAMCOR_RAMB_OFFSET_R_BASE_IDX                                                         2
#define mmCM1_CM_GAMCOR_RAMB_REGION_0_1                                                                0x0ee1
#define mmCM1_CM_GAMCOR_RAMB_REGION_0_1_BASE_IDX                                                       2
#define mmCM1_CM_GAMCOR_RAMB_REGION_32_33                                                              0x0ef1
#define mmCM1_CM_GAMCOR_RAMB_REGION_32_33_BASE_IDX                                                     2
#define mmCM1_CM_BLNDGAM_CONTROL                                                                       0x0ef2
#define mmCM1_CM_BLNDGAM_CONTROL_BASE_IDX                                                              2
#define mmCM1_CM_BLNDGAM_LUT_INDEX                                                                     0x0ef3
#define mmCM1_CM_BLNDGAM_LUT_INDEX_BASE_IDX                                                            2
#define mmCM1_CM_BLNDGAM_LUT_DATA                                                                      0x0ef4
#define mmCM1_CM_BLNDGAM_LUT_DATA_BASE_IDX                                                             2
#define mmCM1_CM_BLNDGAM_LUT_CONTROL                                                                   0x0ef5
#define mmCM1_CM_BLNDGAM_LUT_CONTROL_BASE_IDX                                                          2
#define mmCM1_CM_BLNDGAM_RAMA_START_CNTL_B                                                             0x0ef6
#define mmCM1_CM_BLNDGAM_RAMA_START_CNTL_B_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMA_START_CNTL_G                                                             0x0ef7
#define mmCM1_CM_BLNDGAM_RAMA_START_CNTL_G_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMA_START_CNTL_R                                                             0x0ef8
#define mmCM1_CM_BLNDGAM_RAMA_START_CNTL_R_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMA_START_SLOPE_CNTL_B                                                       0x0ef9
#define mmCM1_CM_BLNDGAM_RAMA_START_SLOPE_CNTL_B_BASE_IDX                                              2
#define mmCM1_CM_BLNDGAM_RAMA_START_SLOPE_CNTL_G                                                       0x0efa
#define mmCM1_CM_BLNDGAM_RAMA_START_SLOPE_CNTL_G_BASE_IDX                                              2
#define mmCM1_CM_BLNDGAM_RAMA_START_SLOPE_CNTL_R                                                       0x0efb
#define mmCM1_CM_BLNDGAM_RAMA_START_SLOPE_CNTL_R_BASE_IDX                                              2
#define mmCM1_CM_BLNDGAM_RAMA_END_CNTL1_B                                                              0x0eff
#define mmCM1_CM_BLNDGAM_RAMA_END_CNTL1_B_BASE_IDX                                                     2
#define mmCM1_CM_BLNDGAM_RAMA_END_CNTL2_B                                                              0x0f00
#define mmCM1_CM_BLNDGAM_RAMA_END_CNTL2_B_BASE_IDX                                                     2
#define mmCM1_CM_BLNDGAM_RAMA_END_CNTL1_G                                                              0x0f01
#define mmCM1_CM_BLNDGAM_RAMA_END_CNTL1_G_BASE_IDX                                                     2
#define mmCM1_CM_BLNDGAM_RAMA_END_CNTL2_G                                                              0x0f02
#define mmCM1_CM_BLNDGAM_RAMA_END_CNTL2_G_BASE_IDX                                                     2
#define mmCM1_CM_BLNDGAM_RAMA_END_CNTL1_R                                                              0x0f03
#define mmCM1_CM_BLNDGAM_RAMA_END_CNTL1_R_BASE_IDX                                                     2
#define mmCM1_CM_BLNDGAM_RAMA_END_CNTL2_R                                                              0x0f04
#define mmCM1_CM_BLNDGAM_RAMA_END_CNTL2_R_BASE_IDX                                                     2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_0_1                                                               0x0f08
#define mmCM1_CM_BLNDGAM_RAMA_REGION_0_1_BASE_IDX                                                      2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_2_3                                                               0x0f09
#define mmCM1_CM_BLNDGAM_RAMA_REGION_2_3_BASE_IDX                                                      2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_4_5                                                               0x0f0a
#define mmCM1_CM_BLNDGAM_RAMA_REGION_4_5_BASE_IDX                                                      2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_6_7                                                               0x0f0b
#define mmCM1_CM_BLNDGAM_RAMA_REGION_6_7_BASE_IDX                                                      2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_8_9                                                               0x0f0c
#define mmCM1_CM_BLNDGAM_RAMA_REGION_8_9_BASE_IDX                                                      2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_10_11                                                             0x0f0d
#define mmCM1_CM_BLNDGAM_RAMA_REGION_10_11_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_12_13                                                             0x0f0e
#define mmCM1_CM_BLNDGAM_RAMA_REGION_12_13_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_14_15                                                             0x0f0f
#define mmCM1_CM_BLNDGAM_RAMA_REGION_14_15_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_16_17                                                             0x0f10
#define mmCM1_CM_BLNDGAM_RAMA_REGION_16_17_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_18_19                                                             0x0f11
#define mmCM1_CM_BLNDGAM_RAMA_REGION_18_19_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_20_21                                                             0x0f12
#define mmCM1_CM_BLNDGAM_RAMA_REGION_20_21_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_22_23                                                             0x0f13
#define mmCM1_CM_BLNDGAM_RAMA_REGION_22_23_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_24_25                                                             0x0f14
#define mmCM1_CM_BLNDGAM_RAMA_REGION_24_25_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_26_27                                                             0x0f15
#define mmCM1_CM_BLNDGAM_RAMA_REGION_26_27_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_28_29                                                             0x0f16
#define mmCM1_CM_BLNDGAM_RAMA_REGION_28_29_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_30_31                                                             0x0f17
#define mmCM1_CM_BLNDGAM_RAMA_REGION_30_31_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMA_REGION_32_33                                                             0x0f18
#define mmCM1_CM_BLNDGAM_RAMA_REGION_32_33_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_START_CNTL_B                                                             0x0f19
#define mmCM1_CM_BLNDGAM_RAMB_START_CNTL_B_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_START_CNTL_G                                                             0x0f1a
#define mmCM1_CM_BLNDGAM_RAMB_START_CNTL_G_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_START_CNTL_R                                                             0x0f1b
#define mmCM1_CM_BLNDGAM_RAMB_START_CNTL_R_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_START_SLOPE_CNTL_B                                                       0x0f1c
#define mmCM1_CM_BLNDGAM_RAMB_START_SLOPE_CNTL_B_BASE_IDX                                              2
#define mmCM1_CM_BLNDGAM_RAMB_START_SLOPE_CNTL_G                                                       0x0f1d
#define mmCM1_CM_BLNDGAM_RAMB_START_SLOPE_CNTL_G_BASE_IDX                                              2
#define mmCM1_CM_BLNDGAM_RAMB_START_SLOPE_CNTL_R                                                       0x0f1e
#define mmCM1_CM_BLNDGAM_RAMB_START_SLOPE_CNTL_R_BASE_IDX                                              2
#define mmCM1_CM_BLNDGAM_RAMB_END_CNTL1_B                                                              0x0f22
#define mmCM1_CM_BLNDGAM_RAMB_END_CNTL1_B_BASE_IDX                                                     2
#define mmCM1_CM_BLNDGAM_RAMB_END_CNTL2_B                                                              0x0f23
#define mmCM1_CM_BLNDGAM_RAMB_END_CNTL2_B_BASE_IDX                                                     2
#define mmCM1_CM_BLNDGAM_RAMB_END_CNTL1_G                                                              0x0f24
#define mmCM1_CM_BLNDGAM_RAMB_END_CNTL1_G_BASE_IDX                                                     2
#define mmCM1_CM_BLNDGAM_RAMB_END_CNTL2_G                                                              0x0f25
#define mmCM1_CM_BLNDGAM_RAMB_END_CNTL2_G_BASE_IDX                                                     2
#define mmCM1_CM_BLNDGAM_RAMB_END_CNTL1_R                                                              0x0f26
#define mmCM1_CM_BLNDGAM_RAMB_END_CNTL1_R_BASE_IDX                                                     2
#define mmCM1_CM_BLNDGAM_RAMB_END_CNTL2_R                                                              0x0f27
#define mmCM1_CM_BLNDGAM_RAMB_END_CNTL2_R_BASE_IDX                                                     2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_0_1                                                               0x0f2b
#define mmCM1_CM_BLNDGAM_RAMB_REGION_0_1_BASE_IDX                                                      2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_2_3                                                               0x0f2c
#define mmCM1_CM_BLNDGAM_RAMB_REGION_2_3_BASE_IDX                                                      2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_4_5                                                               0x0f2d
#define mmCM1_CM_BLNDGAM_RAMB_REGION_4_5_BASE_IDX                                                      2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_6_7                                                               0x0f2e
#define mmCM1_CM_BLNDGAM_RAMB_REGION_6_7_BASE_IDX                                                      2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_8_9                                                               0x0f2f
#define mmCM1_CM_BLNDGAM_RAMB_REGION_8_9_BASE_IDX                                                      2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_10_11                                                             0x0f30
#define mmCM1_CM_BLNDGAM_RAMB_REGION_10_11_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_12_13                                                             0x0f31
#define mmCM1_CM_BLNDGAM_RAMB_REGION_12_13_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_14_15                                                             0x0f32
#define mmCM1_CM_BLNDGAM_RAMB_REGION_14_15_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_16_17                                                             0x0f33
#define mmCM1_CM_BLNDGAM_RAMB_REGION_16_17_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_18_19                                                             0x0f34
#define mmCM1_CM_BLNDGAM_RAMB_REGION_18_19_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_20_21                                                             0x0f35
#define mmCM1_CM_BLNDGAM_RAMB_REGION_20_21_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_22_23                                                             0x0f36
#define mmCM1_CM_BLNDGAM_RAMB_REGION_22_23_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_24_25                                                             0x0f37
#define mmCM1_CM_BLNDGAM_RAMB_REGION_24_25_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_26_27                                                             0x0f38
#define mmCM1_CM_BLNDGAM_RAMB_REGION_26_27_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_28_29                                                             0x0f39
#define mmCM1_CM_BLNDGAM_RAMB_REGION_28_29_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_30_31                                                             0x0f3a
#define mmCM1_CM_BLNDGAM_RAMB_REGION_30_31_BASE_IDX                                                    2
#define mmCM1_CM_BLNDGAM_RAMB_REGION_32_33                                                             0x0f3b
#define mmCM1_CM_BLNDGAM_RAMB_REGION_32_33_BASE_IDX                                                    2
#define mmCM1_CM_HDR_MULT_COEF                                                                         0x0f3c
#define mmCM1_CM_HDR_MULT_COEF_BASE_IDX                                                                2
#define mmCM1_CM_MEM_PWR_CTRL                                                                          0x0f3d
#define mmCM1_CM_MEM_PWR_CTRL_BASE_IDX                                                                 2
#define mmCM1_CM_MEM_PWR_STATUS                                                                        0x0f3e
#define mmCM1_CM_MEM_PWR_STATUS_BASE_IDX                                                               2
#define mmCM1_CM_DEALPHA                                                                               0x0f40
#define mmCM1_CM_DEALPHA_BASE_IDX                                                                      2
#define mmCM1_CM_SHAPER_CONTROL                                                                        0x0f42
#define mmCM1_CM_SHAPER_CONTROL_BASE_IDX                                                               2
#define mmCM1_CM_SHAPER_LUT_INDEX                                                                      0x0f48
#define mmCM1_CM_SHAPER_LUT_INDEX_BASE_IDX                                                             2
#define mmCM1_CM_SHAPER_LUT_DATA                                                                       0x0f49
#define mmCM1_CM_SHAPER_LUT_DATA_BASE_IDX                                                              2
#define mmCM1_CM_SHAPER_LUT_WRITE_EN_MASK                                                              0x0f4a
#define mmCM1_CM_SHAPER_LUT_WRITE_EN_MASK_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_START_CNTL_B                                                              0x0f4b
#define mmCM1_CM_SHAPER_RAMA_START_CNTL_B_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_START_CNTL_G                                                              0x0f4c
#define mmCM1_CM_SHAPER_RAMA_START_CNTL_G_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_START_CNTL_R                                                              0x0f4d
#define mmCM1_CM_SHAPER_RAMA_START_CNTL_R_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_END_CNTL_B                                                                0x0f4e
#define mmCM1_CM_SHAPER_RAMA_END_CNTL_B_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMA_END_CNTL_G                                                                0x0f4f
#define mmCM1_CM_SHAPER_RAMA_END_CNTL_G_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMA_END_CNTL_R                                                                0x0f50
#define mmCM1_CM_SHAPER_RAMA_END_CNTL_R_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMA_REGION_0_1                                                                0x0f51
#define mmCM1_CM_SHAPER_RAMA_REGION_0_1_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMA_REGION_2_3                                                                0x0f52
#define mmCM1_CM_SHAPER_RAMA_REGION_2_3_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMA_REGION_4_5                                                                0x0f53
#define mmCM1_CM_SHAPER_RAMA_REGION_4_5_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMA_REGION_6_7                                                                0x0f54
#define mmCM1_CM_SHAPER_RAMA_REGION_6_7_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMA_REGION_8_9                                                                0x0f55
#define mmCM1_CM_SHAPER_RAMA_REGION_8_9_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMA_REGION_10_11                                                              0x0f56
#define mmCM1_CM_SHAPER_RAMA_REGION_10_11_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_REGION_12_13                                                              0x0f57
#define mmCM1_CM_SHAPER_RAMA_REGION_12_13_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_REGION_14_15                                                              0x0f58
#define mmCM1_CM_SHAPER_RAMA_REGION_14_15_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_REGION_16_17                                                              0x0f59
#define mmCM1_CM_SHAPER_RAMA_REGION_16_17_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_REGION_18_19                                                              0x0f5a
#define mmCM1_CM_SHAPER_RAMA_REGION_18_19_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_REGION_20_21                                                              0x0f5b
#define mmCM1_CM_SHAPER_RAMA_REGION_20_21_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_REGION_22_23                                                              0x0f5c
#define mmCM1_CM_SHAPER_RAMA_REGION_22_23_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_REGION_24_25                                                              0x0f5d
#define mmCM1_CM_SHAPER_RAMA_REGION_24_25_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_REGION_26_27                                                              0x0f5e
#define mmCM1_CM_SHAPER_RAMA_REGION_26_27_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_REGION_28_29                                                              0x0f5f
#define mmCM1_CM_SHAPER_RAMA_REGION_28_29_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_REGION_30_31                                                              0x0f60
#define mmCM1_CM_SHAPER_RAMA_REGION_30_31_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMA_REGION_32_33                                                              0x0f61
#define mmCM1_CM_SHAPER_RAMA_REGION_32_33_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_START_CNTL_B                                                              0x0f62
#define mmCM1_CM_SHAPER_RAMB_START_CNTL_B_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_START_CNTL_G                                                              0x0f63
#define mmCM1_CM_SHAPER_RAMB_START_CNTL_G_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_START_CNTL_R                                                              0x0f64
#define mmCM1_CM_SHAPER_RAMB_START_CNTL_R_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_END_CNTL_B                                                                0x0f65
#define mmCM1_CM_SHAPER_RAMB_END_CNTL_B_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMB_END_CNTL_G                                                                0x0f66
#define mmCM1_CM_SHAPER_RAMB_END_CNTL_G_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMB_END_CNTL_R                                                                0x0f67
#define mmCM1_CM_SHAPER_RAMB_END_CNTL_R_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMB_REGION_0_1                                                                0x0f68
#define mmCM1_CM_SHAPER_RAMB_REGION_0_1_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMB_REGION_2_3                                                                0x0f69
#define mmCM1_CM_SHAPER_RAMB_REGION_2_3_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMB_REGION_4_5                                                                0x0f6a
#define mmCM1_CM_SHAPER_RAMB_REGION_4_5_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMB_REGION_6_7                                                                0x0f6b
#define mmCM1_CM_SHAPER_RAMB_REGION_6_7_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMB_REGION_8_9                                                                0x0f6c
#define mmCM1_CM_SHAPER_RAMB_REGION_8_9_BASE_IDX                                                       2
#define mmCM1_CM_SHAPER_RAMB_REGION_10_11                                                              0x0f6d
#define mmCM1_CM_SHAPER_RAMB_REGION_10_11_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_REGION_12_13                                                              0x0f6e
#define mmCM1_CM_SHAPER_RAMB_REGION_12_13_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_REGION_14_15                                                              0x0f6f
#define mmCM1_CM_SHAPER_RAMB_REGION_14_15_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_REGION_16_17                                                              0x0f70
#define mmCM1_CM_SHAPER_RAMB_REGION_16_17_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_REGION_18_19                                                              0x0f71
#define mmCM1_CM_SHAPER_RAMB_REGION_18_19_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_REGION_20_21                                                              0x0f72
#define mmCM1_CM_SHAPER_RAMB_REGION_20_21_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_REGION_22_23                                                              0x0f73
#define mmCM1_CM_SHAPER_RAMB_REGION_22_23_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_REGION_24_25                                                              0x0f74
#define mmCM1_CM_SHAPER_RAMB_REGION_24_25_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_REGION_26_27                                                              0x0f75
#define mmCM1_CM_SHAPER_RAMB_REGION_26_27_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_REGION_28_29                                                              0x0f76
#define mmCM1_CM_SHAPER_RAMB_REGION_28_29_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_REGION_30_31                                                              0x0f77
#define mmCM1_CM_SHAPER_RAMB_REGION_30_31_BASE_IDX                                                     2
#define mmCM1_CM_SHAPER_RAMB_REGION_32_33                                                              0x0f78
#define mmCM1_CM_SHAPER_RAMB_REGION_32_33_BASE_IDX                                                     2
#define mmCM1_CM_MEM_PWR_CTRL2                                                                         0x0f79
#define mmCM1_CM_MEM_PWR_CTRL2_BASE_IDX                                                                2
#define mmCM1_CM_MEM_PWR_STATUS2                                                                       0x0f7a
#define mmCM1_CM_MEM_PWR_STATUS2_BASE_IDX                                                              2
#define mmCM1_CM_3DLUT_MODE                                                                            0x0f7b
#define mmCM1_CM_3DLUT_MODE_BASE_IDX                                                                   2
#define mmCM1_CM_3DLUT_INDEX                                                                           0x0f7c
#define mmCM1_CM_3DLUT_INDEX_BASE_IDX                                                                  2
#define mmCM1_CM_3DLUT_DATA                                                                            0x0f7d
#define mmCM1_CM_3DLUT_DATA_BASE_IDX                                                                   2
#define mmCM1_CM_3DLUT_DATA_30BIT                                                                      0x0f7e
#define mmCM1_CM_3DLUT_DATA_30BIT_BASE_IDX                                                             2
#define mmCM1_CM_3DLUT_READ_WRITE_CONTROL                                                              0x0f7f
#define mmCM1_CM_3DLUT_READ_WRITE_CONTROL_BASE_IDX                                                     2
#define mmCM1_CM_TEST_DEBUG_INDEX                                                                      0x0f84
#define mmCM1_CM_TEST_DEBUG_INDEX_BASE_IDX                                                             2
#define mmCM1_CM_TEST_DEBUG_DATA                                                                       0x0f85
#define mmCM1_CM_TEST_DEBUG_DATA_BASE_IDX                                                              2


// addressBlock: dce_dc_dpp1_dispdec_dpp_dcperfmon_dc_perfmon_dispdec
// base address: 0x3e3c


// addressBlock: dce_dc_opp_fmt0_dispdec
// base address: 0x0
#define mmFMT0_FMT_CLAMP_COMPONENT_R                                                                   0x183c
#define mmFMT0_FMT_CLAMP_COMPONENT_R_BASE_IDX                                                          2
#define mmFMT0_FMT_CLAMP_COMPONENT_G                                                                   0x183d
#define mmFMT0_FMT_CLAMP_COMPONENT_G_BASE_IDX                                                          2
#define mmFMT0_FMT_CLAMP_COMPONENT_B                                                                   0x183e
#define mmFMT0_FMT_CLAMP_COMPONENT_B_BASE_IDX                                                          2
#define mmFMT0_FMT_DYNAMIC_EXP_CNTL                                                                    0x183f
#define mmFMT0_FMT_DYNAMIC_EXP_CNTL_BASE_IDX                                                           2
#define mmFMT0_FMT_CONTROL                                                                             0x1840
#define mmFMT0_FMT_CONTROL_BASE_IDX                                                                    2
#define mmFMT0_FMT_BIT_DEPTH_CONTROL                                                                   0x1841
#define mmFMT0_FMT_BIT_DEPTH_CONTROL_BASE_IDX                                                          2
#define mmFMT0_FMT_DITHER_RAND_R_SEED                                                                  0x1842
#define mmFMT0_FMT_DITHER_RAND_R_SEED_BASE_IDX                                                         2
#define mmFMT0_FMT_DITHER_RAND_G_SEED                                                                  0x1843
#define mmFMT0_FMT_DITHER_RAND_G_SEED_BASE_IDX                                                         2
#define mmFMT0_FMT_DITHER_RAND_B_SEED                                                                  0x1844
#define mmFMT0_FMT_DITHER_RAND_B_SEED_BASE_IDX                                                         2
#define mmFMT0_FMT_CLAMP_CNTL                                                                          0x1845
#define mmFMT0_FMT_CLAMP_CNTL_BASE_IDX                                                                 2
#define mmFMT0_FMT_MAP420_MEMORY_CONTROL                                                               0x1847
#define mmFMT0_FMT_MAP420_MEMORY_CONTROL_BASE_IDX                                                      2
#define mmFMT0_FMT_422_CONTROL                                                                         0x1849
#define mmFMT0_FMT_422_CONTROL_BASE_IDX                                                                2


// addressBlock: dce_dc_opp_dpg0_dispdec
// base address: 0x0
#define mmDPG0_DPG_CONTROL                                                                             0x1854
#define mmDPG0_DPG_CONTROL_BASE_IDX                                                                    2
#define mmDPG0_DPG_RAMP_CONTROL                                                                        0x1855
#define mmDPG0_DPG_RAMP_CONTROL_BASE_IDX                                                               2
#define mmDPG0_DPG_DIMENSIONS                                                                          0x1856
#define mmDPG0_DPG_DIMENSIONS_BASE_IDX                                                                 2
#define mmDPG0_DPG_COLOUR_R_CR                                                                         0x1857
#define mmDPG0_DPG_COLOUR_R_CR_BASE_IDX                                                                2
#define mmDPG0_DPG_COLOUR_G_Y                                                                          0x1858
#define mmDPG0_DPG_COLOUR_G_Y_BASE_IDX                                                                 2
#define mmDPG0_DPG_COLOUR_B_CB                                                                         0x1859
#define mmDPG0_DPG_COLOUR_B_CB_BASE_IDX                                                                2
#define mmDPG0_DPG_OFFSET_SEGMENT                                                                      0x185a
#define mmDPG0_DPG_OFFSET_SEGMENT_BASE_IDX                                                             2
#define mmDPG0_DPG_STATUS                                                                              0x185b
#define mmDPG0_DPG_STATUS_BASE_IDX                                                                     2


// addressBlock: dce_dc_opp_oppbuf0_dispdec
// base address: 0x0
#define mmOPPBUF0_OPPBUF_CONTROL                                                                       0x1884
#define mmOPPBUF0_OPPBUF_CONTROL_BASE_IDX                                                              2
#define mmOPPBUF0_OPPBUF_3D_PARAMETERS_0                                                               0x1885
#define mmOPPBUF0_OPPBUF_3D_PARAMETERS_0_BASE_IDX                                                      2
#define mmOPPBUF0_OPPBUF_3D_PARAMETERS_1                                                               0x1886
#define mmOPPBUF0_OPPBUF_3D_PARAMETERS_1_BASE_IDX                                                      2
#define mmOPPBUF0_OPPBUF_CONTROL1                                                                      0x1889
#define mmOPPBUF0_OPPBUF_CONTROL1_BASE_IDX                                                             2


// addressBlock: dce_dc_opp_opp_pipe0_dispdec
// base address: 0x0
#define mmOPP_PIPE0_OPP_PIPE_CONTROL                                                                   0x188c
#define mmOPP_PIPE0_OPP_PIPE_CONTROL_BASE_IDX                                                          2


// addressBlock: dce_dc_opp_opp_pipe_crc0_dispdec
// base address: 0x0


// addressBlock: dce_dc_opp_fmt1_dispdec
// base address: 0x168
#define mmFMT1_FMT_CLAMP_COMPONENT_R                                                                   0x1896
#define mmFMT1_FMT_CLAMP_COMPONENT_R_BASE_IDX                                                          2
#define mmFMT1_FMT_CLAMP_COMPONENT_G                                                                   0x1897
#define mmFMT1_FMT_CLAMP_COMPONENT_G_BASE_IDX                                                          2
#define mmFMT1_FMT_CLAMP_COMPONENT_B                                                                   0x1898
#define mmFMT1_FMT_CLAMP_COMPONENT_B_BASE_IDX                                                          2
#define mmFMT1_FMT_DYNAMIC_EXP_CNTL                                                                    0x1899
#define mmFMT1_FMT_DYNAMIC_EXP_CNTL_BASE_IDX                                                           2
#define mmFMT1_FMT_CONTROL                                                                             0x189a
#define mmFMT1_FMT_CONTROL_BASE_IDX                                                                    2
#define mmFMT1_FMT_BIT_DEPTH_CONTROL                                                                   0x189b
#define mmFMT1_FMT_BIT_DEPTH_CONTROL_BASE_IDX                                                          2
#define mmFMT1_FMT_DITHER_RAND_R_SEED                                                                  0x189c
#define mmFMT1_FMT_DITHER_RAND_R_SEED_BASE_IDX                                                         2
#define mmFMT1_FMT_DITHER_RAND_G_SEED                                                                  0x189d
#define mmFMT1_FMT_DITHER_RAND_G_SEED_BASE_IDX                                                         2
#define mmFMT1_FMT_DITHER_RAND_B_SEED                                                                  0x189e
#define mmFMT1_FMT_DITHER_RAND_B_SEED_BASE_IDX                                                         2
#define mmFMT1_FMT_CLAMP_CNTL                                                                          0x189f
#define mmFMT1_FMT_CLAMP_CNTL_BASE_IDX                                                                 2
#define mmFMT1_FMT_MAP420_MEMORY_CONTROL                                                               0x18a1
#define mmFMT1_FMT_MAP420_MEMORY_CONTROL_BASE_IDX                                                      2
#define mmFMT1_FMT_422_CONTROL                                                                         0x18a3
#define mmFMT1_FMT_422_CONTROL_BASE_IDX                                                                2


// addressBlock: dce_dc_opp_dpg1_dispdec
// base address: 0x168
#define mmDPG1_DPG_CONTROL                                                                             0x18ae
#define mmDPG1_DPG_CONTROL_BASE_IDX                                                                    2
#define mmDPG1_DPG_RAMP_CONTROL                                                                        0x18af
#define mmDPG1_DPG_RAMP_CONTROL_BASE_IDX                                                               2
#define mmDPG1_DPG_DIMENSIONS                                                                          0x18b0
#define mmDPG1_DPG_DIMENSIONS_BASE_IDX                                                                 2
#define mmDPG1_DPG_COLOUR_R_CR                                                                         0x18b1
#define mmDPG1_DPG_COLOUR_R_CR_BASE_IDX                                                                2
#define mmDPG1_DPG_COLOUR_G_Y                                                                          0x18b2
#define mmDPG1_DPG_COLOUR_G_Y_BASE_IDX                                                                 2
#define mmDPG1_DPG_COLOUR_B_CB                                                                         0x18b3
#define mmDPG1_DPG_COLOUR_B_CB_BASE_IDX                                                                2
#define mmDPG1_DPG_OFFSET_SEGMENT                                                                      0x18b4
#define mmDPG1_DPG_OFFSET_SEGMENT_BASE_IDX                                                             2
#define mmDPG1_DPG_STATUS                                                                              0x18b5
#define mmDPG1_DPG_STATUS_BASE_IDX                                                                     2


// addressBlock: dce_dc_opp_oppbuf1_dispdec
// base address: 0x168
#define mmOPPBUF1_OPPBUF_CONTROL                                                                       0x18de
#define mmOPPBUF1_OPPBUF_CONTROL_BASE_IDX                                                              2
#define mmOPPBUF1_OPPBUF_3D_PARAMETERS_0                                                               0x18df
#define mmOPPBUF1_OPPBUF_3D_PARAMETERS_0_BASE_IDX                                                      2
#define mmOPPBUF1_OPPBUF_3D_PARAMETERS_1                                                               0x18e0
#define mmOPPBUF1_OPPBUF_3D_PARAMETERS_1_BASE_IDX                                                      2
#define mmOPPBUF1_OPPBUF_CONTROL1                                                                      0x18e3
#define mmOPPBUF1_OPPBUF_CONTROL1_BASE_IDX                                                             2


// addressBlock: dce_dc_opp_opp_pipe1_dispdec
// base address: 0x168
#define mmOPP_PIPE1_OPP_PIPE_CONTROL                                                                   0x18e6
#define mmOPP_PIPE1_OPP_PIPE_CONTROL_BASE_IDX                                                          2


// addressBlock: dce_dc_opp_opp_pipe_crc1_dispdec
// base address: 0x168


// addressBlock: dce_dc_opp_opp_top_dispdec
// base address: 0x0


// addressBlock: dce_dc_opp_dscrm0_dispdec
// base address: 0x0
#define mmDSCRM0_DSCRM_DSC_FORWARD_CONFIG                                                              0x1a64
#define mmDSCRM0_DSCRM_DSC_FORWARD_CONFIG_BASE_IDX                                                     2


// addressBlock: dce_dc_opp_dscrm1_dispdec
// base address: 0x4
#define mmDSCRM1_DSCRM_DSC_FORWARD_CONFIG                                                              0x1a65
#define mmDSCRM1_DSCRM_DSC_FORWARD_CONFIG_BASE_IDX                                                     2


// addressBlock: dce_dc_opp_opp_dcperfmon_dc_perfmon_dispdec
// base address: 0x6af8


// addressBlock: dce_dc_optc_odm0_dispdec
// base address: 0x0
#define mmODM0_OPTC_INPUT_GLOBAL_CONTROL                                                               0x1aca
#define mmODM0_OPTC_INPUT_GLOBAL_CONTROL_BASE_IDX                                                      2
#define mmODM0_OPTC_DATA_SOURCE_SELECT                                                                 0x1acb
#define mmODM0_OPTC_DATA_SOURCE_SELECT_BASE_IDX                                                        2
#define mmODM0_OPTC_DATA_FORMAT_CONTROL                                                                0x1acc
#define mmODM0_OPTC_DATA_FORMAT_CONTROL_BASE_IDX                                                       2
#define mmODM0_OPTC_BYTES_PER_PIXEL                                                                    0x1acd
#define mmODM0_OPTC_BYTES_PER_PIXEL_BASE_IDX                                                           2
#define mmODM0_OPTC_WIDTH_CONTROL                                                                      0x1ace
#define mmODM0_OPTC_WIDTH_CONTROL_BASE_IDX                                                             2
#define mmODM0_OPTC_INPUT_CLOCK_CONTROL                                                                0x1acf
#define mmODM0_OPTC_INPUT_CLOCK_CONTROL_BASE_IDX                                                       2
#define mmODM0_OPTC_MEMORY_CONFIG                                                                      0x1ad0
#define mmODM0_OPTC_MEMORY_CONFIG_BASE_IDX                                                             2


// addressBlock: dce_dc_optc_odm1_dispdec
// base address: 0x40
#define mmODM1_OPTC_INPUT_GLOBAL_CONTROL                                                               0x1ada
#define mmODM1_OPTC_INPUT_GLOBAL_CONTROL_BASE_IDX                                                      2
#define mmODM1_OPTC_DATA_SOURCE_SELECT                                                                 0x1adb
#define mmODM1_OPTC_DATA_SOURCE_SELECT_BASE_IDX                                                        2
#define mmODM1_OPTC_DATA_FORMAT_CONTROL                                                                0x1adc
#define mmODM1_OPTC_DATA_FORMAT_CONTROL_BASE_IDX                                                       2
#define mmODM1_OPTC_BYTES_PER_PIXEL                                                                    0x1add
#define mmODM1_OPTC_BYTES_PER_PIXEL_BASE_IDX                                                           2
#define mmODM1_OPTC_WIDTH_CONTROL                                                                      0x1ade
#define mmODM1_OPTC_WIDTH_CONTROL_BASE_IDX                                                             2
#define mmODM1_OPTC_INPUT_CLOCK_CONTROL                                                                0x1adf
#define mmODM1_OPTC_INPUT_CLOCK_CONTROL_BASE_IDX                                                       2
#define mmODM1_OPTC_MEMORY_CONFIG                                                                      0x1ae0
#define mmODM1_OPTC_MEMORY_CONFIG_BASE_IDX                                                             2


// addressBlock: dce_dc_optc_otg0_dispdec
// base address: 0x0
#define mmOTG0_OTG_H_TOTAL                                                                             0x1b2a
#define mmOTG0_OTG_H_TOTAL_BASE_IDX                                                                    2
#define mmOTG0_OTG_H_BLANK_START_END                                                                   0x1b2b
#define mmOTG0_OTG_H_BLANK_START_END_BASE_IDX                                                          2
#define mmOTG0_OTG_H_SYNC_A                                                                            0x1b2c
#define mmOTG0_OTG_H_SYNC_A_BASE_IDX                                                                   2
#define mmOTG0_OTG_H_SYNC_A_CNTL                                                                       0x1b2d
#define mmOTG0_OTG_H_SYNC_A_CNTL_BASE_IDX                                                              2
#define mmOTG0_OTG_H_TIMING_CNTL                                                                       0x1b2e
#define mmOTG0_OTG_H_TIMING_CNTL_BASE_IDX                                                              2
#define mmOTG0_OTG_V_TOTAL                                                                             0x1b2f
#define mmOTG0_OTG_V_TOTAL_BASE_IDX                                                                    2
#define mmOTG0_OTG_V_TOTAL_MIN                                                                         0x1b30
#define mmOTG0_OTG_V_TOTAL_MIN_BASE_IDX                                                                2
#define mmOTG0_OTG_V_TOTAL_MAX                                                                         0x1b31
#define mmOTG0_OTG_V_TOTAL_MAX_BASE_IDX                                                                2
#define mmOTG0_OTG_V_TOTAL_MID                                                                         0x1b32
#define mmOTG0_OTG_V_TOTAL_MID_BASE_IDX                                                                2
#define mmOTG0_OTG_V_TOTAL_CONTROL                                                                     0x1b33
#define mmOTG0_OTG_V_TOTAL_CONTROL_BASE_IDX                                                            2
#define mmOTG0_OTG_V_BLANK_START_END                                                                   0x1b36
#define mmOTG0_OTG_V_BLANK_START_END_BASE_IDX                                                          2
#define mmOTG0_OTG_V_SYNC_A                                                                            0x1b37
#define mmOTG0_OTG_V_SYNC_A_BASE_IDX                                                                   2
#define mmOTG0_OTG_V_SYNC_A_CNTL                                                                       0x1b38
#define mmOTG0_OTG_V_SYNC_A_CNTL_BASE_IDX                                                              2
#define mmOTG0_OTG_TRIGA_CNTL                                                                          0x1b39
#define mmOTG0_OTG_TRIGA_CNTL_BASE_IDX                                                                 2
#define mmOTG0_OTG_TRIGA_MANUAL_TRIG                                                                   0x1b3a
#define mmOTG0_OTG_TRIGA_MANUAL_TRIG_BASE_IDX                                                          2
#define mmOTG0_OTG_FORCE_COUNT_NOW_CNTL                                                                0x1b3d
#define mmOTG0_OTG_FORCE_COUNT_NOW_CNTL_BASE_IDX                                                       2
#define mmOTG0_OTG_CONTROL                                                                             0x1b41
#define mmOTG0_OTG_CONTROL_BASE_IDX                                                                    2
#define mmOTG0_OTG_INTERLACE_CONTROL                                                                   0x1b44
#define mmOTG0_OTG_INTERLACE_CONTROL_BASE_IDX                                                          2
#define mmOTG0_OTG_STATUS                                                                              0x1b49
#define mmOTG0_OTG_STATUS_BASE_IDX                                                                     2
#define mmOTG0_OTG_STATUS_POSITION                                                                     0x1b4a
#define mmOTG0_OTG_STATUS_POSITION_BASE_IDX                                                            2
#define mmOTG0_OTG_NOM_VERT_POSITION                                                                   0x1b4b
#define mmOTG0_OTG_NOM_VERT_POSITION_BASE_IDX                                                          2
#define mmOTG0_OTG_STATUS_FRAME_COUNT                                                                  0x1b4c
#define mmOTG0_OTG_STATUS_FRAME_COUNT_BASE_IDX                                                         2
#define mmOTG0_OTG_VERT_SYNC_CONTROL                                                                   0x1b52
#define mmOTG0_OTG_VERT_SYNC_CONTROL_BASE_IDX                                                          2
#define mmOTG0_OTG_STEREO_STATUS                                                                       0x1b53
#define mmOTG0_OTG_STEREO_STATUS_BASE_IDX                                                              2
#define mmOTG0_OTG_STEREO_CONTROL                                                                      0x1b54
#define mmOTG0_OTG_STEREO_CONTROL_BASE_IDX                                                             2
#define mmOTG0_OTG_DOUBLE_BUFFER_CONTROL                                                               0x1b5b
#define mmOTG0_OTG_DOUBLE_BUFFER_CONTROL_BASE_IDX                                                      2
#define mmOTG0_OTG_BLANK_DATA_COLOR                                                                    0x1b5e
#define mmOTG0_OTG_BLANK_DATA_COLOR_BASE_IDX                                                           2
#define mmOTG0_OTG_BLANK_DATA_COLOR_EXT                                                                0x1b5f
#define mmOTG0_OTG_BLANK_DATA_COLOR_EXT_BASE_IDX                                                       2
#define mmOTG0_OTG_VERTICAL_INTERRUPT0_POSITION                                                        0x1b62
#define mmOTG0_OTG_VERTICAL_INTERRUPT0_POSITION_BASE_IDX                                               2
#define mmOTG0_OTG_VERTICAL_INTERRUPT0_CONTROL                                                         0x1b63
#define mmOTG0_OTG_VERTICAL_INTERRUPT0_CONTROL_BASE_IDX                                                2
#define mmOTG0_OTG_VERTICAL_INTERRUPT1_POSITION                                                        0x1b64
#define mmOTG0_OTG_VERTICAL_INTERRUPT1_POSITION_BASE_IDX                                               2
#define mmOTG0_OTG_VERTICAL_INTERRUPT1_CONTROL                                                         0x1b65
#define mmOTG0_OTG_VERTICAL_INTERRUPT1_CONTROL_BASE_IDX                                                2
#define mmOTG0_OTG_VERTICAL_INTERRUPT2_POSITION                                                        0x1b66
#define mmOTG0_OTG_VERTICAL_INTERRUPT2_POSITION_BASE_IDX                                               2
#define mmOTG0_OTG_VERTICAL_INTERRUPT2_CONTROL                                                         0x1b67
#define mmOTG0_OTG_VERTICAL_INTERRUPT2_CONTROL_BASE_IDX                                                2
#define mmOTG0_OTG_CRC_CNTL                                                                            0x1b68
#define mmOTG0_OTG_CRC_CNTL_BASE_IDX                                                                   2
#define mmOTG0_OTG_CRC_CNTL2                                                                           0x1b69
#define mmOTG0_OTG_CRC_CNTL2_BASE_IDX                                                                  2
#define mmOTG0_OTG_CRC0_WINDOWA_X_CONTROL                                                              0x1b6a
#define mmOTG0_OTG_CRC0_WINDOWA_X_CONTROL_BASE_IDX                                                     2
#define mmOTG0_OTG_CRC0_WINDOWA_Y_CONTROL                                                              0x1b6b
#define mmOTG0_OTG_CRC0_WINDOWA_Y_CONTROL_BASE_IDX                                                     2
#define mmOTG0_OTG_CRC0_WINDOWB_X_CONTROL                                                              0x1b6c
#define mmOTG0_OTG_CRC0_WINDOWB_X_CONTROL_BASE_IDX                                                     2
#define mmOTG0_OTG_CRC0_WINDOWB_Y_CONTROL                                                              0x1b6d
#define mmOTG0_OTG_CRC0_WINDOWB_Y_CONTROL_BASE_IDX                                                     2
#define mmOTG0_OTG_CRC0_DATA_RG                                                                        0x1b6e
#define mmOTG0_OTG_CRC0_DATA_RG_BASE_IDX                                                               2
#define mmOTG0_OTG_CRC0_DATA_B                                                                         0x1b6f
#define mmOTG0_OTG_CRC0_DATA_B_BASE_IDX                                                                2
#define mmOTG0_OTG_CRC1_WINDOWA_X_CONTROL                                                              0x1b70
#define mmOTG0_OTG_CRC1_WINDOWA_X_CONTROL_BASE_IDX                                                     2
#define mmOTG0_OTG_CRC1_WINDOWA_Y_CONTROL                                                              0x1b71
#define mmOTG0_OTG_CRC1_WINDOWA_Y_CONTROL_BASE_IDX                                                     2
#define mmOTG0_OTG_CRC1_WINDOWB_X_CONTROL                                                              0x1b72
#define mmOTG0_OTG_CRC1_WINDOWB_X_CONTROL_BASE_IDX                                                     2
#define mmOTG0_OTG_CRC1_WINDOWB_Y_CONTROL                                                              0x1b73
#define mmOTG0_OTG_CRC1_WINDOWB_Y_CONTROL_BASE_IDX                                                     2
#define mmOTG0_OTG_CRC1_DATA_RG                                                                        0x1b74
#define mmOTG0_OTG_CRC1_DATA_RG_BASE_IDX                                                               2
#define mmOTG0_OTG_CRC1_DATA_B                                                                         0x1b75
#define mmOTG0_OTG_CRC1_DATA_B_BASE_IDX                                                                2
#define mmOTG0_OTG_STATIC_SCREEN_CONTROL                                                               0x1b82
#define mmOTG0_OTG_STATIC_SCREEN_CONTROL_BASE_IDX                                                      2
#define mmOTG0_OTG_3D_STRUCTURE_CONTROL                                                                0x1b83
#define mmOTG0_OTG_3D_STRUCTURE_CONTROL_BASE_IDX                                                       2
#define mmOTG0_OTG_MASTER_UPDATE_MODE                                                                  0x1b85
#define mmOTG0_OTG_MASTER_UPDATE_MODE_BASE_IDX                                                         2
#define mmOTG0_OTG_CLOCK_CONTROL                                                                       0x1b86
#define mmOTG0_OTG_CLOCK_CONTROL_BASE_IDX                                                              2
#define mmOTG0_OTG_VSTARTUP_PARAM                                                                      0x1b87
#define mmOTG0_OTG_VSTARTUP_PARAM_BASE_IDX                                                             2
#define mmOTG0_OTG_VUPDATE_PARAM                                                                       0x1b88
#define mmOTG0_OTG_VUPDATE_PARAM_BASE_IDX                                                              2
#define mmOTG0_OTG_VREADY_PARAM                                                                        0x1b89
#define mmOTG0_OTG_VREADY_PARAM_BASE_IDX                                                               2
#define mmOTG0_OTG_GLOBAL_SYNC_STATUS                                                                  0x1b8a
#define mmOTG0_OTG_GLOBAL_SYNC_STATUS_BASE_IDX                                                         2
#define mmOTG0_OTG_MASTER_UPDATE_LOCK                                                                  0x1b8b
#define mmOTG0_OTG_MASTER_UPDATE_LOCK_BASE_IDX                                                         2
#define mmOTG0_OTG_GSL_CONTROL                                                                         0x1b8c
#define mmOTG0_OTG_GSL_CONTROL_BASE_IDX                                                                2
#define mmOTG0_OTG_GSL_WINDOW_X                                                                        0x1b8d
#define mmOTG0_OTG_GSL_WINDOW_X_BASE_IDX                                                               2
#define mmOTG0_OTG_GSL_WINDOW_Y                                                                        0x1b8e
#define mmOTG0_OTG_GSL_WINDOW_Y_BASE_IDX                                                               2
#define mmOTG0_OTG_VUPDATE_KEEPOUT                                                                     0x1b8f
#define mmOTG0_OTG_VUPDATE_KEEPOUT_BASE_IDX                                                            2
#define mmOTG0_OTG_GLOBAL_CONTROL0                                                                     0x1b90
#define mmOTG0_OTG_GLOBAL_CONTROL0_BASE_IDX                                                            2
#define mmOTG0_OTG_GLOBAL_CONTROL1                                                                     0x1b91
#define mmOTG0_OTG_GLOBAL_CONTROL1_BASE_IDX                                                            2
#define mmOTG0_OTG_GLOBAL_CONTROL2                                                                     0x1b92
#define mmOTG0_OTG_GLOBAL_CONTROL2_BASE_IDX                                                            2
#define mmOTG0_OTG_GLOBAL_CONTROL4                                                                     0x1b94
#define mmOTG0_OTG_GLOBAL_CONTROL4_BASE_IDX                                                            2
#define mmOTG0_OTG_MANUAL_FLOW_CONTROL                                                                 0x1b96
#define mmOTG0_OTG_MANUAL_FLOW_CONTROL_BASE_IDX                                                        2
#define mmOTG0_OTG_DRR_V_TOTAL_CHANGE                                                                  0x1b99
#define mmOTG0_OTG_DRR_V_TOTAL_CHANGE_BASE_IDX                                                         2
#define mmOTG0_OTG_DRR_TRIGGER_WINDOW                                                                  0x1b9a
#define mmOTG0_OTG_DRR_TRIGGER_WINDOW_BASE_IDX                                                         2
#define mmOTG0_OTG_DRR_CONTROL                                                                         0x1b9b
#define mmOTG0_OTG_DRR_CONTROL_BASE_IDX                                                                2
#define mmOTG0_OTG_M_CONST_DTO0                                                                        0x1b9c
#define mmOTG0_OTG_M_CONST_DTO0_BASE_IDX                                                               2
#define mmOTG0_OTG_M_CONST_DTO1                                                                        0x1b9d
#define mmOTG0_OTG_M_CONST_DTO1_BASE_IDX                                                               2
#define mmOTG0_OTG_DSC_START_POSITION                                                                  0x1b9f
#define mmOTG0_OTG_DSC_START_POSITION_BASE_IDX                                                         2
#define mmOTG0_OTG_PIPE_UPDATE_STATUS                                                                  0x1ba0
#define mmOTG0_OTG_PIPE_UPDATE_STATUS_BASE_IDX                                                         2


// addressBlock: dce_dc_optc_otg1_dispdec
// base address: 0x200
#define mmOTG1_OTG_H_TOTAL                                                                             0x1baa
#define mmOTG1_OTG_H_TOTAL_BASE_IDX                                                                    2
#define mmOTG1_OTG_H_BLANK_START_END                                                                   0x1bab
#define mmOTG1_OTG_H_BLANK_START_END_BASE_IDX                                                          2
#define mmOTG1_OTG_H_SYNC_A                                                                            0x1bac
#define mmOTG1_OTG_H_SYNC_A_BASE_IDX                                                                   2
#define mmOTG1_OTG_H_SYNC_A_CNTL                                                                       0x1bad
#define mmOTG1_OTG_H_SYNC_A_CNTL_BASE_IDX                                                              2
#define mmOTG1_OTG_H_TIMING_CNTL                                                                       0x1bae
#define mmOTG1_OTG_H_TIMING_CNTL_BASE_IDX                                                              2
#define mmOTG1_OTG_V_TOTAL                                                                             0x1baf
#define mmOTG1_OTG_V_TOTAL_BASE_IDX                                                                    2
#define mmOTG1_OTG_V_TOTAL_MIN                                                                         0x1bb0
#define mmOTG1_OTG_V_TOTAL_MIN_BASE_IDX                                                                2
#define mmOTG1_OTG_V_TOTAL_MAX                                                                         0x1bb1
#define mmOTG1_OTG_V_TOTAL_MAX_BASE_IDX                                                                2
#define mmOTG1_OTG_V_TOTAL_MID                                                                         0x1bb2
#define mmOTG1_OTG_V_TOTAL_MID_BASE_IDX                                                                2
#define mmOTG1_OTG_V_TOTAL_CONTROL                                                                     0x1bb3
#define mmOTG1_OTG_V_TOTAL_CONTROL_BASE_IDX                                                            2
#define mmOTG1_OTG_V_BLANK_START_END                                                                   0x1bb6
#define mmOTG1_OTG_V_BLANK_START_END_BASE_IDX                                                          2
#define mmOTG1_OTG_V_SYNC_A                                                                            0x1bb7
#define mmOTG1_OTG_V_SYNC_A_BASE_IDX                                                                   2
#define mmOTG1_OTG_V_SYNC_A_CNTL                                                                       0x1bb8
#define mmOTG1_OTG_V_SYNC_A_CNTL_BASE_IDX                                                              2
#define mmOTG1_OTG_TRIGA_CNTL                                                                          0x1bb9
#define mmOTG1_OTG_TRIGA_CNTL_BASE_IDX                                                                 2
#define mmOTG1_OTG_TRIGA_MANUAL_TRIG                                                                   0x1bba
#define mmOTG1_OTG_TRIGA_MANUAL_TRIG_BASE_IDX                                                          2
#define mmOTG1_OTG_FORCE_COUNT_NOW_CNTL                                                                0x1bbd
#define mmOTG1_OTG_FORCE_COUNT_NOW_CNTL_BASE_IDX                                                       2
#define mmOTG1_OTG_CONTROL                                                                             0x1bc1
#define mmOTG1_OTG_CONTROL_BASE_IDX                                                                    2
#define mmOTG1_OTG_INTERLACE_CONTROL                                                                   0x1bc4
#define mmOTG1_OTG_INTERLACE_CONTROL_BASE_IDX                                                          2
#define mmOTG1_OTG_STATUS                                                                              0x1bc9
#define mmOTG1_OTG_STATUS_BASE_IDX                                                                     2
#define mmOTG1_OTG_STATUS_POSITION                                                                     0x1bca
#define mmOTG1_OTG_STATUS_POSITION_BASE_IDX                                                            2
#define mmOTG1_OTG_NOM_VERT_POSITION                                                                   0x1bcb
#define mmOTG1_OTG_NOM_VERT_POSITION_BASE_IDX                                                          2
#define mmOTG1_OTG_STATUS_FRAME_COUNT                                                                  0x1bcc
#define mmOTG1_OTG_STATUS_FRAME_COUNT_BASE_IDX                                                         2
#define mmOTG1_OTG_VERT_SYNC_CONTROL                                                                   0x1bd2
#define mmOTG1_OTG_VERT_SYNC_CONTROL_BASE_IDX                                                          2
#define mmOTG1_OTG_STEREO_STATUS                                                                       0x1bd3
#define mmOTG1_OTG_STEREO_STATUS_BASE_IDX                                                              2
#define mmOTG1_OTG_STEREO_CONTROL                                                                      0x1bd4
#define mmOTG1_OTG_STEREO_CONTROL_BASE_IDX                                                             2
#define mmOTG1_OTG_DOUBLE_BUFFER_CONTROL                                                               0x1bdb
#define mmOTG1_OTG_DOUBLE_BUFFER_CONTROL_BASE_IDX                                                      2
#define mmOTG1_OTG_BLANK_DATA_COLOR                                                                    0x1bde
#define mmOTG1_OTG_BLANK_DATA_COLOR_BASE_IDX                                                           2
#define mmOTG1_OTG_BLANK_DATA_COLOR_EXT                                                                0x1bdf
#define mmOTG1_OTG_BLANK_DATA_COLOR_EXT_BASE_IDX                                                       2
#define mmOTG1_OTG_VERTICAL_INTERRUPT0_POSITION                                                        0x1be2
#define mmOTG1_OTG_VERTICAL_INTERRUPT0_POSITION_BASE_IDX                                               2
#define mmOTG1_OTG_VERTICAL_INTERRUPT0_CONTROL                                                         0x1be3
#define mmOTG1_OTG_VERTICAL_INTERRUPT0_CONTROL_BASE_IDX                                                2
#define mmOTG1_OTG_VERTICAL_INTERRUPT1_POSITION                                                        0x1be4
#define mmOTG1_OTG_VERTICAL_INTERRUPT1_POSITION_BASE_IDX                                               2
#define mmOTG1_OTG_VERTICAL_INTERRUPT1_CONTROL                                                         0x1be5
#define mmOTG1_OTG_VERTICAL_INTERRUPT1_CONTROL_BASE_IDX                                                2
#define mmOTG1_OTG_VERTICAL_INTERRUPT2_POSITION                                                        0x1be6
#define mmOTG1_OTG_VERTICAL_INTERRUPT2_POSITION_BASE_IDX                                               2
#define mmOTG1_OTG_VERTICAL_INTERRUPT2_CONTROL                                                         0x1be7
#define mmOTG1_OTG_VERTICAL_INTERRUPT2_CONTROL_BASE_IDX                                                2
#define mmOTG1_OTG_CRC_CNTL                                                                            0x1be8
#define mmOTG1_OTG_CRC_CNTL_BASE_IDX                                                                   2
#define mmOTG1_OTG_CRC_CNTL2                                                                           0x1be9
#define mmOTG1_OTG_CRC_CNTL2_BASE_IDX                                                                  2
#define mmOTG1_OTG_CRC0_WINDOWA_X_CONTROL                                                              0x1bea
#define mmOTG1_OTG_CRC0_WINDOWA_X_CONTROL_BASE_IDX                                                     2
#define mmOTG1_OTG_CRC0_WINDOWA_Y_CONTROL                                                              0x1beb
#define mmOTG1_OTG_CRC0_WINDOWA_Y_CONTROL_BASE_IDX                                                     2
#define mmOTG1_OTG_CRC0_WINDOWB_X_CONTROL                                                              0x1bec
#define mmOTG1_OTG_CRC0_WINDOWB_X_CONTROL_BASE_IDX                                                     2
#define mmOTG1_OTG_CRC0_WINDOWB_Y_CONTROL                                                              0x1bed
#define mmOTG1_OTG_CRC0_WINDOWB_Y_CONTROL_BASE_IDX                                                     2
#define mmOTG1_OTG_CRC0_DATA_RG                                                                        0x1bee
#define mmOTG1_OTG_CRC0_DATA_RG_BASE_IDX                                                               2
#define mmOTG1_OTG_CRC0_DATA_B                                                                         0x1bef
#define mmOTG1_OTG_CRC0_DATA_B_BASE_IDX                                                                2
#define mmOTG1_OTG_CRC1_WINDOWA_X_CONTROL                                                              0x1bf0
#define mmOTG1_OTG_CRC1_WINDOWA_X_CONTROL_BASE_IDX                                                     2
#define mmOTG1_OTG_CRC1_WINDOWA_Y_CONTROL                                                              0x1bf1
#define mmOTG1_OTG_CRC1_WINDOWA_Y_CONTROL_BASE_IDX                                                     2
#define mmOTG1_OTG_CRC1_WINDOWB_X_CONTROL                                                              0x1bf2
#define mmOTG1_OTG_CRC1_WINDOWB_X_CONTROL_BASE_IDX                                                     2
#define mmOTG1_OTG_CRC1_WINDOWB_Y_CONTROL                                                              0x1bf3
#define mmOTG1_OTG_CRC1_WINDOWB_Y_CONTROL_BASE_IDX                                                     2
#define mmOTG1_OTG_CRC1_DATA_RG                                                                        0x1bf4
#define mmOTG1_OTG_CRC1_DATA_RG_BASE_IDX                                                               2
#define mmOTG1_OTG_CRC1_DATA_B                                                                         0x1bf5
#define mmOTG1_OTG_CRC1_DATA_B_BASE_IDX                                                                2
#define mmOTG1_OTG_STATIC_SCREEN_CONTROL                                                               0x1c02
#define mmOTG1_OTG_STATIC_SCREEN_CONTROL_BASE_IDX                                                      2
#define mmOTG1_OTG_3D_STRUCTURE_CONTROL                                                                0x1c03
#define mmOTG1_OTG_3D_STRUCTURE_CONTROL_BASE_IDX                                                       2
#define mmOTG1_OTG_MASTER_UPDATE_MODE                                                                  0x1c05
#define mmOTG1_OTG_MASTER_UPDATE_MODE_BASE_IDX                                                         2
#define mmOTG1_OTG_CLOCK_CONTROL                                                                       0x1c06
#define mmOTG1_OTG_CLOCK_CONTROL_BASE_IDX                                                              2
#define mmOTG1_OTG_VSTARTUP_PARAM                                                                      0x1c07
#define mmOTG1_OTG_VSTARTUP_PARAM_BASE_IDX                                                             2
#define mmOTG1_OTG_VUPDATE_PARAM                                                                       0x1c08
#define mmOTG1_OTG_VUPDATE_PARAM_BASE_IDX                                                              2
#define mmOTG1_OTG_VREADY_PARAM                                                                        0x1c09
#define mmOTG1_OTG_VREADY_PARAM_BASE_IDX                                                               2
#define mmOTG1_OTG_GLOBAL_SYNC_STATUS                                                                  0x1c0a
#define mmOTG1_OTG_GLOBAL_SYNC_STATUS_BASE_IDX                                                         2
#define mmOTG1_OTG_MASTER_UPDATE_LOCK                                                                  0x1c0b
#define mmOTG1_OTG_MASTER_UPDATE_LOCK_BASE_IDX                                                         2
#define mmOTG1_OTG_GSL_CONTROL                                                                         0x1c0c
#define mmOTG1_OTG_GSL_CONTROL_BASE_IDX                                                                2
#define mmOTG1_OTG_GSL_WINDOW_X                                                                        0x1c0d
#define mmOTG1_OTG_GSL_WINDOW_X_BASE_IDX                                                               2
#define mmOTG1_OTG_GSL_WINDOW_Y                                                                        0x1c0e
#define mmOTG1_OTG_GSL_WINDOW_Y_BASE_IDX                                                               2
#define mmOTG1_OTG_VUPDATE_KEEPOUT                                                                     0x1c0f
#define mmOTG1_OTG_VUPDATE_KEEPOUT_BASE_IDX                                                            2
#define mmOTG1_OTG_GLOBAL_CONTROL0                                                                     0x1c10
#define mmOTG1_OTG_GLOBAL_CONTROL0_BASE_IDX                                                            2
#define mmOTG1_OTG_GLOBAL_CONTROL1                                                                     0x1c11
#define mmOTG1_OTG_GLOBAL_CONTROL1_BASE_IDX                                                            2
#define mmOTG1_OTG_GLOBAL_CONTROL2                                                                     0x1c12
#define mmOTG1_OTG_GLOBAL_CONTROL2_BASE_IDX                                                            2
#define mmOTG1_OTG_GLOBAL_CONTROL4                                                                     0x1c14
#define mmOTG1_OTG_GLOBAL_CONTROL4_BASE_IDX                                                            2
#define mmOTG1_OTG_MANUAL_FLOW_CONTROL                                                                 0x1c16
#define mmOTG1_OTG_MANUAL_FLOW_CONTROL_BASE_IDX                                                        2
#define mmOTG1_OTG_DRR_V_TOTAL_CHANGE                                                                  0x1c19
#define mmOTG1_OTG_DRR_V_TOTAL_CHANGE_BASE_IDX                                                         2
#define mmOTG1_OTG_DRR_TRIGGER_WINDOW                                                                  0x1c1a
#define mmOTG1_OTG_DRR_TRIGGER_WINDOW_BASE_IDX                                                         2
#define mmOTG1_OTG_DRR_CONTROL                                                                         0x1c1b
#define mmOTG1_OTG_DRR_CONTROL_BASE_IDX                                                                2
#define mmOTG1_OTG_M_CONST_DTO0                                                                        0x1c1c
#define mmOTG1_OTG_M_CONST_DTO0_BASE_IDX                                                               2
#define mmOTG1_OTG_M_CONST_DTO1                                                                        0x1c1d
#define mmOTG1_OTG_M_CONST_DTO1_BASE_IDX                                                               2
#define mmOTG1_OTG_DSC_START_POSITION                                                                  0x1c1f
#define mmOTG1_OTG_DSC_START_POSITION_BASE_IDX                                                         2
#define mmOTG1_OTG_PIPE_UPDATE_STATUS                                                                  0x1c20
#define mmOTG1_OTG_PIPE_UPDATE_STATUS_BASE_IDX                                                         2


// addressBlock: dce_dc_optc_optc_misc_dispdec
// base address: 0x0
#define mmDWB_SOURCE_SELECT                                                                            0x1e2a
#define mmDWB_SOURCE_SELECT_BASE_IDX                                                                   2
#define mmGSL_SOURCE_SELECT                                                                            0x1e2b
#define mmGSL_SOURCE_SELECT_BASE_IDX                                                                   2
#define mmODM_MEM_PWR_CTRL                                                                             0x1e2d
#define mmODM_MEM_PWR_CTRL3                                                                            0x1e2f
#define mmODM_MEM_PWR_CTRL3_BASE_IDX                                                                   2


// addressBlock: dce_dc_optc_optc_dcperfmon_dc_perfmon_dispdec
// base address: 0x79a8


// addressBlock: dce_dc_dio_dout_i2c_dispdec
// base address: 0x0
#define mmDC_I2C_CONTROL                                                                               0x1e98
#define mmDC_I2C_CONTROL_BASE_IDX                                                                      2
#define mmDC_I2C_ARBITRATION                                                                           0x1e99
#define mmDC_I2C_ARBITRATION_BASE_IDX                                                                  2
#define mmDC_I2C_SW_STATUS                                                                             0x1e9b
#define mmDC_I2C_SW_STATUS_BASE_IDX                                                                    2
#define mmDC_I2C_DDC1_HW_STATUS                                                                        0x1e9c
#define mmDC_I2C_DDC1_HW_STATUS_BASE_IDX                                                               2
#define mmDC_I2C_DDC2_HW_STATUS                                                                        0x1e9d
#define mmDC_I2C_DDC2_HW_STATUS_BASE_IDX                                                               2
#define mmDC_I2C_DDC1_SPEED                                                                            0x1ea2
#define mmDC_I2C_DDC1_SPEED_BASE_IDX                                                                   2
#define mmDC_I2C_DDC1_SETUP                                                                            0x1ea3
#define mmDC_I2C_DDC1_SETUP_BASE_IDX                                                                   2
#define mmDC_I2C_DDC2_SPEED                                                                            0x1ea4
#define mmDC_I2C_DDC2_SPEED_BASE_IDX                                                                   2
#define mmDC_I2C_DDC2_SETUP                                                                            0x1ea5
#define mmDC_I2C_DDC2_SETUP_BASE_IDX                                                                   2
#define mmDC_I2C_TRANSACTION0                                                                          0x1eae
#define mmDC_I2C_TRANSACTION0_BASE_IDX                                                                 2
#define mmDC_I2C_TRANSACTION1                                                                          0x1eaf
#define mmDC_I2C_TRANSACTION1_BASE_IDX                                                                 2
#define mmDC_I2C_TRANSACTION2                                                                          0x1eb0
#define mmDC_I2C_TRANSACTION2_BASE_IDX                                                                 2
#define mmDC_I2C_TRANSACTION3                                                                          0x1eb1
#define mmDC_I2C_TRANSACTION3_BASE_IDX                                                                 2
#define mmDC_I2C_DATA                                                                                  0x1eb2
#define mmDC_I2C_DATA_BASE_IDX                                                                         2


// addressBlock: dce_dc_dio_dio_misc_dispdec
// base address: 0x0
#define mmDIO_MEM_PWR_STATUS                                                                           0x1edd
#define mmDIO_MEM_PWR_STATUS_BASE_IDX                                                                  2
#define mmDIO_MEM_PWR_CTRL                                                                             0x1ede
#define mmDIO_MEM_PWR_CTRL_BASE_IDX                                                                    2


// addressBlock: dce_dc_dio_hpd0_dispdec
// base address: 0x0
#define mmHPD0_DC_HPD_INT_STATUS                                                                       0x1f14
#define mmHPD0_DC_HPD_INT_STATUS_BASE_IDX                                                              2
#define mmHPD0_DC_HPD_INT_CONTROL                                                                      0x1f15
#define mmHPD0_DC_HPD_INT_CONTROL_BASE_IDX                                                             2
#define mmHPD0_DC_HPD_CONTROL                                                                          0x1f16
#define mmHPD0_DC_HPD_CONTROL_BASE_IDX                                                                 2
#define mmHPD0_DC_HPD_TOGGLE_FILT_CNTL                                                                 0x1f18
#define mmHPD0_DC_HPD_TOGGLE_FILT_CNTL_BASE_IDX                                                        2


// addressBlock: dce_dc_dio_hpd1_dispdec
// base address: 0x20
#define mmHPD1_DC_HPD_INT_STATUS                                                                       0x1f1c
#define mmHPD1_DC_HPD_INT_STATUS_BASE_IDX                                                              2
#define mmHPD1_DC_HPD_INT_CONTROL                                                                      0x1f1d
#define mmHPD1_DC_HPD_INT_CONTROL_BASE_IDX                                                             2
#define mmHPD1_DC_HPD_CONTROL                                                                          0x1f1e
#define mmHPD1_DC_HPD_CONTROL_BASE_IDX                                                                 2
#define mmHPD1_DC_HPD_TOGGLE_FILT_CNTL                                                                 0x1f20
#define mmHPD1_DC_HPD_TOGGLE_FILT_CNTL_BASE_IDX                                                        2


// addressBlock: dce_dc_dio_dio_dcperfmon_dc_perfmon_dispdec
// base address: 0x7d10


// addressBlock: dce_dc_dio_dp_aux0_dispdec
// base address: 0x0
#define mmDP_AUX0_AUX_CONTROL                                                                          0x1f50
#define mmDP_AUX0_AUX_CONTROL_BASE_IDX                                                                 2
#define mmDP_AUX0_AUX_SW_CONTROL                                                                       0x1f51
#define mmDP_AUX0_AUX_SW_CONTROL_BASE_IDX                                                              2
#define mmDP_AUX0_AUX_ARB_CONTROL                                                                      0x1f52
#define mmDP_AUX0_AUX_ARB_CONTROL_BASE_IDX                                                             2
#define mmDP_AUX0_AUX_INTERRUPT_CONTROL                                                                0x1f53
#define mmDP_AUX0_AUX_INTERRUPT_CONTROL_BASE_IDX                                                       2
#define mmDP_AUX0_AUX_SW_STATUS                                                                        0x1f54
#define mmDP_AUX0_AUX_SW_STATUS_BASE_IDX                                                               2
#define mmDP_AUX0_AUX_SW_DATA                                                                          0x1f56
#define mmDP_AUX0_AUX_SW_DATA_BASE_IDX                                                                 2
#define mmDP_AUX0_AUX_DPHY_TX_CONTROL                                                                  0x1f59
#define mmDP_AUX0_AUX_DPHY_TX_CONTROL_BASE_IDX                                                         2
#define mmDP_AUX0_AUX_DPHY_RX_CONTROL0                                                                 0x1f5a
#define mmDP_AUX0_AUX_DPHY_RX_CONTROL0_BASE_IDX                                                        2
#define mmDP_AUX0_AUX_DPHY_RX_CONTROL1                                                                 0x1f5b
#define mmDP_AUX0_AUX_DPHY_RX_CONTROL1_BASE_IDX                                                        2


// addressBlock: dce_dc_dio_dp_aux1_dispdec
// base address: 0x70
#define mmDP_AUX1_AUX_CONTROL                                                                          0x1f6c
#define mmDP_AUX1_AUX_CONTROL_BASE_IDX                                                                 2
#define mmDP_AUX1_AUX_SW_CONTROL                                                                       0x1f6d
#define mmDP_AUX1_AUX_SW_CONTROL_BASE_IDX                                                              2
#define mmDP_AUX1_AUX_ARB_CONTROL                                                                      0x1f6e
#define mmDP_AUX1_AUX_ARB_CONTROL_BASE_IDX                                                             2
#define mmDP_AUX1_AUX_INTERRUPT_CONTROL                                                                0x1f6f
#define mmDP_AUX1_AUX_INTERRUPT_CONTROL_BASE_IDX                                                       2
#define mmDP_AUX1_AUX_SW_STATUS                                                                        0x1f70
#define mmDP_AUX1_AUX_SW_STATUS_BASE_IDX                                                               2
#define mmDP_AUX1_AUX_SW_DATA                                                                          0x1f72
#define mmDP_AUX1_AUX_SW_DATA_BASE_IDX                                                                 2
#define mmDP_AUX1_AUX_DPHY_TX_CONTROL                                                                  0x1f75
#define mmDP_AUX1_AUX_DPHY_TX_CONTROL_BASE_IDX                                                         2
#define mmDP_AUX1_AUX_DPHY_RX_CONTROL0                                                                 0x1f76
#define mmDP_AUX1_AUX_DPHY_RX_CONTROL0_BASE_IDX                                                        2
#define mmDP_AUX1_AUX_DPHY_RX_CONTROL1                                                                 0x1f77
#define mmDP_AUX1_AUX_DPHY_RX_CONTROL1_BASE_IDX                                                        2


// addressBlock: dce_dc_dio_dig0_vpg_vpg_dispdec
// base address: 0x154a0
#define mmVPG0_VPG_GENERIC_PACKET_ACCESS_CTRL                                                          0x2068
#define mmVPG0_VPG_GENERIC_PACKET_ACCESS_CTRL_BASE_IDX                                                 2
#define mmVPG0_VPG_GENERIC_PACKET_DATA                                                                 0x2069
#define mmVPG0_VPG_GENERIC_PACKET_DATA_BASE_IDX                                                        2
#define mmVPG0_VPG_GSP_FRAME_UPDATE_CTRL                                                               0x206a
#define mmVPG0_VPG_GSP_FRAME_UPDATE_CTRL_BASE_IDX                                                      2
#define mmVPG0_VPG_GSP_IMMEDIATE_UPDATE_CTRL                                                           0x206b
#define mmVPG0_VPG_GSP_IMMEDIATE_UPDATE_CTRL_BASE_IDX                                                  2
#define mmVPG0_VPG_GENERIC_STATUS                                                                      0x206c
#define mmVPG0_VPG_GENERIC_STATUS_BASE_IDX                                                             2


// addressBlock: dce_dc_dio_dig0_afmt_afmt_dispdec
// base address: 0x154cc
#define mmAFMT0_AFMT_VBI_PACKET_CONTROL                                                                0x2074
#define mmAFMT0_AFMT_VBI_PACKET_CONTROL_BASE_IDX                                                       2
#define mmAFMT0_AFMT_AUDIO_PACKET_CONTROL2                                                             0x2075
#define mmAFMT0_AFMT_AUDIO_PACKET_CONTROL2_BASE_IDX                                                    2
#define mmAFMT0_AFMT_60958_0                                                                           0x2078
#define mmAFMT0_AFMT_60958_0_BASE_IDX                                                                  2
#define mmAFMT0_AFMT_60958_1                                                                           0x2079
#define mmAFMT0_AFMT_60958_1_BASE_IDX                                                                  2
#define mmAFMT0_AFMT_60958_2                                                                           0x207f
#define mmAFMT0_AFMT_60958_2_BASE_IDX                                                                  2
#define mmAFMT0_AFMT_AUDIO_PACKET_CONTROL                                                              0x2082
#define mmAFMT0_AFMT_AUDIO_PACKET_CONTROL_BASE_IDX                                                     2
#define mmAFMT0_AFMT_INFOFRAME_CONTROL0                                                                0x2083
#define mmAFMT0_AFMT_INFOFRAME_CONTROL0_BASE_IDX                                                       2
#define mmAFMT0_AFMT_AUDIO_SRC_CONTROL                                                                 0x2085
#define mmAFMT0_AFMT_AUDIO_SRC_CONTROL_BASE_IDX                                                        2
#define mmAFMT0_AFMT_MEM_PWR                                                                           0x2087
#define mmAFMT0_AFMT_MEM_PWR_BASE_IDX                                                                  2


// addressBlock: dce_dc_dio_dig0_dme_dme_dispdec
// base address: 0x15524
#define mmDME0_DME_CONTROL                                                                             0x2089
#define mmDME0_DME_CONTROL_BASE_IDX                                                                    2


// addressBlock: dce_dc_dio_dig0_dispdec
// base address: 0x0
#define mmDIG0_DIG_FE_CNTL                                                                             0x208b
#define mmDIG0_DIG_FE_CNTL_BASE_IDX                                                                    2
#define mmDIG0_DIG_CLOCK_PATTERN                                                                       0x208e
#define mmDIG0_DIG_CLOCK_PATTERN_BASE_IDX                                                              2
#define mmDIG0_DIG_FIFO_STATUS                                                                         0x2091
#define mmDIG0_DIG_FIFO_STATUS_BASE_IDX                                                                2
#define mmDIG0_HDMI_METADATA_PACKET_CONTROL                                                            0x2092
#define mmDIG0_HDMI_METADATA_PACKET_CONTROL_BASE_IDX                                                   2
#define mmDIG0_HDMI_CONTROL                                                                            0x2093
#define mmDIG0_HDMI_CONTROL_BASE_IDX                                                                   2
#define mmDIG0_HDMI_AUDIO_PACKET_CONTROL                                                               0x2095
#define mmDIG0_HDMI_AUDIO_PACKET_CONTROL_BASE_IDX                                                      2
#define mmDIG0_HDMI_ACR_PACKET_CONTROL                                                                 0x2096
#define mmDIG0_HDMI_ACR_PACKET_CONTROL_BASE_IDX                                                        2
#define mmDIG0_HDMI_VBI_PACKET_CONTROL                                                                 0x2097
#define mmDIG0_HDMI_VBI_PACKET_CONTROL_BASE_IDX                                                        2
#define mmDIG0_HDMI_INFOFRAME_CONTROL0                                                                 0x2098
#define mmDIG0_HDMI_INFOFRAME_CONTROL0_BASE_IDX                                                        2
#define mmDIG0_HDMI_INFOFRAME_CONTROL1                                                                 0x2099
#define mmDIG0_HDMI_INFOFRAME_CONTROL1_BASE_IDX                                                        2
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL0                                                            0x209a
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL0_BASE_IDX                                                   2
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL6                                                            0x209b
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL6_BASE_IDX                                                   2
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL5                                                            0x209c
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL5_BASE_IDX                                                   2
#define mmDIG0_HDMI_GC                                                                                 0x209d
#define mmDIG0_HDMI_GC_BASE_IDX                                                                        2
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL1                                                            0x209e
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL1_BASE_IDX                                                   2
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL2                                                            0x209f
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL2_BASE_IDX                                                   2
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL3                                                            0x20a0
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL3_BASE_IDX                                                   2
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL4                                                            0x20a1
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL4_BASE_IDX                                                   2
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL7                                                            0x20a2
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL7_BASE_IDX                                                   2
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL8                                                            0x20a3
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL8_BASE_IDX                                                   2
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL9                                                            0x20a4
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL9_BASE_IDX                                                   2
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL10                                                           0x20a5
#define mmDIG0_HDMI_GENERIC_PACKET_CONTROL10_BASE_IDX                                                  2
#define mmDIG0_HDMI_DB_CONTROL                                                                         0x20a6
#define mmDIG0_HDMI_DB_CONTROL_BASE_IDX                                                                2
#define mmDIG0_HDMI_ACR_32_0                                                                           0x20a7
#define mmDIG0_HDMI_ACR_32_0_BASE_IDX                                                                  2
#define mmDIG0_HDMI_ACR_32_1                                                                           0x20a8
#define mmDIG0_HDMI_ACR_32_1_BASE_IDX                                                                  2
#define mmDIG0_HDMI_ACR_44_0                                                                           0x20a9
#define mmDIG0_HDMI_ACR_44_0_BASE_IDX                                                                  2
#define mmDIG0_HDMI_ACR_44_1                                                                           0x20aa
#define mmDIG0_HDMI_ACR_44_1_BASE_IDX                                                                  2
#define mmDIG0_HDMI_ACR_48_0                                                                           0x20ab
#define mmDIG0_HDMI_ACR_48_0_BASE_IDX                                                                  2
#define mmDIG0_HDMI_ACR_48_1                                                                           0x20ac
#define mmDIG0_HDMI_ACR_48_1_BASE_IDX                                                                  2
#define mmDIG0_AFMT_CNTL                                                                               0x20af
#define mmDIG0_AFMT_CNTL_BASE_IDX                                                                      2
#define mmDIG0_DIG_BE_CNTL                                                                             0x20b0
#define mmDIG0_DIG_BE_CNTL_BASE_IDX                                                                    2
#define mmDIG0_DIG_BE_EN_CNTL                                                                          0x20b1
#define mmDIG0_DIG_BE_EN_CNTL_BASE_IDX                                                                 2
#define mmDIG0_TMDS_CNTL                                                                               0x20d7
#define mmDIG0_TMDS_CNTL_BASE_IDX                                                                      2
#define mmDIG0_TMDS_CTL_BITS                                                                           0x20de
#define mmDIG0_TMDS_CTL_BITS_BASE_IDX                                                                  2
#define mmDIG0_TMDS_DCBALANCER_CONTROL                                                                 0x20df
#define mmDIG0_TMDS_DCBALANCER_CONTROL_BASE_IDX                                                        2
#define mmDIG0_DIG_LANE_ENABLE                                                                         0x20e5
#define mmDIG0_DIG_LANE_ENABLE_BASE_IDX                                                                2

// addressBlock: dce_dc_dio_dp0_dispdec
// base address: 0x0
#define mmDP0_DP_LINK_CNTL                                                                             0x2108
#define mmDP0_DP_LINK_CNTL_BASE_IDX                                                                    2
#define mmDP0_DP_PIXEL_FORMAT                                                                          0x2109
#define mmDP0_DP_PIXEL_FORMAT_BASE_IDX                                                                 2
#define mmDP0_DP_MSA_COLORIMETRY                                                                       0x210a
#define mmDP0_DP_MSA_COLORIMETRY_BASE_IDX                                                              2
#define mmDP0_DP_CONFIG                                                                                0x210b
#define mmDP0_DP_CONFIG_BASE_IDX                                                                       2
#define mmDP0_DP_VID_STREAM_CNTL                                                                       0x210c
#define mmDP0_DP_VID_STREAM_CNTL_BASE_IDX                                                              2
#define mmDP0_DP_STEER_FIFO                                                                            0x210d
#define mmDP0_DP_STEER_FIFO_BASE_IDX                                                                   2
#define mmDP0_DP_MSA_MISC                                                                              0x210e
#define mmDP0_DP_MSA_MISC_BASE_IDX                                                                     2
#define mmDP0_DP_DPHY_INTERNAL_CTRL                                                                    0x210f
#define mmDP0_DP_DPHY_INTERNAL_CTRL_BASE_IDX                                                           2
#define mmDP0_DP_VID_TIMING                                                                            0x2110
#define mmDP0_DP_VID_TIMING_BASE_IDX                                                                   2
#define mmDP0_DP_VID_N                                                                                 0x2111
#define mmDP0_DP_VID_N_BASE_IDX                                                                        2
#define mmDP0_DP_VID_M                                                                                 0x2112
#define mmDP0_DP_VID_M_BASE_IDX                                                                        2
#define mmDP0_DP_LINK_FRAMING_CNTL                                                                     0x2113
#define mmDP0_DP_LINK_FRAMING_CNTL_BASE_IDX                                                            2
#define mmDP0_DP_DPHY_CNTL                                                                             0x2117
#define mmDP0_DP_DPHY_CNTL_BASE_IDX                                                                    2
#define mmDP0_DP_DPHY_TRAINING_PATTERN_SEL                                                             0x2118
#define mmDP0_DP_DPHY_TRAINING_PATTERN_SEL_BASE_IDX                                                    2
#define mmDP0_DP_DPHY_SYM0                                                                             0x2119
#define mmDP0_DP_DPHY_SYM0_BASE_IDX                                                                    2
#define mmDP0_DP_DPHY_SYM1                                                                             0x211a
#define mmDP0_DP_DPHY_SYM1_BASE_IDX                                                                    2
#define mmDP0_DP_DPHY_SYM2                                                                             0x211b
#define mmDP0_DP_DPHY_SYM2_BASE_IDX                                                                    2
#define mmDP0_DP_DPHY_PRBS_CNTL                                                                        0x211d
#define mmDP0_DP_DPHY_PRBS_CNTL_BASE_IDX                                                               2
#define mmDP0_DP_DPHY_SCRAM_CNTL                                                                       0x211e
#define mmDP0_DP_DPHY_SCRAM_CNTL_BASE_IDX                                                              2
#define mmDP0_DP_DPHY_FAST_TRAINING                                                                    0x2124
#define mmDP0_DP_DPHY_FAST_TRAINING_BASE_IDX                                                           2
#define mmDP0_DP_SEC_CNTL                                                                              0x212b
#define mmDP0_DP_SEC_CNTL_BASE_IDX                                                                     2
#define mmDP0_DP_SEC_CNTL1                                                                             0x212c
#define mmDP0_DP_SEC_CNTL1_BASE_IDX                                                                    2
#define mmDP0_DP_SEC_FRAMING4                                                                          0x2130
#define mmDP0_DP_SEC_FRAMING4_BASE_IDX                                                                 2
#define mmDP0_DP_SEC_AUD_N                                                                             0x2131
#define mmDP0_DP_SEC_AUD_N_BASE_IDX                                                                    2
#define mmDP0_DP_SEC_AUD_N_READBACK                                                                    0x2132
#define mmDP0_DP_SEC_AUD_N_READBACK_BASE_IDX                                                           2
#define mmDP0_DP_SEC_AUD_M                                                                             0x2133
#define mmDP0_DP_SEC_AUD_M_READBACK                                                                    0x2134
#define mmDP0_DP_SEC_AUD_M_READBACK_BASE_IDX                                                           2
#define mmDP0_DP_SEC_TIMESTAMP                                                                         0x2135
#define mmDP0_DP_SEC_TIMESTAMP_BASE_IDX                                                                2
#define mmDP0_DP_MSE_RATE_CNTL                                                                         0x2137
#define mmDP0_DP_MSE_RATE_CNTL_BASE_IDX                                                                2
#define mmDP0_DP_MSE_RATE_UPDATE                                                                       0x2139
#define mmDP0_DP_MSE_RATE_UPDATE_BASE_IDX                                                              2
#define mmDP0_DP_MSE_SAT0                                                                              0x213a
#define mmDP0_DP_MSE_SAT0_BASE_IDX                                                                     2
#define mmDP0_DP_MSE_SAT1                                                                              0x213b
#define mmDP0_DP_MSE_SAT1_BASE_IDX                                                                     2
#define mmDP0_DP_MSE_SAT2                                                                              0x213c
#define mmDP0_DP_MSE_SAT2_BASE_IDX                                                                     2
#define mmDP0_DP_MSE_SAT_UPDATE                                                                        0x213d
#define mmDP0_DP_MSE_SAT_UPDATE_BASE_IDX                                                               2
#define mmDP0_DP_DPHY_BS_SR_SWAP_CNTL                                                                  0x2144
#define mmDP0_DP_DPHY_BS_SR_SWAP_CNTL_BASE_IDX                                                         2
#define mmDP0_DP_DPHY_HBR2_PATTERN_CONTROL                                                             0x2145
#define mmDP0_DP_DPHY_HBR2_PATTERN_CONTROL_BASE_IDX                                                    2
#define mmDP0_DP_MSA_TIMING_PARAM1                                                                     0x214c
#define mmDP0_DP_MSA_TIMING_PARAM1_BASE_IDX                                                            2
#define mmDP0_DP_MSA_TIMING_PARAM2                                                                     0x214d
#define mmDP0_DP_MSA_TIMING_PARAM2_BASE_IDX                                                            2
#define mmDP0_DP_MSA_TIMING_PARAM3                                                                     0x214e
#define mmDP0_DP_MSA_TIMING_PARAM3_BASE_IDX                                                            2
#define mmDP0_DP_MSA_TIMING_PARAM4                                                                     0x214f
#define mmDP0_DP_MSA_TIMING_PARAM4_BASE_IDX                                                            2
#define mmDP0_DP_DSC_CNTL                                                                              0x2152
#define mmDP0_DP_DSC_CNTL_BASE_IDX                                                                     2
#define mmDP0_DP_SEC_CNTL2                                                                             0x2153
#define mmDP0_DP_SEC_CNTL2_BASE_IDX                                                                    2
#define mmDP0_DP_SEC_CNTL5                                                                             0x2156
#define mmDP0_DP_SEC_CNTL5_BASE_IDX                                                                    2
#define mmDP0_DP_SEC_CNTL6                                                                             0x2157
#define mmDP0_DP_SEC_CNTL6_BASE_IDX                                                                    2
#define mmDP0_DP_DB_CNTL                                                                               0x2159
#define mmDP0_DP_DB_CNTL_BASE_IDX                                                                      2
#define mmDP0_DP_MSA_VBID_MISC                                                                         0x215a
#define mmDP0_DP_MSA_VBID_MISC_BASE_IDX                                                                2
#define mmDP0_DP_SEC_METADATA_TRANSMISSION                                                             0x215b
#define mmDP0_DP_SEC_METADATA_TRANSMISSION_BASE_IDX                                                    2
#define mmDP0_DP_DSC_BYTES_PER_PIXEL                                                                   0x215c
#define mmDP0_DP_DSC_BYTES_PER_PIXEL_BASE_IDX                                                          2
#define mmDP0_DP_GSP11_CNTL                                                                            0x2161
#define mmDP0_DP_GSP11_CNTL_BASE_IDX                                                                   2


// addressBlock: dce_dc_dio_dig1_vpg_vpg_dispdec
// base address: 0x158a0
#define mmVPG1_VPG_GENERIC_PACKET_ACCESS_CTRL                                                          0x2168
#define mmVPG1_VPG_GENERIC_PACKET_ACCESS_CTRL_BASE_IDX                                                 2
#define mmVPG1_VPG_GENERIC_PACKET_DATA                                                                 0x2169
#define mmVPG1_VPG_GENERIC_PACKET_DATA_BASE_IDX                                                        2
#define mmVPG1_VPG_GSP_FRAME_UPDATE_CTRL                                                               0x216a
#define mmVPG1_VPG_GSP_FRAME_UPDATE_CTRL_BASE_IDX                                                      2
#define mmVPG1_VPG_GSP_IMMEDIATE_UPDATE_CTRL                                                           0x216b
#define mmVPG1_VPG_GSP_IMMEDIATE_UPDATE_CTRL_BASE_IDX                                                  2
#define mmVPG1_VPG_GENERIC_STATUS                                                                      0x216c
#define mmVPG1_VPG_GENERIC_STATUS_BASE_IDX                                                             2


// addressBlock: dce_dc_dio_dig1_afmt_afmt_dispdec
// base address: 0x158cc
#define mmAFMT1_AFMT_VBI_PACKET_CONTROL                                                                0x2174
#define mmAFMT1_AFMT_VBI_PACKET_CONTROL_BASE_IDX                                                       2
#define mmAFMT1_AFMT_AUDIO_PACKET_CONTROL2                                                             0x2175
#define mmAFMT1_AFMT_AUDIO_PACKET_CONTROL2_BASE_IDX                                                    2
#define mmAFMT1_AFMT_60958_0                                                                           0x2178
#define mmAFMT1_AFMT_60958_0_BASE_IDX                                                                  2
#define mmAFMT1_AFMT_60958_1                                                                           0x2179
#define mmAFMT1_AFMT_60958_1_BASE_IDX                                                                  2
#define mmAFMT1_AFMT_60958_2                                                                           0x217f
#define mmAFMT1_AFMT_60958_2_BASE_IDX                                                                  2
#define mmAFMT1_AFMT_AUDIO_PACKET_CONTROL                                                              0x2182
#define mmAFMT1_AFMT_AUDIO_PACKET_CONTROL_BASE_IDX                                                     2
#define mmAFMT1_AFMT_INFOFRAME_CONTROL0                                                                0x2183
#define mmAFMT1_AFMT_INFOFRAME_CONTROL0_BASE_IDX                                                       2
#define mmAFMT1_AFMT_AUDIO_SRC_CONTROL                                                                 0x2185
#define mmAFMT1_AFMT_AUDIO_SRC_CONTROL_BASE_IDX                                                        2
#define mmAFMT1_AFMT_MEM_PWR                                                                           0x2187
#define mmAFMT1_AFMT_MEM_PWR_BASE_IDX                                                                  2


// addressBlock: dce_dc_dio_dig1_dme_dme_dispdec
// base address: 0x15924
#define mmDME1_DME_CONTROL                                                                             0x2189
#define mmDME1_DME_CONTROL_BASE_IDX                                                                    2


// addressBlock: dce_dc_dio_dig1_dispdec
// base address: 0x400
#define mmDIG1_DIG_FE_CNTL                                                                             0x218b
#define mmDIG1_DIG_FE_CNTL_BASE_IDX                                                                    2
#define mmDIG1_DIG_CLOCK_PATTERN                                                                       0x218e
#define mmDIG1_DIG_CLOCK_PATTERN_BASE_IDX                                                              2
#define mmDIG1_DIG_FIFO_STATUS                                                                         0x2191
#define mmDIG1_DIG_FIFO_STATUS_BASE_IDX                                                                2
#define mmDIG1_HDMI_METADATA_PACKET_CONTROL                                                            0x2192
#define mmDIG1_HDMI_METADATA_PACKET_CONTROL_BASE_IDX                                                   2
#define mmDIG1_HDMI_CONTROL                                                                            0x2193
#define mmDIG1_HDMI_CONTROL_BASE_IDX                                                                   2
#define mmDIG1_HDMI_AUDIO_PACKET_CONTROL                                                               0x2195
#define mmDIG1_HDMI_AUDIO_PACKET_CONTROL_BASE_IDX                                                      2
#define mmDIG1_HDMI_ACR_PACKET_CONTROL                                                                 0x2196
#define mmDIG1_HDMI_ACR_PACKET_CONTROL_BASE_IDX                                                        2
#define mmDIG1_HDMI_VBI_PACKET_CONTROL                                                                 0x2197
#define mmDIG1_HDMI_VBI_PACKET_CONTROL_BASE_IDX                                                        2
#define mmDIG1_HDMI_INFOFRAME_CONTROL0                                                                 0x2198
#define mmDIG1_HDMI_INFOFRAME_CONTROL0_BASE_IDX                                                        2
#define mmDIG1_HDMI_INFOFRAME_CONTROL1                                                                 0x2199
#define mmDIG1_HDMI_INFOFRAME_CONTROL1_BASE_IDX                                                        2
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL0                                                            0x219a
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL0_BASE_IDX                                                   2
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL6                                                            0x219b
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL6_BASE_IDX                                                   2
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL5                                                            0x219c
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL5_BASE_IDX                                                   2
#define mmDIG1_HDMI_GC                                                                                 0x219d
#define mmDIG1_HDMI_GC_BASE_IDX                                                                        2
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL1                                                            0x219e
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL1_BASE_IDX                                                   2
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL2                                                            0x219f
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL2_BASE_IDX                                                   2
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL3                                                            0x21a0
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL3_BASE_IDX                                                   2
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL4                                                            0x21a1
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL4_BASE_IDX                                                   2
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL7                                                            0x21a2
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL7_BASE_IDX                                                   2
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL8                                                            0x21a3
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL8_BASE_IDX                                                   2
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL9                                                            0x21a4
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL9_BASE_IDX                                                   2
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL10                                                           0x21a5
#define mmDIG1_HDMI_GENERIC_PACKET_CONTROL10_BASE_IDX                                                  2
#define mmDIG1_HDMI_DB_CONTROL                                                                         0x21a6
#define mmDIG1_HDMI_DB_CONTROL_BASE_IDX                                                                2
#define mmDIG1_HDMI_ACR_32_0                                                                           0x21a7
#define mmDIG1_HDMI_ACR_32_0_BASE_IDX                                                                  2
#define mmDIG1_HDMI_ACR_32_1                                                                           0x21a8
#define mmDIG1_HDMI_ACR_32_1_BASE_IDX                                                                  2
#define mmDIG1_HDMI_ACR_44_0                                                                           0x21a9
#define mmDIG1_HDMI_ACR_44_0_BASE_IDX                                                                  2
#define mmDIG1_HDMI_ACR_44_1                                                                           0x21aa
#define mmDIG1_HDMI_ACR_44_1_BASE_IDX                                                                  2
#define mmDIG1_HDMI_ACR_48_0                                                                           0x21ab
#define mmDIG1_HDMI_ACR_48_0_BASE_IDX                                                                  2
#define mmDIG1_HDMI_ACR_48_1                                                                           0x21ac
#define mmDIG1_HDMI_ACR_48_1_BASE_IDX                                                                  2
#define mmDIG1_AFMT_CNTL                                                                               0x21af
#define mmDIG1_AFMT_CNTL_BASE_IDX                                                                      2
#define mmDIG1_DIG_BE_CNTL                                                                             0x21b0
#define mmDIG1_DIG_BE_CNTL_BASE_IDX                                                                    2
#define mmDIG1_DIG_BE_EN_CNTL                                                                          0x21b1
#define mmDIG1_DIG_BE_EN_CNTL_BASE_IDX                                                                 2
#define mmDIG1_TMDS_CNTL                                                                               0x21d7
#define mmDIG1_TMDS_CNTL_BASE_IDX                                                                      2
#define mmDIG1_TMDS_CTL_BITS                                                                           0x21de
#define mmDIG1_TMDS_CTL_BITS_BASE_IDX                                                                  2
#define mmDIG1_TMDS_DCBALANCER_CONTROL                                                                 0x21df
#define mmDIG1_TMDS_DCBALANCER_CONTROL_BASE_IDX                                                        2
#define mmDIG1_DIG_LANE_ENABLE                                                                         0x21e5
#define mmDIG1_DIG_LANE_ENABLE_BASE_IDX                                                                2

// addressBlock: dce_dc_dio_dp1_dispdec
// base address: 0x400
#define mmDP1_DP_LINK_CNTL                                                                             0x2208
#define mmDP1_DP_LINK_CNTL_BASE_IDX                                                                    2
#define mmDP1_DP_PIXEL_FORMAT                                                                          0x2209
#define mmDP1_DP_PIXEL_FORMAT_BASE_IDX                                                                 2
#define mmDP1_DP_MSA_COLORIMETRY                                                                       0x220a
#define mmDP1_DP_MSA_COLORIMETRY_BASE_IDX                                                              2
#define mmDP1_DP_CONFIG                                                                                0x220b
#define mmDP1_DP_CONFIG_BASE_IDX                                                                       2
#define mmDP1_DP_VID_STREAM_CNTL                                                                       0x220c
#define mmDP1_DP_VID_STREAM_CNTL_BASE_IDX                                                              2
#define mmDP1_DP_STEER_FIFO                                                                            0x220d
#define mmDP1_DP_STEER_FIFO_BASE_IDX                                                                   2
#define mmDP1_DP_MSA_MISC                                                                              0x220e
#define mmDP1_DP_MSA_MISC_BASE_IDX                                                                     2
#define mmDP1_DP_DPHY_INTERNAL_CTRL                                                                    0x220f
#define mmDP1_DP_DPHY_INTERNAL_CTRL_BASE_IDX                                                           2
#define mmDP1_DP_VID_TIMING                                                                            0x2210
#define mmDP1_DP_VID_TIMING_BASE_IDX                                                                   2
#define mmDP1_DP_VID_N                                                                                 0x2211
#define mmDP1_DP_VID_N_BASE_IDX                                                                        2
#define mmDP1_DP_VID_M                                                                                 0x2212
#define mmDP1_DP_VID_M_BASE_IDX                                                                        2
#define mmDP1_DP_LINK_FRAMING_CNTL                                                                     0x2213
#define mmDP1_DP_LINK_FRAMING_CNTL_BASE_IDX                                                            2
#define mmDP1_DP_DPHY_CNTL                                                                             0x2217
#define mmDP1_DP_DPHY_CNTL_BASE_IDX                                                                    2
#define mmDP1_DP_DPHY_TRAINING_PATTERN_SEL                                                             0x2218
#define mmDP1_DP_DPHY_TRAINING_PATTERN_SEL_BASE_IDX                                                    2
#define mmDP1_DP_DPHY_SYM0                                                                             0x2219
#define mmDP1_DP_DPHY_SYM0_BASE_IDX                                                                    2
#define mmDP1_DP_DPHY_SYM1                                                                             0x221a
#define mmDP1_DP_DPHY_SYM1_BASE_IDX                                                                    2
#define mmDP1_DP_DPHY_SYM2                                                                             0x221b
#define mmDP1_DP_DPHY_SYM2_BASE_IDX                                                                    2
#define mmDP1_DP_DPHY_PRBS_CNTL                                                                        0x221d
#define mmDP1_DP_DPHY_PRBS_CNTL_BASE_IDX                                                               2
#define mmDP1_DP_DPHY_SCRAM_CNTL                                                                       0x221e
#define mmDP1_DP_DPHY_SCRAM_CNTL_BASE_IDX                                                              2
#define mmDP1_DP_DPHY_FAST_TRAINING                                                                    0x2224
#define mmDP1_DP_DPHY_FAST_TRAINING_BASE_IDX                                                           2
#define mmDP1_DP_SEC_CNTL                                                                              0x222b
#define mmDP1_DP_SEC_CNTL_BASE_IDX                                                                     2
#define mmDP1_DP_SEC_CNTL1                                                                             0x222c
#define mmDP1_DP_SEC_CNTL1_BASE_IDX                                                                    2
#define mmDP1_DP_SEC_FRAMING4                                                                          0x2230
#define mmDP1_DP_SEC_FRAMING4_BASE_IDX                                                                 2
#define mmDP1_DP_SEC_AUD_N                                                                             0x2231
#define mmDP1_DP_SEC_AUD_N_BASE_IDX                                                                    2
#define mmDP1_DP_SEC_AUD_N_READBACK                                                                    0x2232
#define mmDP1_DP_SEC_AUD_N_READBACK_BASE_IDX                                                           2
#define mmDP1_DP_SEC_AUD_M                                                                             0x2233
#define mmDP1_DP_SEC_AUD_M_READBACK                                                                    0x2234
#define mmDP1_DP_SEC_AUD_M_READBACK_BASE_IDX                                                           2
#define mmDP1_DP_SEC_TIMESTAMP                                                                         0x2235
#define mmDP1_DP_SEC_TIMESTAMP_BASE_IDX                                                                2
#define mmDP1_DP_MSE_RATE_CNTL                                                                         0x2237
#define mmDP1_DP_MSE_RATE_CNTL_BASE_IDX                                                                2
#define mmDP1_DP_MSE_RATE_UPDATE                                                                       0x2239
#define mmDP1_DP_MSE_RATE_UPDATE_BASE_IDX                                                              2
#define mmDP1_DP_MSE_SAT0                                                                              0x223a
#define mmDP1_DP_MSE_SAT0_BASE_IDX                                                                     2
#define mmDP1_DP_MSE_SAT1                                                                              0x223b
#define mmDP1_DP_MSE_SAT1_BASE_IDX                                                                     2
#define mmDP1_DP_MSE_SAT2                                                                              0x223c
#define mmDP1_DP_MSE_SAT2_BASE_IDX                                                                     2
#define mmDP1_DP_MSE_SAT_UPDATE                                                                        0x223d
#define mmDP1_DP_MSE_SAT_UPDATE_BASE_IDX                                                               2
#define mmDP1_DP_DPHY_BS_SR_SWAP_CNTL                                                                  0x2244
#define mmDP1_DP_DPHY_BS_SR_SWAP_CNTL_BASE_IDX                                                         2
#define mmDP1_DP_DPHY_HBR2_PATTERN_CONTROL                                                             0x2245
#define mmDP1_DP_DPHY_HBR2_PATTERN_CONTROL_BASE_IDX                                                    2
#define mmDP1_DP_MSA_TIMING_PARAM1                                                                     0x224c
#define mmDP1_DP_MSA_TIMING_PARAM1_BASE_IDX                                                            2
#define mmDP1_DP_MSA_TIMING_PARAM2                                                                     0x224d
#define mmDP1_DP_MSA_TIMING_PARAM2_BASE_IDX                                                            2
#define mmDP1_DP_MSA_TIMING_PARAM3                                                                     0x224e
#define mmDP1_DP_MSA_TIMING_PARAM3_BASE_IDX                                                            2
#define mmDP1_DP_MSA_TIMING_PARAM4                                                                     0x224f
#define mmDP1_DP_MSA_TIMING_PARAM4_BASE_IDX                                                            2
#define mmDP1_DP_DSC_CNTL                                                                              0x2252
#define mmDP1_DP_DSC_CNTL_BASE_IDX                                                                     2
#define mmDP1_DP_SEC_CNTL2                                                                             0x2253
#define mmDP1_DP_SEC_CNTL2_BASE_IDX                                                                    2
#define mmDP1_DP_SEC_CNTL5                                                                             0x2256
#define mmDP1_DP_SEC_CNTL5_BASE_IDX                                                                    2
#define mmDP1_DP_SEC_CNTL6                                                                             0x2257
#define mmDP1_DP_SEC_CNTL6_BASE_IDX                                                                    2
#define mmDP1_DP_DB_CNTL                                                                               0x2259
#define mmDP1_DP_DB_CNTL_BASE_IDX                                                                      2
#define mmDP1_DP_MSA_VBID_MISC                                                                         0x225a
#define mmDP1_DP_MSA_VBID_MISC_BASE_IDX                                                                2
#define mmDP1_DP_SEC_METADATA_TRANSMISSION                                                             0x225b
#define mmDP1_DP_SEC_METADATA_TRANSMISSION_BASE_IDX                                                    2
#define mmDP1_DP_DSC_BYTES_PER_PIXEL                                                                   0x225c
#define mmDP1_DP_DSC_BYTES_PER_PIXEL_BASE_IDX                                                          2
#define mmDP1_DP_GSP11_CNTL                                                                            0x2261
#define mmDP1_DP_GSP11_CNTL_BASE_IDX                                                                   2


// addressBlock: dce_dc_dcio_dcio_dispdec
// base address: 0x0
#define mmDC_GENERICA                                                                                  0x2868
#define mmDC_GENERICA_BASE_IDX                                                                         2
#define mmDC_GENERICB                                                                                  0x2869
#define mmDC_GENERICB_BASE_IDX                                                                         2
#define mmUNIPHYA_CHANNEL_XBAR_CNTL                                                                    0x286e
#define mmUNIPHYA_CHANNEL_XBAR_CNTL_BASE_IDX                                                           2
#define mmUNIPHYB_CHANNEL_XBAR_CNTL                                                                    0x2870
#define mmUNIPHYB_CHANNEL_XBAR_CNTL_BASE_IDX                                                           2
#define mmDC_PINSTRAPS                                                                                 0x2880
#define mmDC_PINSTRAPS_BASE_IDX                                                                        2
#define mmLVTMA_PWRSEQ_CNTL                                                                            0x2883
#define mmLVTMA_PWRSEQ_CNTL_BASE_IDX                                                                   2
#define mmLVTMA_PWRSEQ_STATE                                                                           0x2884
#define mmLVTMA_PWRSEQ_STATE_BASE_IDX                                                                  2
#define mmLVTMA_PWRSEQ_REF_DIV                                                                         0x2885
#define mmLVTMA_PWRSEQ_REF_DIV_BASE_IDX                                                                2
#define mmBL_PWM_CNTL                                                                                  0x2888
#define mmBL_PWM_CNTL_BASE_IDX                                                                         2
#define mmBL_PWM_CNTL2                                                                                 0x2889
#define mmBL_PWM_CNTL2_BASE_IDX                                                                        2
#define mmBL_PWM_PERIOD_CNTL                                                                           0x288a
#define mmBL_PWM_PERIOD_CNTL_BASE_IDX                                                                  2
#define mmBL_PWM_GRP1_REG_LOCK                                                                         0x288b
#define mmBL_PWM_GRP1_REG_LOCK_BASE_IDX                                                                2
#define mmDCIO_SOFT_RESET                                                                              0x289e
#define mmDCIO_SOFT_RESET_BASE_IDX                                                                     2


// addressBlock: dce_dc_dcio_dcio_chip_dispdec
// base address: 0x0
#define mmDC_GPIO_GENERIC_MASK                                                                         0x28c8
#define mmDC_GPIO_GENERIC_MASK_BASE_IDX                                                                2
#define mmDC_GPIO_GENERIC_A                                                                            0x28c9
#define mmDC_GPIO_GENERIC_A_BASE_IDX                                                                   2
#define mmDC_GPIO_GENERIC_EN                                                                           0x28ca
#define mmDC_GPIO_GENERIC_EN_BASE_IDX                                                                  2
#define mmDC_GPIO_GENERIC_Y                                                                            0x28cb
#define mmDC_GPIO_GENERIC_Y_BASE_IDX                                                                   2
#define mmDC_GPIO_DDC1_MASK                                                                            0x28d0
#define mmDC_GPIO_DDC1_MASK_BASE_IDX                                                                   2
#define mmDC_GPIO_DDC1_A                                                                               0x28d1
#define mmDC_GPIO_DDC1_A_BASE_IDX                                                                      2
#define mmDC_GPIO_DDC1_EN                                                                              0x28d2
#define mmDC_GPIO_DDC1_EN_BASE_IDX                                                                     2
#define mmDC_GPIO_DDC1_Y                                                                               0x28d3
#define mmDC_GPIO_DDC1_Y_BASE_IDX                                                                      2
#define mmDC_GPIO_DDC2_MASK                                                                            0x28d4
#define mmDC_GPIO_DDC2_MASK_BASE_IDX                                                                   2
#define mmDC_GPIO_DDC2_A                                                                               0x28d5
#define mmDC_GPIO_DDC2_A_BASE_IDX                                                                      2
#define mmDC_GPIO_DDC2_EN                                                                              0x28d6
#define mmDC_GPIO_DDC2_EN_BASE_IDX                                                                     2
#define mmDC_GPIO_DDC2_Y                                                                               0x28d7
#define mmDC_GPIO_DDC2_Y_BASE_IDX                                                                      2
#define mmDC_GPIO_DDCVGA_MASK                                                                          0x28e8
#define mmDC_GPIO_DDCVGA_MASK_BASE_IDX                                                                 2
#define mmDC_GPIO_DDCVGA_A                                                                             0x28e9
#define mmDC_GPIO_DDCVGA_A_BASE_IDX                                                                    2
#define mmDC_GPIO_DDCVGA_EN                                                                            0x28ea
#define mmDC_GPIO_DDCVGA_EN_BASE_IDX                                                                   2
#define mmDC_GPIO_DDCVGA_Y                                                                             0x28eb
#define mmDC_GPIO_DDCVGA_Y_BASE_IDX                                                                    2
#define mmDC_GPIO_GENLK_MASK                                                                           0x28f0
#define mmDC_GPIO_GENLK_A                                                                              0x28f1
#define mmDC_GPIO_GENLK_A_BASE_IDX                                                                     2
#define mmDC_GPIO_HPD_MASK                                                                             0x28f4
#define mmDC_GPIO_HPD_MASK_BASE_IDX                                                                    2
#define mmDC_GPIO_HPD_A                                                                                0x28f5
#define mmDC_GPIO_HPD_A_BASE_IDX                                                                       2
#define mmDC_GPIO_HPD_EN                                                                               0x28f6
#define mmDC_GPIO_HPD_EN_BASE_IDX                                                                      2
#define mmDC_GPIO_HPD_Y                                                                                0x28f7
#define mmDC_GPIO_HPD_Y_BASE_IDX                                                                       2
#define mmDC_GPIO_PWRSEQ_A                                                                             0x28f9
#define mmDC_GPIO_PWRSEQ_A_BASE_IDX                                                                    2
#define mmDC_GPIO_PAD_STRENGTH_1                                                                       0x28fc
#define mmDC_GPIO_PAD_STRENGTH_1_BASE_IDX                                                              2
#define mmDC_GPIO_PAD_STRENGTH_2                                                                       0x28fd
#define mmDC_GPIO_PAD_STRENGTH_2_BASE_IDX                                                              2
#define mmPHY_AUX_CNTL                                                                                 0x28ff
#define mmPHY_AUX_CNTL_BASE_IDX                                                                        2
#define mmDC_GPIO_AUX_CTRL_5                                                                           0x291d
#define mmDC_GPIO_AUX_CTRL_5_BASE_IDX                                                                  2



// addressBlock: dce_dc_dsc0_dispdec_dsc_top_dispdec
// base address: 0x0
#define mmDSC_TOP0_DSC_TOP_CONTROL                                                                     0x3000
#define mmDSC_TOP0_DSC_TOP_CONTROL_BASE_IDX                                                            2
#define mmDSC_TOP0_DSC_DEBUG_CONTROL                                                                   0x3001
#define mmDSC_TOP0_DSC_DEBUG_CONTROL_BASE_IDX                                                          2


// addressBlock: dce_dc_dsc0_dispdec_dsccif_dispdec
// base address: 0x0
#define mmDSCCIF0_DSCCIF_CONFIG0                                                                       0x3005
#define mmDSCCIF0_DSCCIF_CONFIG0_BASE_IDX                                                              2
#define mmDSCCIF0_DSCCIF_CONFIG1                                                                       0x3006
#define mmDSCCIF0_DSCCIF_CONFIG1_BASE_IDX                                                              2


// addressBlock: dce_dc_dsc0_dispdec_dscc_dispdec
// base address: 0x0
#define mmDSCC0_DSCC_CONFIG0                                                                           0x300a
#define mmDSCC0_DSCC_CONFIG0_BASE_IDX                                                                  2
#define mmDSCC0_DSCC_CONFIG1                                                                           0x300b
#define mmDSCC0_DSCC_CONFIG1_BASE_IDX                                                                  2
#define mmDSCC0_DSCC_STATUS                                                                            0x300c
#define mmDSCC0_DSCC_STATUS_BASE_IDX                                                                   2
#define mmDSCC0_DSCC_INTERRUPT_CONTROL_STATUS                                                          0x300d
#define mmDSCC0_DSCC_INTERRUPT_CONTROL_STATUS_BASE_IDX                                                 2
#define mmDSCC0_DSCC_PPS_CONFIG0                                                                       0x300e
#define mmDSCC0_DSCC_PPS_CONFIG0_BASE_IDX                                                              2
#define mmDSCC0_DSCC_PPS_CONFIG1                                                                       0x300f
#define mmDSCC0_DSCC_PPS_CONFIG1_BASE_IDX                                                              2
#define mmDSCC0_DSCC_PPS_CONFIG2                                                                       0x3010
#define mmDSCC0_DSCC_PPS_CONFIG2_BASE_IDX                                                              2
#define mmDSCC0_DSCC_PPS_CONFIG3                                                                       0x3011
#define mmDSCC0_DSCC_PPS_CONFIG3_BASE_IDX                                                              2
#define mmDSCC0_DSCC_PPS_CONFIG4                                                                       0x3012
#define mmDSCC0_DSCC_PPS_CONFIG4_BASE_IDX                                                              2
#define mmDSCC0_DSCC_PPS_CONFIG5                                                                       0x3013
#define mmDSCC0_DSCC_PPS_CONFIG5_BASE_IDX                                                              2
#define mmDSCC0_DSCC_PPS_CONFIG6                                                                       0x3014
#define mmDSCC0_DSCC_PPS_CONFIG6_BASE_IDX                                                              2
#define mmDSCC0_DSCC_PPS_CONFIG7                                                                       0x3015
#define mmDSCC0_DSCC_PPS_CONFIG7_BASE_IDX                                                              2
#define mmDSCC0_DSCC_PPS_CONFIG8                                                                       0x3016
#define mmDSCC0_DSCC_PPS_CONFIG8_BASE_IDX                                                              2
#define mmDSCC0_DSCC_PPS_CONFIG9                                                                       0x3017
#define mmDSCC0_DSCC_PPS_CONFIG9_BASE_IDX                                                              2
#define mmDSCC0_DSCC_PPS_CONFIG10                                                                      0x3018
#define mmDSCC0_DSCC_PPS_CONFIG10_BASE_IDX                                                             2
#define mmDSCC0_DSCC_PPS_CONFIG11                                                                      0x3019
#define mmDSCC0_DSCC_PPS_CONFIG11_BASE_IDX                                                             2
#define mmDSCC0_DSCC_PPS_CONFIG12                                                                      0x301a
#define mmDSCC0_DSCC_PPS_CONFIG12_BASE_IDX                                                             2
#define mmDSCC0_DSCC_PPS_CONFIG13                                                                      0x301b
#define mmDSCC0_DSCC_PPS_CONFIG13_BASE_IDX                                                             2
#define mmDSCC0_DSCC_PPS_CONFIG14                                                                      0x301c
#define mmDSCC0_DSCC_PPS_CONFIG14_BASE_IDX                                                             2
#define mmDSCC0_DSCC_PPS_CONFIG15                                                                      0x301d
#define mmDSCC0_DSCC_PPS_CONFIG15_BASE_IDX                                                             2
#define mmDSCC0_DSCC_PPS_CONFIG16                                                                      0x301e
#define mmDSCC0_DSCC_PPS_CONFIG16_BASE_IDX                                                             2
#define mmDSCC0_DSCC_PPS_CONFIG17                                                                      0x301f
#define mmDSCC0_DSCC_PPS_CONFIG17_BASE_IDX                                                             2
#define mmDSCC0_DSCC_PPS_CONFIG18                                                                      0x3020
#define mmDSCC0_DSCC_PPS_CONFIG18_BASE_IDX                                                             2
#define mmDSCC0_DSCC_PPS_CONFIG19                                                                      0x3021
#define mmDSCC0_DSCC_PPS_CONFIG19_BASE_IDX                                                             2
#define mmDSCC0_DSCC_PPS_CONFIG20                                                                      0x3022
#define mmDSCC0_DSCC_PPS_CONFIG20_BASE_IDX                                                             2
#define mmDSCC0_DSCC_PPS_CONFIG21                                                                      0x3023
#define mmDSCC0_DSCC_PPS_CONFIG21_BASE_IDX                                                             2
#define mmDSCC0_DSCC_PPS_CONFIG22                                                                      0x3024
#define mmDSCC0_DSCC_PPS_CONFIG22_BASE_IDX                                                             2
#define mmDSCC0_DSCC_MEM_POWER_CONTROL                                                                 0x3025
#define mmDSCC0_DSCC_MEM_POWER_CONTROL_BASE_IDX                                                        2
#define mmDSCC0_DSCC_R_Y_SQUARED_ERROR_LOWER                                                           0x3026
#define mmDSCC0_DSCC_R_Y_SQUARED_ERROR_LOWER_BASE_IDX                                                  2
#define mmDSCC0_DSCC_R_Y_SQUARED_ERROR_UPPER                                                           0x3027
#define mmDSCC0_DSCC_R_Y_SQUARED_ERROR_UPPER_BASE_IDX                                                  2
#define mmDSCC0_DSCC_G_CB_SQUARED_ERROR_LOWER                                                          0x3028
#define mmDSCC0_DSCC_G_CB_SQUARED_ERROR_LOWER_BASE_IDX                                                 2
#define mmDSCC0_DSCC_G_CB_SQUARED_ERROR_UPPER                                                          0x3029
#define mmDSCC0_DSCC_G_CB_SQUARED_ERROR_UPPER_BASE_IDX                                                 2
#define mmDSCC0_DSCC_B_CR_SQUARED_ERROR_LOWER                                                          0x302a
#define mmDSCC0_DSCC_B_CR_SQUARED_ERROR_LOWER_BASE_IDX                                                 2
#define mmDSCC0_DSCC_B_CR_SQUARED_ERROR_UPPER                                                          0x302b
#define mmDSCC0_DSCC_B_CR_SQUARED_ERROR_UPPER_BASE_IDX                                                 2
#define mmDSCC0_DSCC_MAX_ABS_ERROR0                                                                    0x302c
#define mmDSCC0_DSCC_MAX_ABS_ERROR0_BASE_IDX                                                           2
#define mmDSCC0_DSCC_MAX_ABS_ERROR1                                                                    0x302d
#define mmDSCC0_DSCC_MAX_ABS_ERROR1_BASE_IDX                                                           2
#define mmDSCC0_DSCC_RATE_BUFFER0_MAX_FULLNESS_LEVEL                                                   0x302e
#define mmDSCC0_DSCC_RATE_BUFFER0_MAX_FULLNESS_LEVEL_BASE_IDX                                          2
#define mmDSCC0_DSCC_RATE_BUFFER1_MAX_FULLNESS_LEVEL                                                   0x302f
#define mmDSCC0_DSCC_RATE_BUFFER1_MAX_FULLNESS_LEVEL_BASE_IDX                                          2
#define mmDSCC0_DSCC_RATE_BUFFER2_MAX_FULLNESS_LEVEL                                                   0x3030
#define mmDSCC0_DSCC_RATE_BUFFER2_MAX_FULLNESS_LEVEL_BASE_IDX                                          2
#define mmDSCC0_DSCC_RATE_BUFFER3_MAX_FULLNESS_LEVEL                                                   0x3031
#define mmDSCC0_DSCC_RATE_BUFFER3_MAX_FULLNESS_LEVEL_BASE_IDX                                          2
#define mmDSCC0_DSCC_RATE_CONTROL_BUFFER0_MAX_FULLNESS_LEVEL                                           0x3032
#define mmDSCC0_DSCC_RATE_CONTROL_BUFFER0_MAX_FULLNESS_LEVEL_BASE_IDX                                  2
#define mmDSCC0_DSCC_RATE_CONTROL_BUFFER1_MAX_FULLNESS_LEVEL                                           0x3033
#define mmDSCC0_DSCC_RATE_CONTROL_BUFFER1_MAX_FULLNESS_LEVEL_BASE_IDX                                  2
#define mmDSCC0_DSCC_RATE_CONTROL_BUFFER2_MAX_FULLNESS_LEVEL                                           0x3034
#define mmDSCC0_DSCC_RATE_CONTROL_BUFFER2_MAX_FULLNESS_LEVEL_BASE_IDX                                  2
#define mmDSCC0_DSCC_RATE_CONTROL_BUFFER3_MAX_FULLNESS_LEVEL                                           0x3035
#define mmDSCC0_DSCC_RATE_CONTROL_BUFFER3_MAX_FULLNESS_LEVEL_BASE_IDX                                  2
#define mmDSCC0_DSCC_TEST_DEBUG_BUS_ROTATE                                                             0x303a
#define mmDSCC0_DSCC_TEST_DEBUG_BUS_ROTATE_BASE_IDX                                                    2


// addressBlock: dce_dc_dsc0_dispdec_dsc_dcperfmon_dc_perfmon_dispdec
// base address: 0xc140


// addressBlock: dce_dc_dsc1_dispdec_dsc_top_dispdec
// base address: 0x170
#define mmDSC_TOP1_DSC_TOP_CONTROL                                                                     0x305c
#define mmDSC_TOP1_DSC_TOP_CONTROL_BASE_IDX                                                            2
#define mmDSC_TOP1_DSC_DEBUG_CONTROL                                                                   0x305d
#define mmDSC_TOP1_DSC_DEBUG_CONTROL_BASE_IDX                                                          2


// addressBlock: dce_dc_dsc1_dispdec_dsccif_dispdec
// base address: 0x170
#define mmDSCCIF1_DSCCIF_CONFIG0                                                                       0x3061
#define mmDSCCIF1_DSCCIF_CONFIG0_BASE_IDX                                                              2
#define mmDSCCIF1_DSCCIF_CONFIG1                                                                       0x3062
#define mmDSCCIF1_DSCCIF_CONFIG1_BASE_IDX                                                              2


// addressBlock: dce_dc_dsc1_dispdec_dscc_dispdec
// base address: 0x170
#define mmDSCC1_DSCC_CONFIG0                                                                           0x3066
#define mmDSCC1_DSCC_CONFIG0_BASE_IDX                                                                  2
#define mmDSCC1_DSCC_CONFIG1                                                                           0x3067
#define mmDSCC1_DSCC_CONFIG1_BASE_IDX                                                                  2
#define mmDSCC1_DSCC_STATUS                                                                            0x3068
#define mmDSCC1_DSCC_STATUS_BASE_IDX                                                                   2
#define mmDSCC1_DSCC_INTERRUPT_CONTROL_STATUS                                                          0x3069
#define mmDSCC1_DSCC_INTERRUPT_CONTROL_STATUS_BASE_IDX                                                 2
#define mmDSCC1_DSCC_PPS_CONFIG0                                                                       0x306a
#define mmDSCC1_DSCC_PPS_CONFIG0_BASE_IDX                                                              2
#define mmDSCC1_DSCC_PPS_CONFIG1                                                                       0x306b
#define mmDSCC1_DSCC_PPS_CONFIG1_BASE_IDX                                                              2
#define mmDSCC1_DSCC_PPS_CONFIG2                                                                       0x306c
#define mmDSCC1_DSCC_PPS_CONFIG2_BASE_IDX                                                              2
#define mmDSCC1_DSCC_PPS_CONFIG3                                                                       0x306d
#define mmDSCC1_DSCC_PPS_CONFIG3_BASE_IDX                                                              2
#define mmDSCC1_DSCC_PPS_CONFIG4                                                                       0x306e
#define mmDSCC1_DSCC_PPS_CONFIG4_BASE_IDX                                                              2
#define mmDSCC1_DSCC_PPS_CONFIG5                                                                       0x306f
#define mmDSCC1_DSCC_PPS_CONFIG5_BASE_IDX                                                              2
#define mmDSCC1_DSCC_PPS_CONFIG6                                                                       0x3070
#define mmDSCC1_DSCC_PPS_CONFIG6_BASE_IDX                                                              2
#define mmDSCC1_DSCC_PPS_CONFIG7                                                                       0x3071
#define mmDSCC1_DSCC_PPS_CONFIG7_BASE_IDX                                                              2
#define mmDSCC1_DSCC_PPS_CONFIG8                                                                       0x3072
#define mmDSCC1_DSCC_PPS_CONFIG8_BASE_IDX                                                              2
#define mmDSCC1_DSCC_PPS_CONFIG9                                                                       0x3073
#define mmDSCC1_DSCC_PPS_CONFIG9_BASE_IDX                                                              2
#define mmDSCC1_DSCC_PPS_CONFIG10                                                                      0x3074
#define mmDSCC1_DSCC_PPS_CONFIG10_BASE_IDX                                                             2
#define mmDSCC1_DSCC_PPS_CONFIG11                                                                      0x3075
#define mmDSCC1_DSCC_PPS_CONFIG11_BASE_IDX                                                             2
#define mmDSCC1_DSCC_PPS_CONFIG12                                                                      0x3076
#define mmDSCC1_DSCC_PPS_CONFIG12_BASE_IDX                                                             2
#define mmDSCC1_DSCC_PPS_CONFIG13                                                                      0x3077
#define mmDSCC1_DSCC_PPS_CONFIG13_BASE_IDX                                                             2
#define mmDSCC1_DSCC_PPS_CONFIG14                                                                      0x3078
#define mmDSCC1_DSCC_PPS_CONFIG14_BASE_IDX                                                             2
#define mmDSCC1_DSCC_PPS_CONFIG15                                                                      0x3079
#define mmDSCC1_DSCC_PPS_CONFIG15_BASE_IDX                                                             2
#define mmDSCC1_DSCC_PPS_CONFIG16                                                                      0x307a
#define mmDSCC1_DSCC_PPS_CONFIG16_BASE_IDX                                                             2
#define mmDSCC1_DSCC_PPS_CONFIG17                                                                      0x307b
#define mmDSCC1_DSCC_PPS_CONFIG17_BASE_IDX                                                             2
#define mmDSCC1_DSCC_PPS_CONFIG18                                                                      0x307c
#define mmDSCC1_DSCC_PPS_CONFIG18_BASE_IDX                                                             2
#define mmDSCC1_DSCC_PPS_CONFIG19                                                                      0x307d
#define mmDSCC1_DSCC_PPS_CONFIG19_BASE_IDX                                                             2
#define mmDSCC1_DSCC_PPS_CONFIG20                                                                      0x307e
#define mmDSCC1_DSCC_PPS_CONFIG20_BASE_IDX                                                             2
#define mmDSCC1_DSCC_PPS_CONFIG21                                                                      0x307f
#define mmDSCC1_DSCC_PPS_CONFIG21_BASE_IDX                                                             2
#define mmDSCC1_DSCC_PPS_CONFIG22                                                                      0x3080
#define mmDSCC1_DSCC_PPS_CONFIG22_BASE_IDX                                                             2
#define mmDSCC1_DSCC_MEM_POWER_CONTROL                                                                 0x3081
#define mmDSCC1_DSCC_MEM_POWER_CONTROL_BASE_IDX                                                        2
#define mmDSCC1_DSCC_R_Y_SQUARED_ERROR_LOWER                                                           0x3082
#define mmDSCC1_DSCC_R_Y_SQUARED_ERROR_LOWER_BASE_IDX                                                  2
#define mmDSCC1_DSCC_R_Y_SQUARED_ERROR_UPPER                                                           0x3083
#define mmDSCC1_DSCC_R_Y_SQUARED_ERROR_UPPER_BASE_IDX                                                  2
#define mmDSCC1_DSCC_G_CB_SQUARED_ERROR_LOWER                                                          0x3084
#define mmDSCC1_DSCC_G_CB_SQUARED_ERROR_LOWER_BASE_IDX                                                 2
#define mmDSCC1_DSCC_G_CB_SQUARED_ERROR_UPPER                                                          0x3085
#define mmDSCC1_DSCC_G_CB_SQUARED_ERROR_UPPER_BASE_IDX                                                 2
#define mmDSCC1_DSCC_B_CR_SQUARED_ERROR_LOWER                                                          0x3086
#define mmDSCC1_DSCC_B_CR_SQUARED_ERROR_LOWER_BASE_IDX                                                 2
#define mmDSCC1_DSCC_B_CR_SQUARED_ERROR_UPPER                                                          0x3087
#define mmDSCC1_DSCC_B_CR_SQUARED_ERROR_UPPER_BASE_IDX                                                 2
#define mmDSCC1_DSCC_MAX_ABS_ERROR0                                                                    0x3088
#define mmDSCC1_DSCC_MAX_ABS_ERROR0_BASE_IDX                                                           2
#define mmDSCC1_DSCC_MAX_ABS_ERROR1                                                                    0x3089
#define mmDSCC1_DSCC_MAX_ABS_ERROR1_BASE_IDX                                                           2
#define mmDSCC1_DSCC_RATE_BUFFER0_MAX_FULLNESS_LEVEL                                                   0x308a
#define mmDSCC1_DSCC_RATE_BUFFER0_MAX_FULLNESS_LEVEL_BASE_IDX                                          2
#define mmDSCC1_DSCC_RATE_BUFFER1_MAX_FULLNESS_LEVEL                                                   0x308b
#define mmDSCC1_DSCC_RATE_BUFFER1_MAX_FULLNESS_LEVEL_BASE_IDX                                          2
#define mmDSCC1_DSCC_RATE_BUFFER2_MAX_FULLNESS_LEVEL                                                   0x308c
#define mmDSCC1_DSCC_RATE_BUFFER2_MAX_FULLNESS_LEVEL_BASE_IDX                                          2
#define mmDSCC1_DSCC_RATE_BUFFER3_MAX_FULLNESS_LEVEL                                                   0x308d
#define mmDSCC1_DSCC_RATE_BUFFER3_MAX_FULLNESS_LEVEL_BASE_IDX                                          2
#define mmDSCC1_DSCC_RATE_CONTROL_BUFFER0_MAX_FULLNESS_LEVEL                                           0x308e
#define mmDSCC1_DSCC_RATE_CONTROL_BUFFER0_MAX_FULLNESS_LEVEL_BASE_IDX                                  2
#define mmDSCC1_DSCC_RATE_CONTROL_BUFFER1_MAX_FULLNESS_LEVEL                                           0x308f
#define mmDSCC1_DSCC_RATE_CONTROL_BUFFER1_MAX_FULLNESS_LEVEL_BASE_IDX                                  2
#define mmDSCC1_DSCC_RATE_CONTROL_BUFFER2_MAX_FULLNESS_LEVEL                                           0x3090
#define mmDSCC1_DSCC_RATE_CONTROL_BUFFER2_MAX_FULLNESS_LEVEL_BASE_IDX                                  2
#define mmDSCC1_DSCC_RATE_CONTROL_BUFFER3_MAX_FULLNESS_LEVEL                                           0x3091
#define mmDSCC1_DSCC_RATE_CONTROL_BUFFER3_MAX_FULLNESS_LEVEL_BASE_IDX                                  2
#define mmDSCC1_DSCC_TEST_DEBUG_BUS_ROTATE                                                             0x3096
#define mmDSCC1_DSCC_TEST_DEBUG_BUS_ROTATE_BASE_IDX                                                    2


// addressBlock: dce_dc_dsc1_dispdec_dsc_dcperfmon_dc_perfmon_dispdec
// base address: 0xc2b0


// addressBlock: dce_dc_wb0_dispdec_dwb_top_dispdec
// base address: 0x0
#define mmDWB_ENABLE_CLK_CTRL                                                                          0x3228
#define mmDWB_ENABLE_CLK_CTRL_BASE_IDX                                                                 2
#define mmDWB_MEM_PWR_CTRL                                                                             0x3229
#define mmDWB_MEM_PWR_CTRL_BASE_IDX                                                                    2
#define mmFC_MODE_CTRL                                                                                 0x322a
#define mmFC_MODE_CTRL_BASE_IDX                                                                        2
#define mmFC_FLOW_CTRL                                                                                 0x322b
#define mmFC_FLOW_CTRL_BASE_IDX                                                                        2
#define mmFC_WINDOW_START                                                                              0x322c
#define mmFC_WINDOW_START_BASE_IDX                                                                     2
#define mmFC_WINDOW_SIZE                                                                               0x322d
#define mmFC_WINDOW_SIZE_BASE_IDX                                                                      2
#define mmFC_SOURCE_SIZE                                                                               0x322e
#define mmFC_SOURCE_SIZE_BASE_IDX                                                                      2
#define mmDWB_UPDATE_CTRL                                                                              0x322f
#define mmDWB_UPDATE_CTRL_BASE_IDX                                                                     2
#define mmDWB_CRC_CTRL                                                                                 0x3230
#define mmDWB_CRC_CTRL_BASE_IDX                                                                        2
#define mmDWB_CRC_MASK_R_G                                                                             0x3231
#define mmDWB_CRC_MASK_R_G_BASE_IDX                                                                    2
#define mmDWB_CRC_MASK_B_A                                                                             0x3232
#define mmDWB_CRC_MASK_B_A_BASE_IDX                                                                    2
#define mmDWB_CRC_VAL_R_G                                                                              0x3233
#define mmDWB_CRC_VAL_R_G_BASE_IDX                                                                     2
#define mmDWB_CRC_VAL_B_A                                                                              0x3234
#define mmDWB_CRC_VAL_B_A_BASE_IDX                                                                     2
#define mmDWB_OUT_CTRL                                                                                 0x3235
#define mmDWB_OUT_CTRL_BASE_IDX                                                                        2
#define mmDWB_MMHUBBUB_BACKPRESSURE_CNT_EN                                                             0x3236
#define mmDWB_MMHUBBUB_BACKPRESSURE_CNT_EN_BASE_IDX                                                    2
#define mmDWB_MMHUBBUB_BACKPRESSURE_CNT                                                                0x3237
#define mmDWB_MMHUBBUB_BACKPRESSURE_CNT_BASE_IDX                                                       2
#define mmDWB_HOST_READ_CONTROL                                                                        0x3238
#define mmDWB_HOST_READ_CONTROL_BASE_IDX                                                               2
#define mmDWB_SOFT_RESET                                                                               0x323b
#define mmDWB_SOFT_RESET_BASE_IDX                                                                      2


// addressBlock: dce_dc_wb0_dispdec_wb_dcperfmon_dc_perfmon_dispdec
// base address: 0xca20


// addressBlock: dce_dc_wb0_dispdec_dwbcp_dispdec
// base address: 0x0
#define mmDWB_HDR_MULT_COEF                                                                            0x3294
#define mmDWB_HDR_MULT_COEF_BASE_IDX                                                                   2
#define mmDWB_GAMUT_REMAP_MODE                                                                         0x3295
#define mmDWB_GAMUT_REMAP_MODE_BASE_IDX                                                                2
#define mmDWB_GAMUT_REMAP_COEF_FORMAT                                                                  0x3296
#define mmDWB_GAMUT_REMAP_COEF_FORMAT_BASE_IDX                                                         2
#define mmDWB_GAMUT_REMAPA_C11_C12                                                                     0x3297
#define mmDWB_GAMUT_REMAPA_C11_C12_BASE_IDX                                                            2
#define mmDWB_GAMUT_REMAPA_C13_C14                                                                     0x3298
#define mmDWB_GAMUT_REMAPA_C13_C14_BASE_IDX                                                            2
#define mmDWB_GAMUT_REMAPA_C21_C22                                                                     0x3299
#define mmDWB_GAMUT_REMAPA_C21_C22_BASE_IDX                                                            2
#define mmDWB_GAMUT_REMAPA_C23_C24                                                                     0x329a
#define mmDWB_GAMUT_REMAPA_C23_C24_BASE_IDX                                                            2
#define mmDWB_GAMUT_REMAPA_C31_C32                                                                     0x329b
#define mmDWB_GAMUT_REMAPA_C31_C32_BASE_IDX                                                            2
#define mmDWB_GAMUT_REMAPA_C33_C34                                                                     0x329c
#define mmDWB_GAMUT_REMAPA_C33_C34_BASE_IDX                                                            2
#define mmDWB_GAMUT_REMAPB_C11_C12                                                                     0x329d
#define mmDWB_GAMUT_REMAPB_C11_C12_BASE_IDX                                                            2
#define mmDWB_GAMUT_REMAPB_C13_C14                                                                     0x329e
#define mmDWB_GAMUT_REMAPB_C13_C14_BASE_IDX                                                            2
#define mmDWB_GAMUT_REMAPB_C21_C22                                                                     0x329f
#define mmDWB_GAMUT_REMAPB_C21_C22_BASE_IDX                                                            2
#define mmDWB_GAMUT_REMAPB_C23_C24                                                                     0x32a0
#define mmDWB_GAMUT_REMAPB_C23_C24_BASE_IDX                                                            2
#define mmDWB_GAMUT_REMAPB_C31_C32                                                                     0x32a1
#define mmDWB_GAMUT_REMAPB_C31_C32_BASE_IDX                                                            2
#define mmDWB_GAMUT_REMAPB_C33_C34                                                                     0x32a2
#define mmDWB_GAMUT_REMAPB_C33_C34_BASE_IDX                                                            2
#define mmDWB_OGAM_CONTROL                                                                             0x32a3
#define mmDWB_OGAM_CONTROL_BASE_IDX                                                                    2
#define mmDWB_OGAM_LUT_INDEX                                                                           0x32a4
#define mmDWB_OGAM_LUT_INDEX_BASE_IDX                                                                  2
#define mmDWB_OGAM_LUT_DATA                                                                            0x32a5
#define mmDWB_OGAM_LUT_DATA_BASE_IDX                                                                   2
#define mmDWB_OGAM_LUT_CONTROL                                                                         0x32a6
#define mmDWB_OGAM_LUT_CONTROL_BASE_IDX                                                                2
#define mmDWB_OGAM_RAMA_START_CNTL_B                                                                   0x32a7
#define mmDWB_OGAM_RAMA_START_CNTL_B_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMA_START_CNTL_G                                                                   0x32a8
#define mmDWB_OGAM_RAMA_START_CNTL_G_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMA_START_CNTL_R                                                                   0x32a9
#define mmDWB_OGAM_RAMA_START_CNTL_R_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMA_START_BASE_CNTL_B                                                              0x32aa
#define mmDWB_OGAM_RAMA_START_BASE_CNTL_B_BASE_IDX                                                     2
#define mmDWB_OGAM_RAMA_START_SLOPE_CNTL_B                                                             0x32ab
#define mmDWB_OGAM_RAMA_START_SLOPE_CNTL_B_BASE_IDX                                                    2
#define mmDWB_OGAM_RAMA_START_BASE_CNTL_G                                                              0x32ac
#define mmDWB_OGAM_RAMA_START_BASE_CNTL_G_BASE_IDX                                                     2
#define mmDWB_OGAM_RAMA_START_SLOPE_CNTL_G                                                             0x32ad
#define mmDWB_OGAM_RAMA_START_SLOPE_CNTL_G_BASE_IDX                                                    2
#define mmDWB_OGAM_RAMA_START_BASE_CNTL_R                                                              0x32ae
#define mmDWB_OGAM_RAMA_START_BASE_CNTL_R_BASE_IDX                                                     2
#define mmDWB_OGAM_RAMA_START_SLOPE_CNTL_R                                                             0x32af
#define mmDWB_OGAM_RAMA_START_SLOPE_CNTL_R_BASE_IDX                                                    2
#define mmDWB_OGAM_RAMA_END_CNTL1_B                                                                    0x32b0
#define mmDWB_OGAM_RAMA_END_CNTL1_B_BASE_IDX                                                           2
#define mmDWB_OGAM_RAMA_END_CNTL2_B                                                                    0x32b1
#define mmDWB_OGAM_RAMA_END_CNTL2_B_BASE_IDX                                                           2
#define mmDWB_OGAM_RAMA_END_CNTL1_G                                                                    0x32b2
#define mmDWB_OGAM_RAMA_END_CNTL1_G_BASE_IDX                                                           2
#define mmDWB_OGAM_RAMA_END_CNTL2_G                                                                    0x32b3
#define mmDWB_OGAM_RAMA_END_CNTL2_G_BASE_IDX                                                           2
#define mmDWB_OGAM_RAMA_END_CNTL1_R                                                                    0x32b4
#define mmDWB_OGAM_RAMA_END_CNTL1_R_BASE_IDX                                                           2
#define mmDWB_OGAM_RAMA_END_CNTL2_R                                                                    0x32b5
#define mmDWB_OGAM_RAMA_END_CNTL2_R_BASE_IDX                                                           2
#define mmDWB_OGAM_RAMA_OFFSET_B                                                                       0x32b6
#define mmDWB_OGAM_RAMA_OFFSET_B_BASE_IDX                                                              2
#define mmDWB_OGAM_RAMA_OFFSET_G                                                                       0x32b7
#define mmDWB_OGAM_RAMA_OFFSET_G_BASE_IDX                                                              2
#define mmDWB_OGAM_RAMA_OFFSET_R                                                                       0x32b8
#define mmDWB_OGAM_RAMA_OFFSET_R_BASE_IDX                                                              2
#define mmDWB_OGAM_RAMA_REGION_0_1                                                                     0x32b9
#define mmDWB_OGAM_RAMA_REGION_0_1_BASE_IDX                                                            2
#define mmDWB_OGAM_RAMA_REGION_2_3                                                                     0x32ba
#define mmDWB_OGAM_RAMA_REGION_2_3_BASE_IDX                                                            2
#define mmDWB_OGAM_RAMA_REGION_4_5                                                                     0x32bb
#define mmDWB_OGAM_RAMA_REGION_4_5_BASE_IDX                                                            2
#define mmDWB_OGAM_RAMA_REGION_6_7                                                                     0x32bc
#define mmDWB_OGAM_RAMA_REGION_6_7_BASE_IDX                                                            2
#define mmDWB_OGAM_RAMA_REGION_8_9                                                                     0x32bd
#define mmDWB_OGAM_RAMA_REGION_8_9_BASE_IDX                                                            2
#define mmDWB_OGAM_RAMA_REGION_10_11                                                                   0x32be
#define mmDWB_OGAM_RAMA_REGION_10_11_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMA_REGION_12_13                                                                   0x32bf
#define mmDWB_OGAM_RAMA_REGION_12_13_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMA_REGION_14_15                                                                   0x32c0
#define mmDWB_OGAM_RAMA_REGION_14_15_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMA_REGION_16_17                                                                   0x32c1
#define mmDWB_OGAM_RAMA_REGION_16_17_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMA_REGION_18_19                                                                   0x32c2
#define mmDWB_OGAM_RAMA_REGION_18_19_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMA_REGION_20_21                                                                   0x32c3
#define mmDWB_OGAM_RAMA_REGION_20_21_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMA_REGION_22_23                                                                   0x32c4
#define mmDWB_OGAM_RAMA_REGION_22_23_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMA_REGION_24_25                                                                   0x32c5
#define mmDWB_OGAM_RAMA_REGION_24_25_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMA_REGION_26_27                                                                   0x32c6
#define mmDWB_OGAM_RAMA_REGION_26_27_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMA_REGION_28_29                                                                   0x32c7
#define mmDWB_OGAM_RAMA_REGION_28_29_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMA_REGION_30_31                                                                   0x32c8
#define mmDWB_OGAM_RAMA_REGION_30_31_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMA_REGION_32_33                                                                   0x32c9
#define mmDWB_OGAM_RAMA_REGION_32_33_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_START_CNTL_B                                                                   0x32ca
#define mmDWB_OGAM_RAMB_START_CNTL_B_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_START_CNTL_G                                                                   0x32cb
#define mmDWB_OGAM_RAMB_START_CNTL_G_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_START_CNTL_R                                                                   0x32cc
#define mmDWB_OGAM_RAMB_START_CNTL_R_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_START_BASE_CNTL_B                                                              0x32cd
#define mmDWB_OGAM_RAMB_START_BASE_CNTL_B_BASE_IDX                                                     2
#define mmDWB_OGAM_RAMB_START_SLOPE_CNTL_B                                                             0x32ce
#define mmDWB_OGAM_RAMB_START_SLOPE_CNTL_B_BASE_IDX                                                    2
#define mmDWB_OGAM_RAMB_START_BASE_CNTL_G                                                              0x32cf
#define mmDWB_OGAM_RAMB_START_BASE_CNTL_G_BASE_IDX                                                     2
#define mmDWB_OGAM_RAMB_START_SLOPE_CNTL_G                                                             0x32d0
#define mmDWB_OGAM_RAMB_START_SLOPE_CNTL_G_BASE_IDX                                                    2
#define mmDWB_OGAM_RAMB_START_BASE_CNTL_R                                                              0x32d1
#define mmDWB_OGAM_RAMB_START_BASE_CNTL_R_BASE_IDX                                                     2
#define mmDWB_OGAM_RAMB_START_SLOPE_CNTL_R                                                             0x32d2
#define mmDWB_OGAM_RAMB_START_SLOPE_CNTL_R_BASE_IDX                                                    2
#define mmDWB_OGAM_RAMB_END_CNTL1_B                                                                    0x32d3
#define mmDWB_OGAM_RAMB_END_CNTL1_B_BASE_IDX                                                           2
#define mmDWB_OGAM_RAMB_END_CNTL2_B                                                                    0x32d4
#define mmDWB_OGAM_RAMB_END_CNTL2_B_BASE_IDX                                                           2
#define mmDWB_OGAM_RAMB_END_CNTL1_G                                                                    0x32d5
#define mmDWB_OGAM_RAMB_END_CNTL1_G_BASE_IDX                                                           2
#define mmDWB_OGAM_RAMB_END_CNTL2_G                                                                    0x32d6
#define mmDWB_OGAM_RAMB_END_CNTL2_G_BASE_IDX                                                           2
#define mmDWB_OGAM_RAMB_END_CNTL1_R                                                                    0x32d7
#define mmDWB_OGAM_RAMB_END_CNTL1_R_BASE_IDX                                                           2
#define mmDWB_OGAM_RAMB_END_CNTL2_R                                                                    0x32d8
#define mmDWB_OGAM_RAMB_END_CNTL2_R_BASE_IDX                                                           2
#define mmDWB_OGAM_RAMB_OFFSET_B                                                                       0x32d9
#define mmDWB_OGAM_RAMB_OFFSET_B_BASE_IDX                                                              2
#define mmDWB_OGAM_RAMB_OFFSET_G                                                                       0x32da
#define mmDWB_OGAM_RAMB_OFFSET_G_BASE_IDX                                                              2
#define mmDWB_OGAM_RAMB_OFFSET_R                                                                       0x32db
#define mmDWB_OGAM_RAMB_OFFSET_R_BASE_IDX                                                              2
#define mmDWB_OGAM_RAMB_REGION_0_1                                                                     0x32dc
#define mmDWB_OGAM_RAMB_REGION_0_1_BASE_IDX                                                            2
#define mmDWB_OGAM_RAMB_REGION_2_3                                                                     0x32dd
#define mmDWB_OGAM_RAMB_REGION_2_3_BASE_IDX                                                            2
#define mmDWB_OGAM_RAMB_REGION_4_5                                                                     0x32de
#define mmDWB_OGAM_RAMB_REGION_4_5_BASE_IDX                                                            2
#define mmDWB_OGAM_RAMB_REGION_6_7                                                                     0x32df
#define mmDWB_OGAM_RAMB_REGION_6_7_BASE_IDX                                                            2
#define mmDWB_OGAM_RAMB_REGION_8_9                                                                     0x32e0
#define mmDWB_OGAM_RAMB_REGION_8_9_BASE_IDX                                                            2
#define mmDWB_OGAM_RAMB_REGION_10_11                                                                   0x32e1
#define mmDWB_OGAM_RAMB_REGION_10_11_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_REGION_12_13                                                                   0x32e2
#define mmDWB_OGAM_RAMB_REGION_12_13_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_REGION_14_15                                                                   0x32e3
#define mmDWB_OGAM_RAMB_REGION_14_15_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_REGION_16_17                                                                   0x32e4
#define mmDWB_OGAM_RAMB_REGION_16_17_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_REGION_18_19                                                                   0x32e5
#define mmDWB_OGAM_RAMB_REGION_18_19_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_REGION_20_21                                                                   0x32e6
#define mmDWB_OGAM_RAMB_REGION_20_21_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_REGION_22_23                                                                   0x32e7
#define mmDWB_OGAM_RAMB_REGION_22_23_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_REGION_24_25                                                                   0x32e8
#define mmDWB_OGAM_RAMB_REGION_24_25_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_REGION_26_27                                                                   0x32e9
#define mmDWB_OGAM_RAMB_REGION_26_27_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_REGION_28_29                                                                   0x32ea
#define mmDWB_OGAM_RAMB_REGION_28_29_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_REGION_30_31                                                                   0x32eb
#define mmDWB_OGAM_RAMB_REGION_30_31_BASE_IDX                                                          2
#define mmDWB_OGAM_RAMB_REGION_32_33                                                                   0x32ec
#define mmDWB_OGAM_RAMB_REGION_32_33_BASE_IDX                                                          2


// addressBlock: dce_dc_mpc_mpcc0_dispdec
// base address: 0x0
#define mmMPCC0_MPCC_TOP_SEL                                                                           0x0000
#define mmMPCC0_MPCC_TOP_SEL_BASE_IDX                                                                  3
#define mmMPCC0_MPCC_BOT_SEL                                                                           0x0001
#define mmMPCC0_MPCC_BOT_SEL_BASE_IDX                                                                  3
#define mmMPCC0_MPCC_OPP_ID                                                                            0x0002
#define mmMPCC0_MPCC_OPP_ID_BASE_IDX                                                                   3
#define mmMPCC0_MPCC_CONTROL                                                                           0x0003
#define mmMPCC0_MPCC_CONTROL_BASE_IDX                                                                  3
#define mmMPCC0_MPCC_SM_CONTROL                                                                        0x0004
#define mmMPCC0_MPCC_SM_CONTROL_BASE_IDX                                                               3
#define mmMPCC0_MPCC_UPDATE_LOCK_SEL                                                                   0x0005
#define mmMPCC0_MPCC_UPDATE_LOCK_SEL_BASE_IDX                                                          3
#define mmMPCC0_MPCC_TOP_GAIN                                                                          0x0006
#define mmMPCC0_MPCC_TOP_GAIN_BASE_IDX                                                                 3
#define mmMPCC0_MPCC_BOT_GAIN_INSIDE                                                                   0x0007
#define mmMPCC0_MPCC_BOT_GAIN_INSIDE_BASE_IDX                                                          3
#define mmMPCC0_MPCC_BOT_GAIN_OUTSIDE                                                                  0x0008
#define mmMPCC0_MPCC_BOT_GAIN_OUTSIDE_BASE_IDX                                                         3
#define mmMPCC0_MPCC_BG_R_CR                                                                           0x0009
#define mmMPCC0_MPCC_BG_R_CR_BASE_IDX                                                                  3
#define mmMPCC0_MPCC_BG_G_Y                                                                            0x000a
#define mmMPCC0_MPCC_BG_G_Y_BASE_IDX                                                                   3
#define mmMPCC0_MPCC_BG_B_CB                                                                           0x000b
#define mmMPCC0_MPCC_BG_B_CB_BASE_IDX                                                                  3
#define mmMPCC0_MPCC_MEM_PWR_CTRL                                                                      0x000c
#define mmMPCC0_MPCC_MEM_PWR_CTRL_BASE_IDX                                                             3
#define mmMPCC0_MPCC_STATUS                                                                            0x000d
#define mmMPCC0_MPCC_STATUS_BASE_IDX                                                                   3


// addressBlock: dce_dc_mpc_mpcc1_dispdec
// base address: 0x80
#define mmMPCC1_MPCC_TOP_SEL                                                                           0x0020
#define mmMPCC1_MPCC_TOP_SEL_BASE_IDX                                                                  3
#define mmMPCC1_MPCC_BOT_SEL                                                                           0x0021
#define mmMPCC1_MPCC_BOT_SEL_BASE_IDX                                                                  3
#define mmMPCC1_MPCC_OPP_ID                                                                            0x0022
#define mmMPCC1_MPCC_OPP_ID_BASE_IDX                                                                   3
#define mmMPCC1_MPCC_CONTROL                                                                           0x0023
#define mmMPCC1_MPCC_CONTROL_BASE_IDX                                                                  3
#define mmMPCC1_MPCC_SM_CONTROL                                                                        0x0024
#define mmMPCC1_MPCC_SM_CONTROL_BASE_IDX                                                               3
#define mmMPCC1_MPCC_UPDATE_LOCK_SEL                                                                   0x0025
#define mmMPCC1_MPCC_UPDATE_LOCK_SEL_BASE_IDX                                                          3
#define mmMPCC1_MPCC_TOP_GAIN                                                                          0x0026
#define mmMPCC1_MPCC_TOP_GAIN_BASE_IDX                                                                 3
#define mmMPCC1_MPCC_BOT_GAIN_INSIDE                                                                   0x0027
#define mmMPCC1_MPCC_BOT_GAIN_INSIDE_BASE_IDX                                                          3
#define mmMPCC1_MPCC_BOT_GAIN_OUTSIDE                                                                  0x0028
#define mmMPCC1_MPCC_BOT_GAIN_OUTSIDE_BASE_IDX                                                         3
#define mmMPCC1_MPCC_BG_R_CR                                                                           0x0029
#define mmMPCC1_MPCC_BG_R_CR_BASE_IDX                                                                  3
#define mmMPCC1_MPCC_BG_G_Y                                                                            0x002a
#define mmMPCC1_MPCC_BG_G_Y_BASE_IDX                                                                   3
#define mmMPCC1_MPCC_BG_B_CB                                                                           0x002b
#define mmMPCC1_MPCC_BG_B_CB_BASE_IDX                                                                  3
#define mmMPCC1_MPCC_MEM_PWR_CTRL                                                                      0x002c
#define mmMPCC1_MPCC_MEM_PWR_CTRL_BASE_IDX                                                             3
#define mmMPCC1_MPCC_STATUS                                                                            0x002d
#define mmMPCC1_MPCC_STATUS_BASE_IDX                                                                   3


// addressBlock: dce_dc_mpc_mpcc_ogam0_dispdec
// base address: 0x0
#define mmMPCC_OGAM0_MPCC_OGAM_CONTROL                                                                 0x0100
#define mmMPCC_OGAM0_MPCC_OGAM_CONTROL_BASE_IDX                                                        3
#define mmMPCC_OGAM0_MPCC_OGAM_LUT_INDEX                                                               0x0101
#define mmMPCC_OGAM0_MPCC_OGAM_LUT_INDEX_BASE_IDX                                                      3
#define mmMPCC_OGAM0_MPCC_OGAM_LUT_DATA                                                                0x0102
#define mmMPCC_OGAM0_MPCC_OGAM_LUT_DATA_BASE_IDX                                                       3
#define mmMPCC_OGAM0_MPCC_OGAM_LUT_CONTROL                                                             0x0103
#define mmMPCC_OGAM0_MPCC_OGAM_LUT_CONTROL_BASE_IDX                                                    3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_CNTL_B                                                       0x0104
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_CNTL_B_BASE_IDX                                              3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_CNTL_G                                                       0x0105
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_CNTL_G_BASE_IDX                                              3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_CNTL_R                                                       0x0106
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_CNTL_R_BASE_IDX                                              3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_SLOPE_CNTL_B                                                 0x0107
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_SLOPE_CNTL_B_BASE_IDX                                        3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_SLOPE_CNTL_G                                                 0x0108
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_SLOPE_CNTL_G_BASE_IDX                                        3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_SLOPE_CNTL_R                                                 0x0109
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_SLOPE_CNTL_R_BASE_IDX                                        3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_BASE_CNTL_B                                                  0x010a
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_BASE_CNTL_B_BASE_IDX                                         3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_BASE_CNTL_G                                                  0x010b
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_BASE_CNTL_G_BASE_IDX                                         3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_BASE_CNTL_R                                                  0x010c
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_START_BASE_CNTL_R_BASE_IDX                                         3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_END_CNTL1_B                                                        0x010d
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_END_CNTL1_B_BASE_IDX                                               3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_END_CNTL2_B                                                        0x010e
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_END_CNTL2_B_BASE_IDX                                               3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_END_CNTL1_G                                                        0x010f
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_END_CNTL1_G_BASE_IDX                                               3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_END_CNTL2_G                                                        0x0110
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_END_CNTL2_G_BASE_IDX                                               3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_END_CNTL1_R                                                        0x0111
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_END_CNTL1_R_BASE_IDX                                               3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_END_CNTL2_R                                                        0x0112
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_END_CNTL2_R_BASE_IDX                                               3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_OFFSET_B                                                           0x0113
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_OFFSET_B_BASE_IDX                                                  3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_OFFSET_G                                                           0x0114
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_OFFSET_G_BASE_IDX                                                  3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_OFFSET_R                                                           0x0115
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_OFFSET_R_BASE_IDX                                                  3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_REGION_0_1                                                         0x0116
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_REGION_0_1_BASE_IDX                                                3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_REGION_32_33                                                       0x0126
#define mmMPCC_OGAM0_MPCC_OGAM_RAMA_REGION_32_33_BASE_IDX                                              3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_CNTL_B                                                       0x0127
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_CNTL_B_BASE_IDX                                              3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_CNTL_G                                                       0x0128
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_CNTL_G_BASE_IDX                                              3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_CNTL_R                                                       0x0129
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_CNTL_R_BASE_IDX                                              3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_SLOPE_CNTL_B                                                 0x012a
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_SLOPE_CNTL_B_BASE_IDX                                        3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_SLOPE_CNTL_G                                                 0x012b
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_SLOPE_CNTL_G_BASE_IDX                                        3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_SLOPE_CNTL_R                                                 0x012c
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_SLOPE_CNTL_R_BASE_IDX                                        3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_BASE_CNTL_B                                                  0x012d
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_BASE_CNTL_B_BASE_IDX                                         3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_BASE_CNTL_G                                                  0x012e
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_BASE_CNTL_G_BASE_IDX                                         3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_BASE_CNTL_R                                                  0x012f
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_START_BASE_CNTL_R_BASE_IDX                                         3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_END_CNTL1_B                                                        0x0130
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_END_CNTL1_B_BASE_IDX                                               3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_END_CNTL2_B                                                        0x0131
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_END_CNTL2_B_BASE_IDX                                               3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_END_CNTL1_G                                                        0x0132
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_END_CNTL1_G_BASE_IDX                                               3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_END_CNTL2_G                                                        0x0133
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_END_CNTL2_G_BASE_IDX                                               3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_END_CNTL1_R                                                        0x0134
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_END_CNTL1_R_BASE_IDX                                               3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_END_CNTL2_R                                                        0x0135
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_END_CNTL2_R_BASE_IDX                                               3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_OFFSET_B                                                           0x0136
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_OFFSET_B_BASE_IDX                                                  3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_OFFSET_G                                                           0x0137
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_OFFSET_G_BASE_IDX                                                  3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_OFFSET_R                                                           0x0138
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_OFFSET_R_BASE_IDX                                                  3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_REGION_0_1                                                         0x0139
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_REGION_0_1_BASE_IDX                                                3
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_REGION_32_33                                                       0x0149
#define mmMPCC_OGAM0_MPCC_OGAM_RAMB_REGION_32_33_BASE_IDX                                              3
#define mmMPCC_OGAM0_MPCC_GAMUT_REMAP_COEF_FORMAT                                                      0x014a
#define mmMPCC_OGAM0_MPCC_GAMUT_REMAP_COEF_FORMAT_BASE_IDX                                             3
#define mmMPCC_OGAM0_MPCC_GAMUT_REMAP_MODE                                                             0x014b
#define mmMPCC_OGAM0_MPCC_GAMUT_REMAP_MODE_BASE_IDX                                                    3
#define mmMPCC_OGAM0_MPC_GAMUT_REMAP_C11_C12_A                                                         0x014c
#define mmMPCC_OGAM0_MPC_GAMUT_REMAP_C11_C12_A_BASE_IDX                                                3
#define mmMPCC_OGAM0_MPC_GAMUT_REMAP_C33_C34_A                                                         0x0151
#define mmMPCC_OGAM0_MPC_GAMUT_REMAP_C33_C34_A_BASE_IDX                                                3
#define mmMPCC_OGAM0_MPC_GAMUT_REMAP_C11_C12_B                                                         0x0152
#define mmMPCC_OGAM0_MPC_GAMUT_REMAP_C11_C12_B_BASE_IDX                                                3
#define mmMPCC_OGAM0_MPC_GAMUT_REMAP_C33_C34_B                                                         0x0157
#define mmMPCC_OGAM0_MPC_GAMUT_REMAP_C33_C34_B_BASE_IDX                                                3


// addressBlock: dce_dc_mpc_mpcc_ogam1_dispdec
// base address: 0x200
#define mmMPCC_OGAM1_MPCC_OGAM_CONTROL                                                                 0x0180
#define mmMPCC_OGAM1_MPCC_OGAM_CONTROL_BASE_IDX                                                        3
#define mmMPCC_OGAM1_MPCC_OGAM_LUT_INDEX                                                               0x0181
#define mmMPCC_OGAM1_MPCC_OGAM_LUT_INDEX_BASE_IDX                                                      3
#define mmMPCC_OGAM1_MPCC_OGAM_LUT_DATA                                                                0x0182
#define mmMPCC_OGAM1_MPCC_OGAM_LUT_DATA_BASE_IDX                                                       3
#define mmMPCC_OGAM1_MPCC_OGAM_LUT_CONTROL                                                             0x0183
#define mmMPCC_OGAM1_MPCC_OGAM_LUT_CONTROL_BASE_IDX                                                    3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_CNTL_B                                                       0x0184
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_CNTL_B_BASE_IDX                                              3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_CNTL_G                                                       0x0185
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_CNTL_G_BASE_IDX                                              3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_CNTL_R                                                       0x0186
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_CNTL_R_BASE_IDX                                              3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_SLOPE_CNTL_B                                                 0x0187
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_SLOPE_CNTL_B_BASE_IDX                                        3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_SLOPE_CNTL_G                                                 0x0188
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_SLOPE_CNTL_G_BASE_IDX                                        3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_SLOPE_CNTL_R                                                 0x0189
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_SLOPE_CNTL_R_BASE_IDX                                        3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_BASE_CNTL_B                                                  0x018a
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_BASE_CNTL_B_BASE_IDX                                         3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_BASE_CNTL_G                                                  0x018b
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_BASE_CNTL_G_BASE_IDX                                         3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_BASE_CNTL_R                                                  0x018c
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_START_BASE_CNTL_R_BASE_IDX                                         3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_END_CNTL1_B                                                        0x018d
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_END_CNTL1_B_BASE_IDX                                               3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_END_CNTL2_B                                                        0x018e
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_END_CNTL2_B_BASE_IDX                                               3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_END_CNTL1_G                                                        0x018f
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_END_CNTL1_G_BASE_IDX                                               3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_END_CNTL2_G                                                        0x0190
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_END_CNTL2_G_BASE_IDX                                               3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_END_CNTL1_R                                                        0x0191
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_END_CNTL1_R_BASE_IDX                                               3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_END_CNTL2_R                                                        0x0192
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_END_CNTL2_R_BASE_IDX                                               3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_OFFSET_B                                                           0x0193
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_OFFSET_B_BASE_IDX                                                  3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_OFFSET_G                                                           0x0194
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_OFFSET_G_BASE_IDX                                                  3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_OFFSET_R                                                           0x0195
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_OFFSET_R_BASE_IDX                                                  3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_REGION_0_1                                                         0x0196
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_REGION_0_1_BASE_IDX                                                3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_REGION_32_33                                                       0x01a6
#define mmMPCC_OGAM1_MPCC_OGAM_RAMA_REGION_32_33_BASE_IDX                                              3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_CNTL_B                                                       0x01a7
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_CNTL_B_BASE_IDX                                              3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_CNTL_G                                                       0x01a8
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_CNTL_G_BASE_IDX                                              3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_CNTL_R                                                       0x01a9
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_CNTL_R_BASE_IDX                                              3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_SLOPE_CNTL_B                                                 0x01aa
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_SLOPE_CNTL_B_BASE_IDX                                        3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_SLOPE_CNTL_G                                                 0x01ab
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_SLOPE_CNTL_G_BASE_IDX                                        3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_SLOPE_CNTL_R                                                 0x01ac
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_SLOPE_CNTL_R_BASE_IDX                                        3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_BASE_CNTL_B                                                  0x01ad
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_BASE_CNTL_B_BASE_IDX                                         3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_BASE_CNTL_G                                                  0x01ae
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_BASE_CNTL_G_BASE_IDX                                         3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_BASE_CNTL_R                                                  0x01af
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_START_BASE_CNTL_R_BASE_IDX                                         3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_END_CNTL1_B                                                        0x01b0
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_END_CNTL1_B_BASE_IDX                                               3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_END_CNTL2_B                                                        0x01b1
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_END_CNTL2_B_BASE_IDX                                               3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_END_CNTL1_G                                                        0x01b2
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_END_CNTL1_G_BASE_IDX                                               3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_END_CNTL2_G                                                        0x01b3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_END_CNTL2_G_BASE_IDX                                               3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_END_CNTL1_R                                                        0x01b4
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_END_CNTL1_R_BASE_IDX                                               3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_END_CNTL2_R                                                        0x01b5
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_END_CNTL2_R_BASE_IDX                                               3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_OFFSET_B                                                           0x01b6
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_OFFSET_B_BASE_IDX                                                  3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_OFFSET_G                                                           0x01b7
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_OFFSET_G_BASE_IDX                                                  3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_OFFSET_R                                                           0x01b8
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_OFFSET_R_BASE_IDX                                                  3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_REGION_0_1                                                         0x01b9
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_REGION_0_1_BASE_IDX                                                3
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_REGION_32_33                                                       0x01c9
#define mmMPCC_OGAM1_MPCC_OGAM_RAMB_REGION_32_33_BASE_IDX                                              3
#define mmMPCC_OGAM1_MPCC_GAMUT_REMAP_COEF_FORMAT                                                      0x01ca
#define mmMPCC_OGAM1_MPCC_GAMUT_REMAP_COEF_FORMAT_BASE_IDX                                             3
#define mmMPCC_OGAM1_MPCC_GAMUT_REMAP_MODE                                                             0x01cb
#define mmMPCC_OGAM1_MPCC_GAMUT_REMAP_MODE_BASE_IDX                                                    3
#define mmMPCC_OGAM1_MPC_GAMUT_REMAP_C11_C12_A                                                         0x01cc
#define mmMPCC_OGAM1_MPC_GAMUT_REMAP_C11_C12_A_BASE_IDX                                                3
#define mmMPCC_OGAM1_MPC_GAMUT_REMAP_C33_C34_A                                                         0x01d1
#define mmMPCC_OGAM1_MPC_GAMUT_REMAP_C33_C34_A_BASE_IDX                                                3
#define mmMPCC_OGAM1_MPC_GAMUT_REMAP_C11_C12_B                                                         0x01d2
#define mmMPCC_OGAM1_MPC_GAMUT_REMAP_C11_C12_B_BASE_IDX                                                3
#define mmMPCC_OGAM1_MPC_GAMUT_REMAP_C33_C34_B                                                         0x01d7
#define mmMPCC_OGAM1_MPC_GAMUT_REMAP_C33_C34_B_BASE_IDX                                                3


// addressBlock: dce_dc_mpc_mpc_cfg_dispdec
// base address: 0x0
#define mmMPC_CRC_CTRL                                                                                 0x0502
#define mmMPC_CRC_CTRL_BASE_IDX                                                                        3
#define mmMPC_CRC_RESULT_AR                                                                            0x0504
#define mmMPC_CRC_RESULT_AR_BASE_IDX                                                                   3
#define mmMPC_CRC_RESULT_GB                                                                            0x0505
#define mmMPC_CRC_RESULT_GB_BASE_IDX                                                                   3
#define mmMPC_CRC_RESULT_C                                                                             0x0506
#define mmMPC_CRC_RESULT_C_BASE_IDX                                                                    3
#define mmCUR_VUPDATE_LOCK_SET0                                                                        0x0513
#define mmCUR_VUPDATE_LOCK_SET0_BASE_IDX                                                               3
#define mmCUR_VUPDATE_LOCK_SET1                                                                        0x0518
#define mmCUR_VUPDATE_LOCK_SET1_BASE_IDX                                                               3
#define mmMPC_DWB0_MUX                                                                                 0x055c
#define mmMPC_DWB0_MUX_BASE_IDX                                                                        3


// addressBlock: dce_dc_mpc_mpc_ocsc_dispdec
// base address: 0x0
#define mmMPC_OUT0_MUX                                                                                 0x0580
#define mmMPC_OUT0_MUX_BASE_IDX                                                                        3
#define mmMPC_OUT0_DENORM_CONTROL                                                                      0x0581
#define mmMPC_OUT0_DENORM_CONTROL_BASE_IDX                                                             3
#define mmMPC_OUT0_DENORM_CLAMP_G_Y                                                                    0x0582
#define mmMPC_OUT0_DENORM_CLAMP_G_Y_BASE_IDX                                                           3
#define mmMPC_OUT0_DENORM_CLAMP_B_CB                                                                   0x0583
#define mmMPC_OUT0_DENORM_CLAMP_B_CB_BASE_IDX                                                          3
#define mmMPC_OUT1_MUX                                                                                 0x0584
#define mmMPC_OUT1_MUX_BASE_IDX                                                                        3
#define mmMPC_OUT1_DENORM_CONTROL                                                                      0x0585
#define mmMPC_OUT1_DENORM_CONTROL_BASE_IDX                                                             3
#define mmMPC_OUT1_DENORM_CLAMP_G_Y                                                                    0x0586
#define mmMPC_OUT1_DENORM_CLAMP_G_Y_BASE_IDX                                                           3
#define mmMPC_OUT1_DENORM_CLAMP_B_CB                                                                   0x0587
#define mmMPC_OUT1_DENORM_CLAMP_B_CB_BASE_IDX                                                          3
#define mmMPC_OUT_CSC_COEF_FORMAT                                                                      0x0598
#define mmMPC_OUT_CSC_COEF_FORMAT_BASE_IDX                                                             3
#define mmMPC_OUT0_CSC_MODE                                                                            0x0599
#define mmMPC_OUT0_CSC_MODE_BASE_IDX                                                                   3
#define mmMPC_OUT0_CSC_C11_C12_A                                                                       0x059a
#define mmMPC_OUT0_CSC_C11_C12_A_BASE_IDX                                                              3
#define mmMPC_OUT0_CSC_C33_C34_A                                                                       0x059f
#define mmMPC_OUT0_CSC_C33_C34_A_BASE_IDX                                                              3
#define mmMPC_OUT0_CSC_C11_C12_B                                                                       0x05a0
#define mmMPC_OUT0_CSC_C11_C12_B_BASE_IDX                                                              3
#define mmMPC_OUT0_CSC_C33_C34_B                                                                       0x05a5
#define mmMPC_OUT0_CSC_C33_C34_B_BASE_IDX                                                              3
#define mmMPC_OUT1_CSC_MODE                                                                            0x05a6
#define mmMPC_OUT1_CSC_MODE_BASE_IDX                                                                   3
#define mmMPC_OUT1_CSC_C11_C12_A                                                                       0x05a7
#define mmMPC_OUT1_CSC_C11_C12_A_BASE_IDX                                                              3
#define mmMPC_OUT1_CSC_C33_C34_A                                                                       0x05ac
#define mmMPC_OUT1_CSC_C33_C34_A_BASE_IDX                                                              3
#define mmMPC_OUT1_CSC_C11_C12_B                                                                       0x05ad
#define mmMPC_OUT1_CSC_C11_C12_B_BASE_IDX                                                              3
#define mmMPC_OUT1_CSC_C33_C34_B                                                                       0x05b2
#define mmMPC_OUT1_CSC_C33_C34_B_BASE_IDX                                                              3


// addressBlock: dce_dc_mpc_mpc_rmu_dispdec
// base address: 0x0
#define mmMPC_RMU_CONTROL                                                                              0x0680
#define mmMPC_RMU_CONTROL_BASE_IDX                                                                     3
#define mmMPC_RMU_MEM_PWR_CTRL                                                                         0x0681
#define mmMPC_RMU_MEM_PWR_CTRL_BASE_IDX                                                                3
#define mmMPC_RMU0_SHAPER_CONTROL                                                                      0x0682
#define mmMPC_RMU0_SHAPER_CONTROL_BASE_IDX                                                             3
#define mmMPC_RMU0_SHAPER_OFFSET_R                                                                     0x0683
#define mmMPC_RMU0_SHAPER_OFFSET_R_BASE_IDX                                                            3
#define mmMPC_RMU0_SHAPER_OFFSET_G                                                                     0x0684
#define mmMPC_RMU0_SHAPER_OFFSET_G_BASE_IDX                                                            3
#define mmMPC_RMU0_SHAPER_OFFSET_B                                                                     0x0685
#define mmMPC_RMU0_SHAPER_OFFSET_B_BASE_IDX                                                            3
#define mmMPC_RMU0_SHAPER_SCALE_R                                                                      0x0686
#define mmMPC_RMU0_SHAPER_SCALE_R_BASE_IDX                                                             3
#define mmMPC_RMU0_SHAPER_SCALE_G_B                                                                    0x0687
#define mmMPC_RMU0_SHAPER_SCALE_G_B_BASE_IDX                                                           3
#define mmMPC_RMU0_SHAPER_LUT_INDEX                                                                    0x0688
#define mmMPC_RMU0_SHAPER_LUT_INDEX_BASE_IDX                                                           3
#define mmMPC_RMU0_SHAPER_LUT_DATA                                                                     0x0689
#define mmMPC_RMU0_SHAPER_LUT_DATA_BASE_IDX                                                            3
#define mmMPC_RMU0_SHAPER_LUT_WRITE_EN_MASK                                                            0x068a
#define mmMPC_RMU0_SHAPER_LUT_WRITE_EN_MASK_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_START_CNTL_B                                                            0x068b
#define mmMPC_RMU0_SHAPER_RAMA_START_CNTL_B_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_START_CNTL_G                                                            0x068c
#define mmMPC_RMU0_SHAPER_RAMA_START_CNTL_G_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_START_CNTL_R                                                            0x068d
#define mmMPC_RMU0_SHAPER_RAMA_START_CNTL_R_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_END_CNTL_B                                                              0x068e
#define mmMPC_RMU0_SHAPER_RAMA_END_CNTL_B_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMA_END_CNTL_G                                                              0x068f
#define mmMPC_RMU0_SHAPER_RAMA_END_CNTL_G_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMA_END_CNTL_R                                                              0x0690
#define mmMPC_RMU0_SHAPER_RAMA_END_CNTL_R_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_0_1                                                              0x0691
#define mmMPC_RMU0_SHAPER_RAMA_REGION_0_1_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_2_3                                                              0x0692
#define mmMPC_RMU0_SHAPER_RAMA_REGION_2_3_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_4_5                                                              0x0693
#define mmMPC_RMU0_SHAPER_RAMA_REGION_4_5_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_6_7                                                              0x0694
#define mmMPC_RMU0_SHAPER_RAMA_REGION_6_7_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_8_9                                                              0x0695
#define mmMPC_RMU0_SHAPER_RAMA_REGION_8_9_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_10_11                                                            0x0696
#define mmMPC_RMU0_SHAPER_RAMA_REGION_10_11_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_12_13                                                            0x0697
#define mmMPC_RMU0_SHAPER_RAMA_REGION_12_13_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_14_15                                                            0x0698
#define mmMPC_RMU0_SHAPER_RAMA_REGION_14_15_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_16_17                                                            0x0699
#define mmMPC_RMU0_SHAPER_RAMA_REGION_16_17_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_18_19                                                            0x069a
#define mmMPC_RMU0_SHAPER_RAMA_REGION_18_19_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_20_21                                                            0x069b
#define mmMPC_RMU0_SHAPER_RAMA_REGION_20_21_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_22_23                                                            0x069c
#define mmMPC_RMU0_SHAPER_RAMA_REGION_22_23_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_24_25                                                            0x069d
#define mmMPC_RMU0_SHAPER_RAMA_REGION_24_25_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_26_27                                                            0x069e
#define mmMPC_RMU0_SHAPER_RAMA_REGION_26_27_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_28_29                                                            0x069f
#define mmMPC_RMU0_SHAPER_RAMA_REGION_28_29_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_30_31                                                            0x06a0
#define mmMPC_RMU0_SHAPER_RAMA_REGION_30_31_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMA_REGION_32_33                                                            0x06a1
#define mmMPC_RMU0_SHAPER_RAMA_REGION_32_33_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_START_CNTL_B                                                            0x06a2
#define mmMPC_RMU0_SHAPER_RAMB_START_CNTL_B_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_START_CNTL_G                                                            0x06a3
#define mmMPC_RMU0_SHAPER_RAMB_START_CNTL_G_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_START_CNTL_R                                                            0x06a4
#define mmMPC_RMU0_SHAPER_RAMB_START_CNTL_R_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_END_CNTL_B                                                              0x06a5
#define mmMPC_RMU0_SHAPER_RAMB_END_CNTL_B_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMB_END_CNTL_G                                                              0x06a6
#define mmMPC_RMU0_SHAPER_RAMB_END_CNTL_G_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMB_END_CNTL_R                                                              0x06a7
#define mmMPC_RMU0_SHAPER_RAMB_END_CNTL_R_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_0_1                                                              0x06a8
#define mmMPC_RMU0_SHAPER_RAMB_REGION_0_1_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_2_3                                                              0x06a9
#define mmMPC_RMU0_SHAPER_RAMB_REGION_2_3_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_4_5                                                              0x06aa
#define mmMPC_RMU0_SHAPER_RAMB_REGION_4_5_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_6_7                                                              0x06ab
#define mmMPC_RMU0_SHAPER_RAMB_REGION_6_7_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_8_9                                                              0x06ac
#define mmMPC_RMU0_SHAPER_RAMB_REGION_8_9_BASE_IDX                                                     3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_10_11                                                            0x06ad
#define mmMPC_RMU0_SHAPER_RAMB_REGION_10_11_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_12_13                                                            0x06ae
#define mmMPC_RMU0_SHAPER_RAMB_REGION_12_13_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_14_15                                                            0x06af
#define mmMPC_RMU0_SHAPER_RAMB_REGION_14_15_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_16_17                                                            0x06b0
#define mmMPC_RMU0_SHAPER_RAMB_REGION_16_17_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_18_19                                                            0x06b1
#define mmMPC_RMU0_SHAPER_RAMB_REGION_18_19_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_20_21                                                            0x06b2
#define mmMPC_RMU0_SHAPER_RAMB_REGION_20_21_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_22_23                                                            0x06b3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_22_23_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_24_25                                                            0x06b4
#define mmMPC_RMU0_SHAPER_RAMB_REGION_24_25_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_26_27                                                            0x06b5
#define mmMPC_RMU0_SHAPER_RAMB_REGION_26_27_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_28_29                                                            0x06b6
#define mmMPC_RMU0_SHAPER_RAMB_REGION_28_29_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_30_31                                                            0x06b7
#define mmMPC_RMU0_SHAPER_RAMB_REGION_30_31_BASE_IDX                                                   3
#define mmMPC_RMU0_SHAPER_RAMB_REGION_32_33                                                            0x06b8
#define mmMPC_RMU0_SHAPER_RAMB_REGION_32_33_BASE_IDX                                                   3
#define mmMPC_RMU0_3DLUT_MODE                                                                          0x06b9
#define mmMPC_RMU0_3DLUT_MODE_BASE_IDX                                                                 3
#define mmMPC_RMU0_3DLUT_INDEX                                                                         0x06ba
#define mmMPC_RMU0_3DLUT_INDEX_BASE_IDX                                                                3
#define mmMPC_RMU0_3DLUT_DATA                                                                          0x06bb
#define mmMPC_RMU0_3DLUT_DATA_BASE_IDX                                                                 3
#define mmMPC_RMU0_3DLUT_DATA_30BIT                                                                    0x06bc
#define mmMPC_RMU0_3DLUT_DATA_30BIT_BASE_IDX                                                           3
#define mmMPC_RMU0_3DLUT_READ_WRITE_CONTROL                                                            0x06bd
#define mmMPC_RMU0_3DLUT_READ_WRITE_CONTROL_BASE_IDX                                                   3
#define mmMPC_RMU0_3DLUT_OUT_NORM_FACTOR                                                               0x06be
#define mmMPC_RMU0_3DLUT_OUT_NORM_FACTOR_BASE_IDX                                                      3
#define mmMPC_RMU0_3DLUT_OUT_OFFSET_R                                                                  0x06bf
#define mmMPC_RMU0_3DLUT_OUT_OFFSET_R_BASE_IDX                                                         3
#define mmMPC_RMU0_3DLUT_OUT_OFFSET_G                                                                  0x06c0
#define mmMPC_RMU0_3DLUT_OUT_OFFSET_G_BASE_IDX                                                         3
#define mmMPC_RMU0_3DLUT_OUT_OFFSET_B                                                                  0x06c1
#define mmMPC_RMU0_3DLUT_OUT_OFFSET_B_BASE_IDX                                                         3
// addressBlock: dce_dc_mpc_mpc_dcperfmon_dc_perfmon_dispdec
// base address: 0x1901c


// addressBlock: dce_dc_hpo_hdmi_stream_enc0_afmt_afmt_dispdec
// base address: 0x2646c
#define mmAFMT2_AFMT_VBI_PACKET_CONTROL                                                                0x091c
#define mmAFMT2_AFMT_VBI_PACKET_CONTROL_BASE_IDX                                                       3
#define mmAFMT2_AFMT_AUDIO_PACKET_CONTROL2                                                             0x091d
#define mmAFMT2_AFMT_AUDIO_PACKET_CONTROL2_BASE_IDX                                                    3
#define mmAFMT2_AFMT_60958_0                                                                           0x0920
#define mmAFMT2_AFMT_60958_0_BASE_IDX                                                                  3
#define mmAFMT2_AFMT_60958_1                                                                           0x0921
#define mmAFMT2_AFMT_60958_1_BASE_IDX                                                                  3
#define mmAFMT2_AFMT_60958_2                                                                           0x0927
#define mmAFMT2_AFMT_60958_2_BASE_IDX                                                                  3
#define mmAFMT2_AFMT_AUDIO_PACKET_CONTROL                                                              0x092a
#define mmAFMT2_AFMT_AUDIO_PACKET_CONTROL_BASE_IDX                                                     3
#define mmAFMT2_AFMT_INFOFRAME_CONTROL0                                                                0x092b
#define mmAFMT2_AFMT_INFOFRAME_CONTROL0_BASE_IDX                                                       3
#define mmAFMT2_AFMT_AUDIO_SRC_CONTROL                                                                 0x092d
#define mmAFMT2_AFMT_AUDIO_SRC_CONTROL_BASE_IDX                                                        3
#define mmAFMT2_AFMT_MEM_PWR                                                                           0x092f
#define mmAFMT2_AFMT_MEM_PWR_BASE_IDX                                                                  3


// addressBlock: dce_dc_hpo_hdmi_stream_enc0_vpg_vpg_dispdec
// base address: 0x264c4
#define mmVPG2_VPG_GENERIC_PACKET_ACCESS_CTRL                                                          0x0931
#define mmVPG2_VPG_GENERIC_PACKET_ACCESS_CTRL_BASE_IDX                                                 3
#define mmVPG2_VPG_GENERIC_PACKET_DATA                                                                 0x0932
#define mmVPG2_VPG_GENERIC_PACKET_DATA_BASE_IDX                                                        3
#define mmVPG2_VPG_GSP_FRAME_UPDATE_CTRL                                                               0x0933
#define mmVPG2_VPG_GSP_FRAME_UPDATE_CTRL_BASE_IDX                                                      3
#define mmVPG2_VPG_GSP_IMMEDIATE_UPDATE_CTRL                                                           0x0934
#define mmVPG2_VPG_GSP_IMMEDIATE_UPDATE_CTRL_BASE_IDX                                                  3
#define mmVPG2_VPG_GENERIC_STATUS                                                                      0x0935
#define mmVPG2_VPG_GENERIC_STATUS_BASE_IDX                                                             3


// addressBlock: dce_dc_hpo_hdmi_stream_enc0_dme_dme_dispdec
// base address: 0x264f0
#define mmDME2_DME_CONTROL                                                                             0x093c
#define mmDME2_DME_CONTROL_BASE_IDX                                                                    3


// addressBlock: dce_dc_hpo_hpo_top_dispdec
// base address: 0x0
#define mmHPO_TOP_CLOCK_CONTROL                                                                        0x0e43
#define mmHPO_TOP_CLOCK_CONTROL_BASE_IDX                                                               3


// addressBlock: dce_dc_hpo_hpo_dcperfmon_dc_perfmon_dispdec
// base address: 0x1a698


// addressBlock: dce_dc_opp_abm0_dispdec
// base address: 0x0
#define mmABM0_BL1_PWM_USER_LEVEL                                                                      0x0e7b
#define mmABM0_BL1_PWM_USER_LEVEL_BASE_IDX                                                             3
#define mmABM0_BL1_PWM_TARGET_ABM_LEVEL                                                                0x0e7c
#define mmABM0_BL1_PWM_TARGET_ABM_LEVEL_BASE_IDX                                                       3
#define mmABM0_BL1_PWM_CURRENT_ABM_LEVEL                                                               0x0e7d
#define mmABM0_BL1_PWM_CURRENT_ABM_LEVEL_BASE_IDX                                                      3
#define mmABM0_BL1_PWM_BL_UPDATE_SAMPLE_RATE                                                           0x0e81
#define mmABM0_BL1_PWM_BL_UPDATE_SAMPLE_RATE_BASE_IDX                                                  3
#define mmABM0_DC_ABM1_IPCSC_COEFF_SEL                                                                 0x0e84
#define mmABM0_DC_ABM1_IPCSC_COEFF_SEL_BASE_IDX                                                        3
#define mmABM0_DC_ABM1_ACE_OFFSET_SLOPE_0                                                              0x0e85
#define mmABM0_DC_ABM1_ACE_OFFSET_SLOPE_0_BASE_IDX                                                     3
#define mmABM0_DC_ABM1_ACE_THRES_12                                                                    0x0e8a
#define mmABM0_DC_ABM1_ACE_THRES_12_BASE_IDX                                                           3
#define mmABM0_DC_ABM1_HGLS_REG_READ_PROGRESS                                                          0x0e8e
#define mmABM0_DC_ABM1_HGLS_REG_READ_PROGRESS_BASE_IDX                                                 3
#define mmABM0_DC_ABM1_HG_MISC_CTRL                                                                    0x0e8f
#define mmABM0_DC_ABM1_HG_MISC_CTRL_BASE_IDX                                                           3
#define mmABM0_DC_ABM1_LS_MIN_MAX_PIXEL_VALUE_THRES                                                    0x0e94
#define mmABM0_DC_ABM1_LS_MIN_MAX_PIXEL_VALUE_THRES_BASE_IDX                                           3
#define mmABM0_DC_ABM1_HG_SAMPLE_RATE                                                                  0x0e97
#define mmABM0_DC_ABM1_HG_SAMPLE_RATE_BASE_IDX                                                         3
#define mmABM0_DC_ABM1_LS_SAMPLE_RATE                                                                  0x0e98
#define mmABM0_DC_ABM1_LS_SAMPLE_RATE_BASE_IDX                                                         3


// addressBlock: dce_dc_opp_abm1_dispdec
// base address: 0x104
#define mmABM1_BL1_PWM_USER_LEVEL                                                                      0x0ebc
#define mmABM1_BL1_PWM_USER_LEVEL_BASE_IDX                                                             3
#define mmABM1_BL1_PWM_TARGET_ABM_LEVEL                                                                0x0ebd
#define mmABM1_BL1_PWM_TARGET_ABM_LEVEL_BASE_IDX                                                       3
#define mmABM1_BL1_PWM_CURRENT_ABM_LEVEL                                                               0x0ebe
#define mmABM1_BL1_PWM_CURRENT_ABM_LEVEL_BASE_IDX                                                      3
#define mmABM1_BL1_PWM_BL_UPDATE_SAMPLE_RATE                                                           0x0ec2
#define mmABM1_BL1_PWM_BL_UPDATE_SAMPLE_RATE_BASE_IDX                                                  3
#define mmABM1_DC_ABM1_IPCSC_COEFF_SEL                                                                 0x0ec5
#define mmABM1_DC_ABM1_IPCSC_COEFF_SEL_BASE_IDX                                                        3
#define mmABM1_DC_ABM1_ACE_OFFSET_SLOPE_0                                                              0x0ec6
#define mmABM1_DC_ABM1_ACE_OFFSET_SLOPE_0_BASE_IDX                                                     3
#define mmABM1_DC_ABM1_ACE_THRES_12                                                                    0x0ecb
#define mmABM1_DC_ABM1_ACE_THRES_12_BASE_IDX                                                           3
#define mmABM1_DC_ABM1_HGLS_REG_READ_PROGRESS                                                          0x0ecf
#define mmABM1_DC_ABM1_HGLS_REG_READ_PROGRESS_BASE_IDX                                                 3
#define mmABM1_DC_ABM1_HG_MISC_CTRL                                                                    0x0ed0
#define mmABM1_DC_ABM1_HG_MISC_CTRL_BASE_IDX                                                           3
#define mmABM1_DC_ABM1_LS_MIN_MAX_PIXEL_VALUE_THRES                                                    0x0ed5
#define mmABM1_DC_ABM1_LS_MIN_MAX_PIXEL_VALUE_THRES_BASE_IDX                                           3
#define mmABM1_DC_ABM1_HG_SAMPLE_RATE                                                                  0x0ed8
#define mmABM1_DC_ABM1_HG_SAMPLE_RATE_BASE_IDX                                                         3
#define mmABM1_DC_ABM1_LS_SAMPLE_RATE                                                                  0x0ed9
#define mmABM1_DC_ABM1_LS_SAMPLE_RATE_BASE_IDX                                                         3


// addressBlock: dce_dc_hda_azcontroller_azdec
// base address: 0x0


// addressBlock: dce_dc_hda_azendpoint_azdec
// base address: 0x0


// addressBlock: dce_dc_hda_azinputendpoint_azdec
// base address: 0x0



// addressBlock: vga_vgaseqind
// base address: 0x0


// addressBlock: vga_vgacrtind
// base address: 0x0


// addressBlock: vga_vgagrphind
// base address: 0x0


// addressBlock: vga_vgaattrind
// base address: 0x0


// addressBlock: azendpoint_f2codecind
// base address: 0x0


// addressBlock: azendpoint_descriptorind
// base address: 0x0


// addressBlock: azendpoint_sinkinfoind
// base address: 0x0


// addressBlock: azf0controller_azinputcrc0resultind
// base address: 0x0


// addressBlock: azf0controller_azinputcrc1resultind
// base address: 0x0


// addressBlock: azf0controller_azcrc0resultind
// base address: 0x0


// addressBlock: azf0controller_azcrc1resultind
// base address: 0x0


// addressBlock: azinputendpoint_f2codecind
// base address: 0x0


// addressBlock: azroot_f2codecind
// base address: 0x0


// addressBlock: azf0stream0_streamind
// base address: 0x0


// addressBlock: azf0stream1_streamind
// base address: 0x0


// addressBlock: azf0stream2_streamind
// base address: 0x0


// addressBlock: azf0stream3_streamind
// base address: 0x0


// addressBlock: azf0stream4_streamind
// base address: 0x0


// addressBlock: azf0stream5_streamind
// base address: 0x0


// addressBlock: azf0stream6_streamind
// base address: 0x0


// addressBlock: azf0stream7_streamind
// base address: 0x0


// addressBlock: azf0stream8_streamind
// base address: 0x0


// addressBlock: azf0stream9_streamind
// base address: 0x0


// addressBlock: azf0stream10_streamind
// base address: 0x0


// addressBlock: azf0stream11_streamind
// base address: 0x0


// addressBlock: azf0stream12_streamind
// base address: 0x0


// addressBlock: azf0stream13_streamind
// base address: 0x0


// addressBlock: azf0stream14_streamind
// base address: 0x0


// addressBlock: azf0stream15_streamind
// base address: 0x0


// addressBlock: azf0endpoint0_endpointind
// base address: 0x0


// addressBlock: azf0endpoint1_endpointind
// base address: 0x0


// addressBlock: azf0endpoint2_endpointind
// base address: 0x0


// addressBlock: azf0endpoint3_endpointind
// base address: 0x0


// addressBlock: azf0endpoint4_endpointind
// base address: 0x0


// addressBlock: azf0endpoint5_endpointind
// base address: 0x0


// addressBlock: azf0endpoint6_endpointind
// base address: 0x0


// addressBlock: azf0endpoint7_endpointind
// base address: 0x0


// addressBlock: azf0inputendpoint0_inputendpointind
// base address: 0x0


// addressBlock: azf0inputendpoint1_inputendpointind
// base address: 0x0


// addressBlock: azf0inputendpoint2_inputendpointind
// base address: 0x0


// addressBlock: azf0inputendpoint3_inputendpointind
// base address: 0x0


// addressBlock: azf0inputendpoint4_inputendpointind
// base address: 0x0


// addressBlock: azf0inputendpoint5_inputendpointind
// base address: 0x0


// addressBlock: azf0inputendpoint6_inputendpointind
// base address: 0x0


// addressBlock: azf0inputendpoint7_inputendpointind
// base address: 0x0

#endif
