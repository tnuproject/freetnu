/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/gc/gc_9_4_2_sh_mask.h. */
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
 */
#ifndef _gc_9_4_2_SH_MASK_HEADER


// addressBlock: didtind
//DIDT_SQ_CTRL0
#define DIDT_SQ_CTRL0__DIDT_CTRL_EN__SHIFT                                                                    0x0
#define DIDT_SQ_CTRL0__PHASE_OFFSET__SHIFT                                                                    0x1
#define DIDT_SQ_CTRL0__DIDT_CTRL_RST__SHIFT                                                                   0x3
#define DIDT_SQ_CTRL0__DIDT_CLK_EN_OVERRIDE__SHIFT                                                            0x4
#define DIDT_SQ_CTRL0__DIDT_STALL_CTRL_EN__SHIFT                                                              0x5
#define DIDT_SQ_CTRL0__DIDT_TUNING_CTRL_EN__SHIFT                                                             0x6
#define DIDT_SQ_CTRL0__DIDT_STALL_AUTO_RELEASE_EN__SHIFT                                                      0x7
#define DIDT_SQ_CTRL0__DIDT_HI_POWER_THRESHOLD__SHIFT                                                         0x8
#define DIDT_SQ_CTRL0__DIDT_AUTO_MPD_EN__SHIFT                                                                0x18
#define DIDT_SQ_CTRL0__DIDT_STALL_EVENT_EN__SHIFT                                                             0x19
#define DIDT_SQ_CTRL0__DIDT_STALL_EVENT_COUNTER_CLEAR__SHIFT                                                  0x1a
#define DIDT_SQ_CTRL0__DIDT_CTRL_EN_MASK                                                                      0x00000001L
#define DIDT_SQ_CTRL0__PHASE_OFFSET_MASK                                                                      0x00000006L
#define DIDT_SQ_CTRL0__DIDT_CTRL_RST_MASK                                                                     0x00000008L
#define DIDT_SQ_CTRL0__DIDT_CLK_EN_OVERRIDE_MASK                                                              0x00000010L
#define DIDT_SQ_CTRL0__DIDT_STALL_CTRL_EN_MASK                                                                0x00000020L
#define DIDT_SQ_CTRL0__DIDT_TUNING_CTRL_EN_MASK                                                               0x00000040L
#define DIDT_SQ_CTRL0__DIDT_STALL_AUTO_RELEASE_EN_MASK                                                        0x00000080L
#define DIDT_SQ_CTRL0__DIDT_HI_POWER_THRESHOLD_MASK                                                           0x00FFFF00L
#define DIDT_SQ_CTRL0__DIDT_AUTO_MPD_EN_MASK                                                                  0x01000000L
#define DIDT_SQ_CTRL0__DIDT_STALL_EVENT_EN_MASK                                                               0x02000000L
#define DIDT_SQ_CTRL0__DIDT_STALL_EVENT_COUNTER_CLEAR_MASK                                                    0x04000000L
//DIDT_SQ_CTRL2
#define DIDT_SQ_CTRL2__MAX_POWER_DELTA__SHIFT                                                                 0x0
#define DIDT_SQ_CTRL2__SHORT_TERM_INTERVAL_SIZE__SHIFT                                                        0x10
#define DIDT_SQ_CTRL2__LONG_TERM_INTERVAL_RATIO__SHIFT                                                        0x1b
#define DIDT_SQ_CTRL2__MAX_POWER_DELTA_MASK                                                                   0x00003FFFL
#define DIDT_SQ_CTRL2__SHORT_TERM_INTERVAL_SIZE_MASK                                                          0x03FF0000L
#define DIDT_SQ_CTRL2__LONG_TERM_INTERVAL_RATIO_MASK                                                          0x78000000L
//DIDT_SQ_STALL_CTRL
#define DIDT_SQ_STALL_CTRL__DIDT_STALL_DELAY_HI__SHIFT                                                        0x0
#define DIDT_SQ_STALL_CTRL__DIDT_STALL_DELAY_LO__SHIFT                                                        0x6
#define DIDT_SQ_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_HI__SHIFT                                                 0xc
#define DIDT_SQ_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_LO__SHIFT                                                 0x12
#define DIDT_SQ_STALL_CTRL__DIDT_STALL_DELAY_HI_MASK                                                          0x0000003FL
#define DIDT_SQ_STALL_CTRL__DIDT_STALL_DELAY_LO_MASK                                                          0x00000FC0L
#define DIDT_SQ_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_HI_MASK                                                   0x0003F000L
#define DIDT_SQ_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_LO_MASK                                                   0x00FC0000L
//DIDT_SQ_TUNING_CTRL
#define DIDT_SQ_TUNING_CTRL__MAX_POWER_DELTA_HI__SHIFT                                                        0x0
#define DIDT_SQ_TUNING_CTRL__MAX_POWER_DELTA_LO__SHIFT                                                        0xe
#define DIDT_SQ_TUNING_CTRL__MAX_POWER_DELTA_HI_MASK                                                          0x00003FFFL
#define DIDT_SQ_TUNING_CTRL__MAX_POWER_DELTA_LO_MASK                                                          0x0FFFC000L
//DIDT_SQ_STALL_AUTO_RELEASE_CTRL
//DIDT_SQ_CTRL3
#define DIDT_SQ_CTRL3__GC_DIDT_ENABLE__SHIFT                                                                  0x0
#define DIDT_SQ_CTRL3__GC_DIDT_CLK_EN_OVERRIDE__SHIFT                                                         0x1
#define DIDT_SQ_CTRL3__THROTTLE_POLICY__SHIFT                                                                 0x2
#define DIDT_SQ_CTRL3__DIDT_TRIGGER_THROTTLE_LOWBIT__SHIFT                                                    0x4
#define DIDT_SQ_CTRL3__DIDT_POWER_LEVEL_LOWBIT__SHIFT                                                         0x9
#define DIDT_SQ_CTRL3__DIDT_STALL_PATTERN_BIT_NUMS__SHIFT                                                     0xe
#define DIDT_SQ_CTRL3__GC_DIDT_LEVEL_COMB_EN__SHIFT                                                           0x16
#define DIDT_SQ_CTRL3__SE_DIDT_LEVEL_COMB_EN__SHIFT                                                           0x17
#define DIDT_SQ_CTRL3__QUALIFY_STALL_EN__SHIFT                                                                0x18
#define DIDT_SQ_CTRL3__DIDT_STALL_SEL__SHIFT                                                                  0x19
#define DIDT_SQ_CTRL3__DIDT_FORCE_STALL__SHIFT                                                                0x1b
#define DIDT_SQ_CTRL3__DIDT_STALL_DELAY_EN__SHIFT                                                             0x1c
#define DIDT_SQ_CTRL3__GC_DIDT_ENABLE_MASK                                                                    0x00000001L
#define DIDT_SQ_CTRL3__GC_DIDT_CLK_EN_OVERRIDE_MASK                                                           0x00000002L
#define DIDT_SQ_CTRL3__THROTTLE_POLICY_MASK                                                                   0x0000000CL
#define DIDT_SQ_CTRL3__DIDT_TRIGGER_THROTTLE_LOWBIT_MASK                                                      0x000001F0L
#define DIDT_SQ_CTRL3__DIDT_POWER_LEVEL_LOWBIT_MASK                                                           0x00003E00L
#define DIDT_SQ_CTRL3__DIDT_STALL_PATTERN_BIT_NUMS_MASK                                                       0x003FC000L
#define DIDT_SQ_CTRL3__GC_DIDT_LEVEL_COMB_EN_MASK                                                             0x00400000L
#define DIDT_SQ_CTRL3__SE_DIDT_LEVEL_COMB_EN_MASK                                                             0x00800000L
#define DIDT_SQ_CTRL3__QUALIFY_STALL_EN_MASK                                                                  0x01000000L
#define DIDT_SQ_CTRL3__DIDT_STALL_SEL_MASK                                                                    0x06000000L
#define DIDT_SQ_CTRL3__DIDT_FORCE_STALL_MASK                                                                  0x08000000L
#define DIDT_SQ_CTRL3__DIDT_STALL_DELAY_EN_MASK                                                               0x10000000L
//DIDT_SQ_STALL_PATTERN_1_2
#define DIDT_SQ_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_1__SHIFT                                                0x0
#define DIDT_SQ_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_2__SHIFT                                                0x10
#define DIDT_SQ_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_1_MASK                                                  0x00007FFFL
#define DIDT_SQ_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_2_MASK                                                  0x7FFF0000L
//DIDT_SQ_STALL_PATTERN_3_4
#define DIDT_SQ_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_3__SHIFT                                                0x0
#define DIDT_SQ_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_4__SHIFT                                                0x10
#define DIDT_SQ_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_3_MASK                                                  0x00007FFFL
#define DIDT_SQ_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_4_MASK                                                  0x7FFF0000L
//DIDT_SQ_STALL_PATTERN_5_6
#define DIDT_SQ_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_5__SHIFT                                                0x0
#define DIDT_SQ_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_6__SHIFT                                                0x10
#define DIDT_SQ_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_5_MASK                                                  0x00007FFFL
#define DIDT_SQ_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_6_MASK                                                  0x7FFF0000L
//DIDT_SQ_STALL_PATTERN_7
#define DIDT_SQ_STALL_PATTERN_7__DIDT_STALL_PATTERN_7__SHIFT                                                  0x0
#define DIDT_SQ_STALL_PATTERN_7__DIDT_STALL_PATTERN_7_MASK                                                    0x00007FFFL
//DIDT_SQ_MPD_SCALE_FACTOR
//DIDT_SQ_THROTTLE_CNTL0
//DIDT_SQ_THROTTLE_CNTL1
//DIDT_SQ_THROTTLE_CNTL_STATUS
//DIDT_SQ_WEIGHT0_3
#define DIDT_SQ_WEIGHT0_3__WEIGHT0__SHIFT                                                                     0x0
#define DIDT_SQ_WEIGHT0_3__WEIGHT1__SHIFT                                                                     0x8
#define DIDT_SQ_WEIGHT0_3__WEIGHT2__SHIFT                                                                     0x10
#define DIDT_SQ_WEIGHT0_3__WEIGHT3__SHIFT                                                                     0x18
#define DIDT_SQ_WEIGHT0_3__WEIGHT0_MASK                                                                       0x000000FFL
#define DIDT_SQ_WEIGHT0_3__WEIGHT1_MASK                                                                       0x0000FF00L
#define DIDT_SQ_WEIGHT0_3__WEIGHT2_MASK                                                                       0x00FF0000L
#define DIDT_SQ_WEIGHT0_3__WEIGHT3_MASK                                                                       0xFF000000L
//DIDT_SQ_WEIGHT4_7
#define DIDT_SQ_WEIGHT4_7__WEIGHT4__SHIFT                                                                     0x0
#define DIDT_SQ_WEIGHT4_7__WEIGHT5__SHIFT                                                                     0x8
#define DIDT_SQ_WEIGHT4_7__WEIGHT6__SHIFT                                                                     0x10
#define DIDT_SQ_WEIGHT4_7__WEIGHT7__SHIFT                                                                     0x18
#define DIDT_SQ_WEIGHT4_7__WEIGHT4_MASK                                                                       0x000000FFL
#define DIDT_SQ_WEIGHT4_7__WEIGHT5_MASK                                                                       0x0000FF00L
#define DIDT_SQ_WEIGHT4_7__WEIGHT6_MASK                                                                       0x00FF0000L
#define DIDT_SQ_WEIGHT4_7__WEIGHT7_MASK                                                                       0xFF000000L
//DIDT_SQ_WEIGHT8_11
#define DIDT_SQ_WEIGHT8_11__WEIGHT8__SHIFT                                                                    0x0
#define DIDT_SQ_WEIGHT8_11__WEIGHT9__SHIFT                                                                    0x8
#define DIDT_SQ_WEIGHT8_11__WEIGHT10__SHIFT                                                                   0x10
#define DIDT_SQ_WEIGHT8_11__WEIGHT11__SHIFT                                                                   0x18
#define DIDT_SQ_WEIGHT8_11__WEIGHT8_MASK                                                                      0x000000FFL
#define DIDT_SQ_WEIGHT8_11__WEIGHT9_MASK                                                                      0x0000FF00L
#define DIDT_SQ_WEIGHT8_11__WEIGHT10_MASK                                                                     0x00FF0000L
#define DIDT_SQ_WEIGHT8_11__WEIGHT11_MASK                                                                     0xFF000000L
//DIDT_SQ_EDC_CTRL
#define DIDT_SQ_EDC_CTRL__EDC_EN__SHIFT                                                                       0x0
#define DIDT_SQ_EDC_CTRL__EDC_SW_RST__SHIFT                                                                   0x1
#define DIDT_SQ_EDC_CTRL__EDC_CLK_EN_OVERRIDE__SHIFT                                                          0x2
#define DIDT_SQ_EDC_CTRL__EDC_FORCE_STALL__SHIFT                                                              0x3
#define DIDT_SQ_EDC_CTRL__EDC_TRIGGER_THROTTLE_LOWBIT__SHIFT                                                  0x4
#define DIDT_SQ_EDC_CTRL__EDC_STALL_PATTERN_BIT_NUMS__SHIFT                                                   0x9
#define DIDT_SQ_EDC_CTRL__EDC_ALLOW_WRITE_PWRDELTA__SHIFT                                                     0x11
#define DIDT_SQ_EDC_CTRL__GC_EDC_EN__SHIFT                                                                    0x12
#define DIDT_SQ_EDC_CTRL__GC_EDC_STALL_POLICY__SHIFT                                                          0x13
#define DIDT_SQ_EDC_CTRL__GC_EDC_LEVEL_COMB_EN__SHIFT                                                         0x15
#define DIDT_SQ_EDC_CTRL__SE_EDC_LEVEL_COMB_EN__SHIFT                                                         0x16
#define DIDT_SQ_EDC_CTRL__EDC_EN_MASK                                                                         0x00000001L
#define DIDT_SQ_EDC_CTRL__EDC_SW_RST_MASK                                                                     0x00000002L
#define DIDT_SQ_EDC_CTRL__EDC_CLK_EN_OVERRIDE_MASK                                                            0x00000004L
#define DIDT_SQ_EDC_CTRL__EDC_FORCE_STALL_MASK                                                                0x00000008L
#define DIDT_SQ_EDC_CTRL__EDC_TRIGGER_THROTTLE_LOWBIT_MASK                                                    0x000001F0L
#define DIDT_SQ_EDC_CTRL__EDC_STALL_PATTERN_BIT_NUMS_MASK                                                     0x0001FE00L
#define DIDT_SQ_EDC_CTRL__EDC_ALLOW_WRITE_PWRDELTA_MASK                                                       0x00020000L
#define DIDT_SQ_EDC_CTRL__GC_EDC_EN_MASK                                                                      0x00040000L
#define DIDT_SQ_EDC_CTRL__GC_EDC_STALL_POLICY_MASK                                                            0x00180000L
#define DIDT_SQ_EDC_CTRL__GC_EDC_LEVEL_COMB_EN_MASK                                                           0x00200000L
#define DIDT_SQ_EDC_CTRL__SE_EDC_LEVEL_COMB_EN_MASK                                                           0x00400000L
//DIDT_SQ_THROTTLE_CTRL
#define DIDT_SQ_THROTTLE_CTRL__PWRBRK_STALL_EN__SHIFT                                                         0x2
//DIDT_SQ_EDC_STALL_PATTERN_1_2
#define DIDT_SQ_EDC_STALL_PATTERN_1_2__EDC_STALL_PATTERN_1__SHIFT                                             0x0
#define DIDT_SQ_EDC_STALL_PATTERN_1_2__EDC_STALL_PATTERN_2__SHIFT                                             0x10
#define DIDT_SQ_EDC_STALL_PATTERN_1_2__EDC_STALL_PATTERN_1_MASK                                               0x00007FFFL
#define DIDT_SQ_EDC_STALL_PATTERN_1_2__EDC_STALL_PATTERN_2_MASK                                               0x7FFF0000L
//DIDT_SQ_EDC_STALL_PATTERN_3_4
#define DIDT_SQ_EDC_STALL_PATTERN_3_4__EDC_STALL_PATTERN_3__SHIFT                                             0x0
#define DIDT_SQ_EDC_STALL_PATTERN_3_4__EDC_STALL_PATTERN_4__SHIFT                                             0x10
#define DIDT_SQ_EDC_STALL_PATTERN_3_4__EDC_STALL_PATTERN_3_MASK                                               0x00007FFFL
#define DIDT_SQ_EDC_STALL_PATTERN_3_4__EDC_STALL_PATTERN_4_MASK                                               0x7FFF0000L
//DIDT_SQ_EDC_STALL_PATTERN_5_6
#define DIDT_SQ_EDC_STALL_PATTERN_5_6__EDC_STALL_PATTERN_5__SHIFT                                             0x0
#define DIDT_SQ_EDC_STALL_PATTERN_5_6__EDC_STALL_PATTERN_6__SHIFT                                             0x10
#define DIDT_SQ_EDC_STALL_PATTERN_5_6__EDC_STALL_PATTERN_5_MASK                                               0x00007FFFL
#define DIDT_SQ_EDC_STALL_PATTERN_5_6__EDC_STALL_PATTERN_6_MASK                                               0x7FFF0000L
//DIDT_SQ_EDC_STALL_PATTERN_7
#define DIDT_SQ_EDC_STALL_PATTERN_7__EDC_STALL_PATTERN_7__SHIFT                                               0x0
#define DIDT_SQ_EDC_STALL_PATTERN_7__EDC_STALL_PATTERN_7_MASK                                                 0x00007FFFL
//DIDT_SQ_EDC_STATUS
//DIDT_SQ_EDC_STALL_DELAY_1
#define DIDT_SQ_EDC_STALL_DELAY_1__EDC_STALL_DELAY_SQ0__SHIFT                                                 0x0
#define DIDT_SQ_EDC_STALL_DELAY_1__EDC_STALL_DELAY_SQ1__SHIFT                                                 0x8
#define DIDT_SQ_EDC_STALL_DELAY_1__EDC_STALL_DELAY_SQ2__SHIFT                                                 0x10
#define DIDT_SQ_EDC_STALL_DELAY_1__EDC_STALL_DELAY_SQ3__SHIFT                                                 0x18
#define DIDT_SQ_EDC_STALL_DELAY_1__EDC_STALL_DELAY_SQ0_MASK                                                   0x000000FFL
#define DIDT_SQ_EDC_STALL_DELAY_1__EDC_STALL_DELAY_SQ1_MASK                                                   0x0000FF00L
#define DIDT_SQ_EDC_STALL_DELAY_1__EDC_STALL_DELAY_SQ2_MASK                                                   0x00FF0000L
#define DIDT_SQ_EDC_STALL_DELAY_1__EDC_STALL_DELAY_SQ3_MASK                                                   0xFF000000L
//DIDT_SQ_EDC_STALL_DELAY_2
#define DIDT_SQ_EDC_STALL_DELAY_2__EDC_STALL_DELAY_SQ4__SHIFT                                                 0x0
#define DIDT_SQ_EDC_STALL_DELAY_2__EDC_STALL_DELAY_SQ5__SHIFT                                                 0x8
#define DIDT_SQ_EDC_STALL_DELAY_2__EDC_STALL_DELAY_SQ6__SHIFT                                                 0x10
#define DIDT_SQ_EDC_STALL_DELAY_2__EDC_STALL_DELAY_SQ7__SHIFT                                                 0x18
#define DIDT_SQ_EDC_STALL_DELAY_2__EDC_STALL_DELAY_SQ4_MASK                                                   0x000000FFL
#define DIDT_SQ_EDC_STALL_DELAY_2__EDC_STALL_DELAY_SQ5_MASK                                                   0x0000FF00L
#define DIDT_SQ_EDC_STALL_DELAY_2__EDC_STALL_DELAY_SQ6_MASK                                                   0x00FF0000L
#define DIDT_SQ_EDC_STALL_DELAY_2__EDC_STALL_DELAY_SQ7_MASK                                                   0xFF000000L
//DIDT_SQ_EDC_STALL_DELAY_3
#define DIDT_SQ_EDC_STALL_DELAY_3__EDC_STALL_DELAY_SQ8__SHIFT                                                 0x0
#define DIDT_SQ_EDC_STALL_DELAY_3__EDC_STALL_DELAY_SQ9__SHIFT                                                 0x8
#define DIDT_SQ_EDC_STALL_DELAY_3__EDC_STALL_DELAY_SQ10__SHIFT                                                0x10
#define DIDT_SQ_EDC_STALL_DELAY_3__EDC_STALL_DELAY_SQ11__SHIFT                                                0x18
#define DIDT_SQ_EDC_STALL_DELAY_3__EDC_STALL_DELAY_SQ8_MASK                                                   0x000000FFL
#define DIDT_SQ_EDC_STALL_DELAY_3__EDC_STALL_DELAY_SQ9_MASK                                                   0x0000FF00L
#define DIDT_SQ_EDC_STALL_DELAY_3__EDC_STALL_DELAY_SQ10_MASK                                                  0x00FF0000L
#define DIDT_SQ_EDC_STALL_DELAY_3__EDC_STALL_DELAY_SQ11_MASK                                                  0xFF000000L
//DIDT_SQ_EDC_STALL_DELAY_4
#define DIDT_SQ_EDC_STALL_DELAY_4__EDC_STALL_DELAY_SQ12__SHIFT                                                0x0
#define DIDT_SQ_EDC_STALL_DELAY_4__EDC_STALL_DELAY_SQ13__SHIFT                                                0x8
#define DIDT_SQ_EDC_STALL_DELAY_4__EDC_STALL_DELAY_SQ12_MASK                                                  0x000000FFL
//DIDT_SQ_EDC_OVERFLOW
//DIDT_SQ_EDC_ROLLING_POWER_DELTA
//DIDT_DB_CTRL0
#define DIDT_DB_CTRL0__DIDT_CTRL_EN__SHIFT                                                                    0x0
#define DIDT_DB_CTRL0__PHASE_OFFSET__SHIFT                                                                    0x1
#define DIDT_DB_CTRL0__DIDT_CTRL_RST__SHIFT                                                                   0x3
#define DIDT_DB_CTRL0__DIDT_CLK_EN_OVERRIDE__SHIFT                                                            0x4
#define DIDT_DB_CTRL0__DIDT_STALL_CTRL_EN__SHIFT                                                              0x5
#define DIDT_DB_CTRL0__DIDT_TUNING_CTRL_EN__SHIFT                                                             0x6
#define DIDT_DB_CTRL0__DIDT_STALL_AUTO_RELEASE_EN__SHIFT                                                      0x7
#define DIDT_DB_CTRL0__DIDT_HI_POWER_THRESHOLD__SHIFT                                                         0x8
#define DIDT_DB_CTRL0__DIDT_AUTO_MPD_EN__SHIFT                                                                0x18
#define DIDT_DB_CTRL0__DIDT_STALL_EVENT_EN__SHIFT                                                             0x19
#define DIDT_DB_CTRL0__DIDT_STALL_EVENT_COUNTER_CLEAR__SHIFT                                                  0x1a
#define DIDT_DB_CTRL0__DIDT_CTRL_EN_MASK                                                                      0x00000001L
#define DIDT_DB_CTRL0__PHASE_OFFSET_MASK                                                                      0x00000006L
#define DIDT_DB_CTRL0__DIDT_CTRL_RST_MASK                                                                     0x00000008L
#define DIDT_DB_CTRL0__DIDT_CLK_EN_OVERRIDE_MASK                                                              0x00000010L
#define DIDT_DB_CTRL0__DIDT_STALL_CTRL_EN_MASK                                                                0x00000020L
#define DIDT_DB_CTRL0__DIDT_TUNING_CTRL_EN_MASK                                                               0x00000040L
#define DIDT_DB_CTRL0__DIDT_STALL_AUTO_RELEASE_EN_MASK                                                        0x00000080L
#define DIDT_DB_CTRL0__DIDT_HI_POWER_THRESHOLD_MASK                                                           0x00FFFF00L
#define DIDT_DB_CTRL0__DIDT_AUTO_MPD_EN_MASK                                                                  0x01000000L
#define DIDT_DB_CTRL0__DIDT_STALL_EVENT_EN_MASK                                                               0x02000000L
#define DIDT_DB_CTRL0__DIDT_STALL_EVENT_COUNTER_CLEAR_MASK                                                    0x04000000L
//DIDT_DB_CTRL2
#define DIDT_DB_CTRL2__MAX_POWER_DELTA__SHIFT                                                                 0x0
#define DIDT_DB_CTRL2__SHORT_TERM_INTERVAL_SIZE__SHIFT                                                        0x10
#define DIDT_DB_CTRL2__LONG_TERM_INTERVAL_RATIO__SHIFT                                                        0x1b
#define DIDT_DB_CTRL2__MAX_POWER_DELTA_MASK                                                                   0x00003FFFL
#define DIDT_DB_CTRL2__SHORT_TERM_INTERVAL_SIZE_MASK                                                          0x03FF0000L
#define DIDT_DB_CTRL2__LONG_TERM_INTERVAL_RATIO_MASK                                                          0x78000000L
//DIDT_DB_STALL_CTRL
#define DIDT_DB_STALL_CTRL__DIDT_STALL_DELAY_HI__SHIFT                                                        0x0
#define DIDT_DB_STALL_CTRL__DIDT_STALL_DELAY_LO__SHIFT                                                        0x6
#define DIDT_DB_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_HI__SHIFT                                                 0xc
#define DIDT_DB_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_LO__SHIFT                                                 0x12
#define DIDT_DB_STALL_CTRL__DIDT_STALL_DELAY_HI_MASK                                                          0x0000003FL
#define DIDT_DB_STALL_CTRL__DIDT_STALL_DELAY_LO_MASK                                                          0x00000FC0L
#define DIDT_DB_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_HI_MASK                                                   0x0003F000L
#define DIDT_DB_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_LO_MASK                                                   0x00FC0000L
//DIDT_DB_TUNING_CTRL
#define DIDT_DB_TUNING_CTRL__MAX_POWER_DELTA_HI__SHIFT                                                        0x0
#define DIDT_DB_TUNING_CTRL__MAX_POWER_DELTA_LO__SHIFT                                                        0xe
#define DIDT_DB_TUNING_CTRL__MAX_POWER_DELTA_HI_MASK                                                          0x00003FFFL
#define DIDT_DB_TUNING_CTRL__MAX_POWER_DELTA_LO_MASK                                                          0x0FFFC000L
//DIDT_DB_STALL_AUTO_RELEASE_CTRL
//DIDT_DB_CTRL3
#define DIDT_DB_CTRL3__GC_DIDT_ENABLE__SHIFT                                                                  0x0
#define DIDT_DB_CTRL3__GC_DIDT_CLK_EN_OVERRIDE__SHIFT                                                         0x1
#define DIDT_DB_CTRL3__THROTTLE_POLICY__SHIFT                                                                 0x2
#define DIDT_DB_CTRL3__DIDT_TRIGGER_THROTTLE_LOWBIT__SHIFT                                                    0x4
#define DIDT_DB_CTRL3__DIDT_POWER_LEVEL_LOWBIT__SHIFT                                                         0x9
#define DIDT_DB_CTRL3__DIDT_STALL_PATTERN_BIT_NUMS__SHIFT                                                     0xe
#define DIDT_DB_CTRL3__GC_DIDT_LEVEL_COMB_EN__SHIFT                                                           0x16
#define DIDT_DB_CTRL3__SE_DIDT_LEVEL_COMB_EN__SHIFT                                                           0x17
#define DIDT_DB_CTRL3__QUALIFY_STALL_EN__SHIFT                                                                0x18
#define DIDT_DB_CTRL3__DIDT_STALL_SEL__SHIFT                                                                  0x19
#define DIDT_DB_CTRL3__DIDT_FORCE_STALL__SHIFT                                                                0x1b
#define DIDT_DB_CTRL3__DIDT_STALL_DELAY_EN__SHIFT                                                             0x1c
#define DIDT_DB_CTRL3__GC_DIDT_ENABLE_MASK                                                                    0x00000001L
#define DIDT_DB_CTRL3__GC_DIDT_CLK_EN_OVERRIDE_MASK                                                           0x00000002L
#define DIDT_DB_CTRL3__THROTTLE_POLICY_MASK                                                                   0x0000000CL
#define DIDT_DB_CTRL3__DIDT_TRIGGER_THROTTLE_LOWBIT_MASK                                                      0x000001F0L
#define DIDT_DB_CTRL3__DIDT_POWER_LEVEL_LOWBIT_MASK                                                           0x00003E00L
#define DIDT_DB_CTRL3__DIDT_STALL_PATTERN_BIT_NUMS_MASK                                                       0x003FC000L
#define DIDT_DB_CTRL3__GC_DIDT_LEVEL_COMB_EN_MASK                                                             0x00400000L
#define DIDT_DB_CTRL3__SE_DIDT_LEVEL_COMB_EN_MASK                                                             0x00800000L
#define DIDT_DB_CTRL3__QUALIFY_STALL_EN_MASK                                                                  0x01000000L
#define DIDT_DB_CTRL3__DIDT_STALL_SEL_MASK                                                                    0x06000000L
#define DIDT_DB_CTRL3__DIDT_FORCE_STALL_MASK                                                                  0x08000000L
#define DIDT_DB_CTRL3__DIDT_STALL_DELAY_EN_MASK                                                               0x10000000L
//DIDT_DB_STALL_PATTERN_1_2
#define DIDT_DB_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_1__SHIFT                                                0x0
#define DIDT_DB_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_2__SHIFT                                                0x10
#define DIDT_DB_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_1_MASK                                                  0x00007FFFL
#define DIDT_DB_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_2_MASK                                                  0x7FFF0000L
//DIDT_DB_STALL_PATTERN_3_4
#define DIDT_DB_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_3__SHIFT                                                0x0
#define DIDT_DB_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_4__SHIFT                                                0x10
#define DIDT_DB_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_3_MASK                                                  0x00007FFFL
#define DIDT_DB_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_4_MASK                                                  0x7FFF0000L
//DIDT_DB_STALL_PATTERN_5_6
#define DIDT_DB_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_5__SHIFT                                                0x0
#define DIDT_DB_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_6__SHIFT                                                0x10
#define DIDT_DB_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_5_MASK                                                  0x00007FFFL
#define DIDT_DB_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_6_MASK                                                  0x7FFF0000L
//DIDT_DB_STALL_PATTERN_7
#define DIDT_DB_STALL_PATTERN_7__DIDT_STALL_PATTERN_7__SHIFT                                                  0x0
#define DIDT_DB_STALL_PATTERN_7__DIDT_STALL_PATTERN_7_MASK                                                    0x00007FFFL
//DIDT_DB_MPD_SCALE_FACTOR
//DIDT_DB_THROTTLE_CNTL0
//DIDT_DB_THROTTLE_CNTL1
//DIDT_DB_THROTTLE_CNTL_STATUS
//DIDT_DB_WEIGHT0_3
//DIDT_DB_WEIGHT4_7
//DIDT_DB_WEIGHT8_11
//DIDT_DB_EDC_CTRL
#define DIDT_DB_EDC_CTRL__EDC_EN__SHIFT                                                                       0x0
#define DIDT_DB_EDC_CTRL__EDC_SW_RST__SHIFT                                                                   0x1
#define DIDT_DB_EDC_CTRL__EDC_EN_MASK                                                                         0x00000001L
#define DIDT_DB_EDC_CTRL__EDC_SW_RST_MASK                                                                     0x00000002L
//DIDT_DB_THROTTLE_CTRL
//DIDT_DB_EDC_STALL_PATTERN_1_2
//DIDT_DB_EDC_STALL_PATTERN_3_4
//DIDT_DB_EDC_STALL_PATTERN_5_6
//DIDT_DB_EDC_STALL_PATTERN_7
//DIDT_DB_EDC_STATUS
//DIDT_DB_EDC_STALL_DELAY_1
//DIDT_DB_EDC_OVERFLOW
//DIDT_DB_EDC_ROLLING_POWER_DELTA
//DIDT_TD_CTRL0
#define DIDT_TD_CTRL0__DIDT_CTRL_EN__SHIFT                                                                    0x0
#define DIDT_TD_CTRL0__PHASE_OFFSET__SHIFT                                                                    0x1
#define DIDT_TD_CTRL0__DIDT_CTRL_RST__SHIFT                                                                   0x3
#define DIDT_TD_CTRL0__DIDT_CLK_EN_OVERRIDE__SHIFT                                                            0x4
#define DIDT_TD_CTRL0__DIDT_STALL_CTRL_EN__SHIFT                                                              0x5
#define DIDT_TD_CTRL0__DIDT_TUNING_CTRL_EN__SHIFT                                                             0x6
#define DIDT_TD_CTRL0__DIDT_STALL_AUTO_RELEASE_EN__SHIFT                                                      0x7
#define DIDT_TD_CTRL0__DIDT_HI_POWER_THRESHOLD__SHIFT                                                         0x8
#define DIDT_TD_CTRL0__DIDT_AUTO_MPD_EN__SHIFT                                                                0x18
#define DIDT_TD_CTRL0__DIDT_STALL_EVENT_EN__SHIFT                                                             0x19
#define DIDT_TD_CTRL0__DIDT_STALL_EVENT_COUNTER_CLEAR__SHIFT                                                  0x1a
#define DIDT_TD_CTRL0__DIDT_CTRL_EN_MASK                                                                      0x00000001L
#define DIDT_TD_CTRL0__PHASE_OFFSET_MASK                                                                      0x00000006L
#define DIDT_TD_CTRL0__DIDT_CTRL_RST_MASK                                                                     0x00000008L
#define DIDT_TD_CTRL0__DIDT_CLK_EN_OVERRIDE_MASK                                                              0x00000010L
#define DIDT_TD_CTRL0__DIDT_STALL_CTRL_EN_MASK                                                                0x00000020L
#define DIDT_TD_CTRL0__DIDT_TUNING_CTRL_EN_MASK                                                               0x00000040L
#define DIDT_TD_CTRL0__DIDT_STALL_AUTO_RELEASE_EN_MASK                                                        0x00000080L
#define DIDT_TD_CTRL0__DIDT_HI_POWER_THRESHOLD_MASK                                                           0x00FFFF00L
#define DIDT_TD_CTRL0__DIDT_AUTO_MPD_EN_MASK                                                                  0x01000000L
#define DIDT_TD_CTRL0__DIDT_STALL_EVENT_EN_MASK                                                               0x02000000L
#define DIDT_TD_CTRL0__DIDT_STALL_EVENT_COUNTER_CLEAR_MASK                                                    0x04000000L
//DIDT_TD_CTRL2
#define DIDT_TD_CTRL2__MAX_POWER_DELTA__SHIFT                                                                 0x0
#define DIDT_TD_CTRL2__SHORT_TERM_INTERVAL_SIZE__SHIFT                                                        0x10
#define DIDT_TD_CTRL2__LONG_TERM_INTERVAL_RATIO__SHIFT                                                        0x1b
#define DIDT_TD_CTRL2__MAX_POWER_DELTA_MASK                                                                   0x00003FFFL
#define DIDT_TD_CTRL2__SHORT_TERM_INTERVAL_SIZE_MASK                                                          0x03FF0000L
#define DIDT_TD_CTRL2__LONG_TERM_INTERVAL_RATIO_MASK                                                          0x78000000L
//DIDT_TD_STALL_CTRL
#define DIDT_TD_STALL_CTRL__DIDT_STALL_DELAY_HI__SHIFT                                                        0x0
#define DIDT_TD_STALL_CTRL__DIDT_STALL_DELAY_LO__SHIFT                                                        0x6
#define DIDT_TD_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_HI__SHIFT                                                 0xc
#define DIDT_TD_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_LO__SHIFT                                                 0x12
#define DIDT_TD_STALL_CTRL__DIDT_STALL_DELAY_HI_MASK                                                          0x0000003FL
#define DIDT_TD_STALL_CTRL__DIDT_STALL_DELAY_LO_MASK                                                          0x00000FC0L
#define DIDT_TD_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_HI_MASK                                                   0x0003F000L
#define DIDT_TD_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_LO_MASK                                                   0x00FC0000L
//DIDT_TD_TUNING_CTRL
#define DIDT_TD_TUNING_CTRL__MAX_POWER_DELTA_HI__SHIFT                                                        0x0
#define DIDT_TD_TUNING_CTRL__MAX_POWER_DELTA_LO__SHIFT                                                        0xe
#define DIDT_TD_TUNING_CTRL__MAX_POWER_DELTA_HI_MASK                                                          0x00003FFFL
#define DIDT_TD_TUNING_CTRL__MAX_POWER_DELTA_LO_MASK                                                          0x0FFFC000L
//DIDT_TD_STALL_AUTO_RELEASE_CTRL
//DIDT_TD_CTRL3
#define DIDT_TD_CTRL3__GC_DIDT_ENABLE__SHIFT                                                                  0x0
#define DIDT_TD_CTRL3__GC_DIDT_CLK_EN_OVERRIDE__SHIFT                                                         0x1
#define DIDT_TD_CTRL3__THROTTLE_POLICY__SHIFT                                                                 0x2
#define DIDT_TD_CTRL3__DIDT_TRIGGER_THROTTLE_LOWBIT__SHIFT                                                    0x4
#define DIDT_TD_CTRL3__DIDT_POWER_LEVEL_LOWBIT__SHIFT                                                         0x9
#define DIDT_TD_CTRL3__DIDT_STALL_PATTERN_BIT_NUMS__SHIFT                                                     0xe
#define DIDT_TD_CTRL3__GC_DIDT_LEVEL_COMB_EN__SHIFT                                                           0x16
#define DIDT_TD_CTRL3__SE_DIDT_LEVEL_COMB_EN__SHIFT                                                           0x17
#define DIDT_TD_CTRL3__QUALIFY_STALL_EN__SHIFT                                                                0x18
#define DIDT_TD_CTRL3__DIDT_STALL_SEL__SHIFT                                                                  0x19
#define DIDT_TD_CTRL3__DIDT_FORCE_STALL__SHIFT                                                                0x1b
#define DIDT_TD_CTRL3__DIDT_STALL_DELAY_EN__SHIFT                                                             0x1c
#define DIDT_TD_CTRL3__GC_DIDT_ENABLE_MASK                                                                    0x00000001L
#define DIDT_TD_CTRL3__GC_DIDT_CLK_EN_OVERRIDE_MASK                                                           0x00000002L
#define DIDT_TD_CTRL3__THROTTLE_POLICY_MASK                                                                   0x0000000CL
#define DIDT_TD_CTRL3__DIDT_TRIGGER_THROTTLE_LOWBIT_MASK                                                      0x000001F0L
#define DIDT_TD_CTRL3__DIDT_POWER_LEVEL_LOWBIT_MASK                                                           0x00003E00L
#define DIDT_TD_CTRL3__DIDT_STALL_PATTERN_BIT_NUMS_MASK                                                       0x003FC000L
#define DIDT_TD_CTRL3__GC_DIDT_LEVEL_COMB_EN_MASK                                                             0x00400000L
#define DIDT_TD_CTRL3__SE_DIDT_LEVEL_COMB_EN_MASK                                                             0x00800000L
#define DIDT_TD_CTRL3__QUALIFY_STALL_EN_MASK                                                                  0x01000000L
#define DIDT_TD_CTRL3__DIDT_STALL_SEL_MASK                                                                    0x06000000L
#define DIDT_TD_CTRL3__DIDT_FORCE_STALL_MASK                                                                  0x08000000L
#define DIDT_TD_CTRL3__DIDT_STALL_DELAY_EN_MASK                                                               0x10000000L
//DIDT_TD_STALL_PATTERN_1_2
#define DIDT_TD_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_1__SHIFT                                                0x0
#define DIDT_TD_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_2__SHIFT                                                0x10
#define DIDT_TD_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_1_MASK                                                  0x00007FFFL
#define DIDT_TD_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_2_MASK                                                  0x7FFF0000L
//DIDT_TD_STALL_PATTERN_3_4
#define DIDT_TD_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_3__SHIFT                                                0x0
#define DIDT_TD_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_4__SHIFT                                                0x10
#define DIDT_TD_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_3_MASK                                                  0x00007FFFL
#define DIDT_TD_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_4_MASK                                                  0x7FFF0000L
//DIDT_TD_STALL_PATTERN_5_6
#define DIDT_TD_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_5__SHIFT                                                0x0
#define DIDT_TD_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_6__SHIFT                                                0x10
#define DIDT_TD_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_5_MASK                                                  0x00007FFFL
#define DIDT_TD_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_6_MASK                                                  0x7FFF0000L
//DIDT_TD_STALL_PATTERN_7
#define DIDT_TD_STALL_PATTERN_7__DIDT_STALL_PATTERN_7__SHIFT                                                  0x0
#define DIDT_TD_STALL_PATTERN_7__DIDT_STALL_PATTERN_7_MASK                                                    0x00007FFFL
//DIDT_TD_MPD_SCALE_FACTOR
//DIDT_TD_THROTTLE_CNTL0
//DIDT_TD_THROTTLE_CNTL1
//DIDT_TD_THROTTLE_CNTL_STATUS
//DIDT_TD_WEIGHT0_3
#define DIDT_TD_WEIGHT0_3__WEIGHT0__SHIFT                                                                     0x0
#define DIDT_TD_WEIGHT0_3__WEIGHT1__SHIFT                                                                     0x8
#define DIDT_TD_WEIGHT0_3__WEIGHT2__SHIFT                                                                     0x10
#define DIDT_TD_WEIGHT0_3__WEIGHT3__SHIFT                                                                     0x18
#define DIDT_TD_WEIGHT0_3__WEIGHT0_MASK                                                                       0x000000FFL
#define DIDT_TD_WEIGHT0_3__WEIGHT1_MASK                                                                       0x0000FF00L
#define DIDT_TD_WEIGHT0_3__WEIGHT2_MASK                                                                       0x00FF0000L
#define DIDT_TD_WEIGHT0_3__WEIGHT3_MASK                                                                       0xFF000000L
//DIDT_TD_WEIGHT4_7
#define DIDT_TD_WEIGHT4_7__WEIGHT4__SHIFT                                                                     0x0
#define DIDT_TD_WEIGHT4_7__WEIGHT5__SHIFT                                                                     0x8
#define DIDT_TD_WEIGHT4_7__WEIGHT6__SHIFT                                                                     0x10
#define DIDT_TD_WEIGHT4_7__WEIGHT7__SHIFT                                                                     0x18
#define DIDT_TD_WEIGHT4_7__WEIGHT4_MASK                                                                       0x000000FFL
#define DIDT_TD_WEIGHT4_7__WEIGHT5_MASK                                                                       0x0000FF00L
#define DIDT_TD_WEIGHT4_7__WEIGHT6_MASK                                                                       0x00FF0000L
#define DIDT_TD_WEIGHT4_7__WEIGHT7_MASK                                                                       0xFF000000L
//DIDT_TD_WEIGHT8_11
//DIDT_TD_EDC_CTRL
#define DIDT_TD_EDC_CTRL__EDC_EN__SHIFT                                                                       0x0
#define DIDT_TD_EDC_CTRL__EDC_SW_RST__SHIFT                                                                   0x1
#define DIDT_TD_EDC_CTRL__EDC_CLK_EN_OVERRIDE__SHIFT                                                          0x2
#define DIDT_TD_EDC_CTRL__EDC_FORCE_STALL__SHIFT                                                              0x3
#define DIDT_TD_EDC_CTRL__EDC_TRIGGER_THROTTLE_LOWBIT__SHIFT                                                  0x4
#define DIDT_TD_EDC_CTRL__EDC_STALL_PATTERN_BIT_NUMS__SHIFT                                                   0x9
#define DIDT_TD_EDC_CTRL__EDC_ALLOW_WRITE_PWRDELTA__SHIFT                                                     0x11
#define DIDT_TD_EDC_CTRL__GC_EDC_EN__SHIFT                                                                    0x12
#define DIDT_TD_EDC_CTRL__GC_EDC_STALL_POLICY__SHIFT                                                          0x13
#define DIDT_TD_EDC_CTRL__GC_EDC_LEVEL_COMB_EN__SHIFT                                                         0x15
#define DIDT_TD_EDC_CTRL__SE_EDC_LEVEL_COMB_EN__SHIFT                                                         0x16
#define DIDT_TD_EDC_CTRL__EDC_EN_MASK                                                                         0x00000001L
#define DIDT_TD_EDC_CTRL__EDC_SW_RST_MASK                                                                     0x00000002L
#define DIDT_TD_EDC_CTRL__EDC_CLK_EN_OVERRIDE_MASK                                                            0x00000004L
#define DIDT_TD_EDC_CTRL__EDC_FORCE_STALL_MASK                                                                0x00000008L
#define DIDT_TD_EDC_CTRL__EDC_TRIGGER_THROTTLE_LOWBIT_MASK                                                    0x000001F0L
#define DIDT_TD_EDC_CTRL__EDC_STALL_PATTERN_BIT_NUMS_MASK                                                     0x0001FE00L
#define DIDT_TD_EDC_CTRL__EDC_ALLOW_WRITE_PWRDELTA_MASK                                                       0x00020000L
#define DIDT_TD_EDC_CTRL__GC_EDC_EN_MASK                                                                      0x00040000L
#define DIDT_TD_EDC_CTRL__GC_EDC_STALL_POLICY_MASK                                                            0x00180000L
#define DIDT_TD_EDC_CTRL__GC_EDC_LEVEL_COMB_EN_MASK                                                           0x00200000L
#define DIDT_TD_EDC_CTRL__SE_EDC_LEVEL_COMB_EN_MASK                                                           0x00400000L
//DIDT_TD_THROTTLE_CTRL
//DIDT_TD_EDC_STALL_PATTERN_1_2
//DIDT_TD_EDC_STALL_PATTERN_3_4
//DIDT_TD_EDC_STALL_PATTERN_5_6
//DIDT_TD_EDC_STALL_PATTERN_7
//DIDT_TD_EDC_STATUS
//DIDT_TD_EDC_STALL_DELAY_1
//DIDT_TD_EDC_STALL_DELAY_2
//DIDT_TD_EDC_STALL_DELAY_3
//DIDT_TD_EDC_STALL_DELAY_4
//DIDT_TD_EDC_OVERFLOW
//DIDT_TD_EDC_ROLLING_POWER_DELTA
//DIDT_TCP_CTRL0
#define DIDT_TCP_CTRL0__DIDT_CTRL_EN__SHIFT                                                                   0x0
#define DIDT_TCP_CTRL0__PHASE_OFFSET__SHIFT                                                                   0x1
#define DIDT_TCP_CTRL0__DIDT_CTRL_RST__SHIFT                                                                  0x3
#define DIDT_TCP_CTRL0__DIDT_CLK_EN_OVERRIDE__SHIFT                                                           0x4
#define DIDT_TCP_CTRL0__DIDT_STALL_CTRL_EN__SHIFT                                                             0x5
#define DIDT_TCP_CTRL0__DIDT_TUNING_CTRL_EN__SHIFT                                                            0x6
#define DIDT_TCP_CTRL0__DIDT_STALL_AUTO_RELEASE_EN__SHIFT                                                     0x7
#define DIDT_TCP_CTRL0__DIDT_HI_POWER_THRESHOLD__SHIFT                                                        0x8
#define DIDT_TCP_CTRL0__DIDT_AUTO_MPD_EN__SHIFT                                                               0x18
#define DIDT_TCP_CTRL0__DIDT_STALL_EVENT_EN__SHIFT                                                            0x19
#define DIDT_TCP_CTRL0__DIDT_STALL_EVENT_COUNTER_CLEAR__SHIFT                                                 0x1a
#define DIDT_TCP_CTRL0__DIDT_CTRL_EN_MASK                                                                     0x00000001L
#define DIDT_TCP_CTRL0__PHASE_OFFSET_MASK                                                                     0x00000006L
#define DIDT_TCP_CTRL0__DIDT_CTRL_RST_MASK                                                                    0x00000008L
#define DIDT_TCP_CTRL0__DIDT_CLK_EN_OVERRIDE_MASK                                                             0x00000010L
#define DIDT_TCP_CTRL0__DIDT_STALL_CTRL_EN_MASK                                                               0x00000020L
#define DIDT_TCP_CTRL0__DIDT_TUNING_CTRL_EN_MASK                                                              0x00000040L
#define DIDT_TCP_CTRL0__DIDT_STALL_AUTO_RELEASE_EN_MASK                                                       0x00000080L
#define DIDT_TCP_CTRL0__DIDT_HI_POWER_THRESHOLD_MASK                                                          0x00FFFF00L
#define DIDT_TCP_CTRL0__DIDT_AUTO_MPD_EN_MASK                                                                 0x01000000L
#define DIDT_TCP_CTRL0__DIDT_STALL_EVENT_EN_MASK                                                              0x02000000L
#define DIDT_TCP_CTRL0__DIDT_STALL_EVENT_COUNTER_CLEAR_MASK                                                   0x04000000L
//DIDT_TCP_CTRL2
#define DIDT_TCP_CTRL2__MAX_POWER_DELTA__SHIFT                                                                0x0
#define DIDT_TCP_CTRL2__SHORT_TERM_INTERVAL_SIZE__SHIFT                                                       0x10
#define DIDT_TCP_CTRL2__LONG_TERM_INTERVAL_RATIO__SHIFT                                                       0x1b
#define DIDT_TCP_CTRL2__MAX_POWER_DELTA_MASK                                                                  0x00003FFFL
#define DIDT_TCP_CTRL2__SHORT_TERM_INTERVAL_SIZE_MASK                                                         0x03FF0000L
#define DIDT_TCP_CTRL2__LONG_TERM_INTERVAL_RATIO_MASK                                                         0x78000000L
//DIDT_TCP_STALL_CTRL
#define DIDT_TCP_STALL_CTRL__DIDT_STALL_DELAY_HI__SHIFT                                                       0x0
#define DIDT_TCP_STALL_CTRL__DIDT_STALL_DELAY_LO__SHIFT                                                       0x6
#define DIDT_TCP_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_HI__SHIFT                                                0xc
#define DIDT_TCP_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_LO__SHIFT                                                0x12
#define DIDT_TCP_STALL_CTRL__DIDT_STALL_DELAY_HI_MASK                                                         0x0000003FL
#define DIDT_TCP_STALL_CTRL__DIDT_STALL_DELAY_LO_MASK                                                         0x00000FC0L
#define DIDT_TCP_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_HI_MASK                                                  0x0003F000L
#define DIDT_TCP_STALL_CTRL__DIDT_MAX_STALLS_ALLOWED_LO_MASK                                                  0x00FC0000L
//DIDT_TCP_TUNING_CTRL
#define DIDT_TCP_TUNING_CTRL__MAX_POWER_DELTA_HI__SHIFT                                                       0x0
#define DIDT_TCP_TUNING_CTRL__MAX_POWER_DELTA_LO__SHIFT                                                       0xe
#define DIDT_TCP_TUNING_CTRL__MAX_POWER_DELTA_HI_MASK                                                         0x00003FFFL
#define DIDT_TCP_TUNING_CTRL__MAX_POWER_DELTA_LO_MASK                                                         0x0FFFC000L
//DIDT_TCP_STALL_AUTO_RELEASE_CTRL
//DIDT_TCP_CTRL3
#define DIDT_TCP_CTRL3__GC_DIDT_ENABLE__SHIFT                                                                 0x0
#define DIDT_TCP_CTRL3__GC_DIDT_CLK_EN_OVERRIDE__SHIFT                                                        0x1
#define DIDT_TCP_CTRL3__THROTTLE_POLICY__SHIFT                                                                0x2
#define DIDT_TCP_CTRL3__DIDT_TRIGGER_THROTTLE_LOWBIT__SHIFT                                                   0x4
#define DIDT_TCP_CTRL3__DIDT_POWER_LEVEL_LOWBIT__SHIFT                                                        0x9
#define DIDT_TCP_CTRL3__DIDT_STALL_PATTERN_BIT_NUMS__SHIFT                                                    0xe
#define DIDT_TCP_CTRL3__GC_DIDT_LEVEL_COMB_EN__SHIFT                                                          0x16
#define DIDT_TCP_CTRL3__SE_DIDT_LEVEL_COMB_EN__SHIFT                                                          0x17
#define DIDT_TCP_CTRL3__QUALIFY_STALL_EN__SHIFT                                                               0x18
#define DIDT_TCP_CTRL3__DIDT_STALL_SEL__SHIFT                                                                 0x19
#define DIDT_TCP_CTRL3__DIDT_FORCE_STALL__SHIFT                                                               0x1b
#define DIDT_TCP_CTRL3__DIDT_STALL_DELAY_EN__SHIFT                                                            0x1c
#define DIDT_TCP_CTRL3__GC_DIDT_ENABLE_MASK                                                                   0x00000001L
#define DIDT_TCP_CTRL3__GC_DIDT_CLK_EN_OVERRIDE_MASK                                                          0x00000002L
#define DIDT_TCP_CTRL3__THROTTLE_POLICY_MASK                                                                  0x0000000CL
#define DIDT_TCP_CTRL3__DIDT_TRIGGER_THROTTLE_LOWBIT_MASK                                                     0x000001F0L
#define DIDT_TCP_CTRL3__DIDT_POWER_LEVEL_LOWBIT_MASK                                                          0x00003E00L
#define DIDT_TCP_CTRL3__DIDT_STALL_PATTERN_BIT_NUMS_MASK                                                      0x003FC000L
#define DIDT_TCP_CTRL3__GC_DIDT_LEVEL_COMB_EN_MASK                                                            0x00400000L
#define DIDT_TCP_CTRL3__SE_DIDT_LEVEL_COMB_EN_MASK                                                            0x00800000L
#define DIDT_TCP_CTRL3__QUALIFY_STALL_EN_MASK                                                                 0x01000000L
#define DIDT_TCP_CTRL3__DIDT_STALL_SEL_MASK                                                                   0x06000000L
#define DIDT_TCP_CTRL3__DIDT_FORCE_STALL_MASK                                                                 0x08000000L
#define DIDT_TCP_CTRL3__DIDT_STALL_DELAY_EN_MASK                                                              0x10000000L
//DIDT_TCP_STALL_PATTERN_1_2
#define DIDT_TCP_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_1__SHIFT                                               0x0
#define DIDT_TCP_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_2__SHIFT                                               0x10
#define DIDT_TCP_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_1_MASK                                                 0x00007FFFL
#define DIDT_TCP_STALL_PATTERN_1_2__DIDT_STALL_PATTERN_2_MASK                                                 0x7FFF0000L
//DIDT_TCP_STALL_PATTERN_3_4
#define DIDT_TCP_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_3__SHIFT                                               0x0
#define DIDT_TCP_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_4__SHIFT                                               0x10
#define DIDT_TCP_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_3_MASK                                                 0x00007FFFL
#define DIDT_TCP_STALL_PATTERN_3_4__DIDT_STALL_PATTERN_4_MASK                                                 0x7FFF0000L
//DIDT_TCP_STALL_PATTERN_5_6
#define DIDT_TCP_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_5__SHIFT                                               0x0
#define DIDT_TCP_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_6__SHIFT                                               0x10
#define DIDT_TCP_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_5_MASK                                                 0x00007FFFL
#define DIDT_TCP_STALL_PATTERN_5_6__DIDT_STALL_PATTERN_6_MASK                                                 0x7FFF0000L
//DIDT_TCP_STALL_PATTERN_7
#define DIDT_TCP_STALL_PATTERN_7__DIDT_STALL_PATTERN_7__SHIFT                                                 0x0
#define DIDT_TCP_STALL_PATTERN_7__DIDT_STALL_PATTERN_7_MASK                                                   0x00007FFFL
//DIDT_TCP_MPD_SCALE_FACTOR
//DIDT_TCP_THROTTLE_CNTL0
//DIDT_TCP_THROTTLE_CNTL1
//DIDT_TCP_THROTTLE_CNTL_STATUS
//DIDT_TCP_WEIGHT0_3
#define DIDT_TCP_WEIGHT0_3__WEIGHT0__SHIFT                                                                    0x0
#define DIDT_TCP_WEIGHT0_3__WEIGHT1__SHIFT                                                                    0x8
#define DIDT_TCP_WEIGHT0_3__WEIGHT2__SHIFT                                                                    0x10
#define DIDT_TCP_WEIGHT0_3__WEIGHT3__SHIFT                                                                    0x18
#define DIDT_TCP_WEIGHT0_3__WEIGHT0_MASK                                                                      0x000000FFL
#define DIDT_TCP_WEIGHT0_3__WEIGHT1_MASK                                                                      0x0000FF00L
#define DIDT_TCP_WEIGHT0_3__WEIGHT2_MASK                                                                      0x00FF0000L
#define DIDT_TCP_WEIGHT0_3__WEIGHT3_MASK                                                                      0xFF000000L
//DIDT_TCP_WEIGHT4_7
#define DIDT_TCP_WEIGHT4_7__WEIGHT4__SHIFT                                                                    0x0
#define DIDT_TCP_WEIGHT4_7__WEIGHT5__SHIFT                                                                    0x8
#define DIDT_TCP_WEIGHT4_7__WEIGHT6__SHIFT                                                                    0x10
#define DIDT_TCP_WEIGHT4_7__WEIGHT7__SHIFT                                                                    0x18
#define DIDT_TCP_WEIGHT4_7__WEIGHT4_MASK                                                                      0x000000FFL
#define DIDT_TCP_WEIGHT4_7__WEIGHT5_MASK                                                                      0x0000FF00L
#define DIDT_TCP_WEIGHT4_7__WEIGHT6_MASK                                                                      0x00FF0000L
#define DIDT_TCP_WEIGHT4_7__WEIGHT7_MASK                                                                      0xFF000000L
//DIDT_TCP_WEIGHT8_11
//DIDT_TCP_EDC_CTRL
#define DIDT_TCP_EDC_CTRL__EDC_EN__SHIFT                                                                      0x0
#define DIDT_TCP_EDC_CTRL__EDC_SW_RST__SHIFT                                                                  0x1
#define DIDT_TCP_EDC_CTRL__EDC_EN_MASK                                                                        0x00000001L
#define DIDT_TCP_EDC_CTRL__EDC_SW_RST_MASK                                                                    0x00000002L
//DIDT_TCP_THROTTLE_CTRL
//DIDT_TCP_EDC_STALL_PATTERN_1_2
//DIDT_TCP_EDC_STALL_PATTERN_3_4
//DIDT_TCP_EDC_STALL_PATTERN_5_6
//DIDT_TCP_EDC_STALL_PATTERN_7
//DIDT_TCP_EDC_STATUS
//DIDT_TCP_EDC_STALL_DELAY_1
//DIDT_TCP_EDC_STALL_DELAY_2
//DIDT_TCP_EDC_STALL_DELAY_3
//DIDT_TCP_EDC_STALL_DELAY_4
//DIDT_TCP_EDC_OVERFLOW
//DIDT_TCP_EDC_ROLLING_POWER_DELTA
//DIDT_SQ_STALL_EVENT_COUNTER
//DIDT_DB_STALL_EVENT_COUNTER
//DIDT_TD_STALL_EVENT_COUNTER
//DIDT_TCP_STALL_EVENT_COUNTER
//DIDT_DBR_STALL_EVENT_COUNTER
//DIDT_SQ_EDC_PCC_PERF_COUNTER
//DIDT_TD_EDC_PCC_PERF_COUNTER
//DIDT_TCP_EDC_PCC_PERF_COUNTER
//DIDT_DB_EDC_PCC_PERF_COUNTER
//DIDT_DBR_EDC_PCC_PERF_COUNTER
//DIDT_SQ_CTRL1
#define DIDT_SQ_CTRL1__MIN_POWER__SHIFT                                                                       0x0
#define DIDT_SQ_CTRL1__MAX_POWER__SHIFT                                                                       0x10
#define DIDT_SQ_CTRL1__MIN_POWER_MASK                                                                         0x0000FFFFL
#define DIDT_SQ_CTRL1__MAX_POWER_MASK                                                                         0xFFFF0000L
//DIDT_SQ_EDC_THRESHOLD
//DIDT_DB_CTRL1
#define DIDT_DB_CTRL1__MIN_POWER__SHIFT                                                                       0x0
#define DIDT_DB_CTRL1__MAX_POWER__SHIFT                                                                       0x10
#define DIDT_DB_CTRL1__MIN_POWER_MASK                                                                         0x0000FFFFL
#define DIDT_DB_CTRL1__MAX_POWER_MASK                                                                         0xFFFF0000L
//DIDT_DB_EDC_THRESHOLD
//DIDT_TD_CTRL1
#define DIDT_TD_CTRL1__MIN_POWER__SHIFT                                                                       0x0
#define DIDT_TD_CTRL1__MAX_POWER__SHIFT                                                                       0x10
#define DIDT_TD_CTRL1__MIN_POWER_MASK                                                                         0x0000FFFFL
#define DIDT_TD_CTRL1__MAX_POWER_MASK                                                                         0xFFFF0000L
//DIDT_TD_EDC_THRESHOLD
//DIDT_TCP_CTRL1
#define DIDT_TCP_CTRL1__MIN_POWER__SHIFT                                                                      0x0
#define DIDT_TCP_CTRL1__MAX_POWER__SHIFT                                                                      0x10
#define DIDT_TCP_CTRL1__MIN_POWER_MASK                                                                        0x0000FFFFL
#define DIDT_TCP_CTRL1__MAX_POWER_MASK                                                                        0xFFFF0000L
//DIDT_TCP_EDC_THRESHOLD


