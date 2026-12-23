/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/mp/mp_13_0_6_sh_mask.h. */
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
#ifndef _mp_13_0_6_SH_MASK_HEADER


// addressBlock: aid_mp_SmuMp0_SmnDec
//MP0_SMN_C2PMSG_32
//MP0_SMN_C2PMSG_33
//MP0_SMN_C2PMSG_34
//MP0_SMN_C2PMSG_35
//MP0_SMN_C2PMSG_36
//MP0_SMN_C2PMSG_37
//MP0_SMN_C2PMSG_38
//MP0_SMN_C2PMSG_39
//MP0_SMN_C2PMSG_40
//MP0_SMN_C2PMSG_41
//MP0_SMN_C2PMSG_42
//MP0_SMN_C2PMSG_43
//MP0_SMN_C2PMSG_44
//MP0_SMN_C2PMSG_45
//MP0_SMN_C2PMSG_46
//MP0_SMN_C2PMSG_47
//MP0_SMN_C2PMSG_48
//MP0_SMN_C2PMSG_49
//MP0_SMN_C2PMSG_50
//MP0_SMN_C2PMSG_51
//MP0_SMN_C2PMSG_52
//MP0_SMN_C2PMSG_53
//MP0_SMN_C2PMSG_54
//MP0_SMN_C2PMSG_55
//MP0_SMN_C2PMSG_56
//MP0_SMN_C2PMSG_57
//MP0_SMN_C2PMSG_58
//MP0_SMN_C2PMSG_59
//MP0_SMN_C2PMSG_60
//MP0_SMN_C2PMSG_61
//MP0_SMN_C2PMSG_62
//MP0_SMN_C2PMSG_63
//MP0_SMN_C2PMSG_64
//MP0_SMN_C2PMSG_65
//MP0_SMN_C2PMSG_66
//MP0_SMN_C2PMSG_67
//MP0_SMN_C2PMSG_68
//MP0_SMN_C2PMSG_69
//MP0_SMN_C2PMSG_70
//MP0_SMN_C2PMSG_71
//MP0_SMN_C2PMSG_72
//MP0_SMN_C2PMSG_73
//MP0_SMN_C2PMSG_74
//MP0_SMN_C2PMSG_75
//MP0_SMN_C2PMSG_76
//MP0_SMN_C2PMSG_77
//MP0_SMN_C2PMSG_78
//MP0_SMN_C2PMSG_79
//MP0_SMN_C2PMSG_80
//MP0_SMN_C2PMSG_81
//MP0_SMN_C2PMSG_82
//MP0_SMN_C2PMSG_83
//MP0_SMN_C2PMSG_84
//MP0_SMN_C2PMSG_85
//MP0_SMN_C2PMSG_86
//MP0_SMN_C2PMSG_87
//MP0_SMN_C2PMSG_88
//MP0_SMN_C2PMSG_89
//MP0_SMN_C2PMSG_90
//MP0_SMN_C2PMSG_91
//MP0_SMN_C2PMSG_92
//MP0_SMN_C2PMSG_93
//MP0_SMN_C2PMSG_94
//MP0_SMN_C2PMSG_95
//MP0_SMN_C2PMSG_96
//MP0_SMN_C2PMSG_97
//MP0_SMN_C2PMSG_98
//MP0_SMN_C2PMSG_99
//MP0_SMN_C2PMSG_100
//MP0_SMN_C2PMSG_101
//MP0_SMN_C2PMSG_102
//MP0_SMN_C2PMSG_103
//MP0_SMN_IH_CREDIT
//MP0_SMN_IH_SW_INT
//MP0_SMN_IH_SW_INT_CTRL


