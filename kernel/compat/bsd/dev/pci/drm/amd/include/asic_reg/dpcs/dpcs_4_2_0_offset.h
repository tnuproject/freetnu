/* FreeTNU: this copy leaves out the register definitions that no driver file
 * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/dev/pci/drm/amd/include/asic_reg/dpcs/dpcs_4_2_0_offset.h. */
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
#ifndef _dpcs_4_2_0_OFFSET_HEADER



// addressBlock: dpcssys_dpcssys_cr0_dispdec
// base address: 0x0


// addressBlock: dpcssys_dpcssys_cr1_dispdec
// base address: 0x360


// addressBlock: dpcssys_dpcssys_cr2_dispdec
// base address: 0x6c0


// addressBlock: dpcssys_dpcssys_cr3_dispdec
// base address: 0xa20


// addressBlock: dpcssys_dpcssys_cr4_dispdec
// base address: 0xd80


// addressBlock: dpcssys_pwrseq0_dispdec_pwrseq_dispdec
// base address: 0x0


// addressBlock: dpcssys_pwrseq1_dispdec_pwrseq_dispdec
// base address: 0x1b0


// addressBlock: dpcssys_dpcs0_rdpcstx0_dispdec
// base address: 0x0
#define regRDPCSTX0_RDPCSTX_CNTL                                                                        0x2930
#define regRDPCSTX0_RDPCSTX_CNTL_BASE_IDX                                                               2
#define regRDPCSTX0_RDPCSTX_CLOCK_CNTL                                                                  0x2931
#define regRDPCSTX0_RDPCSTX_CLOCK_CNTL_BASE_IDX                                                         2
#define regRDPCSTX0_RDPCSTX_INTERRUPT_CONTROL                                                           0x2932
#define regRDPCSTX0_RDPCSTX_INTERRUPT_CONTROL_BASE_IDX                                                  2
#define regRDPCSTX0_RDPCS_TX_CR_ADDR                                                                    0x2934
#define regRDPCSTX0_RDPCS_TX_CR_ADDR_BASE_IDX                                                           2
#define regRDPCSTX0_RDPCS_TX_CR_DATA                                                                    0x2935
#define regRDPCSTX0_RDPCS_TX_CR_DATA_BASE_IDX                                                           2
#define regRDPCSTX0_RDPCSTX_SCRATCH                                                                     0x2937
#define regRDPCSTX0_RDPCSTX_SCRATCH_BASE_IDX                                                            2
#define regRDPCSTX0_RDPCSTX_DMCU_DPALT_DIS_BLOCK_REG                                                    0x293c
#define regRDPCSTX0_RDPCSTX_DMCU_DPALT_DIS_BLOCK_REG_BASE_IDX                                           2
#define regRDPCSTX0_RDPCSTX_DEBUG_CONFIG                                                                0x293d
#define regRDPCSTX0_RDPCSTX_DEBUG_CONFIG_BASE_IDX                                                       2
#define regRDPCSTX0_RDPCSTX_PHY_CNTL0                                                                   0x2940
#define regRDPCSTX0_RDPCSTX_PHY_CNTL0_BASE_IDX                                                          2
#define regRDPCSTX0_RDPCSTX_PHY_CNTL1                                                                   0x2941
#define regRDPCSTX0_RDPCSTX_PHY_CNTL2                                                                   0x2942
#define regRDPCSTX0_RDPCSTX_PHY_CNTL2_BASE_IDX                                                          2
#define regRDPCSTX0_RDPCSTX_PHY_CNTL3                                                                   0x2943
#define regRDPCSTX0_RDPCSTX_PHY_CNTL3_BASE_IDX                                                          2
#define regRDPCSTX0_RDPCSTX_PHY_CNTL4                                                                   0x2944
#define regRDPCSTX0_RDPCSTX_PHY_CNTL4_BASE_IDX                                                          2
#define regRDPCSTX0_RDPCSTX_PHY_CNTL5                                                                   0x2945
#define regRDPCSTX0_RDPCSTX_PHY_CNTL5_BASE_IDX                                                          2
#define regRDPCSTX0_RDPCSTX_PHY_CNTL6                                                                   0x2946
#define regRDPCSTX0_RDPCSTX_PHY_CNTL6_BASE_IDX                                                          2
#define regRDPCSTX0_RDPCSTX_PHY_CNTL7                                                                   0x2947
#define regRDPCSTX0_RDPCSTX_PHY_CNTL7_BASE_IDX                                                          2
#define regRDPCSTX0_RDPCSTX_PHY_CNTL8                                                                   0x2948
#define regRDPCSTX0_RDPCSTX_PHY_CNTL8_BASE_IDX                                                          2
#define regRDPCSTX0_RDPCSTX_PHY_CNTL9                                                                   0x2949
#define regRDPCSTX0_RDPCSTX_PHY_CNTL9_BASE_IDX                                                          2
#define regRDPCSTX0_RDPCSTX_PHY_CNTL10                                                                  0x294a
#define regRDPCSTX0_RDPCSTX_PHY_CNTL10_BASE_IDX                                                         2
#define regRDPCSTX0_RDPCSTX_PHY_CNTL11                                                                  0x294b
#define regRDPCSTX0_RDPCSTX_PHY_CNTL11_BASE_IDX                                                         2
#define regRDPCSTX0_RDPCSTX_PHY_CNTL12                                                                  0x294c
#define regRDPCSTX0_RDPCSTX_PHY_CNTL12_BASE_IDX                                                         2
#define regRDPCSTX0_RDPCSTX_PHY_CNTL13                                                                  0x294d
#define regRDPCSTX0_RDPCSTX_PHY_CNTL13_BASE_IDX                                                         2
#define regRDPCSTX0_RDPCSTX_PHY_CNTL14                                                                  0x294e
#define regRDPCSTX0_RDPCSTX_PHY_CNTL14_BASE_IDX                                                         2
#define regRDPCSTX0_RDPCSTX_PHY_FUSE0                                                                   0x294f
#define regRDPCSTX0_RDPCSTX_PHY_FUSE0_BASE_IDX                                                          2
#define regRDPCSTX0_RDPCSTX_PHY_FUSE1                                                                   0x2950
#define regRDPCSTX0_RDPCSTX_PHY_FUSE1_BASE_IDX                                                          2
#define regRDPCSTX0_RDPCSTX_PHY_FUSE2                                                                   0x2951
#define regRDPCSTX0_RDPCSTX_PHY_FUSE2_BASE_IDX                                                          2
#define regRDPCSTX0_RDPCSTX_PHY_FUSE3                                                                   0x2952
#define regRDPCSTX0_RDPCSTX_PHY_FUSE3_BASE_IDX                                                          2
#define regRDPCSTX0_RDPCSTX_PHY_RX_LD_VAL                                                               0x2953
#define regRDPCSTX0_RDPCSTX_PHY_RX_LD_VAL_BASE_IDX                                                      2