// addressBlock: gc_cpdec
//CP_CPC_STATUS
//CP_CPC_BUSY_STAT
//CP_CPC_STALLED_STAT1
//CP_CPF_STATUS
//CP_CPF_BUSY_STAT
//CP_CPF_STALLED_STAT1
//CP_CPC_GRBM_FREE_COUNT
//CP_CPC_PRIV_VIOLATION_ADDR
//CP_MEC_CNTL
#define CP_MEC_CNTL__MEC_ME1_PIPE0_RESET__SHIFT                                                               0x10
#define CP_MEC_CNTL__MEC_ME1_PIPE1_RESET__SHIFT                                                               0x11
#define CP_MEC_CNTL__MEC_ME1_PIPE2_RESET__SHIFT                                                               0x12
#define CP_MEC_CNTL__MEC_ME1_PIPE3_RESET__SHIFT                                                               0x13
#define CP_MEC_CNTL__MEC_ME2_PIPE0_RESET__SHIFT                                                               0x14
#define CP_MEC_CNTL__MEC_ME2_PIPE1_RESET__SHIFT                                                               0x15
#define CP_MEC_CNTL__MEC_ME2_HALT__SHIFT                                                                      0x1c
#define CP_MEC_CNTL__MEC_ME1_HALT__SHIFT                                                                      0x1e
#define CP_MEC_CNTL__MEC_INVALIDATE_ICACHE_MASK                                                               0x00000010L
#define CP_MEC_CNTL__MEC_ME1_PIPE0_RESET_MASK                                                                 0x00010000L
#define CP_MEC_CNTL__MEC_ME1_PIPE1_RESET_MASK                                                                 0x00020000L
#define CP_MEC_CNTL__MEC_ME1_PIPE2_RESET_MASK                                                                 0x00040000L
#define CP_MEC_CNTL__MEC_ME1_PIPE3_RESET_MASK                                                                 0x00080000L
#define CP_MEC_CNTL__MEC_ME2_PIPE0_RESET_MASK                                                                 0x00100000L
#define CP_MEC_CNTL__MEC_ME2_PIPE1_RESET_MASK                                                                 0x00200000L
#define CP_MEC_CNTL__MEC_ME2_HALT_MASK                                                                        0x10000000L
#define CP_MEC_CNTL__MEC_ME1_HALT_MASK                                                                        0x40000000L
//CP_MEC_ME1_HEADER_DUMP
//CP_MEC_ME2_HEADER_DUMP
//CP_CPC_SCRATCH_INDEX
//CP_CPC_SCRATCH_DATA
//CP_CPF_GRBM_FREE_COUNT
//CP_CPC_HALT_HYST_COUNT
//CP_CE_COMPARE_COUNT
//CP_CE_DE_COUNT
//CP_DE_CE_COUNT
//CP_DE_LAST_INVAL_COUNT
//CP_DE_DE_COUNT
//CP_STALLED_STAT3
//CP_STALLED_STAT1
//CP_STALLED_STAT2
//CP_BUSY_STAT
//CP_STAT
//CP_ME_HEADER_DUMP
//CP_PFP_HEADER_DUMP
//CP_GRBM_FREE_COUNT
//CP_CE_HEADER_DUMP
//CP_PFP_INSTR_PNTR
//CP_ME_INSTR_PNTR
//CP_CE_INSTR_PNTR
//CP_MEC1_INSTR_PNTR
//CP_MEC2_INSTR_PNTR
//CP_CSF_STAT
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
//CP_CNTX_STAT
//CP_ME_PREEMPTION
//CP_ROQ_THRESHOLDS
//CP_MEQ_STQ_THRESHOLD
//CP_RB2_RPTR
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
//CP_QUEUE_THRESHOLDS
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
//CP_CEQ1_AVAIL
//CP_CEQ2_AVAIL
//CP_CE_ROQ_RB_STAT
//CP_CE_ROQ_IB1_STAT
//CP_CE_ROQ_IB2_STAT
//CP_PRIV_VIOLATION_ADDR


// addressBlock: gc_cppdec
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
#define CP_RB0_CNTL__RB_BUFSZ_MASK                                                                            0x0000003FL
#define CP_RB0_CNTL__RB_BLKSZ_MASK                                                                            0x00003F00L
#define CP_RB0_CNTL__MIN_IB_AVAILSZ_MASK                                                                      0x00C00000L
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
//CP_RB_WPTR_POLL_ADDR_LO
//CP_RB_WPTR_POLL_ADDR_HI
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
//CP_ME0_PIPE2_PRIORITY
//CP_RING2_PRIORITY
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
//CP_RB2_WPTR
//CP_RB_DOORBELL_CONTROL
#define CP_RB_DOORBELL_CONTROL__DOORBELL_OFFSET__SHIFT                                                        0x2
#define CP_RB_DOORBELL_CONTROL__DOORBELL_EN__SHIFT                                                            0x1e
#define CP_RB_DOORBELL_CONTROL__DOORBELL_HIT__SHIFT                                                           0x1f
#define CP_RB_DOORBELL_CONTROL__DOORBELL_OFFSET_MASK                                                          0x0FFFFFFCL
#define CP_RB_DOORBELL_CONTROL__DOORBELL_EN_MASK                                                              0x40000000L
#define CP_RB_DOORBELL_CONTROL__DOORBELL_HIT_MASK                                                             0x80000000L
//CP_RB_DOORBELL_RANGE_LOWER
#define CP_RB_DOORBELL_RANGE_LOWER__DOORBELL_RANGE_LOWER__SHIFT                                               0x2
#define CP_RB_DOORBELL_RANGE_LOWER__DOORBELL_RANGE_LOWER_MASK                                                 0x0FFFFFFCL
//CP_RB_DOORBELL_RANGE_UPPER
#define CP_RB_DOORBELL_RANGE_UPPER__DOORBELL_RANGE_UPPER_MASK                                                 0x0FFFFFFCL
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
//CP_RB2_BASE
//CP_RB2_CNTL
//CP_RB2_RPTR_ADDR
//CP_RB2_RPTR_ADDR_HI
//CP_RB0_ACTIVE
//CP_RB_ACTIVE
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
//CP_INT_CNTL_RING2
#define CP_INT_CNTL_RING2__CP_ECC_ERROR_INT_ENABLE__SHIFT                                                     0xe
#define CP_INT_CNTL_RING2__CP_ECC_ERROR_INT_ENABLE_MASK                                                       0x00004000L
//CP_INT_STATUS_RING0
//CP_INT_STATUS_RING1
//CP_INT_STATUS_RING2
//CP_ME_F32_INTERRUPT
//CP_PFP_F32_INTERRUPT
//CP_CE_F32_INTERRUPT
//CP_MEC1_F32_INTERRUPT
//CP_MEC2_F32_INTERRUPT
//CP_PWR_CNTL
//CP_MEM_SLP_CNTL
#define CP_MEM_SLP_CNTL__CP_MEM_LS_EN__SHIFT                                                                  0x0
#define CP_MEM_SLP_CNTL__CP_MEM_LS_EN_MASK                                                                    0x00000001L
//CP_ECC_DMA_FIRST_OCCURRENCE
//CP_ECC_FIRSTOCCURRENCE
//CP_ECC_FIRSTOCCURRENCE_RING0
//CP_ECC_FIRSTOCCURRENCE_RING1
//CP_ECC_FIRSTOCCURRENCE_RING2
//GB_EDC_MODE
#define GB_EDC_MODE__DED_MODE__SHIFT                                                                          0x14
#define GB_EDC_MODE__PROP_FED__SHIFT                                                                          0x1d
#define GB_EDC_MODE__DED_MODE_MASK                                                                            0x00300000L
#define GB_EDC_MODE__PROP_FED_MASK                                                                            0x20000000L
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
//CP_ME1_INT_STAT_DEBUG
//CP_ME2_INT_STAT_DEBUG
//CP_ME2_PIPE0_INT_STATUS
//CP_ME2_PIPE1_INT_STATUS
//CP_ME2_PIPE2_INT_STATUS
//CP_ME2_PIPE3_INT_STATUS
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
//CP_CE_PRGRM_CNTR_START
//CP_PFP_PRGRM_CNTR_START
//CP_ME_PRGRM_CNTR_START
//CP_MEC1_PRGRM_CNTR_START
//CP_MEC2_PRGRM_CNTR_START
//CP_CE_INTR_ROUTINE_START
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
#define CP_VMID_RESET__RESET_REQUEST_MASK                                                                     0x0000FFFFL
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
//CP_CPC_IC_BASE_LO
#define CP_CPC_IC_BASE_LO__IC_BASE_LO_MASK                                                                    0xFFFFF000L
//CP_CPC_IC_BASE_HI
#define CP_CPC_IC_BASE_HI__IC_BASE_HI_MASK                                                                    0x0000FFFFL
//CP_CPC_IC_BASE_CNTL
#define CP_CPC_IC_BASE_CNTL__VMID__SHIFT                                                                      0x0
#define CP_CPC_IC_BASE_CNTL__CACHE_POLICY__SHIFT                                                              0x18
#define CP_CPC_IC_BASE_CNTL__VMID_MASK                                                                        0x0000000FL
#define CP_CPC_IC_BASE_CNTL__CACHE_POLICY_MASK                                                                0x01000000L
//CP_CPC_IC_OP_CNTL
#define CP_CPC_IC_OP_CNTL__INVALIDATE_CACHE__SHIFT                                                            0x0
#define CP_CPC_IC_OP_CNTL__INVALIDATE_CACHE_MASK                                                              0x00000001L
//CP_MEC1_F32_INT_DIS
//CP_MEC2_F32_INT_DIS
//CP_VMID_STATUS


