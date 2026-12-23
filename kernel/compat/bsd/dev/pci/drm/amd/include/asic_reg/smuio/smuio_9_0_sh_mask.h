/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/smuio/smuio_9_0_sh_mask.h. */
/*
 * Copyright (C) 2017  Advanced Micro Devices, Inc.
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
#ifndef _smuio_9_0_SH_MASK_HEADER


// addressBlock: smuio_smuio_SmuSmuioDec
//ROM_CNTL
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
/* SMUSVI0_PLANE0_CURRENTVID */
#define SMUSVI0_PLANE0_CURRENTVID__CURRENT_SVI0_PLANE0_VID__SHIFT                                             0x18
#define SMUSVI0_PLANE0_CURRENTVID__CURRENT_SVI0_PLANE0_VID_MASK                                               0xFF000000L

#define SMUSVI0_TEL_PLANE0__SVI0_PLANE0_VDDCOR__SHIFT                                                         0x10
#define SMUSVI0_TEL_PLANE0__SVI0_PLANE0_VDDCOR_MASK                                                           0x01FF0000L

#endif