// addressBlock: dpcssys_dpcs0_rdpcstx1_dispdec
// base address: 0x360
#define regRDPCSTX1_RDPCSTX_CNTL                                                                        0x2a08
#define regRDPCSTX1_RDPCSTX_CNTL_BASE_IDX                                                               2
#define regRDPCSTX1_RDPCSTX_CLOCK_CNTL                                                                  0x2a09
#define regRDPCSTX1_RDPCSTX_CLOCK_CNTL_BASE_IDX                                                         2
#define regRDPCSTX1_RDPCSTX_INTERRUPT_CONTROL                                                           0x2a0a
#define regRDPCSTX1_RDPCSTX_INTERRUPT_CONTROL_BASE_IDX                                                  2
#define regRDPCSTX1_RDPCS_TX_CR_ADDR                                                                    0x2a0c
#define regRDPCSTX1_RDPCS_TX_CR_ADDR_BASE_IDX                                                           2
#define regRDPCSTX1_RDPCS_TX_CR_DATA                                                                    0x2a0d
#define regRDPCSTX1_RDPCS_TX_CR_DATA_BASE_IDX                                                           2
#define regRDPCSTX1_RDPCSTX_DMCU_DPALT_DIS_BLOCK_REG                                                    0x2a14
#define regRDPCSTX1_RDPCSTX_DMCU_DPALT_DIS_BLOCK_REG_BASE_IDX                                           2
#define regRDPCSTX1_RDPCSTX_DEBUG_CONFIG                                                                0x2a15
#define regRDPCSTX1_RDPCSTX_DEBUG_CONFIG_BASE_IDX                                                       2
#define regRDPCSTX1_RDPCSTX_PHY_CNTL0                                                                   0x2a18
#define regRDPCSTX1_RDPCSTX_PHY_CNTL0_BASE_IDX                                                          2
#define regRDPCSTX1_RDPCSTX_PHY_CNTL1                                                                   0x2a19
#define regRDPCSTX1_RDPCSTX_PHY_CNTL2                                                                   0x2a1a
#define regRDPCSTX1_RDPCSTX_PHY_CNTL2_BASE_IDX                                                          2
#define regRDPCSTX1_RDPCSTX_PHY_CNTL3                                                                   0x2a1b
#define regRDPCSTX1_RDPCSTX_PHY_CNTL3_BASE_IDX                                                          2
#define regRDPCSTX1_RDPCSTX_PHY_CNTL4                                                                   0x2a1c
#define regRDPCSTX1_RDPCSTX_PHY_CNTL4_BASE_IDX                                                          2
#define regRDPCSTX1_RDPCSTX_PHY_CNTL5                                                                   0x2a1d
#define regRDPCSTX1_RDPCSTX_PHY_CNTL5_BASE_IDX                                                          2
#define regRDPCSTX1_RDPCSTX_PHY_CNTL6                                                                   0x2a1e
#define regRDPCSTX1_RDPCSTX_PHY_CNTL6_BASE_IDX                                                          2
#define regRDPCSTX1_RDPCSTX_PHY_CNTL7                                                                   0x2a1f
#define regRDPCSTX1_RDPCSTX_PHY_CNTL7_BASE_IDX                                                          2
#define regRDPCSTX1_RDPCSTX_PHY_CNTL8                                                                   0x2a20
#define regRDPCSTX1_RDPCSTX_PHY_CNTL8_BASE_IDX                                                          2
#define regRDPCSTX1_RDPCSTX_PHY_CNTL9                                                                   0x2a21
#define regRDPCSTX1_RDPCSTX_PHY_CNTL9_BASE_IDX                                                          2
#define regRDPCSTX1_RDPCSTX_PHY_CNTL10                                                                  0x2a22
#define regRDPCSTX1_RDPCSTX_PHY_CNTL10_BASE_IDX                                                         2
#define regRDPCSTX1_RDPCSTX_PHY_CNTL11                                                                  0x2a23
#define regRDPCSTX1_RDPCSTX_PHY_CNTL11_BASE_IDX                                                         2
#define regRDPCSTX1_RDPCSTX_PHY_CNTL12                                                                  0x2a24
#define regRDPCSTX1_RDPCSTX_PHY_CNTL12_BASE_IDX                                                         2
#define regRDPCSTX1_RDPCSTX_PHY_CNTL13                                                                  0x2a25
#define regRDPCSTX1_RDPCSTX_PHY_CNTL13_BASE_IDX                                                         2
#define regRDPCSTX1_RDPCSTX_PHY_CNTL14                                                                  0x2a26
#define regRDPCSTX1_RDPCSTX_PHY_CNTL14_BASE_IDX                                                         2
#define regRDPCSTX1_RDPCSTX_PHY_FUSE0                                                                   0x2a27
#define regRDPCSTX1_RDPCSTX_PHY_FUSE0_BASE_IDX                                                          2
#define regRDPCSTX1_RDPCSTX_PHY_FUSE1                                                                   0x2a28
#define regRDPCSTX1_RDPCSTX_PHY_FUSE1_BASE_IDX                                                          2
#define regRDPCSTX1_RDPCSTX_PHY_FUSE2                                                                   0x2a29
#define regRDPCSTX1_RDPCSTX_PHY_FUSE2_BASE_IDX                                                          2
#define regRDPCSTX1_RDPCSTX_PHY_FUSE3                                                                   0x2a2a
#define regRDPCSTX1_RDPCSTX_PHY_FUSE3_BASE_IDX                                                          2
#define regRDPCSTX1_RDPCSTX_PHY_RX_LD_VAL                                                               0x2a2b
#define regRDPCSTX1_RDPCSTX_PHY_RX_LD_VAL_BASE_IDX                                                      2