// addressBlock: gc_cppdec2
//CP_RB_DOORBELL_CONTROL_SCH_0
//CP_RB_DOORBELL_CONTROL_SCH_1
//CP_RB_DOORBELL_CONTROL_SCH_2
//CP_RB_DOORBELL_CONTROL_SCH_3
//CP_RB_DOORBELL_CONTROL_SCH_4
//CP_RB_DOORBELL_CONTROL_SCH_5
//CP_RB_DOORBELL_CONTROL_SCH_6
//CP_RB_DOORBELL_CONTROL_SCH_7
//CP_RB_DOORBELL_CLEAR
//CPF_EDC_TAG_CNT
#define CPF_EDC_TAG_CNT__DED_COUNT__SHIFT                                                                     0x0
#define CPF_EDC_TAG_CNT__SEC_COUNT__SHIFT                                                                     0x2
#define CPF_EDC_TAG_CNT__DED_COUNT_MASK                                                                       0x00000003L
#define CPF_EDC_TAG_CNT__SEC_COUNT_MASK                                                                       0x0000000CL
//CPF_EDC_ROQ_CNT
#define CPF_EDC_ROQ_CNT__DED_COUNT_ME1__SHIFT                                                                 0x0
#define CPF_EDC_ROQ_CNT__SEC_COUNT_ME1__SHIFT                                                                 0x2
#define CPF_EDC_ROQ_CNT__DED_COUNT_ME2__SHIFT                                                                 0x4
#define CPF_EDC_ROQ_CNT__SEC_COUNT_ME2__SHIFT                                                                 0x6
#define CPF_EDC_ROQ_CNT__DED_COUNT_ME1_MASK                                                                   0x00000003L
#define CPF_EDC_ROQ_CNT__SEC_COUNT_ME1_MASK                                                                   0x0000000CL
#define CPF_EDC_ROQ_CNT__DED_COUNT_ME2_MASK                                                                   0x00000030L
#define CPF_EDC_ROQ_CNT__SEC_COUNT_ME2_MASK                                                                   0x000000C0L
//CPG_EDC_TAG_CNT
#define CPG_EDC_TAG_CNT__DED_COUNT__SHIFT                                                                     0x0
#define CPG_EDC_TAG_CNT__SEC_COUNT__SHIFT                                                                     0x2
#define CPG_EDC_TAG_CNT__DED_COUNT_MASK                                                                       0x00000003L
#define CPG_EDC_TAG_CNT__SEC_COUNT_MASK                                                                       0x0000000CL
//CPG_EDC_DMA_CNT
#define CPG_EDC_DMA_CNT__TAG_DED_COUNT__SHIFT                                                                 0x4
#define CPG_EDC_DMA_CNT__TAG_SEC_COUNT__SHIFT                                                                 0x6
#define CPG_EDC_DMA_CNT__TAG_DED_COUNT_MASK                                                                   0x00000030L
#define CPG_EDC_DMA_CNT__TAG_SEC_COUNT_MASK                                                                   0x000000C0L
//CPC_EDC_SCRATCH_CNT
#define CPC_EDC_SCRATCH_CNT__DED_COUNT__SHIFT                                                                 0x0
#define CPC_EDC_SCRATCH_CNT__SEC_COUNT__SHIFT                                                                 0x2
#define CPC_EDC_SCRATCH_CNT__DED_COUNT_MASK                                                                   0x00000003L
#define CPC_EDC_SCRATCH_CNT__SEC_COUNT_MASK                                                                   0x0000000CL
//CPC_EDC_UCODE_CNT
#define CPC_EDC_UCODE_CNT__DED_COUNT__SHIFT                                                                   0x0
#define CPC_EDC_UCODE_CNT__SEC_COUNT__SHIFT                                                                   0x2
#define CPC_EDC_UCODE_CNT__DED_COUNT_MASK                                                                     0x00000003L
#define CPC_EDC_UCODE_CNT__SEC_COUNT_MASK                                                                     0x0000000CL
//DC_EDC_STATE_CNT
#define DC_EDC_STATE_CNT__DED_COUNT_ME1__SHIFT                                                                0x0
#define DC_EDC_STATE_CNT__SEC_COUNT_ME1__SHIFT                                                                0x2
#define DC_EDC_STATE_CNT__DED_COUNT_ME1_MASK                                                                  0x00000003L
#define DC_EDC_STATE_CNT__SEC_COUNT_ME1_MASK                                                                  0x0000000CL
//DC_EDC_CSINVOC_CNT
#define DC_EDC_CSINVOC_CNT__DED_COUNT_ME1__SHIFT                                                              0x0
#define DC_EDC_CSINVOC_CNT__SEC_COUNT_ME1__SHIFT                                                              0x2
#define DC_EDC_CSINVOC_CNT__DED_COUNT1_ME1__SHIFT                                                             0x4
#define DC_EDC_CSINVOC_CNT__SEC_COUNT1_ME1__SHIFT                                                             0x6
#define DC_EDC_CSINVOC_CNT__DED_COUNT_ME1_MASK                                                                0x00000003L
#define DC_EDC_CSINVOC_CNT__SEC_COUNT_ME1_MASK                                                                0x0000000CL
#define DC_EDC_CSINVOC_CNT__DED_COUNT1_ME1_MASK                                                               0x00000030L
#define DC_EDC_CSINVOC_CNT__SEC_COUNT1_ME1_MASK                                                               0x000000C0L
//DC_EDC_RESTORE_CNT
#define DC_EDC_RESTORE_CNT__DED_COUNT_ME1__SHIFT                                                              0x0
#define DC_EDC_RESTORE_CNT__SEC_COUNT_ME1__SHIFT                                                              0x2
#define DC_EDC_RESTORE_CNT__DED_COUNT1_ME1__SHIFT                                                             0x4
#define DC_EDC_RESTORE_CNT__SEC_COUNT1_ME1__SHIFT                                                             0x6
#define DC_EDC_RESTORE_CNT__DED_COUNT_ME1_MASK                                                                0x00000003L
#define DC_EDC_RESTORE_CNT__SEC_COUNT_ME1_MASK                                                                0x0000000CL
#define DC_EDC_RESTORE_CNT__DED_COUNT1_ME1_MASK                                                               0x00000030L
#define DC_EDC_RESTORE_CNT__SEC_COUNT1_ME1_MASK                                                               0x000000C0L
//CP_CPF_DSM_CNTL
//CP_CPG_DSM_CNTL
//CP_CPC_DSM_CNTL
//CP_CPF_DSM_CNTL2
//CP_CPG_DSM_CNTL2
//CP_CPC_DSM_CNTL2
//CP_CPF_DSM_CNTL2A
//CP_CPG_DSM_CNTL2A
//CP_CPC_DSM_CNTL2A
//CP_EDC_FUE_CNTL
//CP_GFX_MQD_CONTROL
#define CP_GFX_MQD_CONTROL__VMID__SHIFT                                                                       0x0
#define CP_GFX_MQD_CONTROL__PRIV_STATE__SHIFT                                                                 0x8
#define CP_GFX_MQD_CONTROL__CACHE_POLICY__SHIFT                                                               0x18
#define CP_GFX_MQD_CONTROL__VMID_MASK                                                                         0x0000000FL
#define CP_GFX_MQD_CONTROL__PRIV_STATE_MASK                                                                   0x00000100L
#define CP_GFX_MQD_CONTROL__CACHE_POLICY_MASK                                                                 0x01000000L
//CP_GFX_MQD_BASE_ADDR
//CP_GFX_MQD_BASE_ADDR_HI
//CP_RB_STATUS
//CPG_UTCL1_STATUS
//CPC_UTCL1_STATUS
//CPF_UTCL1_STATUS
//CP_SD_CNTL
//CP_SOFT_RESET_CNTL
#define CP_SOFT_RESET_CNTL__CMP_HQD_REG_RESET__SHIFT                                                          0x2
#define CP_SOFT_RESET_CNTL__CMP_HQD_REG_RESET_MASK                                                            0x00000004L
//CP_CPC_GFX_CNTL


// addressBlock: gc_cpphqddec
//CP_HQD_GFX_CONTROL
#define CP_HQD_GFX_CONTROL__DB_UPDATED_MSG_EN__SHIFT                                                          0xf
//CP_HQD_GFX_STATUS
//CP_HPD_ROQ_OFFSETS
//CP_HPD_STATUS0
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
#define CP_HQD_PQ_CONTROL__ROQ_PQ_IB_FLIP__SHIFT                                                              0x1d
#define CP_HQD_PQ_CONTROL__PRIV_STATE__SHIFT                                                                  0x1e
#define CP_HQD_PQ_CONTROL__KMD_QUEUE__SHIFT                                                                   0x1f
#define CP_HQD_PQ_CONTROL__QUEUE_SIZE_MASK                                                                    0x0000003FL
#define CP_HQD_PQ_CONTROL__RPTR_BLOCK_SIZE_MASK                                                               0x00003F00L
#define CP_HQD_PQ_CONTROL__TMZ_MASK                                                                           0x00400000L
#define CP_HQD_PQ_CONTROL__NO_UPDATE_RPTR_MASK                                                                0x08000000L
#define CP_HQD_PQ_CONTROL__UNORD_DISPATCH_MASK                                                                0x10000000L
#define CP_HQD_PQ_CONTROL__ROQ_PQ_IB_FLIP_MASK                                                                0x20000000L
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
#define CP_HQD_DEQUEUE_REQUEST__DEQUEUE_REQ_MASK                                                              0x00000007L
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




// addressBlock: gc_didtdec
//DIDT_IND_INDEX
//DIDT_IND_DATA
//DIDT_INDEX_AUTO_INCR_EN


// addressBlock: gc_ea_gceadec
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
//GCEA_ADDRNORM_BASE_ADDR0
//GCEA_ADDRNORM_LIMIT_ADDR0
//GCEA_ADDRNORM_BASE_ADDR1
//GCEA_ADDRNORM_LIMIT_ADDR1
//GCEA_ADDRNORM_OFFSET_ADDR1
//GCEA_ADDRNORM_BASE_ADDR2
//GCEA_ADDRNORM_LIMIT_ADDR2
//GCEA_ADDRNORM_BASE_ADDR3
//GCEA_ADDRNORM_LIMIT_ADDR3
//GCEA_ADDRNORM_OFFSET_ADDR3
//GCEA_ADDRNORM_MEGABASE_ADDR0
//GCEA_ADDRNORM_MEGALIMIT_ADDR0
//GCEA_ADDRNORM_MEGABASE_ADDR1
//GCEA_ADDRNORM_MEGALIMIT_ADDR1
//GCEA_ADDRNORMDRAM_HOLE_CNTL
//GCEA_ADDRNORMGMI_HOLE_CNTL
//GCEA_ADDRNORMDRAM_NP2_CHANNEL_CFG
//GCEA_ADDRNORMGMI_NP2_CHANNEL_CFG
//GCEA_ADDRDEC_BANK_CFG
//GCEA_ADDRDEC_MISC_CFG
//GCEA_ADDRDECDRAM_HARVEST_ENABLE
//GCEA_ADDRDECGMI_HARVEST_ENABLE
//GCEA_ADDRDEC0_BASE_ADDR_CS0
//GCEA_ADDRDEC0_BASE_ADDR_CS1
//GCEA_ADDRDEC0_BASE_ADDR_CS2
//GCEA_ADDRDEC0_BASE_ADDR_CS3
//GCEA_ADDRDEC0_BASE_ADDR_SECCS0
//GCEA_ADDRDEC0_BASE_ADDR_SECCS1
//GCEA_ADDRDEC0_BASE_ADDR_SECCS2
//GCEA_ADDRDEC0_BASE_ADDR_SECCS3
//GCEA_ADDRDEC0_ADDR_MASK_CS01
//GCEA_ADDRDEC0_ADDR_MASK_CS23
//GCEA_ADDRDEC0_ADDR_MASK_SECCS01
//GCEA_ADDRDEC0_ADDR_MASK_SECCS23
//GCEA_ADDRDEC0_ADDR_CFG_CS01
//GCEA_ADDRDEC0_ADDR_CFG_CS23
//GCEA_ADDRDEC0_ADDR_SEL_CS01
//GCEA_ADDRDEC0_ADDR_SEL_CS23
//GCEA_ADDRDEC0_ADDR_SEL2_CS01
//GCEA_ADDRDEC0_ADDR_SEL2_CS23
//GCEA_ADDRDEC0_COL_SEL_LO_CS01
//GCEA_ADDRDEC0_COL_SEL_LO_CS23
//GCEA_ADDRDEC0_COL_SEL_HI_CS01
//GCEA_ADDRDEC0_COL_SEL_HI_CS23
//GCEA_ADDRDEC0_RM_SEL_CS01
//GCEA_ADDRDEC0_RM_SEL_CS23
//GCEA_ADDRDEC0_RM_SEL_SECCS01
//GCEA_ADDRDEC0_RM_SEL_SECCS23
//GCEA_ADDRDEC1_BASE_ADDR_CS0
//GCEA_ADDRDEC1_BASE_ADDR_CS1
//GCEA_ADDRDEC1_BASE_ADDR_CS2
//GCEA_ADDRDEC1_BASE_ADDR_CS3
//GCEA_ADDRDEC1_BASE_ADDR_SECCS0
//GCEA_ADDRDEC1_BASE_ADDR_SECCS1
//GCEA_ADDRDEC1_BASE_ADDR_SECCS2
//GCEA_ADDRDEC1_BASE_ADDR_SECCS3
//GCEA_ADDRDEC1_ADDR_MASK_CS01
//GCEA_ADDRDEC1_ADDR_MASK_CS23
//GCEA_ADDRDEC1_ADDR_MASK_SECCS01
//GCEA_ADDRDEC1_ADDR_MASK_SECCS23
//GCEA_ADDRDEC1_ADDR_CFG_CS01
//GCEA_ADDRDEC1_ADDR_CFG_CS23
//GCEA_ADDRDEC1_ADDR_SEL_CS01
//GCEA_ADDRDEC1_ADDR_SEL_CS23
//GCEA_ADDRDEC1_ADDR_SEL2_CS01
//GCEA_ADDRDEC1_ADDR_SEL2_CS23
//GCEA_ADDRDEC1_COL_SEL_LO_CS01
//GCEA_ADDRDEC1_COL_SEL_LO_CS23
//GCEA_ADDRDEC1_COL_SEL_HI_CS01
//GCEA_ADDRDEC1_COL_SEL_HI_CS23
//GCEA_ADDRDEC1_RM_SEL_CS01
//GCEA_ADDRDEC1_RM_SEL_CS23
//GCEA_ADDRDEC1_RM_SEL_SECCS01
//GCEA_ADDRDEC1_RM_SEL_SECCS23
//GCEA_ADDRDEC2_BASE_ADDR_CS0
//GCEA_ADDRDEC2_BASE_ADDR_CS1
//GCEA_ADDRDEC2_BASE_ADDR_CS2
//GCEA_ADDRDEC2_BASE_ADDR_CS3
//GCEA_ADDRDEC2_BASE_ADDR_SECCS0
//GCEA_ADDRDEC2_BASE_ADDR_SECCS1
//GCEA_ADDRDEC2_BASE_ADDR_SECCS2
//GCEA_ADDRDEC2_BASE_ADDR_SECCS3
//GCEA_ADDRDEC2_ADDR_MASK_CS01
//GCEA_ADDRDEC2_ADDR_MASK_CS23
//GCEA_ADDRDEC2_ADDR_MASK_SECCS01
//GCEA_ADDRDEC2_ADDR_MASK_SECCS23
//GCEA_ADDRDEC2_ADDR_CFG_CS01
//GCEA_ADDRDEC2_ADDR_CFG_CS23
//GCEA_ADDRDEC2_ADDR_SEL_CS01
//GCEA_ADDRDEC2_ADDR_SEL_CS23
//GCEA_ADDRDEC2_ADDR_SEL2_CS01
//GCEA_ADDRDEC2_ADDR_SEL2_CS23
//GCEA_ADDRDEC2_COL_SEL_LO_CS01
//GCEA_ADDRDEC2_COL_SEL_LO_CS23
//GCEA_ADDRDEC2_COL_SEL_HI_CS01
//GCEA_ADDRDEC2_COL_SEL_HI_CS23
//GCEA_ADDRDEC2_RM_SEL_CS01
//GCEA_ADDRDEC2_RM_SEL_CS23
//GCEA_ADDRDEC2_RM_SEL_SECCS01
//GCEA_ADDRDEC2_RM_SEL_SECCS23
//GCEA_ADDRNORMDRAM_GLOBAL_CNTL
//GCEA_ADDRNORMGMI_GLOBAL_CNTL
//GCEA_ADDRNORM_MEGACONTROL_ADDR0
//GCEA_ADDRNORM_MEGACONTROL_ADDR1
//GCEA_ADDRNORMDRAM_MASKING
//GCEA_ADDRNORMGMI_MASKING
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
//GCEA_MISC
//GCEA_LATENCY_SAMPLING
//GCEA_PERFCOUNTER_LO
//GCEA_PERFCOUNTER_HI
//GCEA_PERFCOUNTER0_CFG
//GCEA_PERFCOUNTER1_CFG


// addressBlock: gc_ea_gceadec2
//GCEA_PERFCOUNTER_RSLT_CNTL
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
//GCEA_DSM_CNTL
//GCEA_DSM_CNTLA
//GCEA_DSM_CNTLB
//GCEA_DSM_CNTL2
//GCEA_DSM_CNTL2A
//GCEA_DSM_CNTL2B
//GCEA_TCC_XBR_CREDITS
//GCEA_TCC_XBR_MAXBURST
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
//GCEA_DRAM_BANK_ARB
//GCEA_ADDRDEC_SELECT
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

// addressBlock: gc_ea_pwrdec
//GCEA_CGTT_CLK_CTRL


// addressBlock: gc_gccacdec
//GC_CAC_CTRL_1
//GC_CAC_CTRL_2
//GC_CAC_INDEX_AUTO_INCR_EN
//GC_CAC_AGGR_LOWER
//GC_CAC_AGGR_UPPER
//GC_EDC_PERF_COUNTER
//PCC_PERF_COUNTER
//GC_CAC_SOFT_CTRL
//GC_DIDT_CTRL0
#define GC_DIDT_CTRL0__DIDT_CTRL_EN__SHIFT                                                                    0x0
#define GC_DIDT_CTRL0__PHASE_OFFSET__SHIFT                                                                    0x1
#define GC_DIDT_CTRL0__DIDT_SW_RST__SHIFT                                                                     0x3
#define GC_DIDT_CTRL0__DIDT_CLK_EN_OVERRIDE__SHIFT                                                            0x4
#define GC_DIDT_CTRL0__DIDT_TRIGGER_THROTTLE_LOWBIT__SHIFT                                                    0x5
#define GC_DIDT_CTRL0__DIDT_CTRL_EN_MASK                                                                      0x00000001L
#define GC_DIDT_CTRL0__PHASE_OFFSET_MASK                                                                      0x00000006L
#define GC_DIDT_CTRL0__DIDT_SW_RST_MASK                                                                       0x00000008L
#define GC_DIDT_CTRL0__DIDT_CLK_EN_OVERRIDE_MASK                                                              0x00000010L
#define GC_DIDT_CTRL0__DIDT_TRIGGER_THROTTLE_LOWBIT_MASK                                                      0x000001E0L
//GC_DIDT_CTRL1
//GC_DIDT_CTRL2
//GC_DIDT_WEIGHT
//GC_THROTTLE_CTRL1
#define GC_THROTTLE_CTRL1__PWRBRK_STALL_EN__SHIFT                                                             0x14
#define GC_THROTTLE_CTRL1__PWRBRK_STALL_EN_MASK                                                               0x00100000L
//GC_EDC_CTRL
#define GC_EDC_CTRL__EDC_EN__SHIFT                                                                            0x0
#define GC_EDC_CTRL__EDC_SW_RST__SHIFT                                                                        0x1
#define GC_EDC_CTRL__EDC_CLK_EN_OVERRIDE__SHIFT                                                               0x2
#define GC_EDC_CTRL__EDC_FORCE_STALL__SHIFT                                                                   0x3
#define GC_EDC_CTRL__EDC_TRIGGER_THROTTLE_LOWBIT__SHIFT                                                       0x4
#define GC_EDC_CTRL__EDC_ALLOW_WRITE_PWRDELTA__SHIFT                                                          0x9
#define GC_EDC_CTRL__EDC_EN_MASK                                                                              0x00000001L
#define GC_EDC_CTRL__EDC_SW_RST_MASK                                                                          0x00000002L
#define GC_EDC_CTRL__EDC_CLK_EN_OVERRIDE_MASK                                                                 0x00000004L
#define GC_EDC_CTRL__EDC_FORCE_STALL_MASK                                                                     0x00000008L
#define GC_EDC_CTRL__EDC_TRIGGER_THROTTLE_LOWBIT_MASK                                                         0x000001F0L
#define GC_EDC_CTRL__EDC_ALLOW_WRITE_PWRDELTA_MASK                                                            0x00000200L
//GC_EDC_THRESHOLD
//GC_EDC_STATUS
//GC_EDC_OVERFLOW
//GC_EDC_ROLLING_POWER_DELTA
//GC_EDC_CTRL1
//GC_THROTTLE_CTRL2
//PWRBRK_PERF_COUNTER
//GC_THROTTLE_CTRL
#define GC_THROTTLE_CTRL__PATTERN_MODE__SHIFT                                                                 0x3
#define GC_THROTTLE_CTRL__PATTERN_MODE_MASK                                                                   0x00000008L
//GC_CAC_IND_INDEX
//GC_CAC_IND_DATA
//SE_CAC_IND_INDEX
//SE_CAC_IND_DATA




// addressBlock: gc_gdsdec
//GDS_CONFIG
//GDS_CNTL_STATUS
//GDS_ENHANCE2
//GDS_PROTECTION_FAULT
//GDS_VM_PROTECTION_FAULT
//GDS_EDC_CNT
#define GDS_EDC_CNT__GDS_MEM_DED__SHIFT                                                                       0x0
#define GDS_EDC_CNT__GDS_MEM_SEC__SHIFT                                                                       0x4
#define GDS_EDC_CNT__GDS_MEM_DED_MASK                                                                         0x00000003L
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
//GDS_DSM_CNTL
//GDS_EDC_OA_PHY_CNT
#define GDS_EDC_OA_PHY_CNT__ME0_CS_PIPE_MEM_SEC__SHIFT                                                        0x0
#define GDS_EDC_OA_PHY_CNT__ME0_CS_PIPE_MEM_DED__SHIFT                                                        0x2
#define GDS_EDC_OA_PHY_CNT__PHY_CMD_RAM_MEM_SEC__SHIFT                                                        0x4
#define GDS_EDC_OA_PHY_CNT__PHY_CMD_RAM_MEM_DED__SHIFT                                                        0x6
#define GDS_EDC_OA_PHY_CNT__PHY_DATA_RAM_MEM_SEC__SHIFT                                                       0x8
#define GDS_EDC_OA_PHY_CNT__PHY_DATA_RAM_MEM_DED__SHIFT                                                       0xa
#define GDS_EDC_OA_PHY_CNT__ME0_CS_PIPE_MEM_SEC_MASK                                                          0x00000003L
#define GDS_EDC_OA_PHY_CNT__ME0_CS_PIPE_MEM_DED_MASK                                                          0x0000000CL
#define GDS_EDC_OA_PHY_CNT__PHY_CMD_RAM_MEM_SEC_MASK                                                          0x00000030L
#define GDS_EDC_OA_PHY_CNT__PHY_CMD_RAM_MEM_DED_MASK                                                          0x000000C0L
#define GDS_EDC_OA_PHY_CNT__PHY_DATA_RAM_MEM_SEC_MASK                                                         0x00000300L
#define GDS_EDC_OA_PHY_CNT__PHY_DATA_RAM_MEM_DED_MASK                                                         0x00000C00L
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
//GDS_DSM_CNTL2
//GDS_WD_GDS_CSB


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
//GDS_ENHANCE
//GDS_OA_CGPG_RESTORE
//GDS_CS_CTXSW_STATUS
//GDS_CS_CTXSW_CNT0
//GDS_CS_CTXSW_CNT1
//GDS_CS_CTXSW_CNT2
//GDS_CS_CTXSW_CNT3
//GDS_GFX_CTXSW_STATUS
//GDS_VS_CTXSW_CNT0
//GDS_VS_CTXSW_CNT1
//GDS_VS_CTXSW_CNT2
//GDS_VS_CTXSW_CNT3
//GDS_PS0_CTXSW_CNT0
//GDS_PS0_CTXSW_CNT1
//GDS_PS0_CTXSW_CNT2
//GDS_PS0_CTXSW_CNT3
//GDS_PS1_CTXSW_CNT0
//GDS_PS1_CTXSW_CNT1
//GDS_PS1_CTXSW_CNT2
//GDS_PS1_CTXSW_CNT3
//GDS_PS2_CTXSW_CNT0
//GDS_PS2_CTXSW_CNT1
//GDS_PS2_CTXSW_CNT2
//GDS_PS2_CTXSW_CNT3
//GDS_PS3_CTXSW_CNT0
//GDS_PS3_CTXSW_CNT1
//GDS_PS3_CTXSW_CNT2
//GDS_PS3_CTXSW_CNT3
//GDS_PS4_CTXSW_CNT0
//GDS_PS4_CTXSW_CNT1
//GDS_PS4_CTXSW_CNT2
//GDS_PS4_CTXSW_CNT3
//GDS_PS5_CTXSW_CNT0
//GDS_PS5_CTXSW_CNT1
//GDS_PS5_CTXSW_CNT2
//GDS_PS5_CTXSW_CNT3
//GDS_PS6_CTXSW_CNT0
//GDS_PS6_CTXSW_CNT1
//GDS_PS6_CTXSW_CNT2
//GDS_PS6_CTXSW_CNT3
//GDS_PS7_CTXSW_CNT0
//GDS_PS7_CTXSW_CNT1
//GDS_PS7_CTXSW_CNT2
//GDS_PS7_CTXSW_CNT3
//GDS_GS_CTXSW_CNT0
//GDS_GS_CTXSW_CNT1
//GDS_GS_CTXSW_CNT2
//GDS_GS_CTXSW_CNT3


// addressBlock: gc_gfxdec0
//DB_RENDER_CONTROL
//DB_COUNT_CONTROL
//DB_DEPTH_VIEW
//DB_RENDER_OVERRIDE
//DB_RENDER_OVERRIDE2
//DB_HTILE_DATA_BASE
//DB_HTILE_DATA_BASE_HI
//DB_DEPTH_SIZE
//DB_DEPTH_BOUNDS_MIN
//DB_DEPTH_BOUNDS_MAX
//DB_STENCIL_CLEAR
//DB_DEPTH_CLEAR
//PA_SC_SCREEN_SCISSOR_TL
//PA_SC_SCREEN_SCISSOR_BR
//DB_Z_INFO
//DB_STENCIL_INFO
//DB_Z_READ_BASE
//DB_Z_READ_BASE_HI
//DB_STENCIL_READ_BASE
//DB_STENCIL_READ_BASE_HI
//DB_Z_WRITE_BASE
//DB_Z_WRITE_BASE_HI
//DB_STENCIL_WRITE_BASE
//DB_STENCIL_WRITE_BASE_HI
//DB_DFSM_CONTROL
//DB_Z_INFO2
//DB_STENCIL_INFO2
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
//CP_PERFMON_CNTX_CNTL
//CP_PIPEID
//CP_RINGID
//CP_VMID
//PA_SC_RIGHT_VERT_GRID
//PA_SC_LEFT_VERT_GRID
//PA_SC_HORIZ_GRID
//VGT_MULTI_PRIM_IB_RESET_INDX
//CB_BLEND_RED
//CB_BLEND_GREEN
//CB_BLEND_BLUE
//CB_BLEND_ALPHA
//CB_DCC_CONTROL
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
//SPI_BARYC_CNTL
//SPI_TMPRING_SIZE
//SPI_SHADER_POS_FORMAT
//SPI_SHADER_Z_FORMAT
//SPI_SHADER_COL_FORMAT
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
//CB_MRT0_EPITCH
//CB_MRT1_EPITCH
//CB_MRT2_EPITCH
//CB_MRT3_EPITCH
//CB_MRT4_EPITCH
//CB_MRT5_EPITCH
//CB_MRT6_EPITCH
//CB_MRT7_EPITCH
//CS_COPY_STATE
//GFX_COPY_STATE
//PA_CL_POINT_X_RAD
//PA_CL_POINT_Y_RAD
//PA_CL_POINT_SIZE
//PA_CL_POINT_CULL_RAD
//VGT_DMA_BASE_HI
//VGT_DMA_BASE
//VGT_DRAW_INITIATOR
//VGT_IMMED_DATA
//VGT_EVENT_ADDRESS_REG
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
//PA_CL_OBJPRIM_ID_CNTL
//PA_CL_NGG_CNTL
//PA_SU_OVER_RASTERIZATION_CNTL
//PA_STEREO_CNTL
//PA_SU_POINT_SIZE
//PA_SU_POINT_MINMAX
//PA_SU_LINE_CNTL
//PA_SC_LINE_STIPPLE
//VGT_OUTPUT_PATH_CNTL
//VGT_HOS_CNTL
//VGT_HOS_MAX_TESS_LEVEL
//VGT_HOS_MIN_TESS_LEVEL
//VGT_HOS_REUSE_DEPTH
//VGT_GROUP_PRIM_TYPE
//VGT_GROUP_FIRST_DECR
//VGT_GROUP_DECR
//VGT_GROUP_VECT_0_CNTL
//VGT_GROUP_VECT_1_CNTL
//VGT_GROUP_VECT_0_FMT_CNTL
//VGT_GROUP_VECT_1_FMT_CNTL
//VGT_GS_MODE
//VGT_GS_ONCHIP_CNTL
//PA_SC_MODE_CNTL_0
//PA_SC_MODE_CNTL_1
//VGT_ENHANCE
//VGT_GS_PER_ES
//VGT_ES_PER_GS
//VGT_GS_PER_VS
//VGT_GSVS_RING_OFFSET_1
//VGT_GSVS_RING_OFFSET_2
//VGT_GSVS_RING_OFFSET_3
//VGT_GS_OUT_PRIM_TYPE
//IA_ENHANCE
//VGT_DMA_SIZE
//VGT_DMA_MAX_SIZE
//VGT_DMA_INDEX_TYPE
//WD_ENHANCE
//VGT_PRIMITIVEID_EN
//VGT_DMA_NUM_INSTANCES
//VGT_PRIMITIVEID_RESET
//VGT_EVENT_INITIATOR
//VGT_GS_MAX_PRIMS_PER_SUBGROUP
//VGT_DRAW_PAYLOAD_CNTL
//VGT_INSTANCE_STEP_RATE_0
//VGT_INSTANCE_STEP_RATE_1
//IA_MULTI_VGT_PARAM_BC
//VGT_ESGS_RING_ITEMSIZE
//VGT_GSVS_RING_ITEMSIZE
//VGT_REUSE_OFF
//VGT_VTX_CNT_EN
//DB_HTILE_SURFACE
//DB_SRESULTS_COMPARE_STATE0
//DB_SRESULTS_COMPARE_STATE1
//DB_PRELOAD_CONTROL
//VGT_STRMOUT_BUFFER_SIZE_0
//VGT_STRMOUT_VTX_STRIDE_0
//VGT_STRMOUT_BUFFER_OFFSET_0
//VGT_STRMOUT_BUFFER_SIZE_1
//VGT_STRMOUT_VTX_STRIDE_1
//VGT_STRMOUT_BUFFER_OFFSET_1
//VGT_STRMOUT_BUFFER_SIZE_2
//VGT_STRMOUT_VTX_STRIDE_2
//VGT_STRMOUT_BUFFER_OFFSET_2
//VGT_STRMOUT_BUFFER_SIZE_3
//VGT_STRMOUT_VTX_STRIDE_3
//VGT_STRMOUT_BUFFER_OFFSET_3
//VGT_STRMOUT_DRAW_OPAQUE_OFFSET
//VGT_STRMOUT_DRAW_OPAQUE_BUFFER_FILLED_SIZE
//VGT_STRMOUT_DRAW_OPAQUE_VERTEX_STRIDE
//VGT_GS_MAX_VERT_OUT
//VGT_TESS_DISTRIBUTION
//VGT_SHADER_STAGES_EN
//VGT_LS_HS_CONFIG
//VGT_GS_VERT_ITEMSIZE
//VGT_GS_VERT_ITEMSIZE_1
//VGT_GS_VERT_ITEMSIZE_2
//VGT_GS_VERT_ITEMSIZE_3
//VGT_TF_PARAM
//DB_ALPHA_TO_MASK
//VGT_DISPATCH_DRAW_INDEX
//PA_SU_POLY_OFFSET_DB_FMT_CNTL
//PA_SU_POLY_OFFSET_CLAMP
//PA_SU_POLY_OFFSET_FRONT_SCALE
//PA_SU_POLY_OFFSET_FRONT_OFFSET
//PA_SU_POLY_OFFSET_BACK_SCALE
//PA_SU_POLY_OFFSET_BACK_OFFSET
//VGT_GS_INSTANCE_CNT
//VGT_STRMOUT_CONFIG
//VGT_STRMOUT_BUFFER_CONFIG
//VGT_DMA_EVENT_INITIATOR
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
//VGT_VERTEX_REUSE_BLOCK_CNTL
//VGT_OUT_DEALLOC_CNTL
//CB_COLOR0_BASE
//CB_COLOR0_BASE_EXT
//CB_COLOR0_ATTRIB2
//CB_COLOR0_VIEW
//CB_COLOR0_INFO
//CB_COLOR0_ATTRIB
//CB_COLOR0_DCC_CONTROL
//CB_COLOR0_CMASK
//CB_COLOR0_CMASK_BASE_EXT
//CB_COLOR0_FMASK
//CB_COLOR0_FMASK_BASE_EXT
//CB_COLOR0_CLEAR_WORD0
//CB_COLOR0_CLEAR_WORD1
//CB_COLOR0_DCC_BASE
//CB_COLOR0_DCC_BASE_EXT
//CB_COLOR1_BASE
//CB_COLOR1_BASE_EXT
//CB_COLOR1_ATTRIB2
//CB_COLOR1_VIEW
//CB_COLOR1_INFO
//CB_COLOR1_ATTRIB
//CB_COLOR1_DCC_CONTROL
//CB_COLOR1_CMASK
//CB_COLOR1_CMASK_BASE_EXT
//CB_COLOR1_FMASK
//CB_COLOR1_FMASK_BASE_EXT
//CB_COLOR1_CLEAR_WORD0
//CB_COLOR1_CLEAR_WORD1
//CB_COLOR1_DCC_BASE
//CB_COLOR1_DCC_BASE_EXT
//CB_COLOR2_BASE
//CB_COLOR2_BASE_EXT
//CB_COLOR2_ATTRIB2
//CB_COLOR2_VIEW
//CB_COLOR2_INFO
//CB_COLOR2_ATTRIB
//CB_COLOR2_DCC_CONTROL
//CB_COLOR2_CMASK
//CB_COLOR2_CMASK_BASE_EXT
//CB_COLOR2_FMASK
//CB_COLOR2_FMASK_BASE_EXT
//CB_COLOR2_CLEAR_WORD0
//CB_COLOR2_CLEAR_WORD1
//CB_COLOR2_DCC_BASE
//CB_COLOR2_DCC_BASE_EXT
//CB_COLOR3_BASE
//CB_COLOR3_BASE_EXT
//CB_COLOR3_ATTRIB2
//CB_COLOR3_VIEW
//CB_COLOR3_INFO
//CB_COLOR3_ATTRIB
//CB_COLOR3_DCC_CONTROL
//CB_COLOR3_CMASK
//CB_COLOR3_CMASK_BASE_EXT
//CB_COLOR3_FMASK
//CB_COLOR3_FMASK_BASE_EXT
//CB_COLOR3_CLEAR_WORD0
//CB_COLOR3_CLEAR_WORD1
//CB_COLOR3_DCC_BASE
//CB_COLOR3_DCC_BASE_EXT
//CB_COLOR4_BASE
//CB_COLOR4_BASE_EXT
//CB_COLOR4_ATTRIB2
//CB_COLOR4_VIEW
//CB_COLOR4_INFO
//CB_COLOR4_ATTRIB
//CB_COLOR4_DCC_CONTROL
//CB_COLOR4_CMASK
//CB_COLOR4_CMASK_BASE_EXT
//CB_COLOR4_FMASK
//CB_COLOR4_FMASK_BASE_EXT
//CB_COLOR4_CLEAR_WORD0
//CB_COLOR4_CLEAR_WORD1
//CB_COLOR4_DCC_BASE
//CB_COLOR4_DCC_BASE_EXT
//CB_COLOR5_BASE
//CB_COLOR5_BASE_EXT
//CB_COLOR5_ATTRIB2
//CB_COLOR5_VIEW
//CB_COLOR5_INFO
//CB_COLOR5_ATTRIB
//CB_COLOR5_DCC_CONTROL
//CB_COLOR5_CMASK
//CB_COLOR5_CMASK_BASE_EXT
//CB_COLOR5_FMASK
//CB_COLOR5_FMASK_BASE_EXT
//CB_COLOR5_CLEAR_WORD0
//CB_COLOR5_CLEAR_WORD1
//CB_COLOR5_DCC_BASE
//CB_COLOR5_DCC_BASE_EXT
//CB_COLOR6_BASE
//CB_COLOR6_BASE_EXT
//CB_COLOR6_ATTRIB2
//CB_COLOR6_VIEW
//CB_COLOR6_INFO
//CB_COLOR6_ATTRIB
//CB_COLOR6_DCC_CONTROL
//CB_COLOR6_CMASK
//CB_COLOR6_CMASK_BASE_EXT
//CB_COLOR6_FMASK
//CB_COLOR6_FMASK_BASE_EXT
//CB_COLOR6_CLEAR_WORD0
//CB_COLOR6_CLEAR_WORD1
//CB_COLOR6_DCC_BASE
//CB_COLOR6_DCC_BASE_EXT
//CB_COLOR7_BASE
//CB_COLOR7_BASE_EXT
//CB_COLOR7_ATTRIB2
//CB_COLOR7_VIEW
//CB_COLOR7_INFO
//CB_COLOR7_ATTRIB
//CB_COLOR7_DCC_CONTROL
//CB_COLOR7_CMASK
//CB_COLOR7_CMASK_BASE_EXT
//CB_COLOR7_FMASK
//CB_COLOR7_FMASK_BASE_EXT
//CB_COLOR7_CLEAR_WORD0
//CB_COLOR7_CLEAR_WORD1
//CB_COLOR7_DCC_BASE
//CB_COLOR7_DCC_BASE_EXT


