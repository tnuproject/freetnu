/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/vpe/vpe_6_1_0_offset.h. */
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
#ifndef _vpe_6_1_0_OFFSET_HEADER



// addressBlock: vpe_vpedec
// base address: 0x46000
#define regVPEC_UCODE_ADDR                                                                              0x0001
#define regVPEC_UCODE_DATA                                                                              0x0002
#define regVPEC_F32_CNTL                                                                                0x0003
#define regVPEC_CNTL                                                                                    0x0014
#define regVPEC_QUEUE_RESET_REQ                                                                         0x002a
#define regVPEC_QUEUE_RESET_REQ_BASE_IDX                                                                0
#define regVPEC_PUB_DUMMY2                                                                              0x0037
#define regVPEC_QUEUE0_RB_CNTL                                                                          0x0080
#define regVPEC_QUEUE0_RB_BASE                                                                          0x0082
#define regVPEC_QUEUE0_RB_BASE_HI                                                                       0x0083
#define regVPEC_QUEUE0_RB_RPTR                                                                          0x0084
#define regVPEC_QUEUE0_RB_RPTR_HI                                                                       0x0085
#define regVPEC_QUEUE0_RB_WPTR                                                                          0x0086
#define regVPEC_QUEUE0_RB_WPTR_HI                                                                       0x0087
#define regVPEC_QUEUE0_RB_RPTR_ADDR_HI                                                                  0x0088
#define regVPEC_QUEUE0_RB_RPTR_ADDR_LO                                                                  0x0089
#define regVPEC_QUEUE0_MINOR_PTR_UPDATE                                                                 0x008b
#define regVPEC_QUEUE0_DOORBELL                                                                         0x008f
#define regVPEC_QUEUE0_DOORBELL_OFFSET                                                                  0x0090
#define regVPEC_QUEUE0_IB_CNTL                                                                          0x00ac
#define regVPEC_QUEUE0_PREEMPT                                                                          0x00bd
#define regVPEC_QUEUE5_DUMMY3                                                                           0x024c
#define regVPEC_QUEUE5_DUMMY4                                                                           0x024d
#define regVPEC_QUEUE6_DUMMY3                                                                           0x02a4
#define regVPEC_QUEUE6_DUMMY4                                                                           0x02a5
#define regVPEC_QUEUE7_DUMMY1                                                                           0x02fa
#define regVPEC_QUEUE7_DUMMY2                                                                           0x02fb
#define regVPEC_QUEUE7_DUMMY3                                                                           0x02fc


// addressBlock: vpe_vpep_vpdpp0_dispdec_vpcnvc_cfg_dispdec
// base address: 0x0


// addressBlock: vpe_vpep_vpdpp0_dispdec_vpdscl_dispdec
// base address: 0x0


// addressBlock: vpe_vpep_vpdpp0_dispdec_vpcm_dispdec
// base address: 0x0


// addressBlock: vpe_vpep_vpdpp0_dispdec_vpdpp_top_dispdec
// base address: 0x0


// addressBlock: vpe_vpep_vpmpc_vpmpcc0_dispdec
// base address: 0x0


// addressBlock: vpe_vpep_vpmpc_vpmpc_cfg_dispdec
// base address: 0x0


// addressBlock: vpe_vpep_vpmpc_vpmpcc_ogam0_dispdec
// base address: 0x0


// addressBlock: vpe_vpep_vpmpc_vpmpcc_mcm0_dispdec
// base address: 0x0


// addressBlock: vpe_vpep_vpmpc_vpmpc_ocsc_dispdec
// base address: 0x0


// addressBlock: vpe_vpep_vpopp_vpfmt0_dispdec
// base address: 0x0


// addressBlock: vpe_vpep_vpopp_vpopp_pipe0_dispdec
// base address: 0x0


// addressBlock: vpe_vpep_vpopp_vpopp_pipe_crc0_dispdec
// base address: 0x0


// addressBlock: vpe_vpep_vpopp_vpopp_top_dispdec
// base address: 0x0


// addressBlock: vpe_vpep_vpcdc_cdc_dispdec
// base address: 0x0


// addressBlock: vpe_vpep_vpcdc_vpcdc_dcperfmon_dc_perfmon_dispdec
// base address: 0x3a708

#endif
