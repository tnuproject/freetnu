/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/smuio/smuio_13_0_2_sh_mask.h. */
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
 *
 */
#ifndef _smuio_13_0_2_SH_MASK_HEADER


// addressBlock: smuio_smuio_SmuSmuioDec
//SMUSVI0_TEL_PLANE0
#define SMUSVI0_TEL_PLANE0__SVI0_PLANE0_VDDCOR__SHIFT                                                         0x10
#define SMUSVI0_TEL_PLANE0__SVI0_PLANE0_VDDCOR_MASK                                                           0x01FF0000L
//SMUSVI0_PLANE0_CURRENTVID
#define SMUSVI0_PLANE0_CURRENTVID__CURRENT_SVI0_PLANE0_VID__SHIFT                                             0x18
#define SMUSVI0_PLANE0_CURRENTVID__CURRENT_SVI0_PLANE0_VID_MASK                                               0xFF000000L
//SMUIO_MCM_CONFIG
#define SMUIO_MCM_CONFIG__DIE_ID__SHIFT                                                                       0x0
#define SMUIO_MCM_CONFIG__PKG_TYPE__SHIFT                                                                     0x1
#define SMUIO_MCM_CONFIG__SOCKET_ID__SHIFT                                                                    0x4
#define SMUIO_MCM_CONFIG__TOPOLOGY_ID__SHIFT                                                                  0xa
#define SMUIO_MCM_CONFIG__DIE_ID_MASK                                                                         0x00000001L
#define SMUIO_MCM_CONFIG__PKG_TYPE_MASK                                                                       0x0000000EL
#define SMUIO_MCM_CONFIG__SOCKET_ID_MASK                                                                      0x000000F0L
#define SMUIO_MCM_CONFIG__TOPOLOGY_ID_MASK                                                                    0x00007C00L
//CKSVII2C_IC_CON
#define CKSVII2C_IC_CON__IC_MASTER_MODE__SHIFT                                                                0x0
#define CKSVII2C_IC_CON__IC_MAX_SPEED_MODE__SHIFT                                                             0x1
#define CKSVII2C_IC_CON__IC_10BITADDR_SLAVE__SHIFT                                                            0x3
#define CKSVII2C_IC_CON__IC_10BITADDR_MASTER__SHIFT                                                           0x4
#define CKSVII2C_IC_CON__IC_RESTART_EN__SHIFT                                                                 0x5
#define CKSVII2C_IC_CON__IC_SLAVE_DISABLE__SHIFT                                                              0x6
#define CKSVII2C_IC_CON__IC_MASTER_MODE_MASK                                                                  0x00000001L
#define CKSVII2C_IC_CON__IC_MAX_SPEED_MODE_MASK                                                               0x00000006L
#define CKSVII2C_IC_CON__IC_10BITADDR_SLAVE_MASK                                                              0x00000008L
#define CKSVII2C_IC_CON__IC_10BITADDR_MASTER_MASK                                                             0x00000010L
#define CKSVII2C_IC_CON__IC_RESTART_EN_MASK                                                                   0x00000020L
#define CKSVII2C_IC_CON__IC_SLAVE_DISABLE_MASK                                                                0x00000040L
//CKSVII2C_IC_TAR
//CKSVII2C_IC_SAR
//CKSVII2C_IC_HS_MADDR
//CKSVII2C_IC_DATA_CMD
#define CKSVII2C_IC_DATA_CMD__DAT__SHIFT                                                                      0x0
#define CKSVII2C_IC_DATA_CMD__CMD__SHIFT                                                                      0x8
#define CKSVII2C_IC_DATA_CMD__STOP__SHIFT                                                                     0x9
#define CKSVII2C_IC_DATA_CMD__RESTART__SHIFT                                                                  0xa
#define CKSVII2C_IC_DATA_CMD__DAT_MASK                                                                        0x000000FFL
#define CKSVII2C_IC_DATA_CMD__CMD_MASK                                                                        0x00000100L
#define CKSVII2C_IC_DATA_CMD__STOP_MASK                                                                       0x00000200L
#define CKSVII2C_IC_DATA_CMD__RESTART_MASK                                                                    0x00000400L
//CKSVII2C_IC_SS_SCL_HCNT
//CKSVII2C_IC_SS_SCL_LCNT
//CKSVII2C_IC_FS_SCL_HCNT
//CKSVII2C_IC_FS_SCL_LCNT
//CKSVII2C_IC_HS_SCL_HCNT
//CKSVII2C_IC_HS_SCL_LCNT
//CKSVII2C_IC_INTR_STAT
#define CKSVII2C_IC_INTR_STAT__R_TX_ABRT__SHIFT                                                               0x6
#define CKSVII2C_IC_INTR_STAT__R_TX_ABRT_MASK                                                                 0x00000040L
//CKSVII2C_IC_INTR_MASK
//CKSVII2C_IC_RAW_INTR_STAT
//CKSVII2C_IC_RX_TL
//CKSVII2C_IC_TX_TL
//CKSVII2C_IC_CLR_INTR
//CKSVII2C_IC_CLR_RX_UNDER
//CKSVII2C_IC_CLR_RX_OVER
//CKSVII2C_IC_CLR_TX_OVER
//CKSVII2C_IC_CLR_RD_REQ
//CKSVII2C_IC_CLR_TX_ABRT
//CKSVII2C_IC_CLR_RX_DONE
//CKSVII2C_IC_CLR_ACTIVITY
//CKSVII2C_IC_CLR_STOP_DET
//CKSVII2C_IC_CLR_START_DET
//CKSVII2C_IC_CLR_GEN_CALL
//CKSVII2C_IC_ENABLE
#define CKSVII2C_IC_ENABLE__ENABLE__SHIFT                                                                     0x0
#define CKSVII2C_IC_ENABLE__ABORT__SHIFT                                                                      0x1
#define CKSVII2C_IC_ENABLE__ENABLE_MASK                                                                       0x00000001L
#define CKSVII2C_IC_ENABLE__ABORT_MASK                                                                        0x00000002L
//CKSVII2C_IC_STATUS
#define CKSVII2C_IC_STATUS__TFNF__SHIFT                                                                       0x1
#define CKSVII2C_IC_STATUS__TFE__SHIFT                                                                        0x2
#define CKSVII2C_IC_STATUS__RFNE__SHIFT                                                                       0x3
#define CKSVII2C_IC_STATUS__TFNF_MASK                                                                         0x00000002L
#define CKSVII2C_IC_STATUS__TFE_MASK                                                                          0x00000004L
#define CKSVII2C_IC_STATUS__RFNE_MASK                                                                         0x00000008L
//CKSVII2C_IC_TXFLR
//CKSVII2C_IC_RXFLR
//CKSVII2C_IC_SDA_HOLD
//CKSVII2C_IC_TX_ABRT_SOURCE
//CKSVII2C_IC_SLV_DATA_NACK_ONLY
//CKSVII2C_IC_DMA_CR
//CKSVII2C_IC_DMA_TDLR
//CKSVII2C_IC_DMA_RDLR
//CKSVII2C_IC_SDA_SETUP
//CKSVII2C_IC_ACK_GENERAL_CALL
//CKSVII2C_IC_ENABLE_STATUS
#define CKSVII2C_IC_ENABLE_STATUS__IC_EN__SHIFT                                                               0x0
#define CKSVII2C_IC_ENABLE_STATUS__IC_EN_MASK                                                                 0x00000001L
//CKSVII2C_IC_FS_SPKLEN
//CKSVII2C_IC_HS_SPKLEN
//CKSVII2C_IC_CLR_RESTART_DET
//CKSVII2C_IC_COMP_PARAM_1
//CKSVII2C_IC_COMP_VERSION
//CKSVII2C_IC_COMP_TYPE
//CKSVII2C1_IC_CON
//CKSVII2C1_IC_TAR
//CKSVII2C1_IC_SAR
//CKSVII2C1_IC_HS_MADDR
//CKSVII2C1_IC_DATA_CMD
//CKSVII2C1_IC_SS_SCL_HCNT
//CKSVII2C1_IC_SS_SCL_LCNT
//CKSVII2C1_IC_FS_SCL_HCNT
//CKSVII2C1_IC_FS_SCL_LCNT
//CKSVII2C1_IC_HS_SCL_HCNT
//CKSVII2C1_IC_HS_SCL_LCNT
//CKSVII2C1_IC_INTR_STAT
//CKSVII2C1_IC_INTR_MASK
//CKSVII2C1_IC_RAW_INTR_STAT
//CKSVII2C1_IC_RX_TL
//CKSVII2C1_IC_TX_TL
//CKSVII2C1_IC_CLR_INTR
//CKSVII2C1_IC_CLR_RX_UNDER
//CKSVII2C1_IC_CLR_RX_OVER
//CKSVII2C1_IC_CLR_TX_OVER
//CKSVII2C1_IC_CLR_RD_REQ
//CKSVII2C1_IC_CLR_TX_ABRT
//CKSVII2C1_IC_CLR_RX_DONE
//CKSVII2C1_IC_CLR_ACTIVITY
//CKSVII2C1_IC_CLR_STOP_DET
//CKSVII2C1_IC_CLR_START_DET
//CKSVII2C1_IC_CLR_GEN_CALL
//CKSVII2C1_IC_ENABLE
//CKSVII2C1_IC_STATUS
//CKSVII2C1_IC_TXFLR
//CKSVII2C1_IC_RXFLR
//CKSVII2C1_IC_SDA_HOLD
//CKSVII2C1_IC_TX_ABRT_SOURCE
//CKSVII2C1_IC_SLV_DATA_NACK_ONLY
//CKSVII2C1_IC_DMA_CR
//CKSVII2C1_IC_DMA_TDLR
//CKSVII2C1_IC_DMA_RDLR
//CKSVII2C1_IC_SDA_SETUP
//CKSVII2C1_IC_ACK_GENERAL_CALL
//CKSVII2C1_IC_ENABLE_STATUS
//CKSVII2C1_IC_FS_SPKLEN
//CKSVII2C1_IC_HS_SPKLEN
//CKSVII2C1_IC_CLR_RESTART_DET
//CKSVII2C1_IC_COMP_PARAM_1
//CKSVII2C1_IC_COMP_VERSION
//CKSVII2C1_IC_COMP_TYPE
//SMUIO_MP_RESET_INTR
//SMUIO_SOC_HALT
//SMUIO_PWRMGT
#define SMUIO_PWRMGT__i2c_clk_gate_en__SHIFT                                                                  0x0
#define SMUIO_PWRMGT__i2c_clk_gate_en_MASK                                                                    0x00000001L
//SMUIO_GFX_MISC_CNTL
#define SMUIO_GFX_MISC_CNTL__SMU_GFX_cold_vs_gfxoff__SHIFT                                                    0x0
#define SMUIO_GFX_MISC_CNTL__SMU_GFX_cold_vs_gfxoff_MASK                                                      0x00000001L
//ROM_CNTL
//PAGE_MIRROR_CNTL
//ROM_STATUS
//CGTT_ROM_CLK_CTRL0
#define CGTT_ROM_CLK_CTRL0__SOFT_OVERRIDE1_MASK                                                               0x40000000L
#define CGTT_ROM_CLK_CTRL0__SOFT_OVERRIDE0_MASK                                                               0x80000000L
//ROM_INDEX
//ROM_DATA
//ROM_START
//ROM_SW_CNTL
//ROM_SW_STATUS
//ROM_SW_COMMAND
//ROM_SW_DATA_1
//ROM_SW_DATA_2
//ROM_SW_DATA_3
//ROM_SW_DATA_4
//ROM_SW_DATA_5
//ROM_SW_DATA_6
//ROM_SW_DATA_7
//ROM_SW_DATA_8
//ROM_SW_DATA_9
//ROM_SW_DATA_10
//ROM_SW_DATA_11
//ROM_SW_DATA_12
//ROM_SW_DATA_13
//ROM_SW_DATA_14
//ROM_SW_DATA_15
//ROM_SW_DATA_16
//ROM_SW_DATA_17
//ROM_SW_DATA_18
//ROM_SW_DATA_19
//ROM_SW_DATA_20
//ROM_SW_DATA_21
//ROM_SW_DATA_22
//ROM_SW_DATA_23
//ROM_SW_DATA_24
//ROM_SW_DATA_25
//ROM_SW_DATA_26
//ROM_SW_DATA_27
//ROM_SW_DATA_28
//ROM_SW_DATA_29
//ROM_SW_DATA_30
//ROM_SW_DATA_31
//ROM_SW_DATA_32
//ROM_SW_DATA_33
//ROM_SW_DATA_34
//ROM_SW_DATA_35
//ROM_SW_DATA_36
//ROM_SW_DATA_37
//ROM_SW_DATA_38
//ROM_SW_DATA_39
//ROM_SW_DATA_40
//ROM_SW_DATA_41
//ROM_SW_DATA_42
//ROM_SW_DATA_43
//ROM_SW_DATA_44
//ROM_SW_DATA_45
//ROM_SW_DATA_46
//ROM_SW_DATA_47
//ROM_SW_DATA_48
//ROM_SW_DATA_49
//ROM_SW_DATA_50
//ROM_SW_DATA_51
//ROM_SW_DATA_52
//ROM_SW_DATA_53
//ROM_SW_DATA_54
//ROM_SW_DATA_55
//ROM_SW_DATA_56
//ROM_SW_DATA_57
//ROM_SW_DATA_58
//ROM_SW_DATA_59
//ROM_SW_DATA_60
//ROM_SW_DATA_61
//ROM_SW_DATA_62
//ROM_SW_DATA_63
//ROM_SW_DATA_64
//SMU_GPIOPAD_SW_INT_STAT
//SMU_GPIOPAD_MASK
//SMU_GPIOPAD_A
//SMU_GPIOPAD_TXIMPSEL
//SMU_GPIOPAD_EN
//SMU_GPIOPAD_Y
//SMU_GPIOPAD_RXEN
//SMU_GPIOPAD_RCVR_SEL0
//SMU_GPIOPAD_RCVR_SEL1
//SMU_GPIOPAD_PU_EN
//SMU_GPIOPAD_PD_EN
//SMU_GPIOPAD_PINSTRAPS
//DFT_PINSTRAPS
//SMU_GPIOPAD_INT_STAT_EN
//SMU_GPIOPAD_INT_STAT
//SMU_GPIOPAD_INT_STAT_AK
//SMU_GPIOPAD_INT_EN
//SMU_GPIOPAD_INT_TYPE
//SMU_GPIOPAD_INT_POLARITY
//ROM_CC_BIF_PINSTRAP
//IO_SMUIO_PINSTRAP
//SMUIO_PCC_CONTROL
//SMUIO_PCC_GPIO_SELECT
//SMUIO_GPIO_INT0_SELECT
//SMUIO_GPIO_INT1_SELECT
//SMUIO_GPIO_INT2_SELECT
//SMUIO_GPIO_INT3_SELECT
//SMU_GPIOPAD_MP_INT0_STAT
//SMU_GPIOPAD_MP_INT1_STAT
//SMU_GPIOPAD_MP_INT2_STAT
//SMU_GPIOPAD_MP_INT3_STAT
//SMIO_INDEX
//S0_VID_SMIO_CNTL
//S1_VID_SMIO_CNTL
//OPEN_DRAIN_SELECT
//SMIO_ENABLE
//SMU_GPIOPAD_S0
//SMU_GPIOPAD_S1
//SMU_GPIOPAD_SCL_EN
//SMU_GPIOPAD_SDA_EN
//SMU_GPIOPAD_SCHMEN