// addressBlock: aid_mp_SmuMp1_SmnDec
//MP1_SMN_C2PMSG_32
//MP1_SMN_C2PMSG_33
//MP1_SMN_C2PMSG_34
//MP1_SMN_C2PMSG_35
//MP1_SMN_C2PMSG_36
//MP1_SMN_C2PMSG_37
//MP1_SMN_C2PMSG_38
//MP1_SMN_C2PMSG_39
//MP1_SMN_C2PMSG_40
//MP1_SMN_C2PMSG_41
//MP1_SMN_C2PMSG_42
//MP1_SMN_C2PMSG_43
//MP1_SMN_C2PMSG_44
//MP1_SMN_C2PMSG_45
//MP1_SMN_C2PMSG_46
//MP1_SMN_C2PMSG_47
//MP1_SMN_C2PMSG_48
//MP1_SMN_C2PMSG_49
//MP1_SMN_C2PMSG_50
//MP1_SMN_C2PMSG_51
//MP1_SMN_C2PMSG_52
//MP1_SMN_C2PMSG_53
//MP1_SMN_C2PMSG_54
//MP1_SMN_C2PMSG_55
//MP1_SMN_C2PMSG_56
//MP1_SMN_C2PMSG_57
//MP1_SMN_C2PMSG_58
//MP1_SMN_C2PMSG_59
//MP1_SMN_C2PMSG_60
//MP1_SMN_C2PMSG_61
//MP1_SMN_C2PMSG_62
//MP1_SMN_C2PMSG_63
//MP1_SMN_C2PMSG_64
//MP1_SMN_C2PMSG_65
//MP1_SMN_C2PMSG_66
//MP1_SMN_C2PMSG_67
#define MP1_SMN_C2PMSG_67__CONTENT__SHIFT                                                                     0x0
#define MP1_SMN_C2PMSG_67__CONTENT_MASK                                                                       0xFFFFFFFFL
//MP1_SMN_C2PMSG_68
//MP1_SMN_C2PMSG_69
//MP1_SMN_C2PMSG_70
//MP1_SMN_C2PMSG_71
//MP1_SMN_C2PMSG_72
//MP1_SMN_C2PMSG_73
//MP1_SMN_C2PMSG_74
//MP1_SMN_C2PMSG_75
//MP1_SMN_C2PMSG_76
//MP1_SMN_C2PMSG_77
//MP1_SMN_C2PMSG_78
//MP1_SMN_C2PMSG_79
//MP1_SMN_C2PMSG_80
//MP1_SMN_C2PMSG_81
//MP1_SMN_C2PMSG_82
//MP1_SMN_C2PMSG_83
#define MP1_SMN_C2PMSG_83__CONTENT__SHIFT                                                                     0x0
#define MP1_SMN_C2PMSG_83__CONTENT_MASK                                                                       0xFFFFFFFFL
//MP1_SMN_C2PMSG_84
//MP1_SMN_C2PMSG_85
//MP1_SMN_C2PMSG_86
//MP1_SMN_C2PMSG_87
//MP1_SMN_C2PMSG_88
//MP1_SMN_C2PMSG_89
//MP1_SMN_C2PMSG_90
//MP1_SMN_C2PMSG_91
#define MP1_SMN_C2PMSG_91__CONTENT__SHIFT                                                                     0x0
#define MP1_SMN_C2PMSG_91__CONTENT_MASK                                                                       0xFFFFFFFFL
//MP1_SMN_C2PMSG_92
//MP1_SMN_C2PMSG_93
//MP1_SMN_C2PMSG_94
//MP1_SMN_C2PMSG_95
//MP1_SMN_C2PMSG_96
//MP1_SMN_C2PMSG_97
//MP1_SMN_C2PMSG_98
//MP1_SMN_C2PMSG_99
//MP1_SMN_C2PMSG_100
//MP1_SMN_C2PMSG_101
//MP1_SMN_C2PMSG_102
//MP1_SMN_C2PMSG_103
//MP1_SMN_C2PMSG_104
//MP1_SMN_C2PMSG_105
//MP1_SMN_C2PMSG_106
//MP1_SMN_C2PMSG_107
//MP1_SMN_C2PMSG_108
//MP1_SMN_C2PMSG_109
//MP1_SMN_C2PMSG_110
//MP1_SMN_C2PMSG_111
//MP1_SMN_C2PMSG_112
//MP1_SMN_C2PMSG_113
//MP1_SMN_C2PMSG_114
//MP1_SMN_C2PMSG_115
//MP1_SMN_C2PMSG_116
//MP1_SMN_C2PMSG_117
//MP1_SMN_C2PMSG_118
//MP1_SMN_C2PMSG_119
//MP1_SMN_C2PMSG_120
//MP1_SMN_C2PMSG_121
//MP1_SMN_C2PMSG_122
//MP1_SMN_C2PMSG_123
//MP1_SMN_C2PMSG_124
//MP1_SMN_C2PMSG_125
//MP1_SMN_C2PMSG_126
//MP1_SMN_C2PMSG_127
//MP1_SMN_IH_CREDIT
//MP1_SMN_IH_SW_INT
#define MP1_SMN_IH_SW_INT__ID__SHIFT                                                                          0x0
#define MP1_SMN_IH_SW_INT__VALID__SHIFT                                                                       0x8
#define MP1_SMN_IH_SW_INT__ID_MASK                                                                            0x000000FFL
#define MP1_SMN_IH_SW_INT__VALID_MASK                                                                         0x00000100L
//MP1_SMN_IH_SW_INT_CTRL
#define MP1_SMN_IH_SW_INT_CTRL__INT_MASK__SHIFT                                                               0x0
#define MP1_SMN_IH_SW_INT_CTRL__INT_ACK__SHIFT                                                                0x8
#define MP1_SMN_IH_SW_INT_CTRL__INT_MASK_MASK                                                                 0x00000001L
#define MP1_SMN_IH_SW_INT_CTRL__INT_ACK_MASK                                                                  0x00000100L
//MP1_SMN_FPS_CNT
//MP1_SMN_PUB_CTRL
#define MP1_SMN_PUB_CTRL__LX3_RESET_MASK                                                                      0x00000001L
//MP1_SMN_EXT_SCRATCH0
//MP1_SMN_EXT_SCRATCH1
//MP1_SMN_EXT_SCRATCH2
//MP1_SMN_EXT_SCRATCH3
//MP1_SMN_EXT_SCRATCH4
//MP1_SMN_EXT_SCRATCH5
//MP1_SMN_EXT_SCRATCH6
//MP1_SMN_EXT_SCRATCH7
//MP1_SMN_EXT_SCRATCH8
//MP1_SMN_EXT_SCRATCH10
//MP1_SMN_EXT_SCRATCH11
//MP1_SMN_EXT_SCRATCH12
//MP1_SMN_EXT_SCRATCH13
//MP1_SMN_EXT_SCRATCH14
//MP1_SMN_EXT_SCRATCH15
//MP1_SMN_EXT_SCRATCH16
//MP1_SMN_EXT_SCRATCH17
//MP1_SMN_EXT_SCRATCH18
//MP1_SMN_EXT_SCRATCH19
//MP1_SMN_EXT_SCRATCH20
//MP1_SMN_EXT_SCRATCH21
//MP1_SMN_EXT_SCRATCH22
//MP1_SMN_EXT_SCRATCH23
//MP1_SMN_EXT_SCRATCH24
//MP1_SMN_EXT_SCRATCH25
//MP1_SMN_EXT_SCRATCH26
//MP1_SMN_EXT_SCRATCH27
//MP1_SMN_EXT_SCRATCH28
//MP1_SMN_EXT_SCRATCH29
//MP1_SMN_EXT_SCRATCH30
//MP1_SMN_EXT_SCRATCH31