// addressBlock: gc_gfxudec
//CP_EOP_DONE_ADDR_LO
//CP_EOP_DONE_ADDR_HI
//CP_EOP_DONE_DATA_LO
//CP_EOP_DONE_DATA_HI
//CP_EOP_LAST_FENCE_LO
//CP_EOP_LAST_FENCE_HI
//CP_STREAM_OUT_ADDR_LO
//CP_STREAM_OUT_ADDR_HI
//CP_NUM_PRIM_WRITTEN_COUNT0_LO
//CP_NUM_PRIM_WRITTEN_COUNT0_HI
//CP_NUM_PRIM_NEEDED_COUNT0_LO
//CP_NUM_PRIM_NEEDED_COUNT0_HI
//CP_NUM_PRIM_WRITTEN_COUNT1_LO
//CP_NUM_PRIM_WRITTEN_COUNT1_HI
//CP_NUM_PRIM_NEEDED_COUNT1_LO
//CP_NUM_PRIM_NEEDED_COUNT1_HI
//CP_NUM_PRIM_WRITTEN_COUNT2_LO
//CP_NUM_PRIM_WRITTEN_COUNT2_HI
//CP_NUM_PRIM_NEEDED_COUNT2_LO
//CP_NUM_PRIM_NEEDED_COUNT2_HI
//CP_NUM_PRIM_WRITTEN_COUNT3_LO
//CP_NUM_PRIM_WRITTEN_COUNT3_HI
//CP_NUM_PRIM_NEEDED_COUNT3_LO
//CP_NUM_PRIM_NEEDED_COUNT3_HI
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
//CP_PIPE_STATS_CONTROL
//CP_STREAM_OUT_CONTROL
//CP_STRMOUT_CNTL
//SCRATCH_REG0
//SCRATCH_REG1
//SCRATCH_REG2
//SCRATCH_REG3
//SCRATCH_REG4
//SCRATCH_REG5
//SCRATCH_REG6
//SCRATCH_REG7
//CP_APPEND_DATA_HI
//CP_APPEND_LAST_CS_FENCE_HI
//CP_APPEND_LAST_PS_FENCE_HI
//SCRATCH_UMSK
//SCRATCH_ADDR
//CP_PFP_ATOMIC_PREOP_LO
//CP_PFP_ATOMIC_PREOP_HI
//CP_PFP_GDS_ATOMIC0_PREOP_LO
//CP_PFP_GDS_ATOMIC0_PREOP_HI
//CP_PFP_GDS_ATOMIC1_PREOP_LO
//CP_PFP_GDS_ATOMIC1_PREOP_HI
//CP_APPEND_ADDR_LO
//CP_APPEND_ADDR_HI
//CP_APPEND_DATA_LO
//CP_APPEND_LAST_CS_FENCE_LO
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
//CP_COHER_BASE_HI
//CP_COHER_START_DELAY
//CP_COHER_CNTL
//CP_COHER_SIZE
//CP_COHER_BASE
//CP_COHER_STATUS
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
//CP_COHER_SIZE_HI
//CP_PFP_IB_CONTROL
//CP_PFP_LOAD_CONTROL
//CP_SCRATCH_INDEX
//CP_SCRATCH_DATA
//CP_RB_OFFSET
//CP_IB2_OFFSET
//CP_IB2_PREAMBLE_BEGIN
//CP_IB2_PREAMBLE_END
//CP_CE_IB1_OFFSET
//CP_CE_IB2_OFFSET
//CP_CE_COUNTER
//CP_CE_RB_OFFSET
//CP_CE_INIT_CMD_BUFSZ
//CP_CE_IB1_CMD_BUFSZ
//CP_CE_IB2_CMD_BUFSZ
//CP_IB2_CMD_BUFSZ
//CP_ST_CMD_BUFSZ
//CP_CE_INIT_BASE_LO
//CP_CE_INIT_BASE_HI
//CP_CE_INIT_BUFSZ
//CP_CE_IB1_BASE_LO
//CP_CE_IB1_BASE_HI
//CP_CE_IB1_BUFSZ
//CP_CE_IB2_BASE_LO
//CP_CE_IB2_BASE_HI
//CP_CE_IB2_BUFSZ
//CP_IB2_BASE_LO
//CP_IB2_BASE_HI
//CP_IB2_BUFSZ
//CP_ST_BASE_LO
//CP_ST_BASE_HI
//CP_ST_BUFSZ
//CP_EOP_DONE_EVENT_CNTL
//CP_EOP_DONE_DATA_CNTL
//CP_EOP_DONE_CNTX_ID
//CP_PFP_COMPLETION_STATUS
//CP_CE_COMPLETION_STATUS
//CP_PRED_NOT_VISIBLE
//CP_PFP_METADATA_BASE_ADDR
//CP_PFP_METADATA_BASE_ADDR_HI
//CP_CE_METADATA_BASE_ADDR
//CP_CE_METADATA_BASE_ADDR_HI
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
#define GRBM_GFX_INDEX__SH_INDEX__SHIFT                                                                       0x8
#define GRBM_GFX_INDEX__SE_INDEX__SHIFT                                                                       0x10
#define GRBM_GFX_INDEX__SH_BROADCAST_WRITES__SHIFT                                                            0x1d
#define GRBM_GFX_INDEX__INSTANCE_BROADCAST_WRITES__SHIFT                                                      0x1e
#define GRBM_GFX_INDEX__SE_BROADCAST_WRITES__SHIFT                                                            0x1f
#define GRBM_GFX_INDEX__INSTANCE_INDEX_MASK                                                                   0x000000FFL
#define GRBM_GFX_INDEX__SH_INDEX_MASK                                                                         0x0000FF00L
#define GRBM_GFX_INDEX__SE_INDEX_MASK                                                                         0x00FF0000L
#define GRBM_GFX_INDEX__SH_BROADCAST_WRITES_MASK                                                              0x20000000L
#define GRBM_GFX_INDEX__INSTANCE_BROADCAST_WRITES_MASK                                                        0x40000000L
#define GRBM_GFX_INDEX__SE_BROADCAST_WRITES_MASK                                                              0x80000000L
//VGT_GSVS_RING_SIZE
//VGT_PRIMITIVE_TYPE
//VGT_INDEX_TYPE
//VGT_STRMOUT_BUFFER_FILLED_SIZE_0
//VGT_STRMOUT_BUFFER_FILLED_SIZE_1
//VGT_STRMOUT_BUFFER_FILLED_SIZE_2
//VGT_STRMOUT_BUFFER_FILLED_SIZE_3
//VGT_MAX_VTX_INDX
//VGT_MIN_VTX_INDX
//VGT_INDX_OFFSET
//VGT_MULTI_PRIM_IB_RESET_EN
//VGT_NUM_INDICES
//VGT_NUM_INSTANCES
//VGT_TF_RING_SIZE
//VGT_HS_OFFCHIP_PARAM
//VGT_TF_MEMORY_BASE
//VGT_TF_MEMORY_BASE_HI
//WD_POS_BUF_BASE
//WD_POS_BUF_BASE_HI
//WD_CNTL_SB_BUF_BASE
//WD_CNTL_SB_BUF_BASE_HI
//WD_INDEX_BUF_BASE
//WD_INDEX_BUF_BASE_HI
//IA_MULTI_VGT_PARAM
//VGT_INSTANCE_BASE_ID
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
//PA_STATE_STEREO_X
//SQ_THREAD_TRACE_BASE
//SQ_THREAD_TRACE_SIZE
//SQ_THREAD_TRACE_MASK
//SQ_THREAD_TRACE_TOKEN_MASK
//SQ_THREAD_TRACE_PERF_MASK
//SQ_THREAD_TRACE_CTRL
//SQ_THREAD_TRACE_MODE
//SQ_THREAD_TRACE_BASE2
//SQ_THREAD_TRACE_TOKEN_MASK2
//SQ_THREAD_TRACE_WPTR
//SQ_THREAD_TRACE_STATUS
//SQ_THREAD_TRACE_HIWATER
//SQ_THREAD_TRACE_CNTR
//SQ_THREAD_TRACE_USERDATA_0
//SQ_THREAD_TRACE_USERDATA_1
//SQ_THREAD_TRACE_USERDATA_2
//SQ_THREAD_TRACE_USERDATA_3
//SQC_CACHES
//SQC_WRITEBACK
//DB_OCCLUSION_COUNT0_LOW
//DB_OCCLUSION_COUNT0_HI
//DB_OCCLUSION_COUNT1_LOW
//DB_OCCLUSION_COUNT1_HI
//DB_OCCLUSION_COUNT2_LOW
//DB_OCCLUSION_COUNT2_HI
//DB_OCCLUSION_COUNT3_LOW
//DB_OCCLUSION_COUNT3_HI
//DB_ZPASS_COUNT_LOW
//DB_ZPASS_COUNT_HI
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
//SPI_CONFIG_CNTL
//SPI_CONFIG_CNTL_1
//SPI_CONFIG_CNTL_2
//SPI_WAVE_LIMIT_CNTL


// addressBlock: gc_grbmdec
//GRBM_CNTL
#define GRBM_CNTL__READ_TIMEOUT__SHIFT                                                                        0x0
#define GRBM_CNTL__READ_TIMEOUT_MASK                                                                          0x000000FFL
//GRBM_SKEW_CNTL
//GRBM_STATUS2
#define GRBM_STATUS2__RLC_BUSY__SHIFT                                                                         0x18
#define GRBM_STATUS2__CPF_BUSY__SHIFT                                                                         0x1c
#define GRBM_STATUS2__CPC_BUSY__SHIFT                                                                         0x1d
#define GRBM_STATUS2__CPG_BUSY__SHIFT                                                                         0x1e
#define GRBM_STATUS2__EA_BUSY_MASK                                                                            0x00010000L
#define GRBM_STATUS2__EA_LINK_BUSY_MASK                                                                       0x00100000L
#define GRBM_STATUS2__RLC_BUSY_MASK                                                                           0x01000000L
#define GRBM_STATUS2__CPF_BUSY_MASK                                                                           0x10000000L
#define GRBM_STATUS2__CPC_BUSY_MASK                                                                           0x20000000L
#define GRBM_STATUS2__CPG_BUSY_MASK                                                                           0x40000000L
//GRBM_PWR_CNTL
//GRBM_STATUS
#define GRBM_STATUS__GUI_ACTIVE__SHIFT                                                                        0x1f
#define GRBM_STATUS__TA_BUSY_MASK                                                                             0x00004000L
#define GRBM_STATUS__GDS_BUSY_MASK                                                                            0x00008000L
#define GRBM_STATUS__VGT_BUSY_MASK                                                                            0x00020000L
#define GRBM_STATUS__IA_BUSY_NO_DMA_MASK                                                                      0x00040000L
#define GRBM_STATUS__IA_BUSY_MASK                                                                             0x00080000L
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
//GRBM_STATUS_SE1
//GRBM_SOFT_RESET
#define GRBM_SOFT_RESET__SOFT_RESET_CP__SHIFT                                                                 0x0
#define GRBM_SOFT_RESET__SOFT_RESET_RLC__SHIFT                                                                0x2
#define GRBM_SOFT_RESET__SOFT_RESET_GFX__SHIFT                                                                0x10
#define GRBM_SOFT_RESET__SOFT_RESET_CPF__SHIFT                                                                0x11
#define GRBM_SOFT_RESET__SOFT_RESET_CPC__SHIFT                                                                0x12
#define GRBM_SOFT_RESET__SOFT_RESET_CPG__SHIFT                                                                0x13
#define GRBM_SOFT_RESET__SOFT_RESET_CP_MASK                                                                   0x00000001L
#define GRBM_SOFT_RESET__SOFT_RESET_RLC_MASK                                                                  0x00000004L
#define GRBM_SOFT_RESET__SOFT_RESET_GFX_MASK                                                                  0x00010000L
#define GRBM_SOFT_RESET__SOFT_RESET_CPF_MASK                                                                  0x00020000L
#define GRBM_SOFT_RESET__SOFT_RESET_CPC_MASK                                                                  0x00040000L
#define GRBM_SOFT_RESET__SOFT_RESET_CPG_MASK                                                                  0x00080000L
//GRBM_GFX_CLKEN_CNTL
//GRBM_WAIT_IDLE_CLOCKS
//GRBM_STATUS_SE2
//GRBM_STATUS_SE3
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
//GRBM_GFX_CNTL
#define GRBM_GFX_CNTL__PIPEID__SHIFT                                                                          0x0
#define GRBM_GFX_CNTL__MEID__SHIFT                                                                            0x2
#define GRBM_GFX_CNTL__VMID__SHIFT                                                                            0x4
#define GRBM_GFX_CNTL__QUEUEID__SHIFT                                                                         0x8
#define GRBM_GFX_CNTL__PIPEID_MASK                                                                            0x00000003L
#define GRBM_GFX_CNTL__MEID_MASK                                                                              0x0000000CL
#define GRBM_GFX_CNTL__VMID_MASK                                                                              0x000000F0L
#define GRBM_GFX_CNTL__QUEUEID_MASK                                                                           0x00000700L
//GRBM_IH_CREDIT
//GRBM_PWR_CNTL2
//GRBM_UTCL2_INVAL_RANGE_START
//GRBM_UTCL2_INVAL_RANGE_END
//GRBM_CHICKEN_BITS
//GRBM_FENCE_RANGE0
//GRBM_FENCE_RANGE1
//GRBM_NOWHERE
//GRBM_SCRATCH_REG0
//GRBM_SCRATCH_REG1
//GRBM_SCRATCH_REG2
//GRBM_SCRATCH_REG3
//GRBM_SCRATCH_REG4
//GRBM_SCRATCH_REG5
//GRBM_SCRATCH_REG6
//GRBM_SCRATCH_REG7
//VIOLATION_DATA_ASYNC_VF_PROG


// addressBlock: gc_hypdec
//CP_HYP_PFP_UCODE_ADDR
//CP_PFP_UCODE_ADDR
//CP_HYP_PFP_UCODE_DATA
//CP_PFP_UCODE_DATA
//CP_HYP_ME_UCODE_ADDR
//CP_ME_RAM_RADDR
//CP_ME_RAM_WADDR
//CP_HYP_ME_UCODE_DATA
//CP_ME_RAM_DATA
//CP_CE_UCODE_ADDR
//CP_HYP_CE_UCODE_ADDR
//CP_CE_UCODE_DATA
//CP_HYP_CE_UCODE_DATA
//CP_HYP_MEC1_UCODE_ADDR
//CP_MEC_ME1_UCODE_ADDR
//CP_HYP_MEC1_UCODE_DATA
//CP_MEC_ME1_UCODE_DATA
//CP_HYP_MEC2_UCODE_ADDR
//CP_MEC_ME2_UCODE_ADDR
//CP_HYP_MEC2_UCODE_DATA
//CP_MEC_ME2_UCODE_DATA
//RLC_GPM_UCODE_ADDR
//RLC_GPM_UCODE_DATA
//GRBM_GFX_INDEX_SR_SELECT
//GRBM_GFX_INDEX_SR_DATA
//GRBM_GFX_CNTL_SR_SELECT
//GRBM_GFX_CNTL_SR_DATA
//GRBM_CAM_INDEX
//GRBM_HYP_CAM_INDEX
//GRBM_CAM_DATA
#define GRBM_CAM_DATA__CAM_ADDR__SHIFT                                                                        0x0
#define GRBM_CAM_DATA__CAM_REMAPADDR__SHIFT                                                                   0x10
//GRBM_HYP_CAM_DATA
//RLC_GPU_IOV_VF_ENABLE
//RLC_GPU_IOV_CFG_REG6
//RLC_GPU_IOV_CFG_REG8
//RLC_RLCV_TIMER_INT_0
//RLC_RLCV_TIMER_CTRL
//RLC_RLCV_TIMER_STAT
//RLC_GPU_IOV_VF_DOORBELL_STATUS
//RLC_GPU_IOV_VF_DOORBELL_STATUS_SET
//RLC_GPU_IOV_VF_DOORBELL_STATUS_CLR
//RLC_GPU_IOV_VF_MASK
//RLC_HYP_SEMAPHORE_0
//RLC_HYP_SEMAPHORE_1
//RLC_CLK_CNTL
#define RLC_CLK_CNTL__RLC_SRAM_CLK_GATER_OVERRIDE_MASK                                                        0x00000100L
//RLC_GPU_IOV_SCH_BLOCK
//RLC_GPU_IOV_CFG_REG1
//RLC_GPU_IOV_CFG_REG2
//RLC_GPU_IOV_VM_BUSY_STATUS
//RLC_GPU_IOV_SCH_0
//RLC_GPU_IOV_ACTIVE_FCN_ID
//RLC_GPU_IOV_SCH_3
//RLC_GPU_IOV_SCH_1
//RLC_GPU_IOV_SCH_2
//RLC_GPU_IOV_INT_STAT
//RLC_RLCV_TIMER_INT_1
//RLC_GPU_IOV_UCODE_ADDR
//RLC_GPU_IOV_UCODE_DATA
//RLC_GPU_IOV_SCRATCH_ADDR
//RLC_GPU_IOV_SCRATCH_DATA
//RLC_GPU_IOV_F32_CNTL
#define RLC_GPU_IOV_F32_CNTL__ENABLE__SHIFT                                                                   0x0
#define RLC_GPU_IOV_F32_CNTL__ENABLE_MASK                                                                     0x00000001L
//RLC_GPU_IOV_F32_RESET
//RLC_GPU_IOV_SDMA0_STATUS
//RLC_GPU_IOV_SDMA1_STATUS
//RLC_GPU_IOV_VIRT_RESET_REQ
//RLC_GPU_IOV_RLC_RESPONSE
//RLC_GPU_IOV_INT_DISABLE
//RLC_GPU_IOV_INT_FORCE
//RLC_GPU_IOV_SDMA0_BUSY_STATUS
//RLC_GPU_IOV_SDMA1_BUSY_STATUS
//RLC_HYP_SEMAPHORE_2
//RLC_HYP_SEMAPHORE_3
//RLC_GPU_IOV_SDMA2_STATUS
//RLC_GPU_IOV_SDMA3_STATUS
//RLC_GPU_IOV_SDMA4_STATUS
//RLC_GPU_IOV_SDMA5_STATUS
//RLC_GPU_IOV_SDMA6_STATUS
//RLC_GPU_IOV_SDMA7_STATUS
//RLC_GPU_IOV_SDMA2_BUSY_STATUS
//RLC_GPU_IOV_SDMA3_BUSY_STATUS
//RLC_GPU_IOV_SDMA4_BUSY_STATUS
//RLC_GPU_IOV_SDMA5_BUSY_STATUS
//RLC_GPU_IOV_SDMA6_BUSY_STATUS
//RLC_GPU_IOV_SDMA7_BUSY_STATUS


// addressBlock: gc_padec
//VGT_VTX_VECT_EJECT_REG
//VGT_DMA_DATA_FIFO_DEPTH
//VGT_DMA_REQ_FIFO_DEPTH
//VGT_DRAW_INIT_FIFO_DEPTH
//VGT_LAST_COPY_STATE
//VGT_CACHE_INVALIDATION
//VGT_STRMOUT_DELAY
//VGT_FIFO_DEPTHS
//VGT_GS_VERTEX_REUSE
//VGT_MC_LAT_CNTL
//IA_CNTL_STATUS
//VGT_CNTL_STATUS
//WD_CNTL_STATUS
//CC_GC_PRIM_CONFIG
//GC_USER_PRIM_CONFIG
//WD_QOS
//WD_UTCL1_CNTL
//WD_UTCL1_STATUS
//IA_UTCL1_CNTL
//IA_UTCL1_STATUS
//VGT_SYS_CONFIG
//VGT_VS_MAX_WAVE_ID
//VGT_GS_MAX_WAVE_ID
//GFX_PIPE_CONTROL
//CC_GC_SHADER_ARRAY_CONFIG
#define CC_GC_SHADER_ARRAY_CONFIG__INACTIVE_CUS__SHIFT                                                        0x10
#define CC_GC_SHADER_ARRAY_CONFIG__INACTIVE_CUS_MASK                                                          0xFFFF0000L
//GC_USER_SHADER_ARRAY_CONFIG
#define GC_USER_SHADER_ARRAY_CONFIG__INACTIVE_CUS__SHIFT                                                      0x10
#define GC_USER_SHADER_ARRAY_CONFIG__INACTIVE_CUS_MASK                                                        0xFFFF0000L
//VGT_DMA_PRIMITIVE_TYPE
//VGT_DMA_CONTROL
//VGT_DMA_LS_HS_CONFIG
//WD_BUF_RESOURCE_1
//WD_BUF_RESOURCE_2
//PA_CL_CNTL_STATUS
//PA_CL_ENHANCE
//PA_SU_CNTL_STATUS
//PA_SC_FIFO_DEPTH_CNTL
//PA_SC_P3D_TRAP_SCREEN_HV_LOCK
//PA_SC_HP3D_TRAP_SCREEN_HV_LOCK
//PA_SC_TRAP_SCREEN_HV_LOCK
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
//PA_SC_ENHANCE_2
//PA_SC_FIFO_SIZE
#define PA_SC_FIFO_SIZE__SC_FRONTEND_PRIM_FIFO_SIZE__SHIFT                                                    0x0
#define PA_SC_FIFO_SIZE__SC_BACKEND_PRIM_FIFO_SIZE__SHIFT                                                     0x6
#define PA_SC_FIFO_SIZE__SC_HIZ_TILE_FIFO_SIZE__SHIFT                                                         0xf
#define PA_SC_FIFO_SIZE__SC_EARLYZ_TILE_FIFO_SIZE__SHIFT                                                      0x15
//PA_SC_IF_FIFO_SIZE
//PA_SC_PKR_WAVE_TABLE_CNTL
//PA_UTCL1_CNTL1
//PA_UTCL1_CNTL2
//PA_SIDEBAND_REQUEST_DELAYS
//PA_SC_ENHANCE
//PA_SC_ENHANCE_1
//PA_SC_DSM_CNTL
//PA_SC_TILE_STEERING_CREST_OVERRIDE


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
//GRBM_SE2_PERFCOUNTER_LO
//GRBM_SE2_PERFCOUNTER_HI
//GRBM_SE3_PERFCOUNTER_LO
//GRBM_SE3_PERFCOUNTER_HI
//WD_PERFCOUNTER0_LO
//WD_PERFCOUNTER0_HI
//WD_PERFCOUNTER1_LO
//WD_PERFCOUNTER1_HI
//WD_PERFCOUNTER2_LO
//WD_PERFCOUNTER2_HI
//WD_PERFCOUNTER3_LO
//WD_PERFCOUNTER3_HI
//IA_PERFCOUNTER0_LO
//IA_PERFCOUNTER0_HI
//IA_PERFCOUNTER1_LO
//IA_PERFCOUNTER1_HI
//IA_PERFCOUNTER2_LO
//IA_PERFCOUNTER2_HI
//IA_PERFCOUNTER3_LO
//IA_PERFCOUNTER3_HI
//VGT_PERFCOUNTER0_LO
//VGT_PERFCOUNTER0_HI
//VGT_PERFCOUNTER1_LO
//VGT_PERFCOUNTER1_HI
//VGT_PERFCOUNTER2_LO
//VGT_PERFCOUNTER2_HI
//VGT_PERFCOUNTER3_LO
//VGT_PERFCOUNTER3_HI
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
//SQ_PERFCOUNTER0_LO
//SQ_PERFCOUNTER0_HI
//SQ_PERFCOUNTER1_LO
//SQ_PERFCOUNTER1_HI
//SQ_PERFCOUNTER2_LO
//SQ_PERFCOUNTER2_HI
//SQ_PERFCOUNTER3_LO
//SQ_PERFCOUNTER3_HI
//SQ_PERFCOUNTER4_LO
//SQ_PERFCOUNTER4_HI
//SQ_PERFCOUNTER5_LO
//SQ_PERFCOUNTER5_HI
//SQ_PERFCOUNTER6_LO
//SQ_PERFCOUNTER6_HI
//SQ_PERFCOUNTER7_LO
//SQ_PERFCOUNTER7_HI
//SQ_PERFCOUNTER8_LO
//SQ_PERFCOUNTER8_HI
//SQ_PERFCOUNTER9_LO
//SQ_PERFCOUNTER9_HI
//SQ_PERFCOUNTER10_LO
//SQ_PERFCOUNTER10_HI
//SQ_PERFCOUNTER11_LO
//SQ_PERFCOUNTER11_HI
//SQ_PERFCOUNTER12_LO
//SQ_PERFCOUNTER12_HI
//SQ_PERFCOUNTER13_LO
//SQ_PERFCOUNTER13_HI
//SQ_PERFCOUNTER14_LO
//SQ_PERFCOUNTER14_HI
//SQ_PERFCOUNTER15_LO
//SQ_PERFCOUNTER15_HI
//SX_PERFCOUNTER0_LO
//SX_PERFCOUNTER0_HI
//SX_PERFCOUNTER1_LO
//SX_PERFCOUNTER1_HI
//SX_PERFCOUNTER2_LO
//SX_PERFCOUNTER2_HI
//SX_PERFCOUNTER3_LO
//SX_PERFCOUNTER3_HI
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
//TCC_PERFCOUNTER0_LO
//TCC_PERFCOUNTER0_HI
//TCC_PERFCOUNTER1_LO
//TCC_PERFCOUNTER1_HI
//TCC_PERFCOUNTER2_LO
//TCC_PERFCOUNTER2_HI
//TCC_PERFCOUNTER3_LO
//TCC_PERFCOUNTER3_HI
//TCA_PERFCOUNTER0_LO
//TCA_PERFCOUNTER0_HI
//TCA_PERFCOUNTER1_LO
//TCA_PERFCOUNTER1_HI
//TCA_PERFCOUNTER2_LO
//TCA_PERFCOUNTER2_HI
//TCA_PERFCOUNTER3_LO
//TCA_PERFCOUNTER3_HI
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
//GRBM_SE2_PERFCOUNTER_SELECT
//GRBM_SE3_PERFCOUNTER_SELECT
//WD_PERFCOUNTER0_SELECT
//WD_PERFCOUNTER1_SELECT
//WD_PERFCOUNTER2_SELECT
//WD_PERFCOUNTER3_SELECT
//IA_PERFCOUNTER0_SELECT
//IA_PERFCOUNTER1_SELECT
//IA_PERFCOUNTER2_SELECT
//IA_PERFCOUNTER3_SELECT
//IA_PERFCOUNTER0_SELECT1
//VGT_PERFCOUNTER0_SELECT
//VGT_PERFCOUNTER1_SELECT
//VGT_PERFCOUNTER2_SELECT
//VGT_PERFCOUNTER3_SELECT
//VGT_PERFCOUNTER0_SELECT1
//VGT_PERFCOUNTER1_SELECT1
//VGT_PERFCOUNTER_SEID_MASK
//PA_SU_PERFCOUNTER0_SELECT
//PA_SU_PERFCOUNTER0_SELECT1
//PA_SU_PERFCOUNTER1_SELECT
//PA_SU_PERFCOUNTER1_SELECT1
//PA_SU_PERFCOUNTER2_SELECT
//PA_SU_PERFCOUNTER3_SELECT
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
//SQ_PERFCOUNTER_CTRL
//SQ_PERFCOUNTER_MASK
//SQ_PERFCOUNTER_CTRL2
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
//TCC_PERFCOUNTER0_SELECT
//TCC_PERFCOUNTER0_SELECT1
//TCC_PERFCOUNTER1_SELECT
//TCC_PERFCOUNTER1_SELECT1
//TCC_PERFCOUNTER2_SELECT
//TCC_PERFCOUNTER3_SELECT
//TCA_PERFCOUNTER0_SELECT
//TCA_PERFCOUNTER0_SELECT1
//TCA_PERFCOUNTER1_SELECT
//TCA_PERFCOUNTER1_SELECT1
//TCA_PERFCOUNTER2_SELECT
//TCA_PERFCOUNTER3_SELECT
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
//RLC_SPM_PERFMON_SEGMENT_SIZE
//RLC_SPM_SE_MUXSEL_ADDR
//RLC_SPM_SE_MUXSEL_DATA
//RLC_SPM_CPG_PERFMON_SAMPLE_DELAY
//RLC_SPM_CPC_PERFMON_SAMPLE_DELAY
//RLC_SPM_CPF_PERFMON_SAMPLE_DELAY
//RLC_SPM_CB_PERFMON_SAMPLE_DELAY
//RLC_SPM_DB_PERFMON_SAMPLE_DELAY
//RLC_SPM_PA_PERFMON_SAMPLE_DELAY
//RLC_SPM_GDS_PERFMON_SAMPLE_DELAY
//RLC_SPM_IA_PERFMON_SAMPLE_DELAY
//RLC_SPM_SC_PERFMON_SAMPLE_DELAY
//RLC_SPM_TCC_PERFMON_SAMPLE_DELAY
//RLC_SPM_TCA_PERFMON_SAMPLE_DELAY
//RLC_SPM_TCP_PERFMON_SAMPLE_DELAY
//RLC_SPM_TA_PERFMON_SAMPLE_DELAY
//RLC_SPM_TD_PERFMON_SAMPLE_DELAY
//RLC_SPM_VGT_PERFMON_SAMPLE_DELAY
//RLC_SPM_SPI_PERFMON_SAMPLE_DELAY
//RLC_SPM_SQG_PERFMON_SAMPLE_DELAY
//RLC_SPM_SX_PERFMON_SAMPLE_DELAY
//RLC_SPM_GLOBAL_MUXSEL_ADDR
//RLC_SPM_GLOBAL_MUXSEL_DATA
//RLC_SPM_RING_RDPTR
//RLC_SPM_SEGMENT_THRESHOLD
//RLC_SPM_RMI_PERFMON_SAMPLE_DELAY
//RLC_SPM_PERFMON_SAMPLE_DELAY_MAX
//RLC_SPM_PERFMON_SEGMENT_SIZE_CORE1
//RLC_PERFMON_CLK_CNTL_UCODE
//RLC_PERFMON_CLK_CNTL
#define RLC_PERFMON_CLK_CNTL__PERFMON_CLOCK_STATE_MASK                                                        0x00000001L
//RLC_PERFMON_CNTL
//RLC_PERFCOUNTER0_SELECT
//RLC_PERFCOUNTER1_SELECT
//RLC_GPU_IOV_PERF_CNT_CNTL
//RLC_GPU_IOV_PERF_CNT_WR_ADDR
//RLC_GPU_IOV_PERF_CNT_WR_DATA
//RLC_GPU_IOV_PERF_CNT_RD_ADDR
//RLC_GPU_IOV_PERF_CNT_RD_DATA
//RMI_PERFCOUNTER0_SELECT
//RMI_PERFCOUNTER0_SELECT1
//RMI_PERFCOUNTER1_SELECT
//RMI_PERFCOUNTER2_SELECT
//RMI_PERFCOUNTER2_SELECT1
//RMI_PERFCOUNTER3_SELECT
//RMI_PERF_COUNTER_CNTL


// addressBlock: gc_pwrdec
//CGTS_SM_CTRL_REG
#define CGTS_SM_CTRL_REG__SM_MODE__SHIFT                                                                      0x11
#define CGTS_SM_CTRL_REG__ON_MONITOR_ADD__SHIFT                                                               0x18
#define CGTS_SM_CTRL_REG__SM_MODE_MASK                                                                        0x000E0000L
#define CGTS_SM_CTRL_REG__SM_MODE_ENABLE_MASK                                                                 0x00100000L
#define CGTS_SM_CTRL_REG__OVERRIDE_MASK                                                                       0x00200000L
#define CGTS_SM_CTRL_REG__LS_OVERRIDE_MASK                                                                    0x00400000L
#define CGTS_SM_CTRL_REG__ON_MONITOR_ADD_EN_MASK                                                              0x00800000L
//CGTS_RD_CTRL_REG
//CGTS_RD_REG
//CGTS_TCC_DISABLE
#define CGTS_TCC_DISABLE__TCC_DISABLE__SHIFT                                                                  0x10
#define CGTS_TCC_DISABLE__TCC_DISABLE_MASK                                                                    0xFFFF0000L
//CGTS_USER_TCC_DISABLE
//CGTS_TCC_DISABLE2
//CGTS_USER_TCC_DISABLE2
//CGTS_CU0_SP0_CTRL_REG
//CGTS_CU0_LDS_SQ_CTRL_REG
//CGTS_CU0_TA_SQC_CTRL_REG
//CGTS_CU0_SP1_CTRL_REG
//CGTS_CU1_SP0_CTRL_REG
//CGTS_CU1_LDS_SQ_CTRL_REG
//CGTS_CU1_TA_SQC_CTRL_REG
//CGTS_CU1_SP1_CTRL_REG
//CGTS_CU2_SP0_CTRL_REG
//CGTS_CU2_LDS_SQ_CTRL_REG
//CGTS_CU2_TA_SQC_CTRL_REG
//CGTS_CU2_SP1_CTRL_REG
//CGTS_CU3_SP0_CTRL_REG
//CGTS_CU3_LDS_SQ_CTRL_REG
//CGTS_CU3_TA_SQC_CTRL_REG
//CGTS_CU3_SP1_CTRL_REG
//CGTS_CU4_SP0_CTRL_REG
//CGTS_CU4_LDS_SQ_CTRL_REG
//CGTS_CU4_TA_SQC_CTRL_REG
//CGTS_CU4_SP1_CTRL_REG
//CGTS_CU5_SP0_CTRL_REG
//CGTS_CU5_LDS_SQ_CTRL_REG
//CGTS_CU5_TA_SQC_CTRL_REG
//CGTS_CU5_SP1_CTRL_REG
//CGTS_CU6_SP0_CTRL_REG
//CGTS_CU6_LDS_SQ_CTRL_REG
//CGTS_CU6_TA_SQC_CTRL_REG
//CGTS_CU6_SP1_CTRL_REG
//CGTS_CU7_SP0_CTRL_REG
//CGTS_CU7_LDS_SQ_CTRL_REG
//CGTS_CU7_TA_SQC_CTRL_REG
//CGTS_CU7_SP1_CTRL_REG
//CGTS_CU8_SP0_CTRL_REG
//CGTS_CU8_LDS_SQ_CTRL_REG
//CGTS_CU8_TA_SQC_CTRL_REG
//CGTS_CU8_SP1_CTRL_REG
//CGTS_CU9_SP0_CTRL_REG
//CGTS_CU9_LDS_SQ_CTRL_REG
//CGTS_CU9_TA_SQC_CTRL_REG
//CGTS_CU9_SP1_CTRL_REG
//CGTS_CU10_SP0_CTRL_REG
//CGTS_CU10_LDS_SQ_CTRL_REG
//CGTS_CU10_TA_SQC_CTRL_REG
//CGTS_CU10_SP1_CTRL_REG
//CGTS_CU11_SP0_CTRL_REG
//CGTS_CU11_LDS_SQ_CTRL_REG
//CGTS_CU11_TA_SQC_CTRL_REG
//CGTS_CU11_SP1_CTRL_REG
//CGTS_CU12_SP0_CTRL_REG
//CGTS_CU12_LDS_SQ_CTRL_REG
//CGTS_CU12_TA_SQC_CTRL_REG
//CGTS_CU12_SP1_CTRL_REG
//CGTS_CU13_SP0_CTRL_REG
//CGTS_CU13_LDS_SQ_CTRL_REG
//CGTS_CU13_TA_SQC_CTRL_REG
//CGTS_CU13_SP1_CTRL_REG
//CGTS_CU14_SP0_CTRL_REG
//CGTS_CU14_LDS_SQ_CTRL_REG
//CGTS_CU14_TA_SQC_CTRL_REG
//CGTS_CU14_SP1_CTRL_REG
//CGTS_CU15_SP0_CTRL_REG
//CGTS_CU15_LDS_SQ_CTRL_REG
//CGTS_CU15_TA_SQC_CTRL_REG
//CGTS_CU15_SP1_CTRL_REG
//CGTS_CU0_TCPI_CTRL_REG
//CGTS_CU1_TCPI_CTRL_REG
//CGTS_CU2_TCPI_CTRL_REG
//CGTS_CU3_TCPI_CTRL_REG
//CGTS_CU4_TCPI_CTRL_REG
//CGTS_CU5_TCPI_CTRL_REG
//CGTS_CU6_TCPI_CTRL_REG
//CGTS_CU7_TCPI_CTRL_REG
//CGTS_CU8_TCPI_CTRL_REG
//CGTS_CU9_TCPI_CTRL_REG
//CGTS_CU10_TCPI_CTRL_REG
//CGTS_CU11_TCPI_CTRL_REG
//CGTS_CU12_TCPI_CTRL_REG
//CGTS_CU13_TCPI_CTRL_REG
//CGTS_CU14_TCPI_CTRL_REG
//CGTS_CU15_TCPI_CTRL_REG
//CGTT_SPI_PS_CLK_CTRL
//CGTT_SPIS_CLK_CTRL
//CGTT_SPI_CLK_CTRL
//CGTT_PC_CLK_CTRL
//CGTT_BCI_CLK_CTRL
//CGTT_PA_CLK_CTRL
//CGTT_SC_CLK_CTRL0
//CGTT_SC_CLK_CTRL1
//CGTT_SC_CLK_CTRL2
//CGTT_SQG_CLK_CTRL
//SQ_ALU_CLK_CTRL
//SQ_TEX_CLK_CTRL
//SQ_LDS_CLK_CTRL
//SQ_POWER_THROTTLE
//SQ_POWER_THROTTLE2
//CGTT_SX_CLK_CTRL0
//CGTT_SX_CLK_CTRL1
//CGTT_SX_CLK_CTRL2
//CGTT_SX_CLK_CTRL3
//CGTT_SX_CLK_CTRL4
//TD_CGTT_CTRL
//TA_CGTT_CTRL
//CGTT_TCI_CLK_CTRL
//CGTT_GDS_CLK_CTRL
//CGTT_TCP_TCR_CLK_CTRL
//CGTT_TCI_TCR_CLK_CTRL
//TCX_CGTT_SCLK_CTRL
//DB_CGTT_CLK_CTRL_0
//CB_CGTT_SCLK_CTRL
//TCC_CGTT_SCLK_CTRL
//TCC_CGTT_SCLK_CTRL2
//TCC_CGTT_SCLK_CTRL3
//TCA_CGTT_SCLK_CTRL
//CGTT_CP_CLK_CTRL
//CGTT_CPF_CLK_CTRL
//CGTT_CPC_CLK_CTRL
//CGTT_RLC_CLK_CTRL
//RLC_GFX_RM_CNTL
//RMI_CGTT_SCLK_CTRL
//SE_CAC_CGTT_CLK_CTRL
//GC_CAC_CGTT_CLK_CTRL
//GRBM_CGTT_CLK_CNTL


