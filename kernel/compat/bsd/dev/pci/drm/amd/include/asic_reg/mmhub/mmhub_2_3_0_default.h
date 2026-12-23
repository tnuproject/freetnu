/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/mmhub/mmhub_2_3_0_default.h. */
/*
 * Copyright (C) 2020  Advanced Micro Devices, Inc.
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
#ifndef _mmhub_2_3_0_DEFAULT_HEADER


// addressBlock: mmhub_dagbdec


// addressBlock: mmhub_mmea_mmeadec0


// addressBlock: mmhub_pctldec


// addressBlock: mmhub_l1tlb_mmutcl1pfdec


// addressBlock: mmhub_l1tlb_mmutcl1pldec


// addressBlock: mmhub_l1tlb_mmutcl1prdec


// addressBlock: mmhub_l1tlb_mmvmtlspfdec


// addressBlock: mmhub_mmutcl2_mmatcl2dec


// addressBlock: mmhub_mmutcl2_mmvml2pfdec
#define mmMMVM_L2_CNTL3_DEFAULT                                                  0x80100007
#define mmMMVM_L2_CNTL4_DEFAULT                                                  0x000000c1
#define mmMMVM_L2_CNTL5_DEFAULT                                                  0x00003fe0


// addressBlock: mmhub_mmutcl2_mmvml2vcdec


// addressBlock: mmhub_mmutcl2_mmvml2pldec


// addressBlock: mmhub_mmutcl2_mmvml2prdec


// addressBlock: mmhub_mmutcl2_mmvmsharedhvdec


// addressBlock: mmhub_mmutcl2_mmvmsharedpfdec


// addressBlock: mmhub_mmutcl2_mmvmsharedvcdec


// addressBlock: mmhub_mmutcl2_mmatcl2pfcntrdec


// addressBlock: mmhub_mmutcl2_mmatcl2pfcntldec


// addressBlock: mmhub_mmutcl2_mmvml2ptdec


// addressBlock: mmhub_mmutcl2_mmvml2indec


// addressBlock: mmhub_mmutcl2_mml2tlbpfdec


// addressBlock: mmhub_mmutcl2_mml2tlbpldec


// addressBlock: mmhub_mmutcl2_mml2tlbprdec

#endif