// addressBlock: aid_mp_SmuMp1Pub_CruDec
//MP1_FIRMWARE_FLAGS
#define MP1_FIRMWARE_FLAGS__INTERRUPTS_ENABLED__SHIFT                                                         0x0
#define MP1_FIRMWARE_FLAGS__INTERRUPTS_ENABLED_MASK                                                           0x00000001L

//MCMP1_IPIDT0
#define MCMP1_IPIDT0__InstanceIdLo__SHIFT                                                                     0x0
#define MCMP1_IPIDT0__HardwareID__SHIFT                                                                       0x20
#define MCMP1_IPIDT0__InstanceIdHi__SHIFT                                                                     0x2c
#define MCMP1_IPIDT0__McaType__SHIFT                                                                          0x30

#define MCMP1_IPIDT0__InstanceIdLo_MASK                                                                       0x00000000FFFFFFFFL
#define MCMP1_IPIDT0__HardwareID_MASK                                                                         0x00000FFF00000000L
#define MCMP1_IPIDT0__InstanceIdHi_MASK                                                                       0x0000F00000000000L
#define MCMP1_IPIDT0__McaType_MASK                                                                            0xFFFF000000000000L

//MCMP1_STATUST0
#define MCMP1_STATUST0__ErrorCode__SHIFT                                                                      0x0
#define MCMP1_STATUST0__PCC__SHIFT                                                                            0x39
#define MCMP1_STATUST0__UC__SHIFT                                                                             0x3d
#define MCMP1_STATUST0__Val__SHIFT                                                                            0x3f

#define MCMP1_STATUST0__ErrorCode_MASK                                                                        0x000000000000FFFFL
#define MCMP1_STATUST0__PCC_MASK                                                                              0x0200000000000000L
#define MCMP1_STATUST0__UC_MASK                                                                               0x2000000000000000L
#define MCMP1_STATUST0__Val_MASK                                                                              0x8000000000000000L

//MCMP1_MISC0T0
#define MCMP1_MISC0T0__ErrCnt__SHIFT                                                                          0x20

#define MCMP1_MISC0T0__ErrCnt_MASK                                                                            0x00000FFF00000000L

#endif
