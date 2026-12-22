/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/pcie/pcie_6_1_0_sh_mask.h. */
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
#ifndef _pcie_6_1_0_SH_MASK_HEADER


// addressBlock: pcie_container_pcs0_pcie_lcu_pcie_pcs_prime_pcie_master_x1_xx16_pcs_prime_dir
//DXIO_HWDID
//DXIO_LINKAGE_LANEGRP
//DXIO_LINKAGE_KPDMX
//DXIO_LINKAGE_KPMX
//DXIO_LINKAGE_KPFIFO
//DXIO_LINKAGE_KPNP
//MAC_CAPABILITIES1
//MAC_CAPABILITIES2


// addressBlock: pcie_container_pcie0_pswuscfg0_cfgdecp
//COMMAND
//STATUS
//LATENCY
//HEADER
//PCIE_LANE_ERROR_STATUS
//PCIE_LANE_0_EQUALIZATION_CNTL
//PCIE_LANE_1_EQUALIZATION_CNTL
//PCIE_LANE_2_EQUALIZATION_CNTL
//PCIE_LANE_3_EQUALIZATION_CNTL
//PCIE_LANE_4_EQUALIZATION_CNTL
//PCIE_LANE_5_EQUALIZATION_CNTL
//PCIE_LANE_6_EQUALIZATION_CNTL
//PCIE_LANE_7_EQUALIZATION_CNTL
//PCIE_LANE_8_EQUALIZATION_CNTL
//PCIE_LANE_9_EQUALIZATION_CNTL
//PCIE_LANE_10_EQUALIZATION_CNTL
//PCIE_LANE_11_EQUALIZATION_CNTL
//PCIE_LANE_12_EQUALIZATION_CNTL
//PCIE_LANE_13_EQUALIZATION_CNTL
//PCIE_LANE_14_EQUALIZATION_CNTL
//PCIE_LANE_15_EQUALIZATION_CNTL
//PCIE_LTR_ENH_CAP_LIST
//PCIE_LTR_CAP
//PCIE_L1_PM_SUB_CAP_LIST
//PCIE_L1_PM_SUB_CAP
//PCIE_L1_PM_SUB_CNTL
#define PCIE_L1_PM_SUB_CNTL__PCI_PM_L1_2_EN_MASK                                                              0x00000001L
#define PCIE_L1_PM_SUB_CNTL__PCI_PM_L1_1_EN_MASK                                                              0x00000002L
#define PCIE_L1_PM_SUB_CNTL__ASPM_L1_2_EN_MASK                                                                0x00000004L
#define PCIE_L1_PM_SUB_CNTL__ASPM_L1_1_EN_MASK                                                                0x00000008L
//PCIE_L1_PM_SUB_CNTL2
//PCIE_MARGINING_ENH_CAP_LIST