// addressBlock: gc_rbdec
//DB_DEBUG
//DB_DEBUG2
//DB_DEBUG3
//DB_DEBUG4
//DB_CREDIT_LIMIT
//DB_WATERMARKS
//DB_SUBTILE_CONTROL
//DB_FREE_CACHELINES
//DB_FIFO_DEPTH1
//DB_FIFO_DEPTH2
//DB_EXCEPTION_CONTROL
//DB_RING_CONTROL
#define DB_RING_CONTROL__COUNTER_CONTROL__SHIFT                                                               0x0
#define DB_RING_CONTROL__COUNTER_CONTROL_MASK                                                                 0x00000003L
//DB_MEM_ARB_WATERMARKS
//DB_RMI_CACHE_POLICY
//DB_DFSM_CONFIG
//DB_DFSM_WATERMARK
//DB_DFSM_TILES_IN_FLIGHT
//DB_DFSM_PRIMS_IN_FLIGHT
//DB_DFSM_WATCHDOG
//DB_DFSM_FLUSH_ENABLE
//DB_DFSM_FLUSH_AUX_EVENT
//CC_RB_REDUNDANCY
//CC_RB_BACKEND_DISABLE
#define CC_RB_BACKEND_DISABLE__BACKEND_DISABLE__SHIFT                                                         0x10
#define CC_RB_BACKEND_DISABLE__BACKEND_DISABLE_MASK                                                           0x00FF0000L
//GB_ADDR_CONFIG
#define GB_ADDR_CONFIG__NUM_PIPES__SHIFT                                                                      0x0
#define GB_ADDR_CONFIG__PIPE_INTERLEAVE_SIZE__SHIFT                                                           0x3
#define GB_ADDR_CONFIG__MAX_COMPRESSED_FRAGS__SHIFT                                                           0x6
#define GB_ADDR_CONFIG__NUM_BANKS__SHIFT                                                                      0xc
#define GB_ADDR_CONFIG__NUM_SHADER_ENGINES__SHIFT                                                             0x13
#define GB_ADDR_CONFIG__NUM_RB_PER_SE__SHIFT                                                                  0x1a
#define GB_ADDR_CONFIG__ROW_SIZE__SHIFT                                                                       0x1c
#define GB_ADDR_CONFIG__NUM_PIPES_MASK                                                                        0x00000007L
#define GB_ADDR_CONFIG__PIPE_INTERLEAVE_SIZE_MASK                                                             0x00000038L
#define GB_ADDR_CONFIG__MAX_COMPRESSED_FRAGS_MASK                                                             0x000000C0L
#define GB_ADDR_CONFIG__NUM_BANKS_MASK                                                                        0x00007000L
#define GB_ADDR_CONFIG__NUM_SHADER_ENGINES_MASK                                                               0x00180000L
#define GB_ADDR_CONFIG__NUM_RB_PER_SE_MASK                                                                    0x0C000000L
#define GB_ADDR_CONFIG__ROW_SIZE_MASK                                                                         0x30000000L
//GB_BACKEND_MAP
//GB_GPU_ID
//CC_RB_DAISY_CHAIN
//GB_ADDR_CONFIG_READ
//GB_TILE_MODE0
#define GB_TILE_MODE0__ARRAY_MODE__SHIFT                                                                      0x2
#define GB_TILE_MODE0__PIPE_CONFIG__SHIFT                                                                     0x6
#define GB_TILE_MODE0__TILE_SPLIT__SHIFT                                                                      0xb
#define GB_TILE_MODE0__MICRO_TILE_MODE_NEW__SHIFT                                                             0x16
#define GB_TILE_MODE0__SAMPLE_SPLIT__SHIFT                                                                    0x19
//GB_TILE_MODE1
//GB_TILE_MODE2
//GB_TILE_MODE3
//GB_TILE_MODE4
//GB_TILE_MODE5
//GB_TILE_MODE6
//GB_TILE_MODE7
//GB_TILE_MODE8
//GB_TILE_MODE9
//GB_TILE_MODE10
//GB_TILE_MODE11
//GB_TILE_MODE12
//GB_TILE_MODE13
//GB_TILE_MODE14
//GB_TILE_MODE15
//GB_TILE_MODE16
//GB_TILE_MODE17
//GB_TILE_MODE18
//GB_TILE_MODE19
//GB_TILE_MODE20
//GB_TILE_MODE21
//GB_TILE_MODE22
//GB_TILE_MODE23
//GB_TILE_MODE24
//GB_TILE_MODE25
//GB_TILE_MODE26
//GB_TILE_MODE27
//GB_TILE_MODE28
//GB_TILE_MODE29
//GB_TILE_MODE30
//GB_TILE_MODE31
//GB_MACROTILE_MODE0
#define GB_MACROTILE_MODE0__BANK_WIDTH__SHIFT                                                                 0x0
#define GB_MACROTILE_MODE0__BANK_HEIGHT__SHIFT                                                                0x2
#define GB_MACROTILE_MODE0__MACRO_TILE_ASPECT__SHIFT                                                          0x4
#define GB_MACROTILE_MODE0__NUM_BANKS__SHIFT                                                                  0x6
//GB_MACROTILE_MODE1
//GB_MACROTILE_MODE2
//GB_MACROTILE_MODE3
//GB_MACROTILE_MODE4
//GB_MACROTILE_MODE5
//GB_MACROTILE_MODE6
//GB_MACROTILE_MODE7
//GB_MACROTILE_MODE8
//GB_MACROTILE_MODE9
//GB_MACROTILE_MODE10
//GB_MACROTILE_MODE11
//GB_MACROTILE_MODE12
//GB_MACROTILE_MODE13
//GB_MACROTILE_MODE14
//GB_MACROTILE_MODE15
//CB_HW_CONTROL
//CB_HW_CONTROL_1
//CB_HW_CONTROL_2
//CB_HW_CONTROL_3
//CB_HW_MEM_ARBITER_RD
//CB_HW_MEM_ARBITER_WR
//CB_DCC_CONFIG
//GC_USER_RB_REDUNDANCY
//GC_USER_RB_BACKEND_DISABLE
#define GC_USER_RB_BACKEND_DISABLE__BACKEND_DISABLE__SHIFT                                                    0x10
#define GC_USER_RB_BACKEND_DISABLE__BACKEND_DISABLE_MASK                                                      0x00FF0000L


// addressBlock: gc_rlcpdec
//RLC_CNTL
#define RLC_CNTL__RLC_ENABLE_F32__SHIFT                                                                       0x0
#define RLC_CNTL__RLC_ENABLE_F32_MASK                                                                         0x00000001L
//RLC_STAT
//RLC_SAFE_MODE
#define RLC_SAFE_MODE__CMD__SHIFT                                                                             0x0
#define RLC_SAFE_MODE__MESSAGE__SHIFT                                                                         0x1
#define RLC_SAFE_MODE__CMD_MASK                                                                               0x00000001L
#define RLC_SAFE_MODE__MESSAGE_MASK                                                                           0x0000001EL
//RLC_MEM_SLP_CNTL
#define RLC_MEM_SLP_CNTL__RLC_MEM_LS_EN__SHIFT                                                                0x0
#define RLC_MEM_SLP_CNTL__RLC_MEM_LS_EN_MASK                                                                  0x00000001L
//RLC_RLCV_SAFE_MODE
//RLC_RLCV_COMMAND
//RLC_REFCLOCK_TIMESTAMP_LSB
//RLC_REFCLOCK_TIMESTAMP_MSB
//RLC_GPM_TIMER_INT_0
//RLC_GPM_TIMER_INT_1
//RLC_GPM_TIMER_INT_2
//RLC_GPM_TIMER_CTRL
//RLC_LB_CNTR_MAX
//RLC_GPM_TIMER_STAT
//RLC_GPM_TIMER_INT_3
//RLC_SERDES_WR_NONCU_MASTER_MASK_1
//RLC_SERDES_NONCU_MASTER_BUSY_1
//RLC_INT_STAT
//RLC_LB_CNTL
#define RLC_LB_CNTL__LOAD_BALANCE_ENABLE__SHIFT                                                               0x0
#define RLC_LB_CNTL__CU_MASK_USED_OFF_HYST__SHIFT                                                             0x4
#define RLC_LB_CNTL__RESERVED__SHIFT                                                                          0xc
#define RLC_LB_CNTL__LOAD_BALANCE_ENABLE_MASK                                                                 0x00000001L
#define RLC_LB_CNTL__LB_CNT_SPIM_ACTIVE_MASK                                                                  0x00000004L
#define RLC_LB_CNTL__CU_MASK_USED_OFF_HYST_MASK                                                               0x00000FF0L
#define RLC_LB_CNTL__RESERVED_MASK                                                                            0xFFFFF000L
//RLC_MGCG_CTRL
//RLC_LB_CNTR_INIT
//RLC_LOAD_BALANCE_CNTR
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
//RLC_CLK_COUNT_GFXCLK_LSB
//RLC_CLK_COUNT_GFXCLK_MSB
//RLC_CLK_COUNT_REFCLK_LSB
//RLC_CLK_COUNT_REFCLK_MSB
//RLC_CLK_COUNT_CTRL
//RLC_CLK_COUNT_STAT
//RLC_GPM_STAT
#define RLC_GPM_STAT__GFX_POWER_STATUS_MASK                                                                   0x00000002L
#define RLC_GPM_STAT__GFX_CLOCK_STATUS_MASK                                                                   0x00000004L
//RLC_GPU_CLOCK_32_RES_SEL
//RLC_GPU_CLOCK_32
//RLC_PG_CNTL
#define RLC_PG_CNTL__GFX_POWER_GATING_ENABLE__SHIFT                                                           0x0
#define RLC_PG_CNTL__DYN_PER_CU_PG_ENABLE__SHIFT                                                              0x2
#define RLC_PG_CNTL__STATIC_PER_CU_PG_ENABLE__SHIFT                                                           0x3
#define RLC_PG_CNTL__GFX_PIPELINE_PG_ENABLE__SHIFT                                                            0x4
#define RLC_PG_CNTL__CP_PG_DISABLE__SHIFT                                                                     0xf
#define RLC_PG_CNTL__GFX_POWER_GATING_ENABLE_MASK                                                             0x00000001L
#define RLC_PG_CNTL__DYN_PER_CU_PG_ENABLE_MASK                                                                0x00000004L
#define RLC_PG_CNTL__STATIC_PER_CU_PG_ENABLE_MASK                                                             0x00000008L
#define RLC_PG_CNTL__GFX_PIPELINE_PG_ENABLE_MASK                                                              0x00000010L
#define RLC_PG_CNTL__CP_PG_DISABLE_MASK                                                                       0x00008000L
//RLC_GPM_THREAD_PRIORITY
//RLC_GPM_THREAD_ENABLE
#define RLC_GPM_THREAD_ENABLE__THREAD0_ENABLE__SHIFT                                                          0x0
#define RLC_GPM_THREAD_ENABLE__THREAD1_ENABLE__SHIFT                                                          0x1
#define RLC_GPM_THREAD_ENABLE__THREAD0_ENABLE_MASK                                                            0x00000001L
#define RLC_GPM_THREAD_ENABLE__THREAD1_ENABLE_MASK                                                            0x00000002L
//RLC_CGTT_MGCG_OVERRIDE
#define RLC_CGTT_MGCG_OVERRIDE__RLC_CGTT_SCLK_OVERRIDE_MASK                                                   0x00000002L
#define RLC_CGTT_MGCG_OVERRIDE__GFXIP_MGCG_OVERRIDE_MASK                                                      0x00000004L
#define RLC_CGTT_MGCG_OVERRIDE__GFXIP_CGCG_OVERRIDE_MASK                                                      0x00000008L
#define RLC_CGTT_MGCG_OVERRIDE__GFXIP_CGLS_OVERRIDE_MASK                                                      0x00000010L
#define RLC_CGTT_MGCG_OVERRIDE__GRBM_CGTT_SCLK_OVERRIDE_MASK                                                  0x00000020L
#define RLC_CGTT_MGCG_OVERRIDE__GFXIP_MGLS_OVERRIDE_MASK                                                      0x00000040L
#define RLC_CGTT_MGCG_OVERRIDE__GFXIP_GFX3D_CG_OVERRIDE_MASK                                                  0x00000080L
#define RLC_CGTT_MGCG_OVERRIDE__GFXIP_FGCG_OVERRIDE_MASK                                                      0x00000100L
#define RLC_CGTT_MGCG_OVERRIDE__GFXIP_REP_FGCG_OVERRIDE_MASK                                                  0x00000200L
#define RLC_CGTT_MGCG_OVERRIDE__ENABLE_CGTS_LEGACY_MASK                                                       0x00010000L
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
//RLC_CU_STATUS
//RLC_LB_INIT_CU_MASK
//RLC_LB_ALWAYS_ACTIVE_CU_MASK
//RLC_LB_PARAMS
#define RLC_LB_PARAMS__FIFO_SAMPLES__SHIFT                                                                    0x1
#define RLC_LB_PARAMS__PG_IDLE_SAMPLES__SHIFT                                                                 0x8
#define RLC_LB_PARAMS__PG_IDLE_SAMPLE_INTERVAL__SHIFT                                                         0x10
#define RLC_LB_PARAMS__FIFO_SAMPLES_MASK                                                                      0x000000FEL
#define RLC_LB_PARAMS__PG_IDLE_SAMPLES_MASK                                                                   0x0000FF00L
#define RLC_LB_PARAMS__PG_IDLE_SAMPLE_INTERVAL_MASK                                                           0xFFFF0000L
//RLC_THREAD1_DELAY
//RLC_PG_ALWAYS_ON_CU_MASK
//RLC_MAX_PG_CU
//RLC_AUTO_PG_CTRL
#define RLC_AUTO_PG_CTRL__GRBM_REG_SAVE_GFX_IDLE_THRESHOLD__SHIFT                                             0x3
#define RLC_AUTO_PG_CTRL__GRBM_REG_SAVE_GFX_IDLE_THRESHOLD_MASK                                               0x0007FFF8L
//RLC_SERDES_RD_PENDING
//RLC_SERDES_RD_MASTER_INDEX
//RLC_SERDES_RD_DATA_0
//RLC_SERDES_RD_DATA_1
//RLC_SERDES_RD_DATA_2
//RLC_SERDES_WR_CU_MASTER_MASK
//RLC_SERDES_WR_NONCU_MASTER_MASK
//RLC_SERDES_WR_CTRL
#define RLC_SERDES_WR_CTRL__BPM_ADDR__SHIFT                                                                   0x0
#define RLC_SERDES_WR_CTRL__BPM_DATA__SHIFT                                                                   0x10
#define RLC_SERDES_WR_CTRL__REG_ADDR__SHIFT                                                                   0x1c
#define RLC_SERDES_WR_CTRL__POWER_DOWN_MASK                                                                   0x00000100L
#define RLC_SERDES_WR_CTRL__POWER_UP_MASK                                                                     0x00000200L
#define RLC_SERDES_WR_CTRL__P1_SELECT_MASK                                                                    0x00000400L
#define RLC_SERDES_WR_CTRL__P2_SELECT_MASK                                                                    0x00000800L
#define RLC_SERDES_WR_CTRL__WRITE_COMMAND_MASK                                                                0x00001000L
#define RLC_SERDES_WR_CTRL__READ_COMMAND_MASK                                                                 0x00002000L
#define RLC_SERDES_WR_CTRL__RDDATA_RESET_MASK                                                                 0x00004000L
#define RLC_SERDES_WR_CTRL__SHORT_FORMAT_MASK                                                                 0x00008000L
#define RLC_SERDES_WR_CTRL__BPM_DATA_MASK                                                                     0x03FF0000L
#define RLC_SERDES_WR_CTRL__SRBM_OVERRIDE_MASK                                                                0x04000000L
#define RLC_SERDES_WR_CTRL__RSVD_BPM_ADDR_MASK                                                                0x08000000L
#define RLC_SERDES_WR_CTRL__REG_ADDR_MASK                                                                     0xF0000000L
//RLC_SERDES_WR_DATA
//RLC_SERDES_CU_MASTER_BUSY
//RLC_SERDES_NONCU_MASTER_BUSY
#define RLC_SERDES_NONCU_MASTER_BUSY__SE_MASTER_BUSY_MASK                                                     0x0000FFFFL
#define RLC_SERDES_NONCU_MASTER_BUSY__GC_MASTER_BUSY_MASK                                                     0x00010000L
#define RLC_SERDES_NONCU_MASTER_BUSY__TC0_MASTER_BUSY_MASK                                                    0x00040000L
#define RLC_SERDES_NONCU_MASTER_BUSY__TC1_MASTER_BUSY_MASK                                                    0x00080000L
//RLC_GPM_GENERAL_0
//RLC_GPM_GENERAL_1
//RLC_GPM_GENERAL_2
//RLC_GPM_GENERAL_3
//RLC_GPM_GENERAL_4
//RLC_GPM_GENERAL_5
//RLC_GPM_GENERAL_6
//RLC_GPM_GENERAL_7
//RLC_GPM_SCRATCH_ADDR
//RLC_GPM_SCRATCH_DATA
//RLC_STATIC_PG_STATUS
//RLC_SPM_MC_CNTL
#define RLC_SPM_MC_CNTL__RLC_SPM_VMID__SHIFT                                                                  0x0
#define RLC_SPM_MC_CNTL__RLC_SPM_VMID_MASK                                                                    0x0000000FL
//RLC_SPM_INT_CNTL
//RLC_SPM_INT_STATUS
//RLC_GPM_LOG_SIZE
//RLC_PG_DELAY_3
#define RLC_PG_DELAY_3__CGCG_ACTIVE_BEFORE_CGPG__SHIFT                                                        0x0
#define RLC_PG_DELAY_3__CGCG_ACTIVE_BEFORE_CGPG_MASK                                                          0x000000FFL
//RLC_GPR_REG1
//RLC_GPR_REG2
//RLC_GPM_LOG_CONT
//RLC_GPM_INT_DISABLE_TH0
//RLC_GPM_INT_FORCE_TH0
//RLC_GPM_INT_FORCE_TH1
//RLC_SRM_CNTL
#define RLC_SRM_CNTL__SRM_ENABLE__SHIFT                                                                       0x0
#define RLC_SRM_CNTL__AUTO_INCR_ADDR__SHIFT                                                                   0x1
#define RLC_SRM_CNTL__SRM_ENABLE_MASK                                                                         0x00000001L
#define RLC_SRM_CNTL__AUTO_INCR_ADDR_MASK                                                                     0x00000002L
//RLC_SRM_ARAM_ADDR
//RLC_SRM_ARAM_DATA
//RLC_SRM_DRAM_ADDR
//RLC_SRM_DRAM_DATA
//RLC_SRM_GPM_COMMAND
//RLC_SRM_GPM_COMMAND_STATUS
//RLC_SRM_RLCV_COMMAND
//RLC_SRM_RLCV_COMMAND_STATUS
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
//RLC_SRM_GPM_ABORT
//RLC_CSIB_ADDR_LO
//RLC_CSIB_ADDR_HI
//RLC_CSIB_LENGTH
//RLC_CP_SCHEDULERS
#define RLC_CP_SCHEDULERS__scheduler0_MASK                                                                    0x000000FFL
//RLC_GPM_GENERAL_8
//RLC_GPM_GENERAL_9
//RLC_GPM_GENERAL_10
//RLC_GPM_GENERAL_11
//RLC_GPM_GENERAL_12
//RLC_GPM_UTCL1_CNTL_0
//RLC_GPM_UTCL1_CNTL_1
//RLC_GPM_UTCL1_CNTL_2
//RLC_SPM_UTCL1_CNTL
//RLC_UTCL1_STATUS_2
//RLC_LB_THR_CONFIG_2
//RLC_LB_THR_CONFIG_3
//RLC_LB_THR_CONFIG_4
//RLC_SPM_UTCL1_ERROR_1
//RLC_SPM_UTCL1_ERROR_2
//RLC_GPM_UTCL1_TH0_ERROR_1
//RLC_LB_THR_CONFIG_1
//RLC_GPM_UTCL1_TH0_ERROR_2
//RLC_GPM_UTCL1_TH1_ERROR_1
//RLC_GPM_UTCL1_TH1_ERROR_2
//RLC_GPM_UTCL1_TH2_ERROR_1
//RLC_GPM_UTCL1_TH2_ERROR_2
//RLC_SEMAPHORE_0
//RLC_SEMAPHORE_1
//RLC_CP_EOF_INT
//RLC_CP_EOF_INT_CNT
//RLC_SPARE_INT
//RLC_PREWALKER_UTCL1_CNTL
//RLC_PREWALKER_UTCL1_TRIG
//RLC_PREWALKER_UTCL1_ADDR_LSB
//RLC_PREWALKER_UTCL1_ADDR_MSB
//RLC_PREWALKER_UTCL1_SIZE_LSB
//RLC_PREWALKER_UTCL1_SIZE_MSB
//RLC_DSM_TRIG
//RLC_UTCL1_STATUS
//RLC_R2I_CNTL_0
//RLC_R2I_CNTL_1
//RLC_R2I_CNTL_2
//RLC_R2I_CNTL_3
//RLC_UTCL2_CNTL
//RLC_LBPW_CU_STAT
//RLC_DS_CNTL
//RLC_GPM_INT_STAT_TH0
//RLC_GPM_GENERAL_13
//RLC_GPM_GENERAL_14
//RLC_GPM_GENERAL_15
//RLC_SPARE_INT_1
//RLC_RLCV_SPARE_INT_1
//RLC_SEMAPHORE_2
//RLC_SEMAPHORE_3
//RLC_GPU_CLOCK_COUNT_LSB_1
//RLC_GPU_CLOCK_COUNT_MSB_1
//RLC_CAPTURE_GPU_CLOCK_COUNT_1
//RLC_GPU_CLOCK_COUNT_LSB_2
//RLC_GPU_CLOCK_COUNT_MSB_2
//RLC_CAPTURE_GPU_CLOCK_COUNT_2
//RLC_CPG_STAT_INVAL
//RLC_EDC_CNT
#define RLC_EDC_CNT__RLCG_INSTR_RAM_SEC_COUNT__SHIFT                                                          0x0
#define RLC_EDC_CNT__RLCG_INSTR_RAM_DED_COUNT__SHIFT                                                          0x2
#define RLC_EDC_CNT__RLCG_SCRATCH_RAM_SEC_COUNT__SHIFT                                                        0x4
#define RLC_EDC_CNT__RLCG_SCRATCH_RAM_DED_COUNT__SHIFT                                                        0x6
#define RLC_EDC_CNT__RLCV_INSTR_RAM_SEC_COUNT__SHIFT                                                          0x8
#define RLC_EDC_CNT__RLCV_INSTR_RAM_DED_COUNT__SHIFT                                                          0xa
#define RLC_EDC_CNT__RLCV_SCRATCH_RAM_SEC_COUNT__SHIFT                                                        0xc
#define RLC_EDC_CNT__RLCV_SCRATCH_RAM_DED_COUNT__SHIFT                                                        0xe
#define RLC_EDC_CNT__RLC_TCTAG_RAM_SEC_COUNT__SHIFT                                                           0x10
#define RLC_EDC_CNT__RLC_TCTAG_RAM_DED_COUNT__SHIFT                                                           0x12
#define RLC_EDC_CNT__RLC_SPM_SCRATCH_RAM_SEC_COUNT__SHIFT                                                     0x14
#define RLC_EDC_CNT__RLC_SPM_SCRATCH_RAM_DED_COUNT__SHIFT                                                      0x16
#define RLC_EDC_CNT__RLC_SRM_DATA_RAM_SEC_COUNT__SHIFT                                                        0x18
#define RLC_EDC_CNT__RLC_SRM_DATA_RAM_DED_COUNT__SHIFT                                                        0x1a
#define RLC_EDC_CNT__RLC_SRM_ADDR_RAM_SEC_COUNT__SHIFT                                                        0x1c
#define RLC_EDC_CNT__RLC_SRM_ADDR_RAM_DED_COUNT__SHIFT                                                        0x1e
#define RLC_EDC_CNT__RLCG_INSTR_RAM_SEC_COUNT_MASK                                                            0x00000003L
#define RLC_EDC_CNT__RLCG_INSTR_RAM_DED_COUNT_MASK                                                            0x0000000CL
#define RLC_EDC_CNT__RLCG_SCRATCH_RAM_SEC_COUNT_MASK                                                          0x00000030L
#define RLC_EDC_CNT__RLCG_SCRATCH_RAM_DED_COUNT_MASK                                                          0x000000C0L
#define RLC_EDC_CNT__RLCV_INSTR_RAM_SEC_COUNT_MASK                                                            0x00000300L
#define RLC_EDC_CNT__RLCV_INSTR_RAM_DED_COUNT_MASK                                                            0x00000C00L
#define RLC_EDC_CNT__RLCV_SCRATCH_RAM_SEC_COUNT_MASK                                                          0x00003000L
#define RLC_EDC_CNT__RLCV_SCRATCH_RAM_DED_COUNT_MASK                                                          0x0000C000L
#define RLC_EDC_CNT__RLC_TCTAG_RAM_SEC_COUNT_MASK                                                             0x00030000L
#define RLC_EDC_CNT__RLC_TCTAG_RAM_DED_COUNT_MASK                                                             0x000C0000L
#define RLC_EDC_CNT__RLC_SPM_SCRATCH_RAM_SEC_COUNT_MASK                                                       0x00300000L
#define RLC_EDC_CNT__RLC_SPM_SCRATCH_RAM_DED_COUNT_MASK                                                        0x00C00000L
#define RLC_EDC_CNT__RLC_SRM_DATA_RAM_SEC_COUNT_MASK                                                          0x03000000L
#define RLC_EDC_CNT__RLC_SRM_DATA_RAM_DED_COUNT_MASK                                                          0x0C000000L
#define RLC_EDC_CNT__RLC_SRM_ADDR_RAM_SEC_COUNT_MASK                                                          0x30000000L
#define RLC_EDC_CNT__RLC_SRM_ADDR_RAM_DED_COUNT_MASK                                                          0xC0000000L
//RLC_EDC_CNT2
#define RLC_EDC_CNT2__RLC_SPM_SE0_SCRATCH_RAM_SEC_COUNT__SHIFT                                                0x0
#define RLC_EDC_CNT2__RLC_SPM_SE0_SCRATCH_RAM_DED_COUNT__SHIFT                                                0x2
#define RLC_EDC_CNT2__RLC_SPM_SE1_SCRATCH_RAM_SEC_COUNT__SHIFT                                                0x4
#define RLC_EDC_CNT2__RLC_SPM_SE1_SCRATCH_RAM_DED_COUNT__SHIFT                                                0x6
#define RLC_EDC_CNT2__RLC_SPM_SE2_SCRATCH_RAM_SEC_COUNT__SHIFT                                                0x8
#define RLC_EDC_CNT2__RLC_SPM_SE2_SCRATCH_RAM_DED_COUNT__SHIFT                                                0xa
#define RLC_EDC_CNT2__RLC_SPM_SE3_SCRATCH_RAM_SEC_COUNT__SHIFT                                                0xc
#define RLC_EDC_CNT2__RLC_SPM_SE3_SCRATCH_RAM_DED_COUNT__SHIFT                                                0xe
#define RLC_EDC_CNT2__RLC_SPM_SE4_SCRATCH_RAM_SEC_COUNT__SHIFT                                                0x10
#define RLC_EDC_CNT2__RLC_SPM_SE4_SCRATCH_RAM_DED_COUNT__SHIFT                                                0x12
#define RLC_EDC_CNT2__RLC_SPM_SE5_SCRATCH_RAM_SEC_COUNT__SHIFT                                                0x14
#define RLC_EDC_CNT2__RLC_SPM_SE5_SCRATCH_RAM_DED_COUNT__SHIFT                                                0x16
#define RLC_EDC_CNT2__RLC_SPM_SE6_SCRATCH_RAM_SEC_COUNT__SHIFT                                                0x18
#define RLC_EDC_CNT2__RLC_SPM_SE6_SCRATCH_RAM_DED_COUNT__SHIFT                                                0x1a
#define RLC_EDC_CNT2__RLC_SPM_SE7_SCRATCH_RAM_SEC_COUNT__SHIFT                                                0x1c
#define RLC_EDC_CNT2__RLC_SPM_SE7_SCRATCH_RAM_DED_COUNT__SHIFT                                                0x1e
#define RLC_EDC_CNT2__RLC_SPM_SE0_SCRATCH_RAM_SEC_COUNT_MASK                                                  0x00000003L
#define RLC_EDC_CNT2__RLC_SPM_SE0_SCRATCH_RAM_DED_COUNT_MASK                                                  0x0000000CL
#define RLC_EDC_CNT2__RLC_SPM_SE1_SCRATCH_RAM_SEC_COUNT_MASK                                                  0x00000030L
#define RLC_EDC_CNT2__RLC_SPM_SE1_SCRATCH_RAM_DED_COUNT_MASK                                                  0x000000C0L
#define RLC_EDC_CNT2__RLC_SPM_SE2_SCRATCH_RAM_SEC_COUNT_MASK                                                  0x00000300L
#define RLC_EDC_CNT2__RLC_SPM_SE2_SCRATCH_RAM_DED_COUNT_MASK                                                  0x00000C00L
#define RLC_EDC_CNT2__RLC_SPM_SE3_SCRATCH_RAM_SEC_COUNT_MASK                                                  0x00003000L
#define RLC_EDC_CNT2__RLC_SPM_SE3_SCRATCH_RAM_DED_COUNT_MASK                                                  0x0000C000L
#define RLC_EDC_CNT2__RLC_SPM_SE4_SCRATCH_RAM_SEC_COUNT_MASK                                                  0x00030000L
#define RLC_EDC_CNT2__RLC_SPM_SE4_SCRATCH_RAM_DED_COUNT_MASK                                                  0x000C0000L
#define RLC_EDC_CNT2__RLC_SPM_SE5_SCRATCH_RAM_SEC_COUNT_MASK                                                  0x00300000L
#define RLC_EDC_CNT2__RLC_SPM_SE5_SCRATCH_RAM_DED_COUNT_MASK                                                  0x00C00000L
#define RLC_EDC_CNT2__RLC_SPM_SE6_SCRATCH_RAM_SEC_COUNT_MASK                                                  0x03000000L
#define RLC_EDC_CNT2__RLC_SPM_SE6_SCRATCH_RAM_DED_COUNT_MASK                                                  0x0C000000L
#define RLC_EDC_CNT2__RLC_SPM_SE7_SCRATCH_RAM_SEC_COUNT_MASK                                                  0x30000000L
#define RLC_EDC_CNT2__RLC_SPM_SE7_SCRATCH_RAM_DED_COUNT_MASK                                                  0xC0000000L
//RLC_DSM_CNTL
//RLC_DSM_CNTLA
//RLC_DSM_CNTL2
//RLC_DSM_CNTL2A
//RLC_RLCV_SPARE_INT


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
//RMI_SPARE
//RMI_SPARE_1
//RMI_SPARE_2


// addressBlock: gc_shdec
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
//SPI_SHADER_PGM_RSRC3_VS
//SPI_SHADER_LATE_ALLOC_VS
//SPI_SHADER_PGM_LO_VS
//SPI_SHADER_PGM_HI_VS
//SPI_SHADER_PGM_RSRC1_VS
//SPI_SHADER_PGM_RSRC2_VS
//SPI_SHADER_USER_DATA_VS_0
//SPI_SHADER_USER_DATA_VS_1
//SPI_SHADER_USER_DATA_VS_2
//SPI_SHADER_USER_DATA_VS_3
//SPI_SHADER_USER_DATA_VS_4
//SPI_SHADER_USER_DATA_VS_5
//SPI_SHADER_USER_DATA_VS_6
//SPI_SHADER_USER_DATA_VS_7
//SPI_SHADER_USER_DATA_VS_8
//SPI_SHADER_USER_DATA_VS_9
//SPI_SHADER_USER_DATA_VS_10
//SPI_SHADER_USER_DATA_VS_11
//SPI_SHADER_USER_DATA_VS_12
//SPI_SHADER_USER_DATA_VS_13
//SPI_SHADER_USER_DATA_VS_14
//SPI_SHADER_USER_DATA_VS_15
//SPI_SHADER_USER_DATA_VS_16
//SPI_SHADER_USER_DATA_VS_17
//SPI_SHADER_USER_DATA_VS_18
//SPI_SHADER_USER_DATA_VS_19
//SPI_SHADER_USER_DATA_VS_20
//SPI_SHADER_USER_DATA_VS_21
//SPI_SHADER_USER_DATA_VS_22
//SPI_SHADER_USER_DATA_VS_23
//SPI_SHADER_USER_DATA_VS_24
//SPI_SHADER_USER_DATA_VS_25
//SPI_SHADER_USER_DATA_VS_26
//SPI_SHADER_USER_DATA_VS_27
//SPI_SHADER_USER_DATA_VS_28
//SPI_SHADER_USER_DATA_VS_29
//SPI_SHADER_USER_DATA_VS_30
//SPI_SHADER_USER_DATA_VS_31
//SPI_SHADER_PGM_RSRC2_GS_VS
//SPI_SHADER_PGM_RSRC4_GS
//SPI_SHADER_USER_DATA_ADDR_LO_GS
//SPI_SHADER_USER_DATA_ADDR_HI_GS
//SPI_SHADER_PGM_LO_ES
//SPI_SHADER_PGM_HI_ES
//SPI_SHADER_PGM_RSRC3_GS
//SPI_SHADER_PGM_LO_GS
//SPI_SHADER_PGM_HI_GS
//SPI_SHADER_PGM_RSRC1_GS
//SPI_SHADER_PGM_RSRC2_GS
//SPI_SHADER_USER_DATA_ES_0
//SPI_SHADER_USER_DATA_ES_1
//SPI_SHADER_USER_DATA_ES_2
//SPI_SHADER_USER_DATA_ES_3
//SPI_SHADER_USER_DATA_ES_4
//SPI_SHADER_USER_DATA_ES_5
//SPI_SHADER_USER_DATA_ES_6
//SPI_SHADER_USER_DATA_ES_7
//SPI_SHADER_USER_DATA_ES_8
//SPI_SHADER_USER_DATA_ES_9
//SPI_SHADER_USER_DATA_ES_10
//SPI_SHADER_USER_DATA_ES_11
//SPI_SHADER_USER_DATA_ES_12
//SPI_SHADER_USER_DATA_ES_13
//SPI_SHADER_USER_DATA_ES_14
//SPI_SHADER_USER_DATA_ES_15
//SPI_SHADER_USER_DATA_ES_16
//SPI_SHADER_USER_DATA_ES_17
//SPI_SHADER_USER_DATA_ES_18
//SPI_SHADER_USER_DATA_ES_19
//SPI_SHADER_USER_DATA_ES_20
//SPI_SHADER_USER_DATA_ES_21
//SPI_SHADER_USER_DATA_ES_22
//SPI_SHADER_USER_DATA_ES_23
//SPI_SHADER_USER_DATA_ES_24
//SPI_SHADER_USER_DATA_ES_25
//SPI_SHADER_USER_DATA_ES_26
//SPI_SHADER_USER_DATA_ES_27
//SPI_SHADER_USER_DATA_ES_28
//SPI_SHADER_USER_DATA_ES_29
//SPI_SHADER_USER_DATA_ES_30
//SPI_SHADER_USER_DATA_ES_31
//SPI_SHADER_PGM_RSRC4_HS
//SPI_SHADER_USER_DATA_ADDR_LO_HS
//SPI_SHADER_USER_DATA_ADDR_HI_HS
//SPI_SHADER_PGM_LO_LS
//SPI_SHADER_PGM_HI_LS
//SPI_SHADER_PGM_RSRC3_HS
//SPI_SHADER_PGM_LO_HS
//SPI_SHADER_PGM_HI_HS
//SPI_SHADER_PGM_RSRC1_HS
//SPI_SHADER_PGM_RSRC2_HS
//SPI_SHADER_USER_DATA_LS_0
//SPI_SHADER_USER_DATA_LS_1
//SPI_SHADER_USER_DATA_LS_2
//SPI_SHADER_USER_DATA_LS_3
//SPI_SHADER_USER_DATA_LS_4
//SPI_SHADER_USER_DATA_LS_5
//SPI_SHADER_USER_DATA_LS_6
//SPI_SHADER_USER_DATA_LS_7
//SPI_SHADER_USER_DATA_LS_8
//SPI_SHADER_USER_DATA_LS_9
//SPI_SHADER_USER_DATA_LS_10
//SPI_SHADER_USER_DATA_LS_11
//SPI_SHADER_USER_DATA_LS_12
//SPI_SHADER_USER_DATA_LS_13
//SPI_SHADER_USER_DATA_LS_14
//SPI_SHADER_USER_DATA_LS_15
//SPI_SHADER_USER_DATA_LS_16
//SPI_SHADER_USER_DATA_LS_17
//SPI_SHADER_USER_DATA_LS_18
//SPI_SHADER_USER_DATA_LS_19
//SPI_SHADER_USER_DATA_LS_20
//SPI_SHADER_USER_DATA_LS_21
//SPI_SHADER_USER_DATA_LS_22
//SPI_SHADER_USER_DATA_LS_23
//SPI_SHADER_USER_DATA_LS_24
//SPI_SHADER_USER_DATA_LS_25
//SPI_SHADER_USER_DATA_LS_26
//SPI_SHADER_USER_DATA_LS_27
//SPI_SHADER_USER_DATA_LS_28
//SPI_SHADER_USER_DATA_LS_29
//SPI_SHADER_USER_DATA_LS_30
//SPI_SHADER_USER_DATA_LS_31
//SPI_SHADER_USER_DATA_COMMON_0
//SPI_SHADER_USER_DATA_COMMON_1
//SPI_SHADER_USER_DATA_COMMON_2
//SPI_SHADER_USER_DATA_COMMON_3
//SPI_SHADER_USER_DATA_COMMON_4
//SPI_SHADER_USER_DATA_COMMON_5
//SPI_SHADER_USER_DATA_COMMON_6
//SPI_SHADER_USER_DATA_COMMON_7
//SPI_SHADER_USER_DATA_COMMON_8
//SPI_SHADER_USER_DATA_COMMON_9
//SPI_SHADER_USER_DATA_COMMON_10
//SPI_SHADER_USER_DATA_COMMON_11
//SPI_SHADER_USER_DATA_COMMON_12
//SPI_SHADER_USER_DATA_COMMON_13
//SPI_SHADER_USER_DATA_COMMON_14
//SPI_SHADER_USER_DATA_COMMON_15
//SPI_SHADER_USER_DATA_COMMON_16
//SPI_SHADER_USER_DATA_COMMON_17
//SPI_SHADER_USER_DATA_COMMON_18
//SPI_SHADER_USER_DATA_COMMON_19
//SPI_SHADER_USER_DATA_COMMON_20
//SPI_SHADER_USER_DATA_COMMON_21
//SPI_SHADER_USER_DATA_COMMON_22
//SPI_SHADER_USER_DATA_COMMON_23
//SPI_SHADER_USER_DATA_COMMON_24
//SPI_SHADER_USER_DATA_COMMON_25
//SPI_SHADER_USER_DATA_COMMON_26
//SPI_SHADER_USER_DATA_COMMON_27
//SPI_SHADER_USER_DATA_COMMON_28
//SPI_SHADER_USER_DATA_COMMON_29
//SPI_SHADER_USER_DATA_COMMON_30
//SPI_SHADER_USER_DATA_COMMON_31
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
//COMPUTE_STATIC_THREAD_MGMT_SE0
//COMPUTE_STATIC_THREAD_MGMT_SE1
//COMPUTE_TMPRING_SIZE
//COMPUTE_STATIC_THREAD_MGMT_SE2
//COMPUTE_STATIC_THREAD_MGMT_SE3
//COMPUTE_RESTART_X
//COMPUTE_RESTART_Y
//COMPUTE_RESTART_Z
//COMPUTE_THREAD_TRACE_ENABLE
//COMPUTE_MISC_RESERVED
//COMPUTE_DISPATCH_ID
//COMPUTE_THREADGROUP_ID
//COMPUTE_RELAUNCH
//COMPUTE_WAVE_RESTORE_ADDR_LO
//COMPUTE_WAVE_RESTORE_ADDR_HI
//COMPUTE_STATIC_THREAD_MGMT_SE4
//COMPUTE_STATIC_THREAD_MGMT_SE5
//COMPUTE_STATIC_THREAD_MGMT_SE6
//COMPUTE_STATIC_THREAD_MGMT_SE7
//COMPUTE_RESTART_X2
//COMPUTE_RESTART_Y2
//COMPUTE_RESTART_Z2
//COMPUTE_SHADER_CHKSUM
//COMPUTE_PGM_RSRC3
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
//COMPUTE_DISPATCH_END
//COMPUTE_NOWHERE