// addressBlock: smuio_smuio_pwr_SmuSmuioDec
//IP_DISCOVERY_VERSION
//SOC_GAP_PWROK
//GFX_GAP_PWROK
//PWROK_REFCLK_GAP_CYCLES
//GOLDEN_TSC_INCREMENT_UPPER
//GOLDEN_TSC_INCREMENT_LOWER
//GOLDEN_TSC_COUNT_UPPER
//GOLDEN_TSC_COUNT_LOWER
//SOC_GOLDEN_TSC_SHADOW_UPPER
//SOC_GOLDEN_TSC_SHADOW_LOWER
//GFX_GOLDEN_TSC_SHADOW_UPPER
//GFX_GOLDEN_TSC_SHADOW_LOWER
//SCRATCH_REGISTER0
//SCRATCH_REGISTER1
//SCRATCH_REGISTER2
//SCRATCH_REGISTER3
//SCRATCH_REGISTER4
//SCRATCH_REGISTER5
//SCRATCH_REGISTER6
//SCRATCH_REGISTER7
//PWR_DISP_TIMER_CONTROL
//PWR_DISP_TIMER_DEBUG
//PWR_DISP_TIMER2_CONTROL
//PWR_DISP_TIMER2_DEBUG
//PWR_DISP_TIMER_GLOBAL_CONTROL
//PWR_IH_CONTROL

#endif