// addressBlock: dpcssys_dpcs0_rdpcstx2_dispdec
// base address: 0x6c0
#define regRDPCSTX2_RDPCSTX_CNTL                                                                        0x2ae0
#define regRDPCSTX2_RDPCSTX_CNTL_BASE_IDX                                                               2
#define regRDPCSTX2_RDPCSTX_CLOCK_CNTL                                                                  0x2ae1
#define regRDPCSTX2_RDPCSTX_CLOCK_CNTL_BASE_IDX                                                         2
#define regRDPCSTX2_RDPCSTX_INTERRUPT_CONTROL                                                           0x2ae2
#define regRDPCSTX2_RDPCSTX_INTERRUPT_CONTROL_BASE_IDX                                                  2
#define regRDPCSTX2_RDPCS_TX_CR_ADDR                                                                    0x2ae4
#define regRDPCSTX2_RDPCS_TX_CR_ADDR_BASE_IDX                                                           2
#define regRDPCSTX2_RDPCS_TX_CR_DATA                                                                    0x2ae5
#define regRDPCSTX2_RDPCS_TX_CR_DATA_BASE_IDX                                                           2
#define regRDPCSTX2_RDPCSTX_DMCU_DPALT_DIS_BLOCK_REG                                                    0x2aec
#define regRDPCSTX2_RDPCSTX_DMCU_DPALT_DIS_BLOCK_REG_BASE_IDX                                           2
#define regRDPCSTX2_RDPCSTX_DEBUG_CONFIG                                                                0x2aed
#define regRDPCSTX2_RDPCSTX_DEBUG_CONFIG_BASE_IDX                                                       2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL0                                                                   0x2af0
#define regRDPCSTX2_RDPCSTX_PHY_CNTL0_BASE_IDX                                                          2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL1                                                                   0x2af1
#define regRDPCSTX2_RDPCSTX_PHY_CNTL2                                                                   0x2af2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL2_BASE_IDX                                                          2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL3                                                                   0x2af3
#define regRDPCSTX2_RDPCSTX_PHY_CNTL3_BASE_IDX                                                          2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL4                                                                   0x2af4
#define regRDPCSTX2_RDPCSTX_PHY_CNTL4_BASE_IDX                                                          2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL5                                                                   0x2af5
#define regRDPCSTX2_RDPCSTX_PHY_CNTL5_BASE_IDX                                                          2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL6                                                                   0x2af6
#define regRDPCSTX2_RDPCSTX_PHY_CNTL6_BASE_IDX                                                          2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL7                                                                   0x2af7
#define regRDPCSTX2_RDPCSTX_PHY_CNTL7_BASE_IDX                                                          2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL8                                                                   0x2af8
#define regRDPCSTX2_RDPCSTX_PHY_CNTL8_BASE_IDX                                                          2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL9                                                                   0x2af9
#define regRDPCSTX2_RDPCSTX_PHY_CNTL9_BASE_IDX                                                          2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL10                                                                  0x2afa
#define regRDPCSTX2_RDPCSTX_PHY_CNTL10_BASE_IDX                                                         2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL11                                                                  0x2afb
#define regRDPCSTX2_RDPCSTX_PHY_CNTL11_BASE_IDX                                                         2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL12                                                                  0x2afc
#define regRDPCSTX2_RDPCSTX_PHY_CNTL12_BASE_IDX                                                         2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL13                                                                  0x2afd
#define regRDPCSTX2_RDPCSTX_PHY_CNTL13_BASE_IDX                                                         2
#define regRDPCSTX2_RDPCSTX_PHY_CNTL14                                                                  0x2afe
#define regRDPCSTX2_RDPCSTX_PHY_CNTL14_BASE_IDX                                                         2
#define regRDPCSTX2_RDPCSTX_PHY_FUSE0                                                                   0x2aff
#define regRDPCSTX2_RDPCSTX_PHY_FUSE0_BASE_IDX                                                          2
#define regRDPCSTX2_RDPCSTX_PHY_FUSE1                                                                   0x2b00
#define regRDPCSTX2_RDPCSTX_PHY_FUSE1_BASE_IDX                                                          2
#define regRDPCSTX2_RDPCSTX_PHY_FUSE2                                                                   0x2b01
#define regRDPCSTX2_RDPCSTX_PHY_FUSE2_BASE_IDX                                                          2
#define regRDPCSTX2_RDPCSTX_PHY_FUSE3                                                                   0x2b02
#define regRDPCSTX2_RDPCSTX_PHY_FUSE3_BASE_IDX                                                          2
#define regRDPCSTX2_RDPCSTX_PHY_RX_LD_VAL                                                               0x2b03
#define regRDPCSTX2_RDPCSTX_PHY_RX_LD_VAL_BASE_IDX                                                      2