// addressBlock: pcie_container_pcie0_pswusp0_pciedir_p
//PCIEP_RESERVED
//PCIEP_SCRATCH
//PCIEP_PORT_CNTL
//PCIE_TX_REQUESTER_ID
//PCIE_P_PORT_LANE_STATUS
//PCIE_ERR_CNTL
//PCIE_RX_CNTL
//PCIE_RX_EXPECTED_SEQNUM
//PCIE_RX_VENDOR_SPECIFIC
//PCIE_RX_CNTL3
//PCIE_RX_CREDITS_ALLOCATED_P
//PCIE_RX_CREDITS_ALLOCATED_NP
//PCIE_RX_CREDITS_ALLOCATED_CPL
//PCIEP_ERROR_INJECT_PHYSICAL
//PCIEP_ERROR_INJECT_TRANSACTION
//PCIEP_NAK_COUNTER
//PCIE_LC_CNTL
#define PCIE_LC_CNTL__LC_L0S_INACTIVITY__SHIFT                                                                0x8
#define PCIE_LC_CNTL__LC_L1_INACTIVITY__SHIFT                                                                 0xc
#define PCIE_LC_CNTL__LC_PMI_TO_L1_DIS__SHIFT                                                                 0x10
#define PCIE_LC_CNTL__LC_L0S_INACTIVITY_MASK                                                                  0x00000F00L
#define PCIE_LC_CNTL__LC_L1_INACTIVITY_MASK                                                                   0x0000F000L
#define PCIE_LC_CNTL__LC_PMI_TO_L1_DIS_MASK                                                                   0x00010000L
#define PCIE_LC_CNTL__LC_DELAY_L1_EXIT_MASK                                                                   0x10000000L
//PCIE_LC_TRAINING_CNTL
#define PCIE_LC_TRAINING_CNTL__LC_DISABLE_TRAINING_BIT_ARCH_MASK                                              0x00002000L
//PCIE_LC_LINK_WIDTH_CNTL
#define PCIE_LC_LINK_WIDTH_CNTL__LC_LINK_WIDTH_RD__SHIFT                                                      0x4
#define PCIE_LC_LINK_WIDTH_CNTL__LC_LINK_WIDTH_RD_MASK                                                        0x00000070L
#define PCIE_LC_LINK_WIDTH_CNTL__LC_L1_RECONFIG_EN_MASK                                                       0x00020000L
#define PCIE_LC_LINK_WIDTH_CNTL__LC_DYN_LANES_PWR_STATE_MASK                                                  0x00600000L
//PCIE_LC_N_FTS_CNTL
#define PCIE_LC_N_FTS_CNTL__LC_XMIT_N_FTS__SHIFT                                                              0x0
#define PCIE_LC_N_FTS_CNTL__LC_XMIT_N_FTS_MASK                                                                0x000000FFL
#define PCIE_LC_N_FTS_CNTL__LC_XMIT_N_FTS_OVERRIDE_EN_MASK                                                    0x00000100L
#define PCIE_LC_N_FTS_CNTL__LC_N_FTS_MASK                                                                     0xFF000000L
//PCIE_LC_SPEED_CNTL
#define PCIE_LC_SPEED_CNTL__LC_CURRENT_DATA_RATE__SHIFT                                                       0x5
#define PCIE_LC_SPEED_CNTL__LC_CURRENT_DATA_RATE_MASK                                                         0x000000E0L
//PCIE_LC_STATE0
//PCIE_LC_STATE1
//PCIE_LC_STATE2
//PCIE_LC_STATE3
//PCIE_LC_STATE4
//PCIE_LC_STATE5
//PCIE_LC_LINK_MANAGEMENT_CNTL2
//PCIE_LC_CNTL2
#define PCIE_LC_CNTL2__LC_ALLOW_PDWN_IN_L1_MASK                                                               0x00020000L
#define PCIE_LC_CNTL2__LC_ALLOW_PDWN_IN_L23_MASK                                                              0x00040000L
#define PCIE_LC_CNTL2__LC_RCV_L0_TO_RCV_L0S_DIS_MASK                                                          0x00200000L
//PCIE_LC_BW_CHANGE_CNTL
//PCIE_LC_CDR_CNTL
//PCIE_LC_LANE_CNTL
//PCIE_LC_CNTL3
#define PCIE_LC_CNTL3__LC_DSC_DONT_ENTER_L23_AFTER_PME_ACK_MASK                                               0x00800000L
#define PCIE_LC_CNTL3__LC_GO_TO_RECOVERY_MASK                                                                 0x40000000L
//PCIE_LC_CNTL4
#define PCIE_LC_CNTL4__LC_L1_POWERDOWN_MASK                                                                   0x00000010L
//PCIE_LC_CNTL5
//PCIE_LC_FORCE_COEFF
//PCIE_LC_BEST_EQ_SETTINGS
//PCIE_LC_FORCE_EQ_REQ_COEFF
//PCIE_LC_CNTL6
#define PCIE_LC_CNTL6__LC_SPC_MODE_8GT__SHIFT                                                                 0x4
#define PCIE_LC_CNTL6__LC_SPC_MODE_8GT_MASK                                                                   0x00000030L
//PCIE_LC_CNTL7
#define PCIE_LC_CNTL7__LC_NBIF_ASPM_INPUT_EN_MASK                                                             0x00000010L
//PCIE_LC_LINK_MANAGEMENT_STATUS
//PCIE_LC_LINK_MANAGEMENT_MASK
//PCIE_LC_LINK_MANAGEMENT_CNTL
//PCIEP_STRAP_LC
//PCIEP_STRAP_MISC
//PCIEP_STRAP_LC2
//PCIE_LC_L1_PM_SUBSTATE
#define PCIE_LC_L1_PM_SUBSTATE__LC_L1_SUBSTATES_OVERRIDE_EN_MASK                                              0x00000001L
#define PCIE_LC_L1_PM_SUBSTATE__LC_PCI_PM_L1_2_OVERRIDE_MASK                                                  0x00000002L
#define PCIE_LC_L1_PM_SUBSTATE__LC_PCI_PM_L1_1_OVERRIDE_MASK                                                  0x00000004L
#define PCIE_LC_L1_PM_SUBSTATE__LC_ASPM_L1_2_OVERRIDE_MASK                                                    0x00000008L
#define PCIE_LC_L1_PM_SUBSTATE__LC_ASPM_L1_1_OVERRIDE_MASK                                                    0x00000010L
//PCIE_LC_L1_PM_SUBSTATE2
//PCIE_LC_L1_PM_SUBSTATE3
//PCIE_LC_L1_PM_SUBSTATE4
//PCIE_LC_L1_PM_SUBSTATE5
//PCIEP_BCH_ECC_CNTL
//PCIE_LC_CNTL8
//PCIE_LC_CNTL9
//PCIE_LC_FORCE_COEFF2
//PCIE_LC_FORCE_EQ_REQ_COEFF2
//PCIE_LC_FINE_GRAIN_CLK_GATE_OVERRIDES
//PCIE_LC_CNTL10
//PCIE_LC_EQ_CNTL_8GT
//PCIE_LC_EQ_CNTL_16GT
//PCIE_LC_SAVE_RESTORE_1
//PCIE_LC_SAVE_RESTORE_2
//PCIE_LC_SAVE_RESTORE_3
//PCIE_LC_EQ_CNTL_32GT
//PCIE_LC_PRESET_MASK_CNTL
//PCIE_LC_RXRECOVER_RXSTANDBY_CNTL
#define PCIE_LC_RXRECOVER_RXSTANDBY_CNTL__LC_RX_L0S_STANDBY_EN_MASK                                           0x00010000L
//PCIE_LC_CNTL11
//PCIE_LC_CNTL12
//PCIE_LC_SPEED_CNTL2
//PCIE_LC_FORCE_COEFF3
//PCIE_LC_FORCE_EQ_REQ_COEFF3
//PCIE_LC_LINK_MANAGEMENT_CNTL3
//PCIE_LC_Z10_IDLE_CNTL
//PCIE_LC_TRANMIT_FIFO_CDC_CNTL
//PCIE_LC_CNTL13
//PCIE_LC_SWDS_CNTL
//PCIE_TX_SEQ
//PCIE_TX_REPLAY
//PCIE_TX_ACK_LATENCY_LIMIT
//PCIE_TX_CREDITS_FCU_THRESHOLD
//PCIE_TX_VENDOR_SPECIFIC
//PCIE_TX_NOP_DLLP
//PCIE_TX_REQUEST_NUM_CNTL
//PCIE_TX_CREDITS_ADVT_P
//PCIE_TX_CREDITS_ADVT_NP
//PCIE_TX_CREDITS_ADVT_CPL
//PCIE_TX_CREDITS_INIT_P
//PCIE_TX_CREDITS_INIT_NP
//PCIE_TX_CREDITS_INIT_CPL
//PCIE_TX_CREDITS_STATUS
//PCIE_FC_P
//PCIE_FC_NP
//PCIE_FC_CPL
//PCIE_FC_P_VC1
//PCIE_FC_NP_VC1
//PCIE_FC_CPL_VC1