// addressBlock: gc_shsdec
//SX_DEBUG_1
//SPI_PS_MAX_WAVE_ID
//SPI_START_PHASE
//SPI_GFX_CNTL
//SPI_DSM_CNTL
//SPI_DSM_CNTL2
//SPI_EDC_CNT
#define SPI_EDC_CNT__SPI_SR_MEM_SEC_COUNT__SHIFT                                                              0x0
#define SPI_EDC_CNT__SPI_SR_MEM_DED_COUNT__SHIFT                                                              0x2
#define SPI_EDC_CNT__SPI_GDS_EXPREQ_SEC_COUNT__SHIFT                                                          0x4
#define SPI_EDC_CNT__SPI_GDS_EXPREQ_DED_COUNT__SHIFT                                                          0x6
#define SPI_EDC_CNT__SPI_WB_GRANT_30_SEC_COUNT__SHIFT                                                         0x8
#define SPI_EDC_CNT__SPI_WB_GRANT_30_DED_COUNT__SHIFT                                                         0xa
#define SPI_EDC_CNT__SPI_LIFE_CNT_SEC_COUNT__SHIFT                                                            0x10
#define SPI_EDC_CNT__SPI_LIFE_CNT_DED_COUNT__SHIFT                                                            0x12
#define SPI_EDC_CNT__SPI_SR_MEM_SEC_COUNT_MASK                                                                0x00000003L
#define SPI_EDC_CNT__SPI_SR_MEM_DED_COUNT_MASK                                                                0x0000000CL
#define SPI_EDC_CNT__SPI_GDS_EXPREQ_SEC_COUNT_MASK                                                            0x00000030L
#define SPI_EDC_CNT__SPI_GDS_EXPREQ_DED_COUNT_MASK                                                            0x000000C0L
#define SPI_EDC_CNT__SPI_WB_GRANT_30_SEC_COUNT_MASK                                                           0x00000300L
#define SPI_EDC_CNT__SPI_WB_GRANT_30_DED_COUNT_MASK                                                           0x00000C00L
#define SPI_EDC_CNT__SPI_LIFE_CNT_SEC_COUNT_MASK                                                              0x00030000L
#define SPI_EDC_CNT__SPI_LIFE_CNT_DED_COUNT_MASK                                                              0x000C0000L
//SPI_CONFIG_PS_CU_EN
//SPI_WF_LIFETIME_CNTL
//SPI_WF_LIFETIME_LIMIT_0
//SPI_WF_LIFETIME_LIMIT_1
//SPI_WF_LIFETIME_LIMIT_2
//SPI_WF_LIFETIME_LIMIT_3
//SPI_WF_LIFETIME_LIMIT_4
//SPI_WF_LIFETIME_LIMIT_5
//SPI_WF_LIFETIME_LIMIT_6
//SPI_WF_LIFETIME_LIMIT_7
//SPI_WF_LIFETIME_LIMIT_8
//SPI_WF_LIFETIME_LIMIT_9
//SPI_WF_LIFETIME_STATUS_0
//SPI_WF_LIFETIME_STATUS_1
//SPI_WF_LIFETIME_STATUS_2
//SPI_WF_LIFETIME_STATUS_3
//SPI_WF_LIFETIME_STATUS_4
//SPI_WF_LIFETIME_STATUS_5
//SPI_WF_LIFETIME_STATUS_6
//SPI_WF_LIFETIME_STATUS_7
//SPI_WF_LIFETIME_STATUS_8
//SPI_WF_LIFETIME_STATUS_9
//SPI_WF_LIFETIME_STATUS_10
//SPI_WF_LIFETIME_STATUS_11
//SPI_WF_LIFETIME_STATUS_12
//SPI_WF_LIFETIME_STATUS_13
//SPI_WF_LIFETIME_STATUS_14
//SPI_WF_LIFETIME_STATUS_15
//SPI_WF_LIFETIME_STATUS_16
//SPI_WF_LIFETIME_STATUS_17
//SPI_WF_LIFETIME_STATUS_18
//SPI_WF_LIFETIME_STATUS_19
//SPI_WF_LIFETIME_STATUS_20
//SPI_LB_CTR_CTRL
//SPI_LB_CU_MASK
//SPI_LB_DATA_REG
//SPI_PG_ENABLE_STATIC_CU_MASK
//SPI_GDS_CREDITS
//SPI_SX_EXPORT_BUFFER_SIZES
//SPI_SX_SCOREBOARD_BUFFER_SIZES
//SPI_CSQ_WF_ACTIVE_STATUS
//SPI_CSQ_WF_ACTIVE_COUNT_0
//SPI_CSQ_WF_ACTIVE_COUNT_1
//SPI_CSQ_WF_ACTIVE_COUNT_2
//SPI_CSQ_WF_ACTIVE_COUNT_3
//SPI_CSQ_WF_ACTIVE_COUNT_4
//SPI_CSQ_WF_ACTIVE_COUNT_5
//SPI_CSQ_WF_ACTIVE_COUNT_6
//SPI_CSQ_WF_ACTIVE_COUNT_7
//SPI_LB_DATA_WAVES
//SPI_LB_DATA_PERCU_WAVE_HSGS
//SPI_LB_DATA_PERCU_WAVE_VSPS
//SPI_LB_DATA_PERCU_WAVE_CS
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
//SPI_GDBG_WAVE_CNTL
//SPI_GDBG_TRAP_CONFIG
//SPI_GDBG_PER_VMID_CNTL
#define SPI_GDBG_PER_VMID_CNTL__TRAP_EN__SHIFT                                                                0x3
#define SPI_GDBG_PER_VMID_CNTL__EXCP_EN__SHIFT                                                                0x4
#define SPI_GDBG_PER_VMID_CNTL__EXCP_REPLACE__SHIFT                                                           0xd
#define SPI_GDBG_PER_VMID_CNTL__TRAP_EN_MASK                                                                  0x0008L
#define SPI_GDBG_PER_VMID_CNTL__EXCP_EN_MASK                                                                  0x1FF0L
#define SPI_GDBG_PER_VMID_CNTL__EXCP_REPLACE_MASK                                                             0x2000L
//SPI_GDBG_WAVE_CNTL3
//SPI_GDBG_TRAP_DATA0
//SPI_GDBG_TRAP_DATA1
//SPI_COMPUTE_QUEUE_RESET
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
//SPI_RESOURCE_RESERVE_CU_10
//SPI_RESOURCE_RESERVE_CU_11
//SPI_RESOURCE_RESERVE_EN_CU_10
//SPI_RESOURCE_RESERVE_EN_CU_11
//SPI_RESOURCE_RESERVE_CU_12
//SPI_RESOURCE_RESERVE_CU_13
//SPI_RESOURCE_RESERVE_CU_14
//SPI_RESOURCE_RESERVE_CU_15
//SPI_RESOURCE_RESERVE_EN_CU_12
//SPI_RESOURCE_RESERVE_EN_CU_13
//SPI_RESOURCE_RESERVE_EN_CU_14
//SPI_RESOURCE_RESERVE_EN_CU_15
//SPI_COMPUTE_WF_CTX_SAVE
//SPI_ARB_CNTL_0


// addressBlock: gc_sqdec
//SQ_CONFIG
#define SQ_CONFIG__DISABLE_BARRIER_WAITCNT__SHIFT                                                             0x0
#define SQ_CONFIG__DISABLE_BARRIER_WAITCNT_MASK                                                               0x00000001L
//SQC_CONFIG
//LDS_CONFIG
//SQ_RANDOM_WAVE_PRI
//SQ_REG_CREDITS
//SQ_FIFO_SIZES
//SQ_DSM_CNTL
//SQ_DSM_CNTL2
//SQ_RUNTIME_CONFIG
//SQ_DEBUG_STS_GLOBAL
//SH_MEM_BASES
#define SH_MEM_BASES__PRIVATE_BASE__SHIFT                                                                     0x0
#define SH_MEM_BASES__SHARED_BASE__SHIFT                                                                      0x10
#define SH_MEM_BASES__PRIVATE_BASE_MASK                                                                       0x0000FFFFL
#define SH_MEM_BASES__SHARED_BASE_MASK                                                                        0xFFFF0000L
//SQ_TIMEOUT_CONFIG
#define SQ_TIMEOUT_CONFIG__PERIOD_SEL__SHIFT                                                                  0x0
#define SQ_TIMEOUT_CONFIG__TIMEOUT_FATAL_DISABLE__SHIFT                                                       0x6
#define SQ_TIMEOUT_CONFIG__PERIOD_SEL_MASK                                                                    0x0000003FL
#define SQ_TIMEOUT_CONFIG__TIMEOUT_FATAL_DISABLE_MASK                                                         0x00000040L
//SQ_TIMEOUT_STATUS
//SH_MEM_CONFIG
#define SH_MEM_CONFIG__ADDRESS_MODE__SHIFT                                                                    0x0
#define SH_MEM_CONFIG__ALIGNMENT_MODE__SHIFT                                                                  0x3
#define SH_MEM_CONFIG__RETRY_DISABLE__SHIFT                                                                   0xc
#define SH_MEM_CONFIG__ALIGNMENT_MODE_MASK                                                                    0x00000018L
#define SH_MEM_CONFIG__RETRY_DISABLE_MASK                                                                     0x00001000L
//SP_MFMA_PORTD_RD_CONFIG
//SH_CAC_CONFIG
//SQ_DEBUG_STS_GLOBAL2
//SQ_DEBUG_STS_GLOBAL3
//CC_GC_SHADER_RATE_CONFIG
//GC_USER_SHADER_RATE_CONFIG
//SQ_INTERRUPT_AUTO_MASK
//SQ_INTERRUPT_MSG_CTRL
#define SQ_INTERRUPT_MSG_CTRL__STALL__SHIFT                                                                   0x0
#define SQ_INTERRUPT_MSG_CTRL__STALL_MASK                                                                     0x00000001L
//SQ_DEBUG_PERFCOUNT_TRAP
//SQ_UTCL1_CNTL1
//SQ_UTCL1_CNTL2
//SQ_UTCL1_STATUS
//SQ_FED_INTERRUPT_STATUS
//SQ_CGTS_CONFIG
//SQ_SHADER_TBA_LO
//SQ_SHADER_TBA_HI
//SQ_SHADER_TMA_LO
//SQ_SHADER_TMA_HI
//SQC_DSM_CNTL
//SQC_DSM_CNTLA
//SQC_DSM_CNTLB
//SQC_DSM_CNTL2
//SQC_DSM_CNTL2A
//SQC_DSM_CNTL2B
//SQC_DSM_CNTL2E
//SQC_EDC_FUE_CNTL
//SQC_EDC_CNT2
#define SQC_EDC_CNT2__INST_BANKA_TAG_RAM_SEC_COUNT__SHIFT                                                     0x0
#define SQC_EDC_CNT2__INST_BANKA_TAG_RAM_DED_COUNT__SHIFT                                                     0x2
#define SQC_EDC_CNT2__INST_BANKA_BANK_RAM_SEC_COUNT__SHIFT                                                    0x4
#define SQC_EDC_CNT2__INST_BANKA_BANK_RAM_DED_COUNT__SHIFT                                                    0x6
#define SQC_EDC_CNT2__DATA_BANKA_TAG_RAM_SEC_COUNT__SHIFT                                                     0x8
#define SQC_EDC_CNT2__DATA_BANKA_TAG_RAM_DED_COUNT__SHIFT                                                     0xa
#define SQC_EDC_CNT2__DATA_BANKA_BANK_RAM_SEC_COUNT__SHIFT                                                    0xc
#define SQC_EDC_CNT2__DATA_BANKA_BANK_RAM_DED_COUNT__SHIFT                                                    0xe
#define SQC_EDC_CNT2__INST_UTCL1_LFIFO_SEC_COUNT__SHIFT                                                       0x10
#define SQC_EDC_CNT2__INST_UTCL1_LFIFO_DED_COUNT__SHIFT                                                       0x12
#define SQC_EDC_CNT2__DATA_BANKA_DIRTY_BIT_RAM_SEC_COUNT__SHIFT                                               0x14
#define SQC_EDC_CNT2__DATA_BANKA_DIRTY_BIT_RAM_DED_COUNT__SHIFT                                               0x16
#define SQC_EDC_CNT2__INST_BANKA_TAG_RAM_SEC_COUNT_MASK                                                       0x00000003L
#define SQC_EDC_CNT2__INST_BANKA_TAG_RAM_DED_COUNT_MASK                                                       0x0000000CL
#define SQC_EDC_CNT2__INST_BANKA_BANK_RAM_SEC_COUNT_MASK                                                      0x00000030L
#define SQC_EDC_CNT2__INST_BANKA_BANK_RAM_DED_COUNT_MASK                                                      0x000000C0L
#define SQC_EDC_CNT2__DATA_BANKA_TAG_RAM_SEC_COUNT_MASK                                                       0x00000300L
#define SQC_EDC_CNT2__DATA_BANKA_TAG_RAM_DED_COUNT_MASK                                                       0x00000C00L
#define SQC_EDC_CNT2__DATA_BANKA_BANK_RAM_SEC_COUNT_MASK                                                      0x00003000L
#define SQC_EDC_CNT2__DATA_BANKA_BANK_RAM_DED_COUNT_MASK                                                      0x0000C000L
#define SQC_EDC_CNT2__INST_UTCL1_LFIFO_SEC_COUNT_MASK                                                         0x00030000L
#define SQC_EDC_CNT2__INST_UTCL1_LFIFO_DED_COUNT_MASK                                                         0x000C0000L
#define SQC_EDC_CNT2__DATA_BANKA_DIRTY_BIT_RAM_SEC_COUNT_MASK                                                 0x00300000L
#define SQC_EDC_CNT2__DATA_BANKA_DIRTY_BIT_RAM_DED_COUNT_MASK                                                 0x00C00000L
//SQC_EDC_CNT3
#define SQC_EDC_CNT3__INST_BANKB_TAG_RAM_SEC_COUNT__SHIFT                                                     0x0
#define SQC_EDC_CNT3__INST_BANKB_TAG_RAM_DED_COUNT__SHIFT                                                     0x2
#define SQC_EDC_CNT3__INST_BANKB_BANK_RAM_SEC_COUNT__SHIFT                                                    0x4
#define SQC_EDC_CNT3__INST_BANKB_BANK_RAM_DED_COUNT__SHIFT                                                    0x6
#define SQC_EDC_CNT3__DATA_BANKB_TAG_RAM_SEC_COUNT__SHIFT                                                     0x8
#define SQC_EDC_CNT3__DATA_BANKB_TAG_RAM_DED_COUNT__SHIFT                                                     0xa
#define SQC_EDC_CNT3__DATA_BANKB_BANK_RAM_SEC_COUNT__SHIFT                                                    0xc
#define SQC_EDC_CNT3__DATA_BANKB_BANK_RAM_DED_COUNT__SHIFT                                                    0xe
#define SQC_EDC_CNT3__DATA_BANKB_DIRTY_BIT_RAM_SEC_COUNT__SHIFT                                               0x10
#define SQC_EDC_CNT3__DATA_BANKB_DIRTY_BIT_RAM_DED_COUNT__SHIFT                                               0x12
#define SQC_EDC_CNT3__INST_BANKB_TAG_RAM_SEC_COUNT_MASK                                                       0x00000003L
#define SQC_EDC_CNT3__INST_BANKB_TAG_RAM_DED_COUNT_MASK                                                       0x0000000CL
#define SQC_EDC_CNT3__INST_BANKB_BANK_RAM_SEC_COUNT_MASK                                                      0x00000030L
#define SQC_EDC_CNT3__INST_BANKB_BANK_RAM_DED_COUNT_MASK                                                      0x000000C0L
#define SQC_EDC_CNT3__DATA_BANKB_TAG_RAM_SEC_COUNT_MASK                                                       0x00000300L
#define SQC_EDC_CNT3__DATA_BANKB_TAG_RAM_DED_COUNT_MASK                                                       0x00000C00L
#define SQC_EDC_CNT3__DATA_BANKB_BANK_RAM_SEC_COUNT_MASK                                                      0x00003000L
#define SQC_EDC_CNT3__DATA_BANKB_BANK_RAM_DED_COUNT_MASK                                                      0x0000C000L
#define SQC_EDC_CNT3__DATA_BANKB_DIRTY_BIT_RAM_SEC_COUNT_MASK                                                 0x00030000L
#define SQC_EDC_CNT3__DATA_BANKB_DIRTY_BIT_RAM_DED_COUNT_MASK                                                 0x000C0000L
//SQC_EDC_PARITY_CNT3
#define SQC_EDC_PARITY_CNT3__INST_BANKA_UTCL1_MISS_FIFO_SEC_COUNT__SHIFT                                      0x0
#define SQC_EDC_PARITY_CNT3__INST_BANKA_UTCL1_MISS_FIFO_DED_COUNT__SHIFT                                      0x2
#define SQC_EDC_PARITY_CNT3__INST_BANKA_MISS_FIFO_SEC_COUNT__SHIFT                                            0x4
#define SQC_EDC_PARITY_CNT3__INST_BANKA_MISS_FIFO_DED_COUNT__SHIFT                                            0x6
#define SQC_EDC_PARITY_CNT3__DATA_BANKA_HIT_FIFO_SEC_COUNT__SHIFT                                             0x8
#define SQC_EDC_PARITY_CNT3__DATA_BANKA_HIT_FIFO_DED_COUNT__SHIFT                                             0xa
#define SQC_EDC_PARITY_CNT3__DATA_BANKA_MISS_FIFO_SEC_COUNT__SHIFT                                            0xc
#define SQC_EDC_PARITY_CNT3__DATA_BANKA_MISS_FIFO_DED_COUNT__SHIFT                                            0xe
#define SQC_EDC_PARITY_CNT3__INST_BANKB_UTCL1_MISS_FIFO_SEC_COUNT__SHIFT                                      0x10
#define SQC_EDC_PARITY_CNT3__INST_BANKB_UTCL1_MISS_FIFO_DED_COUNT__SHIFT                                      0x12
#define SQC_EDC_PARITY_CNT3__INST_BANKB_MISS_FIFO_SEC_COUNT__SHIFT                                            0x14
#define SQC_EDC_PARITY_CNT3__INST_BANKB_MISS_FIFO_DED_COUNT__SHIFT                                            0x16
#define SQC_EDC_PARITY_CNT3__DATA_BANKB_HIT_FIFO_SEC_COUNT__SHIFT                                             0x18
#define SQC_EDC_PARITY_CNT3__DATA_BANKB_HIT_FIFO_DED_COUNT__SHIFT                                             0x1a
#define SQC_EDC_PARITY_CNT3__DATA_BANKB_MISS_FIFO_SEC_COUNT__SHIFT                                            0x1c
#define SQC_EDC_PARITY_CNT3__DATA_BANKB_MISS_FIFO_DED_COUNT__SHIFT                                            0x1e
#define SQC_EDC_PARITY_CNT3__INST_BANKA_UTCL1_MISS_FIFO_SEC_COUNT_MASK                                        0x00000003L
#define SQC_EDC_PARITY_CNT3__INST_BANKA_UTCL1_MISS_FIFO_DED_COUNT_MASK                                        0x0000000CL
#define SQC_EDC_PARITY_CNT3__INST_BANKA_MISS_FIFO_SEC_COUNT_MASK                                              0x00000030L
#define SQC_EDC_PARITY_CNT3__INST_BANKA_MISS_FIFO_DED_COUNT_MASK                                              0x000000C0L
#define SQC_EDC_PARITY_CNT3__DATA_BANKA_HIT_FIFO_SEC_COUNT_MASK                                               0x00000300L
#define SQC_EDC_PARITY_CNT3__DATA_BANKA_HIT_FIFO_DED_COUNT_MASK                                               0x00000C00L
#define SQC_EDC_PARITY_CNT3__DATA_BANKA_MISS_FIFO_SEC_COUNT_MASK                                              0x00003000L
#define SQC_EDC_PARITY_CNT3__DATA_BANKA_MISS_FIFO_DED_COUNT_MASK                                              0x0000C000L
#define SQC_EDC_PARITY_CNT3__INST_BANKB_UTCL1_MISS_FIFO_SEC_COUNT_MASK                                        0x00030000L
#define SQC_EDC_PARITY_CNT3__INST_BANKB_UTCL1_MISS_FIFO_DED_COUNT_MASK                                        0x000C0000L
#define SQC_EDC_PARITY_CNT3__INST_BANKB_MISS_FIFO_SEC_COUNT_MASK                                              0x00300000L
#define SQC_EDC_PARITY_CNT3__INST_BANKB_MISS_FIFO_DED_COUNT_MASK                                              0x00C00000L
#define SQC_EDC_PARITY_CNT3__DATA_BANKB_HIT_FIFO_SEC_COUNT_MASK                                               0x03000000L
#define SQC_EDC_PARITY_CNT3__DATA_BANKB_HIT_FIFO_DED_COUNT_MASK                                               0x0C000000L
#define SQC_EDC_PARITY_CNT3__DATA_BANKB_MISS_FIFO_SEC_COUNT_MASK                                              0x30000000L
#define SQC_EDC_PARITY_CNT3__DATA_BANKB_MISS_FIFO_DED_COUNT_MASK                                              0xC0000000L
//SQ_DEBUG
//SQ_REG_TIMESTAMP
//SQ_CMD_TIMESTAMP
//SQ_HOSTTRAP_STATUS
//SQ_IND_INDEX
#define SQ_IND_INDEX__WAVE_ID__SHIFT                                                                          0x0
#define SQ_IND_INDEX__SIMD_ID__SHIFT                                                                          0x4
#define SQ_IND_INDEX__THREAD_ID__SHIFT                                                                        0x6
#define SQ_IND_INDEX__INDEX__SHIFT                                                                            0x10
#define SQ_IND_INDEX__AUTO_INCR_MASK                                                                          0x00001000L
#define SQ_IND_INDEX__FORCE_READ_MASK                                                                         0x00002000L
//SQ_IND_DATA
//SQ_CONFIG1
#define SQ_CONFIG1__DISABLE_XNACK_CHECK_IN_RETRY_DISABLE__SHIFT                                               0xc
#define SQ_CONFIG1__DISABLE_XNACK_CHECK_IN_RETRY_DISABLE_MASK                                                 0x00001000L
//SQ_CMD
#define SQ_CMD__CMD__SHIFT                                                                                    0x0
#define SQ_CMD__MODE__SHIFT                                                                                   0x4
#define SQ_CMD__CHECK_VMID__SHIFT                                                                             0x7
#define SQ_CMD__VM_ID__SHIFT                                                                                  0x1c
#define SQ_CMD__CMD_MASK                                                                                      0x00000007L
#define SQ_CMD__MODE_MASK                                                                                     0x00000070L
#define SQ_CMD__CHECK_VMID_MASK                                                                               0x00000080L
#define SQ_CMD__VM_ID_MASK                                                                                    0xF0000000L
//SQ_TIME_HI
//SQ_TIME_LO
//SQ_DS_0
//SQ_DS_1
//SQ_EXP_0
//SQ_EXP_1
//SQ_FLAT_0
//SQ_FLAT_1
//SQ_GLBL_0
//SQ_GLBL_1
//SQ_INST
//SQ_MIMG_0
//SQ_MIMG_1
//SQ_MTBUF_0
//SQ_MTBUF_1
//SQ_MUBUF_0
//SQ_MUBUF_1
//SQ_SCRATCH_0
//SQ_SCRATCH_1
//SQ_SMEM_0
//SQ_SMEM_1
//SQ_SOP1
//SQ_SOP2
//SQ_SOPC
//SQ_SOPK
//SQ_SOPP
//SQ_VINTRP
//SQ_VOP1
//SQ_VOP2
//SQ_VOP3P_0
//SQ_VOP3P_1
//SQ_VOP3P_MFMA_0
//SQ_VOP3P_MFMA_1
//SQ_VOP3_0
//SQ_VOP3_0_SDST_ENC
//SQ_VOP3_1
//SQ_VOPC
//SQ_VOP_DPP
//SQ_VOP_SDWA
//SQ_VOP_SDWA_SDST_ENC
//SQ_LB_CTR_CTRL
//SQ_LB_DATA0
//SQ_LB_DATA1
//SQ_LB_DATA2
//SQ_LB_DATA3
//SQ_LB_CTR_SEL
//SQ_LB_CTR0_CU
//SQ_LB_CTR1_CU
//SQ_LB_CTR2_CU
//SQ_LB_CTR3_CU
//SQC_EDC_CNT
#define SQC_EDC_CNT__DATA_CU0_WRITE_DATA_BUF_SEC_COUNT__SHIFT                                                 0x0
#define SQC_EDC_CNT__DATA_CU0_WRITE_DATA_BUF_DED_COUNT__SHIFT                                                 0x2
#define SQC_EDC_CNT__DATA_CU0_UTCL1_LFIFO_SEC_COUNT__SHIFT                                                    0x4
#define SQC_EDC_CNT__DATA_CU0_UTCL1_LFIFO_DED_COUNT__SHIFT                                                    0x6
#define SQC_EDC_CNT__DATA_CU1_WRITE_DATA_BUF_SEC_COUNT__SHIFT                                                 0x8
#define SQC_EDC_CNT__DATA_CU1_WRITE_DATA_BUF_DED_COUNT__SHIFT                                                 0xa
#define SQC_EDC_CNT__DATA_CU1_UTCL1_LFIFO_SEC_COUNT__SHIFT                                                    0xc
#define SQC_EDC_CNT__DATA_CU1_UTCL1_LFIFO_DED_COUNT__SHIFT                                                    0xe
#define SQC_EDC_CNT__DATA_CU2_WRITE_DATA_BUF_SEC_COUNT__SHIFT                                                 0x10
#define SQC_EDC_CNT__DATA_CU2_WRITE_DATA_BUF_DED_COUNT__SHIFT                                                 0x12
#define SQC_EDC_CNT__DATA_CU2_UTCL1_LFIFO_SEC_COUNT__SHIFT                                                    0x14
#define SQC_EDC_CNT__DATA_CU2_UTCL1_LFIFO_DED_COUNT__SHIFT                                                    0x16
#define SQC_EDC_CNT__DATA_CU3_WRITE_DATA_BUF_SEC_COUNT__SHIFT                                                 0x18
#define SQC_EDC_CNT__DATA_CU3_WRITE_DATA_BUF_DED_COUNT__SHIFT                                                 0x1a
#define SQC_EDC_CNT__DATA_CU3_UTCL1_LFIFO_SEC_COUNT__SHIFT                                                    0x1c
#define SQC_EDC_CNT__DATA_CU3_UTCL1_LFIFO_DED_COUNT__SHIFT                                                    0x1e
#define SQC_EDC_CNT__DATA_CU0_WRITE_DATA_BUF_SEC_COUNT_MASK                                                   0x00000003L
#define SQC_EDC_CNT__DATA_CU0_WRITE_DATA_BUF_DED_COUNT_MASK                                                   0x0000000CL
#define SQC_EDC_CNT__DATA_CU0_UTCL1_LFIFO_SEC_COUNT_MASK                                                      0x00000030L
#define SQC_EDC_CNT__DATA_CU0_UTCL1_LFIFO_DED_COUNT_MASK                                                      0x000000C0L
#define SQC_EDC_CNT__DATA_CU1_WRITE_DATA_BUF_SEC_COUNT_MASK                                                   0x00000300L
#define SQC_EDC_CNT__DATA_CU1_WRITE_DATA_BUF_DED_COUNT_MASK                                                   0x00000C00L
#define SQC_EDC_CNT__DATA_CU1_UTCL1_LFIFO_SEC_COUNT_MASK                                                      0x00003000L
#define SQC_EDC_CNT__DATA_CU1_UTCL1_LFIFO_DED_COUNT_MASK                                                      0x0000C000L
#define SQC_EDC_CNT__DATA_CU2_WRITE_DATA_BUF_SEC_COUNT_MASK                                                   0x00030000L
#define SQC_EDC_CNT__DATA_CU2_WRITE_DATA_BUF_DED_COUNT_MASK                                                   0x000C0000L
#define SQC_EDC_CNT__DATA_CU2_UTCL1_LFIFO_SEC_COUNT_MASK                                                      0x00300000L
#define SQC_EDC_CNT__DATA_CU2_UTCL1_LFIFO_DED_COUNT_MASK                                                      0x00C00000L
#define SQC_EDC_CNT__DATA_CU3_WRITE_DATA_BUF_SEC_COUNT_MASK                                                   0x03000000L
#define SQC_EDC_CNT__DATA_CU3_WRITE_DATA_BUF_DED_COUNT_MASK                                                   0x0C000000L
#define SQC_EDC_CNT__DATA_CU3_UTCL1_LFIFO_SEC_COUNT_MASK                                                      0x30000000L
#define SQC_EDC_CNT__DATA_CU3_UTCL1_LFIFO_DED_COUNT_MASK                                                      0xC0000000L
//SQ_EDC_SEC_CNT
//SQ_EDC_DED_CNT
//SQ_EDC_INFO
#define SQ_EDC_INFO__SOURCE__SHIFT                                                                            0x6
#define SQ_EDC_INFO__SOURCE_MASK                                                                              0x000001C0L
//SQ_EDC_CNT
#define SQ_EDC_CNT__LDS_D_SEC_COUNT__SHIFT                                                                    0x0
#define SQ_EDC_CNT__LDS_D_DED_COUNT__SHIFT                                                                    0x2
#define SQ_EDC_CNT__LDS_I_SEC_COUNT__SHIFT                                                                    0x4
#define SQ_EDC_CNT__LDS_I_DED_COUNT__SHIFT                                                                    0x6
#define SQ_EDC_CNT__SGPR_SEC_COUNT__SHIFT                                                                     0x8
#define SQ_EDC_CNT__SGPR_DED_COUNT__SHIFT                                                                     0xa
#define SQ_EDC_CNT__VGPR0_SEC_COUNT__SHIFT                                                                    0xc
#define SQ_EDC_CNT__VGPR0_DED_COUNT__SHIFT                                                                    0xe
#define SQ_EDC_CNT__VGPR1_SEC_COUNT__SHIFT                                                                    0x10
#define SQ_EDC_CNT__VGPR1_DED_COUNT__SHIFT                                                                    0x12
#define SQ_EDC_CNT__VGPR2_SEC_COUNT__SHIFT                                                                    0x14
#define SQ_EDC_CNT__VGPR2_DED_COUNT__SHIFT                                                                    0x16
#define SQ_EDC_CNT__VGPR3_SEC_COUNT__SHIFT                                                                    0x18
#define SQ_EDC_CNT__VGPR3_DED_COUNT__SHIFT                                                                    0x1a
#define SQ_EDC_CNT__LDS_D_SEC_COUNT_MASK                                                                      0x00000003L
#define SQ_EDC_CNT__LDS_D_DED_COUNT_MASK                                                                      0x0000000CL
#define SQ_EDC_CNT__LDS_I_SEC_COUNT_MASK                                                                      0x00000030L
#define SQ_EDC_CNT__LDS_I_DED_COUNT_MASK                                                                      0x000000C0L
#define SQ_EDC_CNT__SGPR_SEC_COUNT_MASK                                                                       0x00000300L
#define SQ_EDC_CNT__SGPR_DED_COUNT_MASK                                                                       0x00000C00L
#define SQ_EDC_CNT__VGPR0_SEC_COUNT_MASK                                                                      0x00003000L
#define SQ_EDC_CNT__VGPR0_DED_COUNT_MASK                                                                      0x0000C000L
#define SQ_EDC_CNT__VGPR1_SEC_COUNT_MASK                                                                      0x00030000L
#define SQ_EDC_CNT__VGPR1_DED_COUNT_MASK                                                                      0x000C0000L
#define SQ_EDC_CNT__VGPR2_SEC_COUNT_MASK                                                                      0x00300000L
#define SQ_EDC_CNT__VGPR2_DED_COUNT_MASK                                                                      0x00C00000L
#define SQ_EDC_CNT__VGPR3_SEC_COUNT_MASK                                                                      0x03000000L
#define SQ_EDC_CNT__VGPR3_DED_COUNT_MASK                                                                      0x0C000000L
//SQ_EDC_FUE_CNTL
//SQ_THREAD_TRACE_WORD_CMN
//SQ_THREAD_TRACE_WORD_EVENT
//SQ_THREAD_TRACE_WORD_INST
//SQ_THREAD_TRACE_WORD_INST_PC_1_OF_2
//SQ_THREAD_TRACE_WORD_INST_USERDATA_1_OF_2
//SQ_THREAD_TRACE_WORD_ISSUE
//SQ_THREAD_TRACE_WORD_MISC
//SQ_THREAD_TRACE_WORD_PERF_1_OF_2
//SQ_THREAD_TRACE_WORD_REG_1_OF_2
//SQ_THREAD_TRACE_WORD_REG_2_OF_2
//SQ_THREAD_TRACE_WORD_REG_CS_1_OF_2
//SQ_THREAD_TRACE_WORD_REG_CS_2_OF_2
//SQ_THREAD_TRACE_WORD_TIMESTAMP_1_OF_2
//SQ_THREAD_TRACE_WORD_WAVE
//SQ_THREAD_TRACE_WORD_WAVE_START
//SQ_THREAD_TRACE_WORD_INST_PC_2_OF_2
//SQ_THREAD_TRACE_WORD_INST_USERDATA_2_OF_2
//SQ_THREAD_TRACE_WORD_PERF_2_OF_2
//SQ_THREAD_TRACE_WORD_TIMESTAMP_2_OF_2
//SQ_WREXEC_EXEC_HI
//SQ_WREXEC_EXEC_LO
//SQ_BUF_RSRC_WORD0
//SQ_BUF_RSRC_WORD1
//SQ_BUF_RSRC_WORD2
//SQ_BUF_RSRC_WORD3
//SQ_IMG_RSRC_WORD0
//SQ_IMG_RSRC_WORD1
//SQ_IMG_RSRC_WORD2
//SQ_IMG_RSRC_WORD3
//SQ_IMG_RSRC_WORD4
//SQ_IMG_RSRC_WORD5
//SQ_IMG_RSRC_WORD6
//SQ_IMG_RSRC_WORD7
//SQ_IMG_SAMP_WORD0
//SQ_IMG_SAMP_WORD1
//SQ_IMG_SAMP_WORD2
//SQ_IMG_SAMP_WORD3
//SQ_FLAT_SCRATCH_WORD0
//SQ_FLAT_SCRATCH_WORD1
//SQ_M0_GPR_IDX_WORD
//SQC_ICACHE_UTCL1_CNTL1
//SQC_ICACHE_UTCL1_CNTL2
//SQC_DCACHE_UTCL1_CNTL1
//SQC_DCACHE_UTCL1_CNTL2
//SQC_ICACHE_UTCL1_STATUS
//SQC_DCACHE_UTCL1_STATUS


