/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/vce/vce_4_0_sh_mask.h. */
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
#ifndef _vce_4_0_SH_MASK_HEADER


// addressBlock: vce0_vce_dec
//VCE_STATUS
#define VCE_STATUS__JOB_BUSY__SHIFT                                                                           0x0
#define VCE_STATUS__JOB_BUSY_MASK                                                                             0x00000001L
//VCE_VCPU_CNTL
#define VCE_VCPU_CNTL__CLK_EN__SHIFT                                                                          0x0
#define VCE_VCPU_CNTL__CLK_EN_MASK                                                                            0x00000001L
//VCE_VCPU_CACHE_OFFSET0
//VCE_VCPU_CACHE_SIZE0
//VCE_VCPU_CACHE_OFFSET1
//VCE_VCPU_CACHE_SIZE1
//VCE_VCPU_CACHE_OFFSET2
//VCE_VCPU_CACHE_SIZE2
//VCE_VCPU_CACHE_OFFSET3
//VCE_VCPU_CACHE_SIZE3
//VCE_VCPU_CACHE_OFFSET4
//VCE_VCPU_CACHE_SIZE4
//VCE_VCPU_CACHE_OFFSET5
//VCE_VCPU_CACHE_SIZE5
//VCE_VCPU_CACHE_OFFSET6
//VCE_VCPU_CACHE_SIZE6
//VCE_VCPU_CACHE_OFFSET7
//VCE_VCPU_CACHE_SIZE7
//VCE_VCPU_CACHE_OFFSET8
//VCE_VCPU_CACHE_SIZE8
//VCE_SOFT_RESET
#define VCE_SOFT_RESET__ECPU_SOFT_RESET__SHIFT                                                                0x0
#define VCE_SOFT_RESET__ECPU_SOFT_RESET_MASK                                                                  0x00000001L
//VCE_RB_BASE_LO2
//VCE_RB_BASE_HI2
//VCE_RB_SIZE2
//VCE_RB_RPTR2
//VCE_RB_WPTR2
//VCE_RB_BASE_LO
//VCE_RB_BASE_HI
//VCE_RB_SIZE
//VCE_RB_RPTR
//VCE_RB_WPTR
//VCE_RB_ARB_CTRL
#define VCE_RB_ARB_CTRL__VCE_CGTT_OVERRIDE__SHIFT                                                             0x10
#define VCE_RB_ARB_CTRL__VCE_CGTT_OVERRIDE_MASK                                                               0x00010000L
//VCE_CLOCK_GATING_A
//VCE_CLOCK_GATING_B
//VCE_RB_BASE_LO3
//VCE_RB_BASE_HI3
//VCE_RB_SIZE3
//VCE_RB_RPTR3
//VCE_RB_WPTR3
//VCE_SYS_INT_EN
#define VCE_SYS_INT_EN__VCE_SYS_INT_TRAP_INTERRUPT_EN__SHIFT                                                  0x3
#define VCE_SYS_INT_EN__VCE_SYS_INT_TRAP_INTERRUPT_EN_MASK                                                    0x00000008L
//VCE_SYS_INT_ACK
//VCE_SYS_INT_STATUS
#define VCE_SYS_INT_STATUS__VCE_SYS_INT_TRAP_INTERRUPT_INT__SHIFT                                             0x3
#define VCE_SYS_INT_STATUS__VCE_SYS_INT_TRAP_INTERRUPT_INT_MASK                                               0x00000008L


// addressBlock: vce0_ctl_dec
//VCE_UENC_CLOCK_GATING
//VCE_UENC_REG_CLOCK_GATING
//VCE_UENC_CLOCK_GATING_2


// addressBlock: vce0_vce_sclk_dec
//VCE_LMI_VCPU_CACHE_40BIT_BAR
//VCE_LMI_CTRL2
//VCE_LMI_SWAP_CNTL3
//VCE_LMI_CTRL
//VCE_LMI_SWAP_CNTL
//VCE_LMI_SWAP_CNTL1
//VCE_LMI_SWAP_CNTL2
//VCE_LMI_CACHE_CTRL
//VCE_LMI_VCPU_CACHE_64BIT_BAR0
//VCE_LMI_VCPU_CACHE_64BIT_BAR1
//VCE_LMI_VCPU_CACHE_64BIT_BAR2
//VCE_LMI_VCPU_CACHE_64BIT_BAR3
//VCE_LMI_VCPU_CACHE_64BIT_BAR4
//VCE_LMI_VCPU_CACHE_64BIT_BAR5
//VCE_LMI_VCPU_CACHE_64BIT_BAR6
//VCE_LMI_VCPU_CACHE_64BIT_BAR7
//VCE_LMI_VCPU_CACHE_40BIT_BAR0
//VCE_LMI_VCPU_CACHE_40BIT_BAR1
//VCE_LMI_VCPU_CACHE_40BIT_BAR2
//VCE_LMI_VCPU_CACHE_40BIT_BAR3
//VCE_LMI_VCPU_CACHE_40BIT_BAR4
//VCE_LMI_VCPU_CACHE_40BIT_BAR5
//VCE_LMI_VCPU_CACHE_40BIT_BAR6
//VCE_LMI_VCPU_CACHE_40BIT_BAR7


// addressBlock: vce0_mmsch_dec
//VCE_MMSCH_VF_VMID
#define VCE_MMSCH_VF_VMID__VF_CTX_VMID__SHIFT                                                                 0x0
#define VCE_MMSCH_VF_VMID__VF_CTX_VMID_MASK                                                                   0x0000000FL
//VCE_MMSCH_VF_CTX_ADDR_LO
//VCE_MMSCH_VF_CTX_ADDR_HI
//VCE_MMSCH_VF_CTX_SIZE
//VCE_MMSCH_VF_GPCOM_ADDR_LO
//VCE_MMSCH_VF_GPCOM_ADDR_HI
//VCE_MMSCH_VF_GPCOM_SIZE
//VCE_MMSCH_VF_MAILBOX_HOST
//VCE_MMSCH_VF_MAILBOX_RESP


// addressBlock: vce0_vce_rb_pg_dec
//VCE_HW_VERSION



#endif