// addressBlock: dpcssys_dpcs0_rdpcstx3_dispdec
// base address: 0xa20
#define regRDPCSTX3_RDPCSTX_CNTL                                                                        0x2bb8
#define regRDPCSTX3_RDPCSTX_CNTL_BASE_IDX                                                               2
#define regRDPCSTX3_RDPCSTX_CLOCK_CNTL                                                                  0x2bb9
#define regRDPCSTX3_RDPCSTX_CLOCK_CNTL_BASE_IDX                                                         2
#define regRDPCSTX3_RDPCSTX_INTERRUPT_CONTROL                                                           0x2bba
#define regRDPCSTX3_RDPCSTX_INTERRUPT_CONTROL_BASE_IDX                                                  2
#define regRDPCSTX3_RDPCS_TX_CR_ADDR                                                                    0x2bbc
#define regRDPCSTX3_RDPCS_TX_CR_ADDR_BASE_IDX                                                           2
#define regRDPCSTX3_RDPCS_TX_CR_DATA                                                                    0x2bbd
#define regRDPCSTX3_RDPCS_TX_CR_DATA_BASE_IDX                                                           2
#define regRDPCSTX3_RDPCSTX_DMCU_DPALT_DIS_BLOCK_REG                                                    0x2bc4
#define regRDPCSTX3_RDPCSTX_DMCU_DPALT_DIS_BLOCK_REG_BASE_IDX                                           2
#define regRDPCSTX3_RDPCSTX_DEBUG_CONFIG                                                                0x2bc5
#define regRDPCSTX3_RDPCSTX_DEBUG_CONFIG_BASE_IDX                                                       2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL0                                                                   0x2bc8
#define regRDPCSTX3_RDPCSTX_PHY_CNTL0_BASE_IDX                                                          2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL1                                                                   0x2bc9
#define regRDPCSTX3_RDPCSTX_PHY_CNTL2                                                                   0x2bca
#define regRDPCSTX3_RDPCSTX_PHY_CNTL2_BASE_IDX                                                          2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL3                                                                   0x2bcb
#define regRDPCSTX3_RDPCSTX_PHY_CNTL3_BASE_IDX                                                          2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL4                                                                   0x2bcc
#define regRDPCSTX3_RDPCSTX_PHY_CNTL4_BASE_IDX                                                          2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL5                                                                   0x2bcd
#define regRDPCSTX3_RDPCSTX_PHY_CNTL5_BASE_IDX                                                          2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL6                                                                   0x2bce
#define regRDPCSTX3_RDPCSTX_PHY_CNTL6_BASE_IDX                                                          2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL7                                                                   0x2bcf
#define regRDPCSTX3_RDPCSTX_PHY_CNTL7_BASE_IDX                                                          2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL8                                                                   0x2bd0
#define regRDPCSTX3_RDPCSTX_PHY_CNTL8_BASE_IDX                                                          2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL9                                                                   0x2bd1
#define regRDPCSTX3_RDPCSTX_PHY_CNTL9_BASE_IDX                                                          2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL10                                                                  0x2bd2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL10_BASE_IDX                                                         2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL11                                                                  0x2bd3
#define regRDPCSTX3_RDPCSTX_PHY_CNTL11_BASE_IDX                                                         2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL12                                                                  0x2bd4
#define regRDPCSTX3_RDPCSTX_PHY_CNTL12_BASE_IDX                                                         2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL13                                                                  0x2bd5
#define regRDPCSTX3_RDPCSTX_PHY_CNTL13_BASE_IDX                                                         2
#define regRDPCSTX3_RDPCSTX_PHY_CNTL14                                                                  0x2bd6
#define regRDPCSTX3_RDPCSTX_PHY_CNTL14_BASE_IDX                                                         2
#define regRDPCSTX3_RDPCSTX_PHY_FUSE0                                                                   0x2bd7
#define regRDPCSTX3_RDPCSTX_PHY_FUSE0_BASE_IDX                                                          2
#define regRDPCSTX3_RDPCSTX_PHY_FUSE1                                                                   0x2bd8
#define regRDPCSTX3_RDPCSTX_PHY_FUSE1_BASE_IDX                                                          2
#define regRDPCSTX3_RDPCSTX_PHY_FUSE2                                                                   0x2bd9
#define regRDPCSTX3_RDPCSTX_PHY_FUSE2_BASE_IDX                                                          2
#define regRDPCSTX3_RDPCSTX_PHY_FUSE3                                                                   0x2bda
#define regRDPCSTX3_RDPCSTX_PHY_FUSE3_BASE_IDX                                                          2
#define regRDPCSTX3_RDPCSTX_PHY_RX_LD_VAL                                                               0x2bdb
#define regRDPCSTX3_RDPCSTX_PHY_RX_LD_VAL_BASE_IDX                                                      2