// addressBlock: gc_tcdec
//TCP_INVALIDATE
//TCP_STATUS
//TCP_CHAN_STEER_0
//TCP_CHAN_STEER_1
//TCP_ADDR_CONFIG
#define TCP_ADDR_CONFIG__ENABLE64KHASH__SHIFT                                                                 0xb
#define TCP_ADDR_CONFIG__ENABLE2MHASH__SHIFT                                                                  0xc
#define TCP_ADDR_CONFIG__ENABLE1GHASH__SHIFT                                                                  0xd
#define TCP_ADDR_CONFIG__ENABLE64KHASH_MASK                                                                   0x00000800L
#define TCP_ADDR_CONFIG__ENABLE2MHASH_MASK                                                                    0x00001000L
#define TCP_ADDR_CONFIG__ENABLE1GHASH_MASK                                                                    0x00002000L
//TCP_CHAN_STEER_2
//TCP_CHAN_STEER_3
//TCP_CHAN_STEER_4
//TCP_CHAN_STEER_5
//TCP_EDC_CNT
//TCP_EDC_CNT_NEW
#define TCP_EDC_CNT_NEW__CACHE_RAM_SEC_COUNT__SHIFT                                                           0x0
#define TCP_EDC_CNT_NEW__CACHE_RAM_DED_COUNT__SHIFT                                                           0x2
#define TCP_EDC_CNT_NEW__LFIFO_RAM_SEC_COUNT__SHIFT                                                           0x4
#define TCP_EDC_CNT_NEW__LFIFO_RAM_DED_COUNT__SHIFT                                                           0x6
#define TCP_EDC_CNT_NEW__CMD_FIFO_SEC_COUNT__SHIFT                                                            0x8
#define TCP_EDC_CNT_NEW__CMD_FIFO_DED_COUNT__SHIFT                                                            0xa
#define TCP_EDC_CNT_NEW__VM_FIFO_SEC_COUNT__SHIFT                                                             0xc
#define TCP_EDC_CNT_NEW__VM_FIFO_DED_COUNT__SHIFT                                                             0xe
#define TCP_EDC_CNT_NEW__DB_RAM_SEC_COUNT__SHIFT                                                              0x10
#define TCP_EDC_CNT_NEW__DB_RAM_DED_COUNT__SHIFT                                                              0x12
#define TCP_EDC_CNT_NEW__UTCL1_LFIFO0_SEC_COUNT__SHIFT                                                        0x14
#define TCP_EDC_CNT_NEW__UTCL1_LFIFO0_DED_COUNT__SHIFT                                                        0x16
#define TCP_EDC_CNT_NEW__UTCL1_LFIFO1_SEC_COUNT__SHIFT                                                        0x18
#define TCP_EDC_CNT_NEW__UTCL1_LFIFO1_DED_COUNT__SHIFT                                                        0x1a
#define TCP_EDC_CNT_NEW__CACHE_RAM_SEC_COUNT_MASK                                                             0x00000003L
#define TCP_EDC_CNT_NEW__CACHE_RAM_DED_COUNT_MASK                                                             0x0000000CL
#define TCP_EDC_CNT_NEW__LFIFO_RAM_SEC_COUNT_MASK                                                             0x00000030L
#define TCP_EDC_CNT_NEW__LFIFO_RAM_DED_COUNT_MASK                                                             0x000000C0L
#define TCP_EDC_CNT_NEW__CMD_FIFO_SEC_COUNT_MASK                                                              0x00000300L
#define TCP_EDC_CNT_NEW__CMD_FIFO_DED_COUNT_MASK                                                              0x00000C00L
#define TCP_EDC_CNT_NEW__VM_FIFO_SEC_COUNT_MASK                                                               0x00003000L
#define TCP_EDC_CNT_NEW__VM_FIFO_DED_COUNT_MASK                                                               0x0000C000L
#define TCP_EDC_CNT_NEW__DB_RAM_SEC_COUNT_MASK                                                                0x00030000L
#define TCP_EDC_CNT_NEW__DB_RAM_DED_COUNT_MASK                                                                0x000C0000L
#define TCP_EDC_CNT_NEW__UTCL1_LFIFO0_SEC_COUNT_MASK                                                          0x00300000L
#define TCP_EDC_CNT_NEW__UTCL1_LFIFO0_DED_COUNT_MASK                                                          0x00C00000L
#define TCP_EDC_CNT_NEW__UTCL1_LFIFO1_SEC_COUNT_MASK                                                          0x03000000L
#define TCP_EDC_CNT_NEW__UTCL1_LFIFO1_DED_COUNT_MASK                                                          0x0C000000L
//TC_CFG_L1_LOAD_POLICY0
//TC_CFG_L1_LOAD_POLICY1
//TC_CFG_L1_STORE_POLICY
//TC_CFG_L2_LOAD_POLICY0
//TC_CFG_L2_LOAD_POLICY1
//TC_CFG_L2_STORE_POLICY0
//TC_CFG_L2_STORE_POLICY1
//TC_CFG_L2_ATOMIC_POLICY
//TC_CFG_L1_VOLATILE
//TC_CFG_L2_VOLATILE
//TCI_MISC
//TCI_CNTL_3
//TCI_DSM_CNTL
//TCI_DSM_CNTL2
//TCI_EDC_CNT
#define TCI_EDC_CNT__WRITE_RAM_SEC_COUNT__SHIFT                                                               0x0
#define TCI_EDC_CNT__WRITE_RAM_DED_COUNT__SHIFT                                                               0x2
#define TCI_EDC_CNT__WRITE_RAM_SEC_COUNT_MASK                                                                 0x00000003L
#define TCI_EDC_CNT__WRITE_RAM_DED_COUNT_MASK                                                                 0x0000000CL
//TCI_STATUS
//TCI_CNTL_1
//TCI_CNTL_2
//TCC_CTRL
//TCC_CTRL2
//TCC_EDC_CNT
#define TCC_EDC_CNT__CACHE_DATA_SEC_COUNT__SHIFT                                                              0x0
#define TCC_EDC_CNT__CACHE_DATA_DED_COUNT__SHIFT                                                              0x2
#define TCC_EDC_CNT__CACHE_DIRTY_SEC_COUNT__SHIFT                                                             0x4
#define TCC_EDC_CNT__CACHE_DIRTY_DED_COUNT__SHIFT                                                             0x6
#define TCC_EDC_CNT__HIGH_RATE_TAG_SEC_COUNT__SHIFT                                                           0x8
#define TCC_EDC_CNT__HIGH_RATE_TAG_DED_COUNT__SHIFT                                                           0xa
#define TCC_EDC_CNT__LOW_RATE_TAG_SEC_COUNT__SHIFT                                                            0xc
#define TCC_EDC_CNT__LOW_RATE_TAG_DED_COUNT__SHIFT                                                            0xe
#define TCC_EDC_CNT__SRC_FIFO_SEC_COUNT__SHIFT                                                                0x10
#define TCC_EDC_CNT__SRC_FIFO_DED_COUNT__SHIFT                                                                0x12
#define TCC_EDC_CNT__LATENCY_FIFO_SEC_COUNT__SHIFT                                                            0x14
#define TCC_EDC_CNT__LATENCY_FIFO_DED_COUNT__SHIFT                                                            0x16
#define TCC_EDC_CNT__LATENCY_FIFO_NEXT_RAM_SEC_COUNT__SHIFT                                                   0x18
#define TCC_EDC_CNT__LATENCY_FIFO_NEXT_RAM_DED_COUNT__SHIFT                                                   0x1a
#define TCC_EDC_CNT__CACHE_DATA_SEC_COUNT_MASK                                                                0x00000003L
#define TCC_EDC_CNT__CACHE_DATA_DED_COUNT_MASK                                                                0x0000000CL
#define TCC_EDC_CNT__CACHE_DIRTY_SEC_COUNT_MASK                                                               0x00000030L
#define TCC_EDC_CNT__CACHE_DIRTY_DED_COUNT_MASK                                                               0x000000C0L
#define TCC_EDC_CNT__HIGH_RATE_TAG_SEC_COUNT_MASK                                                             0x00000300L
#define TCC_EDC_CNT__HIGH_RATE_TAG_DED_COUNT_MASK                                                             0x00000C00L
#define TCC_EDC_CNT__LOW_RATE_TAG_SEC_COUNT_MASK                                                              0x00003000L
#define TCC_EDC_CNT__LOW_RATE_TAG_DED_COUNT_MASK                                                              0x0000C000L
#define TCC_EDC_CNT__SRC_FIFO_SEC_COUNT_MASK                                                                  0x00030000L
#define TCC_EDC_CNT__SRC_FIFO_DED_COUNT_MASK                                                                  0x000C0000L
#define TCC_EDC_CNT__LATENCY_FIFO_SEC_COUNT_MASK                                                              0x00300000L
#define TCC_EDC_CNT__LATENCY_FIFO_DED_COUNT_MASK                                                              0x00C00000L
#define TCC_EDC_CNT__LATENCY_FIFO_NEXT_RAM_SEC_COUNT_MASK                                                     0x03000000L
#define TCC_EDC_CNT__LATENCY_FIFO_NEXT_RAM_DED_COUNT_MASK                                                     0x0C000000L
//TCC_EDC_CNT2
#define TCC_EDC_CNT2__CACHE_TAG_PROBE_FIFO_SEC_COUNT__SHIFT                                                   0x0
#define TCC_EDC_CNT2__CACHE_TAG_PROBE_FIFO_DED_COUNT__SHIFT                                                   0x2
#define TCC_EDC_CNT2__UC_ATOMIC_FIFO_SEC_COUNT__SHIFT                                                         0x4
#define TCC_EDC_CNT2__UC_ATOMIC_FIFO_DED_COUNT__SHIFT                                                         0x6
#define TCC_EDC_CNT2__WRITE_CACHE_READ_SEC_COUNT__SHIFT                                                       0x8
#define TCC_EDC_CNT2__WRITE_CACHE_READ_DED_COUNT__SHIFT                                                       0xa
#define TCC_EDC_CNT2__RETURN_CONTROL_SEC_COUNT__SHIFT                                                         0xc
#define TCC_EDC_CNT2__RETURN_CONTROL_DED_COUNT__SHIFT                                                         0xe
#define TCC_EDC_CNT2__IN_USE_TRANSFER_SEC_COUNT__SHIFT                                                        0x10
#define TCC_EDC_CNT2__IN_USE_TRANSFER_DED_COUNT__SHIFT                                                        0x12
#define TCC_EDC_CNT2__IN_USE_DEC_SEC_COUNT__SHIFT                                                             0x14
#define TCC_EDC_CNT2__IN_USE_DEC_DED_COUNT__SHIFT                                                             0x16
#define TCC_EDC_CNT2__WRITE_RETURN_SEC_COUNT__SHIFT                                                           0x18
#define TCC_EDC_CNT2__WRITE_RETURN_DED_COUNT__SHIFT                                                           0x1a
#define TCC_EDC_CNT2__RETURN_DATA_SEC_COUNT__SHIFT                                                            0x1c
#define TCC_EDC_CNT2__RETURN_DATA_DED_COUNT__SHIFT                                                            0x1e
#define TCC_EDC_CNT2__CACHE_TAG_PROBE_FIFO_SEC_COUNT_MASK                                                     0x00000003L
#define TCC_EDC_CNT2__CACHE_TAG_PROBE_FIFO_DED_COUNT_MASK                                                     0x0000000CL
#define TCC_EDC_CNT2__UC_ATOMIC_FIFO_SEC_COUNT_MASK                                                           0x00000030L
#define TCC_EDC_CNT2__UC_ATOMIC_FIFO_DED_COUNT_MASK                                                           0x000000C0L
#define TCC_EDC_CNT2__WRITE_CACHE_READ_SEC_COUNT_MASK                                                         0x00000300L
#define TCC_EDC_CNT2__WRITE_CACHE_READ_DED_COUNT_MASK                                                         0x00000C00L
#define TCC_EDC_CNT2__RETURN_CONTROL_SEC_COUNT_MASK                                                           0x00003000L
#define TCC_EDC_CNT2__RETURN_CONTROL_DED_COUNT_MASK                                                           0x0000C000L
#define TCC_EDC_CNT2__IN_USE_TRANSFER_SEC_COUNT_MASK                                                          0x00030000L
#define TCC_EDC_CNT2__IN_USE_TRANSFER_DED_COUNT_MASK                                                          0x000C0000L
#define TCC_EDC_CNT2__IN_USE_DEC_SEC_COUNT_MASK                                                               0x00300000L
#define TCC_EDC_CNT2__IN_USE_DEC_DED_COUNT_MASK                                                               0x00C00000L
#define TCC_EDC_CNT2__WRITE_RETURN_SEC_COUNT_MASK                                                             0x03000000L
#define TCC_EDC_CNT2__WRITE_RETURN_DED_COUNT_MASK                                                             0x0C000000L
#define TCC_EDC_CNT2__RETURN_DATA_SEC_COUNT_MASK                                                              0x30000000L
#define TCC_EDC_CNT2__RETURN_DATA_DED_COUNT_MASK                                                              0xC0000000L
//TCC_REDUNDANCY
//TCC_EXE_DISABLE
//TCC_DSM_CNTL
//TCC_DSM_CNTLA
//TCC_DSM_CNTL2
//TCC_DSM_CNTL2A
//TCC_DSM_CNTL2B
//TCC_WBINVL2
//TCC_SOFT_RESET
//TCC_DSM_CNTL3
//TCA_CTRL
//TCA_BURST_MASK
//TCA_BURST_CTRL
//TCA_DSM_CNTL
//TCA_DSM_CNTL2
//TCA_EDC_CNT
#define TCA_EDC_CNT__HOLE_FIFO_SEC_COUNT__SHIFT                                                               0x0
#define TCA_EDC_CNT__HOLE_FIFO_DED_COUNT__SHIFT                                                               0x2
#define TCA_EDC_CNT__REQ_FIFO_SEC_COUNT__SHIFT                                                                0x4
#define TCA_EDC_CNT__REQ_FIFO_DED_COUNT__SHIFT                                                                0x6
#define TCA_EDC_CNT__HOLE_FIFO_SEC_COUNT_MASK                                                                 0x00000003L
#define TCA_EDC_CNT__HOLE_FIFO_DED_COUNT_MASK                                                                 0x0000000CL
#define TCA_EDC_CNT__REQ_FIFO_SEC_COUNT_MASK                                                                  0x00000030L
#define TCA_EDC_CNT__REQ_FIFO_DED_COUNT_MASK                                                                  0x000000C0L
//TCX_CTRL
//TCX_DSM_CNTL
//TCX_DSM_CNTL2
//TCX_EDC_CNT
#define TCX_EDC_CNT__GROUP0_SEC_COUNT__SHIFT                                                                  0x0
#define TCX_EDC_CNT__GROUP0_DED_COUNT__SHIFT                                                                  0x2
#define TCX_EDC_CNT__GROUP1_SEC_COUNT__SHIFT                                                                  0x4
#define TCX_EDC_CNT__GROUP1_DED_COUNT__SHIFT                                                                  0x6
#define TCX_EDC_CNT__GROUP2_SEC_COUNT__SHIFT                                                                  0x8
#define TCX_EDC_CNT__GROUP2_DED_COUNT__SHIFT                                                                  0xa
#define TCX_EDC_CNT__GROUP3_SEC_COUNT__SHIFT                                                                  0xc
#define TCX_EDC_CNT__GROUP3_DED_COUNT__SHIFT                                                                  0xe
#define TCX_EDC_CNT__GROUP4_SEC_COUNT__SHIFT                                                                  0x10
#define TCX_EDC_CNT__GROUP4_DED_COUNT__SHIFT                                                                  0x12
#define TCX_EDC_CNT__GROUP5_SED_COUNT__SHIFT                                                                  0x14
#define TCX_EDC_CNT__GROUP6_SED_COUNT__SHIFT                                                                  0x16
#define TCX_EDC_CNT__GROUP7_SED_COUNT__SHIFT                                                                  0x18
#define TCX_EDC_CNT__GROUP8_SED_COUNT__SHIFT                                                                  0x1a
#define TCX_EDC_CNT__GROUP9_SED_COUNT__SHIFT                                                                  0x1c
#define TCX_EDC_CNT__GROUP10_SED_COUNT__SHIFT                                                                 0x1e
#define TCX_EDC_CNT__GROUP0_SEC_COUNT_MASK                                                                    0x00000003L
#define TCX_EDC_CNT__GROUP0_DED_COUNT_MASK                                                                    0x0000000CL
#define TCX_EDC_CNT__GROUP1_SEC_COUNT_MASK                                                                    0x00000030L
#define TCX_EDC_CNT__GROUP1_DED_COUNT_MASK                                                                    0x000000C0L
#define TCX_EDC_CNT__GROUP2_SEC_COUNT_MASK                                                                    0x00000300L
#define TCX_EDC_CNT__GROUP2_DED_COUNT_MASK                                                                    0x00000C00L
#define TCX_EDC_CNT__GROUP3_SEC_COUNT_MASK                                                                    0x00003000L
#define TCX_EDC_CNT__GROUP3_DED_COUNT_MASK                                                                    0x0000C000L
#define TCX_EDC_CNT__GROUP4_SEC_COUNT_MASK                                                                    0x00030000L
#define TCX_EDC_CNT__GROUP4_DED_COUNT_MASK                                                                    0x000C0000L
#define TCX_EDC_CNT__GROUP5_SED_COUNT_MASK                                                                    0x00300000L
#define TCX_EDC_CNT__GROUP6_SED_COUNT_MASK                                                                    0x00C00000L
#define TCX_EDC_CNT__GROUP7_SED_COUNT_MASK                                                                    0x03000000L
#define TCX_EDC_CNT__GROUP8_SED_COUNT_MASK                                                                    0x0C000000L
#define TCX_EDC_CNT__GROUP9_SED_COUNT_MASK                                                                    0x30000000L
#define TCX_EDC_CNT__GROUP10_SED_COUNT_MASK                                                                   0xC0000000L
//TCX_EDC_CNT2
#define TCX_EDC_CNT2__GROUP11_SED_COUNT__SHIFT                                                                0x0
#define TCX_EDC_CNT2__GROUP12_SED_COUNT__SHIFT                                                                0x2
#define TCX_EDC_CNT2__GROUP13_SED_COUNT__SHIFT                                                                0x4
#define TCX_EDC_CNT2__GROUP14_SED_COUNT__SHIFT                                                                0x6
#define TCX_EDC_CNT2__GROUP11_SED_COUNT_MASK                                                                  0x00000003L
#define TCX_EDC_CNT2__GROUP12_SED_COUNT_MASK                                                                  0x0000000CL
#define TCX_EDC_CNT2__GROUP13_SED_COUNT_MASK                                                                  0x00000030L
#define TCX_EDC_CNT2__GROUP14_SED_COUNT_MASK                                                                  0x000000C0L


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
//TCP_GATCL1_CNTL
//TCP_ATC_EDC_GATCL1_CNT
//TCP_GATCL1_DSM_CNTL
//TCP_DSM_CNTL
//TCP_UTCL1_CNTL1
//TCP_UTCL1_CNTL2
#define TCP_UTCL1_CNTL2__SPARE__SHIFT                                                                         0x0
#define TCP_UTCL1_CNTL2__SPARE_MASK                                                                           0x000000FFL
//TCP_UTCL1_STATUS
//TCP_DSM_CNTL2
//TCP_PERFCOUNTER_FILTER
//TCP_PERFCOUNTER_FILTER_EN


// addressBlock: gc_tpdec
//TD_STATUS
//TD_EDC_CNT
#define TD_EDC_CNT__SS_FIFO_LO_SEC_COUNT__SHIFT                                                               0x0
#define TD_EDC_CNT__SS_FIFO_LO_DED_COUNT__SHIFT                                                               0x2
#define TD_EDC_CNT__SS_FIFO_HI_SEC_COUNT__SHIFT                                                               0x4
#define TD_EDC_CNT__SS_FIFO_HI_DED_COUNT__SHIFT                                                               0x6
#define TD_EDC_CNT__CS_FIFO_SEC_COUNT__SHIFT                                                                  0x8
#define TD_EDC_CNT__CS_FIFO_DED_COUNT__SHIFT                                                                  0xa
#define TD_EDC_CNT__SS_FIFO_LO_SEC_COUNT_MASK                                                                 0x00000003L
#define TD_EDC_CNT__SS_FIFO_LO_DED_COUNT_MASK                                                                 0x0000000CL
#define TD_EDC_CNT__SS_FIFO_HI_SEC_COUNT_MASK                                                                 0x00000030L
#define TD_EDC_CNT__SS_FIFO_HI_DED_COUNT_MASK                                                                 0x000000C0L
#define TD_EDC_CNT__CS_FIFO_SEC_COUNT_MASK                                                                    0x00000300L
#define TD_EDC_CNT__CS_FIFO_DED_COUNT_MASK                                                                    0x00000C00L
//TD_DSM_CNTL
//TD_DSM_CNTL2
//TD_SCRATCH
//TA_CNTL
//TA_CNTL_AUX
//TA_FEATURE_CNTL
//TA_STATUS
//TA_SCRATCH
//TA_DSM_CNTL
//TA_DSM_CNTL2
//TA_EDC_CNT
#define TA_EDC_CNT__TA_FS_DFIFO_SEC_COUNT__SHIFT                                                              0x0
#define TA_EDC_CNT__TA_FS_DFIFO_DED_COUNT__SHIFT                                                              0x2
#define TA_EDC_CNT__TA_FS_AFIFO_LO_SEC_COUNT__SHIFT                                                           0x4
#define TA_EDC_CNT__TA_FS_AFIFO_LO_DED_COUNT__SHIFT                                                           0x6
#define TA_EDC_CNT__TA_FL_LFIFO_SEC_COUNT__SHIFT                                                              0x8
#define TA_EDC_CNT__TA_FL_LFIFO_DED_COUNT__SHIFT                                                              0xa
#define TA_EDC_CNT__TA_FX_LFIFO_SEC_COUNT__SHIFT                                                              0xc
#define TA_EDC_CNT__TA_FX_LFIFO_DED_COUNT__SHIFT                                                              0xe
#define TA_EDC_CNT__TA_FS_CFIFO_SEC_COUNT__SHIFT                                                              0x10
#define TA_EDC_CNT__TA_FS_CFIFO_DED_COUNT__SHIFT                                                              0x12
#define TA_EDC_CNT__TA_FS_AFIFO_HI_SEC_COUNT__SHIFT                                                           0x14
#define TA_EDC_CNT__TA_FS_AFIFO_HI_DED_COUNT__SHIFT                                                           0x16
#define TA_EDC_CNT__TA_FS_DFIFO_SEC_COUNT_MASK                                                                0x00000003L
#define TA_EDC_CNT__TA_FS_DFIFO_DED_COUNT_MASK                                                                0x0000000CL
#define TA_EDC_CNT__TA_FS_AFIFO_LO_SEC_COUNT_MASK                                                             0x00000030L
#define TA_EDC_CNT__TA_FS_AFIFO_LO_DED_COUNT_MASK                                                             0x000000C0L
#define TA_EDC_CNT__TA_FL_LFIFO_SEC_COUNT_MASK                                                                0x00000300L
#define TA_EDC_CNT__TA_FL_LFIFO_DED_COUNT_MASK                                                                0x00000C00L
#define TA_EDC_CNT__TA_FX_LFIFO_SEC_COUNT_MASK                                                                0x00003000L
#define TA_EDC_CNT__TA_FX_LFIFO_DED_COUNT_MASK                                                                0x0000C000L
#define TA_EDC_CNT__TA_FS_CFIFO_SEC_COUNT_MASK                                                                0x00030000L
#define TA_EDC_CNT__TA_FS_CFIFO_DED_COUNT_MASK                                                                0x000C0000L
#define TA_EDC_CNT__TA_FS_AFIFO_HI_SEC_COUNT_MASK                                                             0x00300000L
#define TA_EDC_CNT__TA_FS_AFIFO_HI_DED_COUNT_MASK                                                             0x00C00000L


// addressBlock: gc_utcl2_atcl2dec
//ATC_L2_CNTL
//ATC_L2_CNTL2
//ATC_L2_CACHE_DATA0
//ATC_L2_CACHE_DATA1
//ATC_L2_CACHE_DATA2
//ATC_L2_CACHE_DATA3
//ATC_L2_CNTL3
//ATC_L2_STATUS
//ATC_L2_STATUS2
//ATC_L2_MISC_CG
#define ATC_L2_MISC_CG__ENABLE_MASK                                                                           0x00040000L
#define ATC_L2_MISC_CG__MEM_LS_ENABLE_MASK                                                                    0x00080000L
//ATC_L2_MEM_POWER_LS
//ATC_L2_CGTT_CLK_CTRL
//ATC_L2_CACHE_4K_DSM_INDEX
//ATC_L2_CACHE_32K_DSM_INDEX
//ATC_L2_CACHE_2M_DSM_INDEX
//ATC_L2_CACHE_4K_DSM_CNTL
#define ATC_L2_CACHE_4K_DSM_CNTL__WRITE_COUNTERS__SHIFT                                                       0xc
#define ATC_L2_CACHE_4K_DSM_CNTL__SEC_COUNT__SHIFT                                                            0xd
#define ATC_L2_CACHE_4K_DSM_CNTL__DED_COUNT__SHIFT                                                            0xf
#define ATC_L2_CACHE_4K_DSM_CNTL__WRITE_COUNTERS_MASK                                                         0x00001000L
#define ATC_L2_CACHE_4K_DSM_CNTL__SEC_COUNT_MASK                                                              0x00006000L
#define ATC_L2_CACHE_4K_DSM_CNTL__DED_COUNT_MASK                                                              0x00018000L
//ATC_L2_CACHE_32K_DSM_CNTL
#define ATC_L2_CACHE_32K_DSM_CNTL__WRITE_COUNTERS__SHIFT                                                      0xc
#define ATC_L2_CACHE_32K_DSM_CNTL__SEC_COUNT__SHIFT                                                           0xd
#define ATC_L2_CACHE_32K_DSM_CNTL__DED_COUNT__SHIFT                                                           0xf
#define ATC_L2_CACHE_32K_DSM_CNTL__WRITE_COUNTERS_MASK                                                        0x00001000L
#define ATC_L2_CACHE_32K_DSM_CNTL__SEC_COUNT_MASK                                                             0x00006000L
#define ATC_L2_CACHE_32K_DSM_CNTL__DED_COUNT_MASK                                                             0x00018000L
//ATC_L2_CACHE_2M_DSM_CNTL
#define ATC_L2_CACHE_2M_DSM_CNTL__WRITE_COUNTERS__SHIFT                                                       0xc
#define ATC_L2_CACHE_2M_DSM_CNTL__SEC_COUNT__SHIFT                                                            0xd
#define ATC_L2_CACHE_2M_DSM_CNTL__DED_COUNT__SHIFT                                                            0xf
#define ATC_L2_CACHE_2M_DSM_CNTL__WRITE_COUNTERS_MASK                                                         0x00001000L
#define ATC_L2_CACHE_2M_DSM_CNTL__SEC_COUNT_MASK                                                              0x00006000L
#define ATC_L2_CACHE_2M_DSM_CNTL__DED_COUNT_MASK                                                              0x00018000L
//ATC_L2_CNTL4
//ATC_L2_MM_GROUP_RT_CLASSES


// addressBlock: gc_utcl2_atcl2pfcntldec
//ATC_L2_PERFCOUNTER0_CFG
//ATC_L2_PERFCOUNTER1_CFG
//ATC_L2_PERFCOUNTER_RSLT_CNTL


// addressBlock: gc_utcl2_atcl2pfcntrdec
//ATC_L2_PERFCOUNTER_LO
//ATC_L2_PERFCOUNTER_HI


// addressBlock: gc_utcl2_l2tlbdec
//L2TLB_TLB0_STATUS
//UTC_GPUVA_VMID_TRANSLATION_ASSIST_REQUEST_LO
//UTC_GPUVA_VMID_TRANSLATION_ASSIST_REQUEST_HI
//UTC_GPUVA_VMID_TRANSLATION_ASSIST_RESPONSE_LO
//UTC_GPUVA_VMID_TRANSLATION_ASSIST_RESPONSE_HI


// addressBlock: gc_utcl2_l2tlbpldec
//L2TLB_PERFCOUNTER0_CFG
//L2TLB_PERFCOUNTER1_CFG
//L2TLB_PERFCOUNTER2_CFG
//L2TLB_PERFCOUNTER3_CFG
//L2TLB_PERFCOUNTER_RSLT_CNTL


// addressBlock: gc_utcl2_l2tlbprdec
//L2TLB_PERFCOUNTER_LO
//L2TLB_PERFCOUNTER_HI


// addressBlock: gc_utcl2_vml2pfdec
//VM_L2_CNTL
#define VM_L2_CNTL__ENABLE_L2_CACHE__SHIFT                                                                    0x0
#define VM_L2_CNTL__ENABLE_L2_FRAGMENT_PROCESSING__SHIFT                                                      0x1
#define VM_L2_CNTL__L2_PDE0_CACHE_TAG_GENERATION_MODE__SHIFT                                                  0x8
#define VM_L2_CNTL__ENABLE_L2_PTE_CACHE_LRU_UPDATE_BY_WRITE__SHIFT                                            0x9
#define VM_L2_CNTL__ENABLE_L2_PDE0_CACHE_LRU_UPDATE_BY_WRITE__SHIFT                                           0xa
#define VM_L2_CNTL__ENABLE_DEFAULT_PAGE_OUT_TO_SYSTEM_MEMORY__SHIFT                                           0xb
#define VM_L2_CNTL__EFFECTIVE_L2_QUEUE_SIZE__SHIFT                                                            0xf
#define VM_L2_CNTL__PDE_FAULT_CLASSIFICATION__SHIFT                                                           0x12
#define VM_L2_CNTL__CONTEXT1_IDENTITY_ACCESS_MODE__SHIFT                                                      0x13
#define VM_L2_CNTL__IDENTITY_MODE_FRAGMENT_SIZE__SHIFT                                                        0x15
#define VM_L2_CNTL__ENABLE_L2_CACHE_MASK                                                                      0x00000001L
#define VM_L2_CNTL__ENABLE_L2_FRAGMENT_PROCESSING_MASK                                                        0x00000002L
#define VM_L2_CNTL__L2_PDE0_CACHE_TAG_GENERATION_MODE_MASK                                                    0x00000100L
#define VM_L2_CNTL__ENABLE_L2_PTE_CACHE_LRU_UPDATE_BY_WRITE_MASK                                              0x00000200L
#define VM_L2_CNTL__ENABLE_L2_PDE0_CACHE_LRU_UPDATE_BY_WRITE_MASK                                             0x00000400L
#define VM_L2_CNTL__ENABLE_DEFAULT_PAGE_OUT_TO_SYSTEM_MEMORY_MASK                                             0x00000800L
#define VM_L2_CNTL__EFFECTIVE_L2_QUEUE_SIZE_MASK                                                              0x00038000L
#define VM_L2_CNTL__PDE_FAULT_CLASSIFICATION_MASK                                                             0x00040000L
#define VM_L2_CNTL__CONTEXT1_IDENTITY_ACCESS_MODE_MASK                                                        0x00180000L
#define VM_L2_CNTL__IDENTITY_MODE_FRAGMENT_SIZE_MASK                                                          0x03E00000L
//VM_L2_CNTL2
#define VM_L2_CNTL2__INVALIDATE_ALL_L1_TLBS__SHIFT                                                            0x0
#define VM_L2_CNTL2__INVALIDATE_L2_CACHE__SHIFT                                                               0x1
#define VM_L2_CNTL2__INVALIDATE_ALL_L1_TLBS_MASK                                                              0x00000001L
#define VM_L2_CNTL2__INVALIDATE_L2_CACHE_MASK                                                                 0x00000002L
//VM_L2_CNTL3
#define VM_L2_CNTL3__BANK_SELECT__SHIFT                                                                       0x0
#define VM_L2_CNTL3__L2_CACHE_BIGK_FRAGMENT_SIZE__SHIFT                                                       0xf
#define VM_L2_CNTL3__L2_CACHE_BIGK_ASSOCIATIVITY__SHIFT                                                       0x14
#define VM_L2_CNTL3__BANK_SELECT_MASK                                                                         0x0000003FL
#define VM_L2_CNTL3__L2_CACHE_BIGK_FRAGMENT_SIZE_MASK                                                         0x000F8000L
#define VM_L2_CNTL3__L2_CACHE_BIGK_ASSOCIATIVITY_MASK                                                         0x00100000L
//VM_L2_STATUS
//VM_DUMMY_PAGE_FAULT_CNTL
//VM_DUMMY_PAGE_FAULT_ADDR_LO32
//VM_DUMMY_PAGE_FAULT_ADDR_HI32
//VM_L2_PROTECTION_FAULT_CNTL
#define VM_L2_PROTECTION_FAULT_CNTL__RANGE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                             0x2
#define VM_L2_PROTECTION_FAULT_CNTL__PDE0_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                              0x3
#define VM_L2_PROTECTION_FAULT_CNTL__PDE1_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                              0x4
#define VM_L2_PROTECTION_FAULT_CNTL__PDE2_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                              0x5
#define VM_L2_PROTECTION_FAULT_CNTL__TRANSLATE_FURTHER_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                 0x6
#define VM_L2_PROTECTION_FAULT_CNTL__NACK_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                              0x7
#define VM_L2_PROTECTION_FAULT_CNTL__DUMMY_PAGE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                        0x8
#define VM_L2_PROTECTION_FAULT_CNTL__VALID_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                             0x9
#define VM_L2_PROTECTION_FAULT_CNTL__READ_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                              0xa
#define VM_L2_PROTECTION_FAULT_CNTL__WRITE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                             0xb
#define VM_L2_PROTECTION_FAULT_CNTL__EXECUTE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                           0xc
#define VM_L2_PROTECTION_FAULT_CNTL__CRASH_ON_NO_RETRY_FAULT__SHIFT                                           0x1e
#define VM_L2_PROTECTION_FAULT_CNTL__CRASH_ON_RETRY_FAULT__SHIFT                                              0x1f
#define VM_L2_PROTECTION_FAULT_CNTL__RANGE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                               0x00000004L
#define VM_L2_PROTECTION_FAULT_CNTL__PDE0_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                0x00000008L
#define VM_L2_PROTECTION_FAULT_CNTL__PDE1_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                0x00000010L
#define VM_L2_PROTECTION_FAULT_CNTL__PDE2_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                0x00000020L
#define VM_L2_PROTECTION_FAULT_CNTL__TRANSLATE_FURTHER_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                   0x00000040L
#define VM_L2_PROTECTION_FAULT_CNTL__NACK_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                0x00000080L
#define VM_L2_PROTECTION_FAULT_CNTL__DUMMY_PAGE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                          0x00000100L
#define VM_L2_PROTECTION_FAULT_CNTL__VALID_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                               0x00000200L
#define VM_L2_PROTECTION_FAULT_CNTL__READ_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                0x00000400L
#define VM_L2_PROTECTION_FAULT_CNTL__WRITE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                               0x00000800L
#define VM_L2_PROTECTION_FAULT_CNTL__EXECUTE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                             0x00001000L
#define VM_L2_PROTECTION_FAULT_CNTL__CRASH_ON_NO_RETRY_FAULT_MASK                                             0x40000000L
#define VM_L2_PROTECTION_FAULT_CNTL__CRASH_ON_RETRY_FAULT_MASK                                                0x80000000L
//VM_L2_PROTECTION_FAULT_CNTL2
#define VM_L2_PROTECTION_FAULT_CNTL2__ACTIVE_PAGE_MIGRATION_PTE_READ_RETRY__SHIFT                             0x12
#define VM_L2_PROTECTION_FAULT_CNTL2__ACTIVE_PAGE_MIGRATION_PTE_READ_RETRY_MASK                               0x00040000L
//VM_L2_PROTECTION_FAULT_MM_CNTL3
//VM_L2_PROTECTION_FAULT_MM_CNTL4
//VM_L2_PROTECTION_FAULT_STATUS
#define VM_L2_PROTECTION_FAULT_STATUS__MORE_FAULTS__SHIFT                                                     0x0
#define VM_L2_PROTECTION_FAULT_STATUS__WALKER_ERROR__SHIFT                                                    0x1
#define VM_L2_PROTECTION_FAULT_STATUS__PERMISSION_FAULTS__SHIFT                                               0x4
#define VM_L2_PROTECTION_FAULT_STATUS__MAPPING_ERROR__SHIFT                                                   0x8
#define VM_L2_PROTECTION_FAULT_STATUS__CID__SHIFT                                                             0x9
#define VM_L2_PROTECTION_FAULT_STATUS__RW__SHIFT                                                              0x12
#define VM_L2_PROTECTION_FAULT_STATUS__FED__SHIFT                                                             0x1e
#define VM_L2_PROTECTION_FAULT_STATUS__MORE_FAULTS_MASK                                                       0x00000001L
#define VM_L2_PROTECTION_FAULT_STATUS__WALKER_ERROR_MASK                                                      0x0000000EL
#define VM_L2_PROTECTION_FAULT_STATUS__PERMISSION_FAULTS_MASK                                                 0x000000F0L
#define VM_L2_PROTECTION_FAULT_STATUS__MAPPING_ERROR_MASK                                                     0x00000100L
#define VM_L2_PROTECTION_FAULT_STATUS__CID_MASK                                                               0x0003FE00L
#define VM_L2_PROTECTION_FAULT_STATUS__RW_MASK                                                                0x00040000L
#define VM_L2_PROTECTION_FAULT_STATUS__FED_MASK                                                               0x40000000L
//VM_L2_PROTECTION_FAULT_ADDR_LO32
//VM_L2_PROTECTION_FAULT_ADDR_HI32
//VM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32
#define VM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32__PHYSICAL_PAGE_ADDR_LO32__SHIFT                              0x0
#define VM_L2_PROTECTION_FAULT_DEFAULT_ADDR_LO32__PHYSICAL_PAGE_ADDR_LO32_MASK                                0xFFFFFFFFL
//VM_L2_PROTECTION_FAULT_DEFAULT_ADDR_HI32
#define VM_L2_PROTECTION_FAULT_DEFAULT_ADDR_HI32__PHYSICAL_PAGE_ADDR_HI4__SHIFT                               0x0
#define VM_L2_PROTECTION_FAULT_DEFAULT_ADDR_HI32__PHYSICAL_PAGE_ADDR_HI4_MASK                                 0x0000000FL
//VM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_LO32
//VM_L2_CONTEXT1_IDENTITY_APERTURE_LOW_ADDR_HI32
//VM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_LO32
//VM_L2_CONTEXT1_IDENTITY_APERTURE_HIGH_ADDR_HI32
//VM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_LO32
//VM_L2_CONTEXT_IDENTITY_PHYSICAL_OFFSET_HI32
//VM_L2_CNTL4
#define VM_L2_CNTL4__VMC_TAP_PDE_REQUEST_PHYSICAL__SHIFT                                                      0x6
#define VM_L2_CNTL4__VMC_TAP_PTE_REQUEST_PHYSICAL__SHIFT                                                      0x7
#define VM_L2_CNTL4__VMC_TAP_PDE_REQUEST_PHYSICAL_MASK                                                        0x00000040L
#define VM_L2_CNTL4__VMC_TAP_PTE_REQUEST_PHYSICAL_MASK                                                        0x00000080L
//VM_L2_MM_GROUP_RT_CLASSES
//VM_L2_BANK_SELECT_RESERVED_CID
//VM_L2_BANK_SELECT_RESERVED_CID2
//VM_L2_CACHE_PARITY_CNTL
//VM_L2_CGTT_CLK_CTRL
//VM_L2_CGTT_BUSY_CTRL
//VML2_MEM_ECC_INDEX
//VML2_WALKER_MEM_ECC_INDEX
//UTCL2_MEM_ECC_INDEX
//VML2_MEM_ECC_CNTL
#define VML2_MEM_ECC_CNTL__SEC_COUNT__SHIFT                                                                   0xc
#define VML2_MEM_ECC_CNTL__DED_COUNT__SHIFT                                                                   0xe
#define VML2_MEM_ECC_CNTL__WRITE_COUNTERS__SHIFT                                                              0x10
#define VML2_MEM_ECC_CNTL__SEC_COUNT_MASK                                                                     0x00003000L
#define VML2_MEM_ECC_CNTL__DED_COUNT_MASK                                                                     0x0000C000L
#define VML2_MEM_ECC_CNTL__WRITE_COUNTERS_MASK                                                                0x00010000L
//VML2_WALKER_MEM_ECC_CNTL
#define VML2_WALKER_MEM_ECC_CNTL__SEC_COUNT__SHIFT                                                            0xc
#define VML2_WALKER_MEM_ECC_CNTL__DED_COUNT__SHIFT                                                            0xe
#define VML2_WALKER_MEM_ECC_CNTL__WRITE_COUNTERS__SHIFT                                                       0x10
#define VML2_WALKER_MEM_ECC_CNTL__SEC_COUNT_MASK                                                              0x00003000L
#define VML2_WALKER_MEM_ECC_CNTL__DED_COUNT_MASK                                                              0x0000C000L
#define VML2_WALKER_MEM_ECC_CNTL__WRITE_COUNTERS_MASK                                                         0x00010000L
//UTCL2_MEM_ECC_CNTL
#define UTCL2_MEM_ECC_CNTL__SEC_COUNT__SHIFT                                                                  0xc
#define UTCL2_MEM_ECC_CNTL__DED_COUNT__SHIFT                                                                  0xe
#define UTCL2_MEM_ECC_CNTL__WRITE_COUNTERS__SHIFT                                                             0x10
#define UTCL2_MEM_ECC_CNTL__SEC_COUNT_MASK                                                                    0x00003000L
#define UTCL2_MEM_ECC_CNTL__DED_COUNT_MASK                                                                    0x0000C000L
#define UTCL2_MEM_ECC_CNTL__WRITE_COUNTERS_MASK                                                               0x00010000L
//VML2_MEM_ECC_STATUS
//VML2_WALKER_MEM_ECC_STATUS
//UTCL2_MEM_ECC_STATUS
//UTCL2_EDC_MODE
//UTCL2_EDC_CONFIG