// addressBlock: pcie_container_pcie0_pciedir
//PCIE_RESERVED
//PCIE_SCRATCH
//PCIE_RX_NUM_NAK
//PCIE_RX_NUM_NAK_GENERATED
//PCIE_CNTL
//PCIE_CONFIG_CNTL
#define PCIE_CONFIG_CNTL__DYN_CLK_LATENCY__SHIFT                                                              0x0
#define PCIE_CONFIG_CNTL__DYN_CLK_LATENCY_MASK                                                                0x0000000FL
//PCIE_DEBUG_CNTL
//PCIE_RX_CNTL5
//PCIE_RX_CNTL4
//PCIE_COMMON_AER_MASK
//PCIE_CNTL2
#define PCIE_CNTL2__SLV_MEM_LS_EN__SHIFT                                                                      0x10
#define PCIE_CNTL2__SLV_MEM_AGGRESSIVE_LS_EN__SHIFT                                                           0x11
#define PCIE_CNTL2__SLV_MEM_LS_EN_MASK                                                                        0x00010000L
#define PCIE_CNTL2__SLV_MEM_AGGRESSIVE_LS_EN_MASK                                                             0x00020000L
//PCIE_RX_CNTL2
//PCIE_CI_CNTL
#define PCIE_CI_CNTL__CI_SLV_ORDERING_DIS__SHIFT                                                              0x8
#define PCIE_CI_CNTL__CI_SLV_ORDERING_DIS_MASK                                                                0x00000100L
//PCIE_BUS_CNTL
//PCIE_LC_STATE6
//PCIE_LC_STATE7
//PCIE_LC_STATE8
//PCIE_LC_STATE9
//PCIE_LC_STATE10
//PCIE_LC_STATE11
//PCIE_LC_STATUS1
#define PCIE_LC_STATUS1__LC_REVERSE_RCVR_MASK                                                                 0x00000001L
#define PCIE_LC_STATUS1__LC_REVERSE_XMIT_MASK                                                                 0x00000002L
//PCIE_LC_STATUS2
//PCIE_WPR_CNTL
//PCIE_RX_LAST_TLP0
//PCIE_RX_LAST_TLP1
//PCIE_RX_LAST_TLP2
//PCIE_RX_LAST_TLP3
//PCIE_I2C_REG_ADDR_EXPAND
//PCIE_I2C_REG_DATA
//PCIE_CFG_CNTL
//PCIE_LC_PM_CNTL
//PCIE_LC_PM_CNTL2
//PCIE_LC_STRAP_BUFF_CNTL
//PCIE_P_CNTL
#define PCIE_P_CNTL__P_IGNORE_EDB_ERR_MASK                                                                    0x00000040L
//PCIE_P_BUF_STATUS
//PCIE_P_DECODER_STATUS
//PCIE_P_MISC_STATUS
//PCIE_P_RCV_L0S_FTS_DET
//PCIE_RX_AD
//PCIE_SDP_CTRL
//PCIE_SDP_SWUS_SLV_ATTR_CTRL
//PCIE_SDP_CTRL2
//PCIE_PERF_COUNT_CNTL
//PCIE_PERF_CNTL_TXCLK1
//PCIE_PERF_COUNT0_TXCLK1
//PCIE_PERF_COUNT1_TXCLK1
//PCIE_PERF_CNTL_TXCLK2
//PCIE_PERF_COUNT0_TXCLK2
//PCIE_PERF_COUNT1_TXCLK2
//PCIE_PERF_CNTL_TXCLK3
#define PCIE_PERF_CNTL_TXCLK3__EVENT0_SEL__SHIFT                                                              0x0
#define PCIE_PERF_CNTL_TXCLK3__EVENT1_SEL__SHIFT                                                              0x8
#define PCIE_PERF_CNTL_TXCLK3__EVENT0_SEL_MASK                                                                0x000000FFL
#define PCIE_PERF_CNTL_TXCLK3__EVENT1_SEL_MASK                                                                0x0000FF00L
//PCIE_PERF_COUNT0_TXCLK3
//PCIE_PERF_COUNT1_TXCLK3
//PCIE_PERF_CNTL_TXCLK4
//PCIE_PERF_COUNT0_TXCLK4
//PCIE_PERF_COUNT1_TXCLK4
//PCIE_PERF_CNTL_EVENT_LC_PORT_SEL
//PCIE_PERF_CNTL_EVENT_CI_PORT_SEL
//PCIE_PERF_CNTL_TXCLK5
//PCIE_PERF_COUNT0_TXCLK5
//PCIE_PERF_COUNT1_TXCLK5
//PCIE_PERF_CNTL_TXCLK6
//PCIE_PERF_COUNT0_TXCLK6
//PCIE_PERF_COUNT1_TXCLK6
//PCIE_STRAP_F0
//PCIE_STRAP_MISC
//PCIE_STRAP_MISC2
//PCIE_STRAP_PI
//PCIE_STRAP_I2C_BD
//PCIE_PRBS_CLR
//PCIE_PRBS_STATUS1
//PCIE_PRBS_STATUS2
//PCIE_PRBS_FREERUN
//PCIE_PRBS_MISC
//PCIE_PRBS_USER_PATTERN
//PCIE_PRBS_LO_BITCNT
//PCIE_PRBS_HI_BITCNT
//PCIE_PRBS_ERRCNT_0
//PCIE_PRBS_ERRCNT_1
//PCIE_PRBS_ERRCNT_2
//PCIE_PRBS_ERRCNT_3
//PCIE_PRBS_ERRCNT_4
//PCIE_PRBS_ERRCNT_5
//PCIE_PRBS_ERRCNT_6
//PCIE_PRBS_ERRCNT_7
//PCIE_PRBS_ERRCNT_8
//PCIE_PRBS_ERRCNT_9
//PCIE_PRBS_ERRCNT_10
//PCIE_PRBS_ERRCNT_11
//PCIE_PRBS_ERRCNT_12
//PCIE_PRBS_ERRCNT_13
//PCIE_PRBS_ERRCNT_14
//PCIE_PRBS_ERRCNT_15
//SWRST_COMMAND_STATUS
//SWRST_GENERAL_CONTROL
//SWRST_COMMAND_0
//SWRST_COMMAND_1
//SWRST_CONTROL_0
//SWRST_CONTROL_1
//SWRST_CONTROL_2
//SWRST_CONTROL_3
//SWRST_CONTROL_4
//SWRST_CONTROL_5
//SWRST_CONTROL_6
//SWRST_EP_COMMAND_0
//SWRST_EP_CONTROL_0
//CPM_CONTROL
#define CPM_CONTROL__LCLK_DYN_GATE_ENABLE_MASK                                                                0x00000001L
#define CPM_CONTROL__TXCLK_DYN_GATE_ENABLE_MASK                                                               0x00000002L
#define CPM_CONTROL__TXCLK_LCNT_GATE_ENABLE_MASK                                                              0x00000020L
#define CPM_CONTROL__TXCLK_REGS_GATE_ENABLE_MASK                                                              0x00000040L
#define CPM_CONTROL__TXCLK_PRBS_GATE_ENABLE_MASK                                                              0x00000080L
#define CPM_CONTROL__REFCLK_REGS_GATE_ENABLE_MASK                                                             0x00000100L
#define CPM_CONTROL__REFCLK_XSTCLK_ENABLE_MASK                                                                0x00400000L
#define CPM_CONTROL__CLKREQb_UNGATE_TXCLK_ENABLE_MASK                                                         0x01000000L
//CPM_SPLIT_CONTROL
//CPM_CONTROL_EXT
//CLKREQB_PAD_CNTL
//SMN_APERTURE_ID_A
//SMN_APERTURE_ID_B
//LNCNT_CONTROL
//SMU_INT_PIN_SHARING_PORT_INDICATOR
//PCIE_PGMST_CNTL
//PCIE_PGSLV_CNTL
//LC_CPM_CONTROL_0
//LC_CPM_CONTROL_1
//PCIE_RXMARGIN_CONTROL_CAPABILITIES
//PCIE_RXMARGIN_1_SETTINGS
//PCIE_RXMARGIN_2_SETTINGS
//PCIE_LC_DEBUG_CNTL
//SMU_INT_PIN_SHARING_PORT_INDICATOR_TWO
//PCIE_LC_DESKEW_CNTL
//PCIE_TX_LAST_TLP0
//PCIE_TX_LAST_TLP1
//PCIE_TX_LAST_TLP2
//PCIE_TX_LAST_TLP3
//PCIE_TX_TRACKING_ADDR_LO
//PCIE_TX_TRACKING_ADDR_HI
//PCIE_TX_TRACKING_CTRL_STATUS
//PCIE_TX_CTRL_4
//PCIE_TX_STATUS
//PCIE_TX_F0_ATTR_CNTL
//PCIE_TX_SWUS_ATTR_CNTL
//PCIE_BW_BY_UNITID
//PCIE_MST_CTRL_1
//PCIE_HIP_REG0
//PCIE_HIP_REG1
//PCIE_HIP_REG2
//PCIE_HIP_REG3
//PCIE_HIP_REG4
//PCIE_HIP_REG5
//PCIE_HIP_REG6
//PCIE_HIP_REG7
//PCIE_HIP_REG8
//PCIE_PERF_CNTL_TXCLK7
//PCIE_PERF_COUNT0_TXCLK7
//PCIE_PERF_COUNT1_TXCLK7
//PCIE_PERF_CNTL_TXCLK8
//PCIE_PERF_COUNT0_TXCLK8
//PCIE_PERF_COUNT1_TXCLK8
//PCIE_PERF_CNTL_TXCLK9
//PCIE_PERF_COUNT0_TXCLK9
//PCIE_PERF_COUNT1_TXCLK9
//PCIE_PERF_CNTL_TXCLK10
//PCIE_PERF_COUNT0_TXCLK10
//PCIE_PERF_COUNT1_TXCLK10
//PCIE_LANE_ERROR_COUNTERS_0
//PCIE_LANE_ERROR_COUNTERS_1
//PCIE_LANE_ERROR_COUNTERS_2
//PCIE_LANE_ERROR_COUNTERS_3
//SMU_PCIE_FENCED1_REG
//SMU_PCIE_FENCED2_REG


#endif