// addressBlock: dpcssys_dpcs0_rdpcstx4_dispdec
// base address: 0xd80
#define regRDPCSTX4_RDPCSTX_CNTL                                                                        0x2c90
#define regRDPCSTX4_RDPCSTX_CNTL_BASE_IDX                                                               2
#define regRDPCSTX4_RDPCSTX_CLOCK_CNTL                                                                  0x2c91
#define regRDPCSTX4_RDPCSTX_CLOCK_CNTL_BASE_IDX                                                         2
#define regRDPCSTX4_RDPCSTX_INTERRUPT_CONTROL                                                           0x2c92
#define regRDPCSTX4_RDPCSTX_INTERRUPT_CONTROL_BASE_IDX                                                  2
#define regRDPCSTX4_RDPCS_TX_CR_ADDR                                                                    0x2c94
#define regRDPCSTX4_RDPCS_TX_CR_ADDR_BASE_IDX                                                           2
#define regRDPCSTX4_RDPCS_TX_CR_DATA                                                                    0x2c95
#define regRDPCSTX4_RDPCS_TX_CR_DATA_BASE_IDX                                                           2
#define regRDPCSTX4_RDPCSTX_DMCU_DPALT_DIS_BLOCK_REG                                                    0x2c9c
#define regRDPCSTX4_RDPCSTX_DMCU_DPALT_DIS_BLOCK_REG_BASE_IDX                                           2
#define regRDPCSTX4_RDPCSTX_DEBUG_CONFIG                                                                0x2c9d
#define regRDPCSTX4_RDPCSTX_DEBUG_CONFIG_BASE_IDX                                                       2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL0                                                                   0x2ca0
#define regRDPCSTX4_RDPCSTX_PHY_CNTL0_BASE_IDX                                                          2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL1                                                                   0x2ca1
#define regRDPCSTX4_RDPCSTX_PHY_CNTL2                                                                   0x2ca2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL2_BASE_IDX                                                          2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL3                                                                   0x2ca3
#define regRDPCSTX4_RDPCSTX_PHY_CNTL3_BASE_IDX                                                          2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL4                                                                   0x2ca4
#define regRDPCSTX4_RDPCSTX_PHY_CNTL4_BASE_IDX                                                          2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL5                                                                   0x2ca5
#define regRDPCSTX4_RDPCSTX_PHY_CNTL5_BASE_IDX                                                          2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL6                                                                   0x2ca6
#define regRDPCSTX4_RDPCSTX_PHY_CNTL6_BASE_IDX                                                          2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL7                                                                   0x2ca7
#define regRDPCSTX4_RDPCSTX_PHY_CNTL7_BASE_IDX                                                          2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL8                                                                   0x2ca8
#define regRDPCSTX4_RDPCSTX_PHY_CNTL8_BASE_IDX                                                          2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL9                                                                   0x2ca9
#define regRDPCSTX4_RDPCSTX_PHY_CNTL9_BASE_IDX                                                          2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL10                                                                  0x2caa
#define regRDPCSTX4_RDPCSTX_PHY_CNTL10_BASE_IDX                                                         2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL11                                                                  0x2cab
#define regRDPCSTX4_RDPCSTX_PHY_CNTL11_BASE_IDX                                                         2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL12                                                                  0x2cac
#define regRDPCSTX4_RDPCSTX_PHY_CNTL12_BASE_IDX                                                         2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL13                                                                  0x2cad
#define regRDPCSTX4_RDPCSTX_PHY_CNTL13_BASE_IDX                                                         2
#define regRDPCSTX4_RDPCSTX_PHY_CNTL14                                                                  0x2cae
#define regRDPCSTX4_RDPCSTX_PHY_CNTL14_BASE_IDX                                                         2
#define regRDPCSTX4_RDPCSTX_PHY_FUSE0                                                                   0x2caf
#define regRDPCSTX4_RDPCSTX_PHY_FUSE0_BASE_IDX                                                          2
#define regRDPCSTX4_RDPCSTX_PHY_FUSE1                                                                   0x2cb0
#define regRDPCSTX4_RDPCSTX_PHY_FUSE1_BASE_IDX                                                          2
#define regRDPCSTX4_RDPCSTX_PHY_FUSE2                                                                   0x2cb1
#define regRDPCSTX4_RDPCSTX_PHY_FUSE2_BASE_IDX                                                          2
#define regRDPCSTX4_RDPCSTX_PHY_FUSE3                                                                   0x2cb2
#define regRDPCSTX4_RDPCSTX_PHY_FUSE3_BASE_IDX                                                          2
#define regRDPCSTX4_RDPCSTX_PHY_RX_LD_VAL                                                               0x2cb3
#define regRDPCSTX4_RDPCSTX_PHY_RX_LD_VAL_BASE_IDX                                                      2


