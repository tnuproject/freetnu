/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/mmhub/mmhub_1_0_default.h. */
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
#ifndef _mmhub_1_0_DEFAULT_HEADER


// addressBlock: mmhub_dagbdec


// addressBlock: mmhub_ea_mmeadec


// addressBlock: mmhub_pctldec


// addressBlock: mmhub_l1tlb_vml1dec


// addressBlock: mmhub_l1tlb_vml1pldec


// addressBlock: mmhub_l1tlb_vml1prdec


// addressBlock: mmhub_utcl2_atcl2dec


// addressBlock: mmhub_utcl2_vml2pfdec
#define mmVM_L2_CNTL3_DEFAULT                                                    0x80100007
#define mmVM_L2_CNTL4_DEFAULT                                                    0x000000c1


// addressBlock: mmhub_utcl2_vml2vcdec


// addressBlock: mmhub_utcl2_vml2pldec


// addressBlock: mmhub_utcl2_vml2prdec


// addressBlock: mmhub_utcl2_vmsharedhvdec


// addressBlock: mmhub_utcl2_vmsharedpfdec


// addressBlock: mmhub_utcl2_vmsharedvcdec


// addressBlock: mmhub_utcl2_atcl2pfcntrdec


// addressBlock: mmhub_utcl2_atcl2pfcntldec

#endif
