/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/smuio/smuio_13_0_3_sh_mask.h. */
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
#ifndef _smuio_13_0_3_SH_MASK_HEADER


// addressBlock: aid_smuio_smuio_reset_SmuSmuioDec
//SMUIO_MP_RESET_INTR
//SMUIO_SOC_HALT


// addressBlock: aid_smuio_smuio_tsc_SmuSmuioDec
//PWROK_REFCLK_GAP_CYCLES
//GOLDEN_TSC_INCREMENT_UPPER
//GOLDEN_TSC_INCREMENT_LOWER
//GOLDEN_TSC_COUNT_UPPER
//GOLDEN_TSC_COUNT_LOWER
//SOC_GOLDEN_TSC_SHADOW_UPPER
//SOC_GOLDEN_TSC_SHADOW_LOWER
//SOC_GAP_PWROK


// addressBlock: aid_smuio_smuio_swtimer_SmuSmuioDec
//PWR_VIRT_RESET_REQ
//PWR_DISP_TIMER_CONTROL
//PWR_DISP_TIMER_DEBUG
//PWR_DISP_TIMER2_CONTROL
//PWR_DISP_TIMER2_DEBUG
//PWR_DISP_TIMER_GLOBAL_CONTROL
//PWR_IH_CONTROL


// addressBlock: aid_smuio_smuio_misc_SmuSmuioDec
//SMUIO_MCM_CONFIG
#define SMUIO_MCM_CONFIG__DIE_ID__SHIFT                                                                       0x0
#define SMUIO_MCM_CONFIG__PKG_TYPE__SHIFT                                                                     0x2
#define SMUIO_MCM_CONFIG__SOCKET_ID__SHIFT                                                                    0x8
#define SMUIO_MCM_CONFIG__TOPOLOGY_ID__SHIFT                                                                  0x12
#define SMUIO_MCM_CONFIG__DIE_ID_MASK                                                                         0x00000003L
#define SMUIO_MCM_CONFIG__PKG_TYPE_MASK                                                                       0x0000003CL
#define SMUIO_MCM_CONFIG__SOCKET_ID_MASK                                                                      0x00000F00L
#define SMUIO_MCM_CONFIG__TOPOLOGY_ID_MASK                                                                    0x007C0000L
//IP_DISCOVERY_VERSION
//SCRATCH_REGISTER0
//SCRATCH_REGISTER1
//SCRATCH_REGISTER2
//SCRATCH_REGISTER3
//SCRATCH_REGISTER4
//SCRATCH_REGISTER5
//SCRATCH_REGISTER6
//SCRATCH_REGISTER7


// addressBlock: aid_smuio_smuio_gpio_SmuSmuioDec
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
//SMUIO_PCC_GPIO_SELECT
//SMU_GPIOPAD_S0
//SMU_GPIOPAD_S1
//SMU_GPIOPAD_SCHMEN
//SMU_GPIOPAD_SCL_EN
//SMU_GPIOPAD_SDA_EN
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

#endif