// addressBlock: dpcssys_dcio_dcio_dispdec
// base address: 0x0
#define regDC_GENERICA                                                                                  0x2868
#define regDC_GENERICA_BASE_IDX                                                                         2
#define regDC_GENERICB                                                                                  0x2869
#define regDC_GENERICB_BASE_IDX                                                                         2
#define regUNIPHYA_CHANNEL_XBAR_CNTL                                                                    0x286e
#define regUNIPHYA_CHANNEL_XBAR_CNTL_BASE_IDX                                                           2
#define regUNIPHYB_CHANNEL_XBAR_CNTL                                                                    0x2870
#define regUNIPHYB_CHANNEL_XBAR_CNTL_BASE_IDX                                                           2
#define regUNIPHYC_CHANNEL_XBAR_CNTL                                                                    0x2872
#define regUNIPHYC_CHANNEL_XBAR_CNTL_BASE_IDX                                                           2
#define regUNIPHYD_CHANNEL_XBAR_CNTL                                                                    0x2874
#define regUNIPHYD_CHANNEL_XBAR_CNTL_BASE_IDX                                                           2
#define regUNIPHYE_CHANNEL_XBAR_CNTL                                                                    0x2876
#define regUNIPHYE_CHANNEL_XBAR_CNTL_BASE_IDX                                                           2
#define regDC_PINSTRAPS                                                                                 0x2880
#define regDC_PINSTRAPS_BASE_IDX                                                                        2


