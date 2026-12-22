/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/athub/athub_2_1_0_offset.h. */
/*
 * Copyright (C) 2019  Advanced Micro Devices, Inc.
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
#ifndef _athub_2_1_0_OFFSET_HEADER



// addressBlock: athub_atsdec
// base address: 0x3000
#define mmATHUB_MISC_CNTL                                                                              0x0009
#define mmATHUB_MISC_CNTL_BASE_IDX                                                                     0
#define mmATC_VMID0_PASID_MAPPING                                                                      0x0047
#define mmATC_VMID0_PASID_MAPPING_BASE_IDX                                                             0


// addressBlock: athub_xpbdec
// base address: 0x31a0


// addressBlock: athub_rpbdec
// base address: 0x3350
#define mmRPB_ARB_CNTL                                                                                 0x00d9
#define mmRPB_ARB_CNTL_BASE_IDX                                                                        0
#define mmRPB_ARB_CNTL2                                                                                0x00da
#define mmRPB_ARB_CNTL2_BASE_IDX                                                                       0

#endif