// addressBlock: gc_utcl2_vml2pldec
//MC_VM_L2_PERFCOUNTER0_CFG
//MC_VM_L2_PERFCOUNTER1_CFG
//MC_VM_L2_PERFCOUNTER2_CFG
//MC_VM_L2_PERFCOUNTER3_CFG
//MC_VM_L2_PERFCOUNTER4_CFG
//MC_VM_L2_PERFCOUNTER5_CFG
//MC_VM_L2_PERFCOUNTER6_CFG
//MC_VM_L2_PERFCOUNTER7_CFG
//MC_VM_L2_PERFCOUNTER_RSLT_CNTL


// addressBlock: gc_utcl2_vml2prdec
//MC_VM_L2_PERFCOUNTER_LO
//MC_VM_L2_PERFCOUNTER_HI


// addressBlock: gc_utcl2_vml2vcdec
//VM_CONTEXT0_CNTL
#define VM_CONTEXT0_CNTL__ENABLE_CONTEXT__SHIFT                                                               0x0
#define VM_CONTEXT0_CNTL__PAGE_TABLE_DEPTH__SHIFT                                                             0x1
#define VM_CONTEXT0_CNTL__PAGE_TABLE_BLOCK_SIZE__SHIFT                                                        0x3
#define VM_CONTEXT0_CNTL__RETRY_PERMISSION_OR_INVALID_PAGE_FAULT__SHIFT                                       0x7
#define VM_CONTEXT0_CNTL__RANGE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                        0xa
#define VM_CONTEXT0_CNTL__ENABLE_CONTEXT_MASK                                                                 0x00000001L
#define VM_CONTEXT0_CNTL__PAGE_TABLE_DEPTH_MASK                                                               0x00000006L
#define VM_CONTEXT0_CNTL__PAGE_TABLE_BLOCK_SIZE_MASK                                                          0x00000078L
#define VM_CONTEXT0_CNTL__RETRY_PERMISSION_OR_INVALID_PAGE_FAULT_MASK                                         0x00000080L
#define VM_CONTEXT0_CNTL__RANGE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                          0x00000400L
//VM_CONTEXT1_CNTL
#define VM_CONTEXT1_CNTL__ENABLE_CONTEXT__SHIFT                                                               0x0
#define VM_CONTEXT1_CNTL__PAGE_TABLE_DEPTH__SHIFT                                                             0x1
#define VM_CONTEXT1_CNTL__PAGE_TABLE_BLOCK_SIZE__SHIFT                                                        0x3
#define VM_CONTEXT1_CNTL__RETRY_PERMISSION_OR_INVALID_PAGE_FAULT__SHIFT                                       0x7
#define VM_CONTEXT1_CNTL__RANGE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                        0xa
#define VM_CONTEXT1_CNTL__DUMMY_PAGE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                   0xc
#define VM_CONTEXT1_CNTL__PDE0_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                         0xe
#define VM_CONTEXT1_CNTL__VALID_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                        0x10
#define VM_CONTEXT1_CNTL__READ_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                         0x12
#define VM_CONTEXT1_CNTL__WRITE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                        0x14
#define VM_CONTEXT1_CNTL__EXECUTE_PROTECTION_FAULT_ENABLE_DEFAULT__SHIFT                                      0x16
#define VM_CONTEXT1_CNTL__ENABLE_CONTEXT_MASK                                                                 0x00000001L
#define VM_CONTEXT1_CNTL__PAGE_TABLE_DEPTH_MASK                                                               0x00000006L
#define VM_CONTEXT1_CNTL__PAGE_TABLE_BLOCK_SIZE_MASK                                                          0x00000078L
#define VM_CONTEXT1_CNTL__RETRY_PERMISSION_OR_INVALID_PAGE_FAULT_MASK                                         0x00000080L
#define VM_CONTEXT1_CNTL__RANGE_PROTECTION_FAULT_ENABLE_INTERRUPT_MASK                                        0x00000200L
#define VM_CONTEXT1_CNTL__RANGE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                          0x00000400L
#define VM_CONTEXT1_CNTL__DUMMY_PAGE_PROTECTION_FAULT_ENABLE_INTERRUPT_MASK                                   0x00000800L
#define VM_CONTEXT1_CNTL__DUMMY_PAGE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                     0x00001000L
#define VM_CONTEXT1_CNTL__PDE0_PROTECTION_FAULT_ENABLE_INTERRUPT_MASK                                         0x00002000L
#define VM_CONTEXT1_CNTL__PDE0_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                           0x00004000L
#define VM_CONTEXT1_CNTL__VALID_PROTECTION_FAULT_ENABLE_INTERRUPT_MASK                                        0x00008000L
#define VM_CONTEXT1_CNTL__VALID_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                          0x00010000L
#define VM_CONTEXT1_CNTL__READ_PROTECTION_FAULT_ENABLE_INTERRUPT_MASK                                         0x00020000L
#define VM_CONTEXT1_CNTL__READ_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                           0x00040000L
#define VM_CONTEXT1_CNTL__WRITE_PROTECTION_FAULT_ENABLE_INTERRUPT_MASK                                        0x00080000L
#define VM_CONTEXT1_CNTL__WRITE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                          0x00100000L
#define VM_CONTEXT1_CNTL__EXECUTE_PROTECTION_FAULT_ENABLE_INTERRUPT_MASK                                      0x00200000L
#define VM_CONTEXT1_CNTL__EXECUTE_PROTECTION_FAULT_ENABLE_DEFAULT_MASK                                        0x00400000L
//VM_CONTEXT2_CNTL
//VM_CONTEXT3_CNTL
//VM_CONTEXT4_CNTL
//VM_CONTEXT5_CNTL
//VM_CONTEXT6_CNTL
//VM_CONTEXT7_CNTL
//VM_CONTEXT8_CNTL
//VM_CONTEXT9_CNTL
//VM_CONTEXT10_CNTL
//VM_CONTEXT11_CNTL
//VM_CONTEXT12_CNTL
//VM_CONTEXT13_CNTL
//VM_CONTEXT14_CNTL
//VM_CONTEXT15_CNTL
//VM_CONTEXTS_DISABLE
//VM_INVALIDATE_ENG0_SEM
//VM_INVALIDATE_ENG1_SEM
//VM_INVALIDATE_ENG2_SEM
//VM_INVALIDATE_ENG3_SEM
//VM_INVALIDATE_ENG4_SEM
//VM_INVALIDATE_ENG5_SEM
//VM_INVALIDATE_ENG6_SEM
//VM_INVALIDATE_ENG7_SEM
//VM_INVALIDATE_ENG8_SEM
//VM_INVALIDATE_ENG9_SEM
//VM_INVALIDATE_ENG10_SEM
//VM_INVALIDATE_ENG11_SEM
//VM_INVALIDATE_ENG12_SEM
//VM_INVALIDATE_ENG13_SEM
//VM_INVALIDATE_ENG14_SEM
//VM_INVALIDATE_ENG15_SEM
//VM_INVALIDATE_ENG16_SEM
//VM_INVALIDATE_ENG17_SEM
//VM_INVALIDATE_ENG0_REQ
#define VM_INVALIDATE_ENG0_REQ__PER_VMID_INVALIDATE_REQ__SHIFT                                                0x0
#define VM_INVALIDATE_ENG0_REQ__FLUSH_TYPE__SHIFT                                                             0x10
#define VM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PTES__SHIFT                                                     0x12
#define VM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PDE0__SHIFT                                                     0x13
#define VM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PDE1__SHIFT                                                     0x14
#define VM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PDE2__SHIFT                                                     0x15
#define VM_INVALIDATE_ENG0_REQ__INVALIDATE_L1_PTES__SHIFT                                                     0x16
#define VM_INVALIDATE_ENG0_REQ__CLEAR_PROTECTION_FAULT_STATUS_ADDR__SHIFT                                     0x17
#define VM_INVALIDATE_ENG0_REQ__PER_VMID_INVALIDATE_REQ_MASK                                                  0x0000FFFFL
#define VM_INVALIDATE_ENG0_REQ__FLUSH_TYPE_MASK                                                               0x00030000L
#define VM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PTES_MASK                                                       0x00040000L
#define VM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PDE0_MASK                                                       0x00080000L
#define VM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PDE1_MASK                                                       0x00100000L
#define VM_INVALIDATE_ENG0_REQ__INVALIDATE_L2_PDE2_MASK                                                       0x00200000L
#define VM_INVALIDATE_ENG0_REQ__INVALIDATE_L1_PTES_MASK                                                       0x00400000L
#define VM_INVALIDATE_ENG0_REQ__CLEAR_PROTECTION_FAULT_STATUS_ADDR_MASK                                       0x00800000L
//VM_INVALIDATE_ENG1_REQ
//VM_INVALIDATE_ENG2_REQ
//VM_INVALIDATE_ENG3_REQ
//VM_INVALIDATE_ENG4_REQ
//VM_INVALIDATE_ENG5_REQ
//VM_INVALIDATE_ENG6_REQ
//VM_INVALIDATE_ENG7_REQ
//VM_INVALIDATE_ENG8_REQ
//VM_INVALIDATE_ENG9_REQ
//VM_INVALIDATE_ENG10_REQ
//VM_INVALIDATE_ENG11_REQ
//VM_INVALIDATE_ENG12_REQ
//VM_INVALIDATE_ENG13_REQ
//VM_INVALIDATE_ENG14_REQ
//VM_INVALIDATE_ENG15_REQ
//VM_INVALIDATE_ENG16_REQ
//VM_INVALIDATE_ENG17_REQ
//VM_INVALIDATE_ENG0_ACK
//VM_INVALIDATE_ENG1_ACK
//VM_INVALIDATE_ENG2_ACK
//VM_INVALIDATE_ENG3_ACK
//VM_INVALIDATE_ENG4_ACK
//VM_INVALIDATE_ENG5_ACK
//VM_INVALIDATE_ENG6_ACK
//VM_INVALIDATE_ENG7_ACK
//VM_INVALIDATE_ENG8_ACK
//VM_INVALIDATE_ENG9_ACK
//VM_INVALIDATE_ENG10_ACK
//VM_INVALIDATE_ENG11_ACK
//VM_INVALIDATE_ENG12_ACK
//VM_INVALIDATE_ENG13_ACK
//VM_INVALIDATE_ENG14_ACK
//VM_INVALIDATE_ENG15_ACK
//VM_INVALIDATE_ENG16_ACK
//VM_INVALIDATE_ENG17_ACK
//VM_INVALIDATE_ENG0_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG0_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG1_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG1_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG2_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG2_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG3_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG3_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG4_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG4_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG5_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG5_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG6_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG6_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG7_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG7_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG8_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG8_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG9_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG9_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG10_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG10_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG11_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG11_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG12_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG12_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG13_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG13_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG14_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG14_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG15_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG15_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG16_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG16_ADDR_RANGE_HI32
//VM_INVALIDATE_ENG17_ADDR_RANGE_LO32
//VM_INVALIDATE_ENG17_ADDR_RANGE_HI32
//VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32
#define VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32__PAGE_DIRECTORY_ENTRY_LO32__SHIFT                               0x0
#define VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32__PAGE_DIRECTORY_ENTRY_LO32_MASK                                 0xFFFFFFFFL
//VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32
#define VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32__PAGE_DIRECTORY_ENTRY_HI32__SHIFT                               0x0
#define VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32__PAGE_DIRECTORY_ENTRY_HI32_MASK                                 0xFFFFFFFFL
//VM_CONTEXT1_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT1_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT2_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT2_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT3_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT3_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT4_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT4_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT5_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT5_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT6_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT6_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT7_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT7_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT8_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT8_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT9_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT9_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT10_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT10_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT11_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT11_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT12_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT12_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT13_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT13_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT14_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT14_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT15_PAGE_TABLE_BASE_ADDR_LO32
//VM_CONTEXT15_PAGE_TABLE_BASE_ADDR_HI32
//VM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32
#define VM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32__LOGICAL_PAGE_NUMBER_LO32__SHIFT                               0x0
#define VM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32__LOGICAL_PAGE_NUMBER_LO32_MASK                                 0xFFFFFFFFL
//VM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32
#define VM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32__LOGICAL_PAGE_NUMBER_HI4__SHIFT                                0x0
#define VM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32__LOGICAL_PAGE_NUMBER_HI4_MASK                                  0x0000000FL
//VM_CONTEXT1_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT1_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT2_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT2_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT3_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT3_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT4_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT4_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT5_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT5_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT6_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT6_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT7_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT7_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT8_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT8_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT9_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT9_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT10_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT10_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT11_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT11_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT12_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT12_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT13_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT13_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT14_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT14_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT15_PAGE_TABLE_START_ADDR_LO32
//VM_CONTEXT15_PAGE_TABLE_START_ADDR_HI32
//VM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT1_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT1_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT2_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT2_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT3_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT3_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT4_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT4_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT5_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT5_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT6_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT6_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT7_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT7_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT8_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT8_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT9_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT9_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT10_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT10_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT11_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT11_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT12_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT12_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT13_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT13_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT14_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT14_PAGE_TABLE_END_ADDR_HI32
//VM_CONTEXT15_PAGE_TABLE_END_ADDR_LO32
//VM_CONTEXT15_PAGE_TABLE_END_ADDR_HI32


// addressBlock: gc_utcl2_vmsharedhvdec
//MC_VM_FB_SIZE_OFFSET_VF0
//MC_VM_FB_SIZE_OFFSET_VF1
//MC_VM_FB_SIZE_OFFSET_VF2
//MC_VM_FB_SIZE_OFFSET_VF3
//MC_VM_FB_SIZE_OFFSET_VF4
//MC_VM_FB_SIZE_OFFSET_VF5
//MC_VM_FB_SIZE_OFFSET_VF6
//MC_VM_FB_SIZE_OFFSET_VF7
//MC_VM_FB_SIZE_OFFSET_VF8
//MC_VM_FB_SIZE_OFFSET_VF9
//MC_VM_FB_SIZE_OFFSET_VF10
//MC_VM_FB_SIZE_OFFSET_VF11
//MC_VM_FB_SIZE_OFFSET_VF12
//MC_VM_FB_SIZE_OFFSET_VF13
//MC_VM_FB_SIZE_OFFSET_VF14
//MC_VM_FB_SIZE_OFFSET_VF15
//MC_VM_MARC_BASE_LO_0
//MC_VM_MARC_BASE_LO_1
//MC_VM_MARC_BASE_LO_2
//MC_VM_MARC_BASE_LO_3
//MC_VM_MARC_BASE_HI_0
//MC_VM_MARC_BASE_HI_1
//MC_VM_MARC_BASE_HI_2
//MC_VM_MARC_BASE_HI_3
//MC_VM_MARC_RELOC_LO_0
//MC_VM_MARC_RELOC_LO_1
//MC_VM_MARC_RELOC_LO_2
//MC_VM_MARC_RELOC_LO_3
//MC_VM_MARC_RELOC_HI_0
//MC_VM_MARC_RELOC_HI_1
//MC_VM_MARC_RELOC_HI_2
//MC_VM_MARC_RELOC_HI_3
//MC_VM_MARC_LEN_LO_0
//MC_VM_MARC_LEN_LO_1
//MC_VM_MARC_LEN_LO_2
//MC_VM_MARC_LEN_LO_3
//MC_VM_MARC_LEN_HI_0
//MC_VM_MARC_LEN_HI_1
//MC_VM_MARC_LEN_HI_2
//MC_VM_MARC_LEN_HI_3
//VM_PCIE_ATS_CNTL
//VM_PCIE_ATS_CNTL_VF_0
//VM_PCIE_ATS_CNTL_VF_1
//VM_PCIE_ATS_CNTL_VF_2
//VM_PCIE_ATS_CNTL_VF_3
//VM_PCIE_ATS_CNTL_VF_4
//VM_PCIE_ATS_CNTL_VF_5
//VM_PCIE_ATS_CNTL_VF_6
//VM_PCIE_ATS_CNTL_VF_7
//VM_PCIE_ATS_CNTL_VF_8
//VM_PCIE_ATS_CNTL_VF_9
//VM_PCIE_ATS_CNTL_VF_10
//VM_PCIE_ATS_CNTL_VF_11
//VM_PCIE_ATS_CNTL_VF_12
//VM_PCIE_ATS_CNTL_VF_13
//VM_PCIE_ATS_CNTL_VF_14
//VM_PCIE_ATS_CNTL_VF_15
//MC_SHARED_ACTIVE_FCN_ID
//MC_VM_XGMI_GPUIOV_ENABLE


// addressBlock: gc_utcl2_vmsharedpfdec
//MC_VM_FB_OFFSET
//MC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_LSB
#define MC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_LSB__PHYSICAL_PAGE_NUMBER_LSB__SHIFT                               0x0
#define MC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_LSB__PHYSICAL_PAGE_NUMBER_LSB_MASK                                 0xFFFFFFFFL
//MC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_MSB
#define MC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_MSB__PHYSICAL_PAGE_NUMBER_MSB__SHIFT                               0x0
#define MC_VM_SYSTEM_APERTURE_DEFAULT_ADDR_MSB__PHYSICAL_PAGE_NUMBER_MSB_MASK                                 0x0000000FL
//MC_VM_STEERING
//MC_SHARED_VIRT_RESET_REQ
//MC_MEM_POWER_LS
//MC_VM_CACHEABLE_DRAM_ADDRESS_START
//MC_VM_CACHEABLE_DRAM_ADDRESS_END
//MC_VM_APT_CNTL
//MC_VM_LOCAL_HBM_ADDRESS_START
//MC_VM_LOCAL_HBM_ADDRESS_END
//MC_VM_LOCAL_HBM_ADDRESS_LOCK_CNTL
//UTCL2_CGTT_CLK_CTRL
//MC_VM_XGMI_LFB_CNTL
#define MC_VM_XGMI_LFB_CNTL__PF_LFB_REGION__SHIFT                                                             0x0
#define MC_VM_XGMI_LFB_CNTL__PF_MAX_REGION__SHIFT                                                             0x4
#define MC_VM_XGMI_LFB_CNTL__PF_LFB_REGION_MASK                                                               0x0000000FL
#define MC_VM_XGMI_LFB_CNTL__PF_MAX_REGION_MASK                                                               0x000000F0L
//MC_VM_XGMI_LFB_SIZE
#define MC_VM_XGMI_LFB_SIZE__PF_LFB_SIZE__SHIFT                                                               0x0
#define MC_VM_XGMI_LFB_SIZE__PF_LFB_SIZE_MASK                                                                 0x0001FFFFL
//MC_VM_CACHEABLE_DRAM_CNTL
//MC_VM_HOST_MAPPING


// addressBlock: gc_utcl2_vmsharedvcdec
//MC_VM_FB_LOCATION_BASE
#define MC_VM_FB_LOCATION_BASE__FB_BASE_MASK                                                                  0x00FFFFFFL
//MC_VM_FB_LOCATION_TOP
#define MC_VM_FB_LOCATION_TOP__FB_TOP_MASK                                                                    0x00FFFFFFL
//MC_VM_AGP_TOP
//MC_VM_AGP_BOT
//MC_VM_AGP_BASE
//MC_VM_SYSTEM_APERTURE_LOW_ADDR
#define MC_VM_SYSTEM_APERTURE_LOW_ADDR__LOGICAL_ADDR__SHIFT                                                   0x0
#define MC_VM_SYSTEM_APERTURE_LOW_ADDR__LOGICAL_ADDR_MASK                                                     0x3FFFFFFFL
//MC_VM_SYSTEM_APERTURE_HIGH_ADDR
//MC_VM_MX_L1_TLB_CNTL
#define MC_VM_MX_L1_TLB_CNTL__ENABLE_L1_TLB__SHIFT                                                            0x0
#define MC_VM_MX_L1_TLB_CNTL__SYSTEM_ACCESS_MODE__SHIFT                                                       0x3
#define MC_VM_MX_L1_TLB_CNTL__SYSTEM_APERTURE_UNMAPPED_ACCESS__SHIFT                                          0x5
#define MC_VM_MX_L1_TLB_CNTL__ENABLE_ADVANCED_DRIVER_MODEL__SHIFT                                             0x6
#define MC_VM_MX_L1_TLB_CNTL__MTYPE__SHIFT                                                                    0xb
#define MC_VM_MX_L1_TLB_CNTL__ATC_EN__SHIFT                                                                   0xd
#define MC_VM_MX_L1_TLB_CNTL__ENABLE_L1_TLB_MASK                                                              0x00000001L
#define MC_VM_MX_L1_TLB_CNTL__SYSTEM_ACCESS_MODE_MASK                                                         0x00000018L
#define MC_VM_MX_L1_TLB_CNTL__SYSTEM_APERTURE_UNMAPPED_ACCESS_MASK                                            0x00000020L
#define MC_VM_MX_L1_TLB_CNTL__ENABLE_ADVANCED_DRIVER_MODEL_MASK                                               0x00000040L
#define MC_VM_MX_L1_TLB_CNTL__MTYPE_MASK                                                                      0x00001800L
#define MC_VM_MX_L1_TLB_CNTL__ATC_EN_MASK                                                                     0x00002000L


// addressBlock: gccacind
//GC_CAC_CNTL
//GC_CAC_OVR_SEL
//GC_CAC_OVR_VAL
//GC_CAC_WEIGHT_BCI_0
//GC_CAC_WEIGHT_CB_0
//GC_CAC_WEIGHT_CB_1
//GC_CAC_WEIGHT_CP_0
//GC_CAC_WEIGHT_CP_1
//GC_CAC_WEIGHT_DB_0
//GC_CAC_WEIGHT_DB_1
//GC_CAC_WEIGHT_GDS_0
//GC_CAC_WEIGHT_GDS_1
//GC_CAC_WEIGHT_IA_0
//GC_CAC_WEIGHT_LDS_0
//GC_CAC_WEIGHT_LDS_1
//GC_CAC_WEIGHT_PA_0
//GC_CAC_WEIGHT_PC_0
//GC_CAC_WEIGHT_SC_0
//GC_CAC_WEIGHT_SPI_0
//GC_CAC_WEIGHT_SPI_1
//GC_CAC_WEIGHT_SPI_2
//GC_CAC_WEIGHT_SQ_0
//GC_CAC_WEIGHT_SQ_1
//GC_CAC_WEIGHT_SQ_2
//GC_CAC_WEIGHT_SQ_3
//GC_CAC_WEIGHT_SQ_4
//GC_CAC_WEIGHT_SX_0
//GC_CAC_WEIGHT_SXRB_0
//GC_CAC_WEIGHT_TA_0
//GC_CAC_WEIGHT_TCC_0
//GC_CAC_WEIGHT_TCC_1
//GC_CAC_WEIGHT_TCC_2
//GC_CAC_WEIGHT_TCP_0
//GC_CAC_WEIGHT_TCP_1
//GC_CAC_WEIGHT_TCP_2
//GC_CAC_WEIGHT_TD_0
//GC_CAC_WEIGHT_TD_1
//GC_CAC_WEIGHT_TD_2
//GC_CAC_WEIGHT_VGT_0
//GC_CAC_WEIGHT_VGT_1
//GC_CAC_WEIGHT_WD_0
//GC_CAC_WEIGHT_CU_0
//GC_CAC_ACC_BCI0
//GC_CAC_ACC_CB0
//GC_CAC_ACC_CB1
//GC_CAC_ACC_CB2
//GC_CAC_ACC_CB3
//GC_CAC_ACC_CP0
//GC_CAC_ACC_CP1
//GC_CAC_ACC_CP2
//GC_CAC_ACC_DB0
//GC_CAC_ACC_DB1
//GC_CAC_ACC_DB2
//GC_CAC_ACC_DB3
//GC_CAC_ACC_GDS0
//GC_CAC_ACC_GDS1
//GC_CAC_ACC_GDS2
//GC_CAC_ACC_GDS3
//GC_CAC_ACC_IA0
//GC_CAC_ACC_LDS0
//GC_CAC_ACC_LDS1
//GC_CAC_ACC_LDS2
//GC_CAC_ACC_LDS3
//GC_CAC_ACC_PA0
//GC_CAC_ACC_PA1
//GC_CAC_ACC_PC0
//GC_CAC_ACC_SC0
//GC_CAC_ACC_SPI0
//GC_CAC_ACC_SPI1
//GC_CAC_ACC_SPI2
//GC_CAC_ACC_SPI3
//GC_CAC_ACC_SPI4
//GC_CAC_ACC_SPI5
//GC_CAC_WEIGHT_UTCL2_ATCL2_0
//GC_CAC_ACC_EA0
//GC_CAC_ACC_EA1
//GC_CAC_ACC_EA2
//GC_CAC_ACC_EA3
//GC_CAC_ACC_UTCL2_ATCL20
//GC_CAC_OVRD_EA
//GC_CAC_OVRD_UTCL2_ATCL2
//GC_CAC_WEIGHT_EA_0
//GC_CAC_WEIGHT_EA_1
//GC_CAC_WEIGHT_RMI_0
//GC_CAC_ACC_RMI0
//GC_CAC_OVRD_RMI
//GC_CAC_WEIGHT_UTCL2_ATCL2_1
//GC_CAC_ACC_UTCL2_ATCL21
//GC_CAC_ACC_UTCL2_ATCL22
//GC_CAC_ACC_UTCL2_ATCL23
//GC_CAC_ACC_EA4
//GC_CAC_ACC_EA5
//GC_CAC_WEIGHT_EA_2
//GC_CAC_ACC_SQ0_LOWER
//GC_CAC_ACC_SQ0_UPPER
//GC_CAC_ACC_SQ1_LOWER
//GC_CAC_ACC_SQ1_UPPER
//GC_CAC_ACC_SQ2_LOWER
//GC_CAC_ACC_SQ2_UPPER
//GC_CAC_ACC_SQ3_LOWER
//GC_CAC_ACC_SQ3_UPPER
//GC_CAC_ACC_SQ4_LOWER
//GC_CAC_ACC_SQ4_UPPER
//GC_CAC_ACC_SQ5_LOWER
//GC_CAC_ACC_SQ5_UPPER
//GC_CAC_ACC_SQ6_LOWER
//GC_CAC_ACC_SQ6_UPPER
//GC_CAC_ACC_SQ7_LOWER
//GC_CAC_ACC_SQ7_UPPER
//GC_CAC_ACC_SQ8_LOWER
//GC_CAC_ACC_SQ8_UPPER
//GC_CAC_ACC_SX0
//GC_CAC_ACC_SXRB0
//GC_CAC_ACC_SXRB1
//GC_CAC_ACC_TA0
//GC_CAC_ACC_TCC0
//GC_CAC_ACC_TCC1
//GC_CAC_ACC_TCC2
//GC_CAC_ACC_TCC3
//GC_CAC_ACC_TCC4
//GC_CAC_ACC_TCP0
//GC_CAC_ACC_TCP1
//GC_CAC_ACC_TCP2
//GC_CAC_ACC_TCP3
//GC_CAC_ACC_TCP4
//GC_CAC_ACC_TD0
//GC_CAC_ACC_TD1
//GC_CAC_ACC_TD2
//GC_CAC_ACC_TD3
//GC_CAC_ACC_TD4
//GC_CAC_ACC_TD5
//GC_CAC_ACC_VGT0
//GC_CAC_ACC_VGT1
//GC_CAC_ACC_VGT2
//GC_CAC_ACC_WD0
//GC_CAC_ACC_CU0
//GC_CAC_ACC_CU1
//GC_CAC_ACC_CU2
//GC_CAC_ACC_CU3
//GC_CAC_ACC_CU4
//GC_CAC_ACC_CU5
//GC_CAC_ACC_CU6
//GC_CAC_ACC_CU7
//GC_CAC_ACC_CU8
//GC_CAC_ACC_CU9
//GC_CAC_ACC_CU10
//GC_CAC_ACC_CU11
//GC_CAC_ACC_CU12
//GC_CAC_ACC_CU13
//GC_CAC_OVRD_BCI
//GC_CAC_OVRD_CB
//GC_CAC_OVRD_CP
//GC_CAC_OVRD_DB
//GC_CAC_OVRD_GDS
//GC_CAC_OVRD_IA
//GC_CAC_OVRD_LDS
//GC_CAC_OVRD_PA
//GC_CAC_OVRD_PC
//GC_CAC_OVRD_SC
//GC_CAC_OVRD_SPI
//GC_CAC_OVRD_CU
//GC_CAC_OVRD_SQ
//GC_CAC_OVRD_SX
//GC_CAC_OVRD_SXRB
//GC_CAC_OVRD_TA
//GC_CAC_OVRD_TCC
//GC_CAC_OVRD_TCP
//GC_CAC_OVRD_TD
//GC_CAC_OVRD_VGT
//GC_CAC_OVRD_WD
//GC_CAC_ACC_BCI1
//GC_CAC_WEIGHT_UTCL2_ATCL2_2
//GC_CAC_WEIGHT_UTCL2_ROUTER_0
//GC_CAC_WEIGHT_UTCL2_ROUTER_1
//GC_CAC_WEIGHT_UTCL2_ROUTER_2
//GC_CAC_WEIGHT_UTCL2_ROUTER_3
//GC_CAC_WEIGHT_UTCL2_ROUTER_4
//GC_CAC_WEIGHT_UTCL2_VML2_0
//GC_CAC_WEIGHT_UTCL2_VML2_1
//GC_CAC_WEIGHT_UTCL2_VML2_2
//GC_CAC_ACC_UTCL2_ATCL24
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
//GC_CAC_OVRD_UTCL2_ROUTER
//GC_CAC_OVRD_UTCL2_VML2
//GC_CAC_WEIGHT_UTCL2_WALKER_0
//GC_CAC_WEIGHT_UTCL2_WALKER_1
//GC_CAC_WEIGHT_UTCL2_WALKER_2
//GC_CAC_ACC_UTCL2_WALKER0
//GC_CAC_ACC_UTCL2_WALKER1
//GC_CAC_ACC_UTCL2_WALKER2
//GC_CAC_ACC_UTCL2_WALKER3
//GC_CAC_ACC_UTCL2_WALKER4
//GC_CAC_OVRD_UTCL2_WALKER
//EDC_STALL_PATTERN_1_2
//EDC_STALL_PATTERN_3_4
//EDC_STALL_PATTERN_5_6
//EDC_STALL_PATTERN_7
//PCC_STALL_PATTERN_1_2
//PCC_STALL_PATTERN_3_4
//PCC_STALL_PATTERN_5_6
//PCC_STALL_PATTERN_7
//PCC_THROT_REINCR_FIRST_PATN_1_8
//PCC_THROT_REINCR_FIRST_PATN_9_16
//PCC_THROT_REINCR_FIRST_PATN_17_20
//PCC_THROT_DECR_FIRST_PATN_1_4
//PCC_THROT_DECR_FIRST_PATN_5_7
//PWRBRK_STALL_PATTERN_CTRL
#define PWRBRK_STALL_PATTERN_CTRL__PWRBRK_STEP_INTERVAL__SHIFT                                                0x0
#define PWRBRK_STALL_PATTERN_CTRL__PWRBRK_BEGIN_STEP__SHIFT                                                   0xa
#define PWRBRK_STALL_PATTERN_CTRL__PWRBRK_END_STEP__SHIFT                                                     0xf
#define PWRBRK_STALL_PATTERN_CTRL__PWRBRK_THROTTLE_PATTERN_BIT_NUMS__SHIFT                                    0x14
#define PWRBRK_STALL_PATTERN_CTRL__PWRBRK_END_STEP_MASK                                                       0x000F8000L
//PWRBRK_STALL_PATTERN_1_2
//PWRBRK_STALL_PATTERN_3_4
//PWRBRK_STALL_PATTERN_5_6
//PWRBRK_STALL_PATTERN_7
//PCC_PWRBRK_HYSTERESIS_CTRL
//FIXED_PATTERN_PERF_COUNTER_CTRL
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




// addressBlock: secacind
//SE_CAC_CNTL
//SE_CAC_OVR_SEL
//SE_CAC_OVR_VAL


// addressBlock: sqind
//SQ_DEBUG_STS_LOCAL
//SQ_DEBUG_CTRL_LOCAL
//SQ_WAVE_VALID_AND_IDLE
//SQ_WAVE_MODE
//SQ_WAVE_STATUS
//SQ_WAVE_TRAPSTS
//SQ_WAVE_HW_ID
//SQ_WAVE_GPR_ALLOC
//SQ_WAVE_LDS_ALLOC
//SQ_WAVE_IB_STS
//SQ_WAVE_PC_LO
//SQ_WAVE_PC_HI
//SQ_WAVE_INST_DW0
//SQ_WAVE_INST_DW1
//SQ_WAVE_IB_DBG0
//SQ_WAVE_IB_DBG1
//SQ_WAVE_FLUSH_IB
//SQ_WAVE_TTMP0
//SQ_WAVE_TTMP1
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
//SQ_INTERRUPT_WORD_AUTO_CTXID
//SQ_INTERRUPT_WORD_AUTO_HI
//SQ_INTERRUPT_WORD_AUTO_LO
//SQ_INTERRUPT_WORD_CMN_CTXID
//SQ_INTERRUPT_WORD_CMN_HI
//SQ_INTERRUPT_WORD_WAVE_CTXID
//SQ_INTERRUPT_WORD_WAVE_HI
//SQ_INTERRUPT_WORD_WAVE_LO


#endif