// addressBlock: dpcssys_dcio_dcio_chip_dispdec
// base address: 0x0
#define regDC_GPIO_GENERIC_MASK                                                                         0x28c8
#define regDC_GPIO_GENERIC_MASK_BASE_IDX                                                                2
#define regDC_GPIO_GENERIC_A                                                                            0x28c9
#define regDC_GPIO_GENERIC_A_BASE_IDX                                                                   2
#define regDC_GPIO_GENERIC_EN                                                                           0x28ca
#define regDC_GPIO_GENERIC_EN_BASE_IDX                                                                  2
#define regDC_GPIO_GENERIC_Y                                                                            0x28cb
#define regDC_GPIO_GENERIC_Y_BASE_IDX                                                                   2
#define regDC_GPIO_DDC1_MASK                                                                            0x28d0
#define regDC_GPIO_DDC1_MASK_BASE_IDX                                                                   2
#define regDC_GPIO_DDC1_A                                                                               0x28d1
#define regDC_GPIO_DDC1_A_BASE_IDX                                                                      2
#define regDC_GPIO_DDC1_EN                                                                              0x28d2
#define regDC_GPIO_DDC1_EN_BASE_IDX                                                                     2
#define regDC_GPIO_DDC1_Y                                                                               0x28d3
#define regDC_GPIO_DDC1_Y_BASE_IDX                                                                      2
#define regDC_GPIO_DDC2_MASK                                                                            0x28d4
#define regDC_GPIO_DDC2_MASK_BASE_IDX                                                                   2
#define regDC_GPIO_DDC2_A                                                                               0x28d5
#define regDC_GPIO_DDC2_A_BASE_IDX                                                                      2
#define regDC_GPIO_DDC2_EN                                                                              0x28d6
#define regDC_GPIO_DDC2_EN_BASE_IDX                                                                     2
#define regDC_GPIO_DDC2_Y                                                                               0x28d7
#define regDC_GPIO_DDC2_Y_BASE_IDX                                                                      2
#define regDC_GPIO_DDC3_MASK                                                                            0x28d8
#define regDC_GPIO_DDC3_MASK_BASE_IDX                                                                   2
#define regDC_GPIO_DDC3_A                                                                               0x28d9
#define regDC_GPIO_DDC3_A_BASE_IDX                                                                      2
#define regDC_GPIO_DDC3_EN                                                                              0x28da
#define regDC_GPIO_DDC3_EN_BASE_IDX                                                                     2
#define regDC_GPIO_DDC3_Y                                                                               0x28db
#define regDC_GPIO_DDC3_Y_BASE_IDX                                                                      2
#define regDC_GPIO_DDC4_MASK                                                                            0x28dc
#define regDC_GPIO_DDC4_MASK_BASE_IDX                                                                   2
#define regDC_GPIO_DDC4_A                                                                               0x28dd
#define regDC_GPIO_DDC4_A_BASE_IDX                                                                      2
#define regDC_GPIO_DDC4_EN                                                                              0x28de
#define regDC_GPIO_DDC4_EN_BASE_IDX                                                                     2
#define regDC_GPIO_DDC4_Y                                                                               0x28df
#define regDC_GPIO_DDC4_Y_BASE_IDX                                                                      2
#define regDC_GPIO_DDC5_MASK                                                                            0x28e0
#define regDC_GPIO_DDC5_MASK_BASE_IDX                                                                   2
#define regDC_GPIO_DDC5_A                                                                               0x28e1
#define regDC_GPIO_DDC5_A_BASE_IDX                                                                      2
#define regDC_GPIO_DDC5_EN                                                                              0x28e2
#define regDC_GPIO_DDC5_EN_BASE_IDX                                                                     2
#define regDC_GPIO_DDC5_Y                                                                               0x28e3
#define regDC_GPIO_DDC5_Y_BASE_IDX                                                                      2
#define regDC_GPIO_DDCVGA_MASK                                                                          0x28e8
#define regDC_GPIO_DDCVGA_MASK_BASE_IDX                                                                 2
#define regDC_GPIO_DDCVGA_A                                                                             0x28e9
#define regDC_GPIO_DDCVGA_A_BASE_IDX                                                                    2
#define regDC_GPIO_DDCVGA_EN                                                                            0x28ea
#define regDC_GPIO_DDCVGA_EN_BASE_IDX                                                                   2
#define regDC_GPIO_DDCVGA_Y                                                                             0x28eb
#define regDC_GPIO_DDCVGA_Y_BASE_IDX                                                                    2
#define regDC_GPIO_GENLK_A                                                                              0x28f1
#define regDC_GPIO_GENLK_A_BASE_IDX                                                                     2
#define regDC_GPIO_HPD_MASK                                                                             0x28f4
#define regDC_GPIO_HPD_MASK_BASE_IDX                                                                    2
#define regDC_GPIO_HPD_A                                                                                0x28f5
#define regDC_GPIO_HPD_A_BASE_IDX                                                                       2
#define regDC_GPIO_HPD_EN                                                                               0x28f6
#define regDC_GPIO_HPD_EN_BASE_IDX                                                                      2
#define regDC_GPIO_HPD_Y                                                                                0x28f7
#define regDC_GPIO_HPD_Y_BASE_IDX                                                                       2
#define regPHY_AUX_CNTL                                                                                 0x28ff
#define regPHY_AUX_CNTL_BASE_IDX                                                                        2
#define regDC_GPIO_AUX_CTRL_5                                                                           0x291d
#define regDC_GPIO_AUX_CTRL_5_BASE_IDX                                                                  2


// addressBlock: dpcssys_dcio_dcio_uniphy1_dispdec
// base address: 0x360


// addressBlock: dpcssys_dcio_dcio_uniphy2_dispdec
// base address: 0x6c0


// addressBlock: dpcssys_dcio_dcio_uniphy3_dispdec
// base address: 0xa20


// addressBlock: dpcssys_dcio_dcio_uniphy4_dispdec
// base address: 0xd80


// addressBlock: dpcssys_cr0_rdpcstxcrind
// base address: 0x0


// addressBlock: dpcssys_cr1_rdpcstxcrind
// base address: 0x0


// addressBlock: dpcssys_cr2_rdpcstxcrind
// base address: 0x0


// addressBlock: dpcssys_cr3_rdpcstxcrind
// base address: 0x0


// addressBlock: dpcssys_cr4_rdpcstxcrind
// base address: 0x0

//RDPCSPIPE0_RDPCSPIPE_PHY_CNTL6
#define RDPCSPIPE0_RDPCSPIPE_PHY_CNTL6__RDPCS_PHY_DPALT_DP4__SHIFT                                            0x10
#define RDPCSPIPE0_RDPCSPIPE_PHY_CNTL6__RDPCS_PHY_DPALT_DISABLE__SHIFT                                        0x11
#define RDPCSPIPE0_RDPCSPIPE_PHY_CNTL6__RDPCS_PHY_DPALT_DISABLE_ACK__SHIFT                                    0x12
#define RDPCSPIPE0_RDPCSPIPE_PHY_CNTL6__RDPCS_PHY_DPALT_DP4_MASK                                              0x00010000L
#define RDPCSPIPE0_RDPCSPIPE_PHY_CNTL6__RDPCS_PHY_DPALT_DISABLE_MASK                                          0x00020000L
#define RDPCSPIPE0_RDPCSPIPE_PHY_CNTL6__RDPCS_PHY_DPALT_DISABLE_ACK_MASK                                      0x00040000L

//RDPCSPIPE1_RDPCSPIPE_PHY_CNTL6

//[Note] Hack. RDPCSPIPE only has 2 instances.
#define regRDPCSPIPE0_RDPCSPIPE_PHY_CNTL6                                                              0x2d73
#define regRDPCSPIPE0_RDPCSPIPE_PHY_CNTL6_BASE_IDX                                                     2
#define regRDPCSPIPE1_RDPCSPIPE_PHY_CNTL6                                                              0x2e4b
#define regRDPCSPIPE1_RDPCSPIPE_PHY_CNTL6_BASE_IDX                                                     2
#define regRDPCSPIPE2_RDPCSPIPE_PHY_CNTL6                                                              0x2d73
#define regRDPCSPIPE2_RDPCSPIPE_PHY_CNTL6_BASE_IDX                                                     2
#define regRDPCSPIPE3_RDPCSPIPE_PHY_CNTL6                                                              0x2e4b
#define regRDPCSPIPE3_RDPCSPIPE_PHY_CNTL6_BASE_IDX                                                     2
#define regRDPCSPIPE4_RDPCSPIPE_PHY_CNTL6                                                              0x2d73
#define regRDPCSPIPE4_RDPCSPIPE_PHY_CNTL6_BASE_IDX                                                     2

#endif
