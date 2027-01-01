//! iwx: Intel Wi-Fi 6/6E AX200, AX201, AX210, AX211 and the 9560/9461/9462
//! CNVi parts of Qu platforms that run the same firmware.
//!
//! Ported from OpenBSD's if_iwx.c (ISC licence; Copyright (c) 2014, 2016
//! genua gmbh, 2014 Fixup Software Ltd., 2017, 2019, 2020 Stefan Sperling,
//! 2007-2010 Damien Bergamini; with BSD-licensed parts of Linux iwlwifi,
//! Copyright(c) 2017 Intel Deutschland GmbH, 2018-2019 Intel Corporation).
//! See LICENSE in this directory for the full notices.
//!
//! The firmware does scanning, channel timing and rate control. Frames are
//! 802.11 in both directions; FreeTNU's net80211 layer does authentication,
//! association and WPA2 (CCMP in software, no keys are given to the
//! firmware). The driver is polled from the timer tick: interrupts stay
//! disabled at the PCI level, which keeps it independent from the interrupt
//! controller setup of the machine.
//!
//! Firmware: the `iwx-firmware` package installs the images in
//! /lib/firmware/iwx; the driver loads them as soon as they appear, so
//! installing the package brings the interface up without a reboot.
mod layout;

use self::layout::{O, R, Z};
use super::{map_mmio, r32, w32, w8};
use crate::drivers::pci::{self, PciDevice};
use crate::mm::{phys_to_virt, pmm};
use crate::net::iface::NetDriver;
use crate::net::wlan::WlanDriver;
use alloc::{boxed::Box, collections::VecDeque, format, string::String, vec, vec::Vec};
use core::sync::atomic::{Ordering};

const PAGE: usize = 4096;
const RX_RING: usize = R::RX_MQ_RING_COUNT as usize;
const TX_RING: usize = R::TX_RING_COUNT as usize;
const CMD_QUEUE: usize = R::DQA_CMD_QUEUE as usize;
const MGMT_QUEUE: usize = CMD_QUEUE + 1;

#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Family { F22000, Ax210 }

/// Per-model settings (OpenBSD iwx_attach / iwx_dev_info_table).
struct Cfg {
    fw: &'static str,
    pnvm: Option<&'static str>,
    family: Family,
    integrated: bool,
    ltr_delay: u32,
    low_latency_xtal: bool,
    xtal_latency: u32,
    #[allow(dead_code)]
    uhb: bool,
}

/// PCI IDs handled by this driver.
pub fn supported(id: u16) -> bool {
    matches!(id, 0x2723 | 0x02f0 | 0x06f0 | 0xa0f0 | 0x34f0 | 0x3df0 | 0x4df0 | 0x43f0 | 0x2725 | 0x2726 | 0x51f0 | 0x51f1 | 0x54f0 | 0x7a70 | 0x7af0 | 0x7f70 | 0x7e40)
}

fn hw_rev_type(v: u32) -> u32 { (v & 0xfff0) >> 4 }
fn rf_type(v: u32) -> u32 { (v & 0x0fff000) >> 12 }

fn pick_cfg(pid: u16, subdev: u16, hw_rev: u32, rf_id: u32) -> Result<Cfg, &'static str> {
    let rf = rf_type(rf_id);
    let jf = rf == R::CFG_RF_TYPE_JF1 || rf == R::CFG_RF_TYPE_JF2;
    let qu = |jf_ok: bool| -> &'static str {
        let jf = jf && jf_ok;
        if hw_rev == R::CSR_HW_REV_TYPE_QU_C0 { if jf { "iwx-Qu-c0-jf-b0-77" } else { "iwx-Qu-c0-hr-b0-77" } }
        else if hw_rev == R::CSR_HW_REV_TYPE_QUZ { if jf { "iwx-QuZ-a0-jf-b0-77" } else { "iwx-QuZ-a0-hr-b0-77" } }
        else if jf { "iwx-Qu-b0-jf-b0-77" } else { "iwx-Qu-b0-hr-b0-77" }
    };
    let c = |fw, pnvm, family, integrated, ltr_delay, low_latency_xtal, xtal_latency, uhb| Cfg { fw, pnvm, family, integrated, ltr_delay, low_latency_xtal, xtal_latency, uhb };
    let d200 = R::SOC_FLAGS_LTR_APPLY_DELAY_200;
    let d1820 = R::SOC_FLAGS_LTR_APPLY_DELAY_1820;
    let d2500 = R::SOC_FLAGS_LTR_APPLY_DELAY_2500;
    let none = R::SOC_FLAGS_LTR_APPLY_DELAY_NONE;
    // AX211 and friends: the firmware follows the RF module that is fitted
    let so = |integrated: bool, ltr, lowlat, xtal, uhb| {
        let gf4 = matches!(subdev, 0x1691 | 0x1692 | 0x00b0);
        if rf == R::CFG_RF_TYPE_HR1 || rf == R::CFG_RF_TYPE_HR2 { c("iwx-so-a0-hr-b0-77", None, Family::Ax210, integrated, ltr, lowlat, xtal, false) }
        else if jf { c("iwx-so-a0-jf-b0-77", None, Family::Ax210, integrated, ltr, lowlat, xtal, false) }
        else if gf4 { c("iwx-so-a0-gf4-a0-77", Some("iwx-so-a0-gf4-a0.pnvm"), Family::Ax210, integrated, ltr, lowlat, xtal, uhb) }
        else { c("iwx-so-a0-gf-a0-77", Some("iwx-so-a0-gf-a0.pnvm"), Family::Ax210, integrated, ltr, lowlat, xtal, uhb) }
    };
    Ok(match pid {
        0x2723 => c("iwx-cc-a0-77", None, Family::F22000, false, none, false, 0, false),
        0x02f0 | 0x06f0 => {
            if hw_rev != R::CSR_HW_REV_TYPE_QUZ { return Err("unsupported AX201 variant (not QuZ)"); }
            c(if jf { "iwx-QuZ-a0-jf-b0-77" } else { "iwx-QuZ-a0-hr-b0-77" }, None, Family::F22000, true, d200, false, 500, false)
        }
        0xa0f0 => c(qu(true), None, Family::F22000, true, d200, false, 500, false),
        0x34f0 | 0x3df0 | 0x4df0 => c(qu(true), None, Family::F22000, true, d1820, false, 1820, false),
        0x43f0 => c(qu(true), None, Family::F22000, true, d2500, true, 12000, false),
        0x2725 => {
            if subdev == 0x0090 { so(false, none, false, 0, true) }
            else { c("iwx-ty-a0-gf-a0-77", Some("iwx-ty-a0-gf-a0.pnvm"), Family::Ax210, false, none, false, 0, true) }
        }
        0x2726 | 0x51f0 | 0x54f0 | 0x7af0 | 0x7f70 => so(false, none, false, 0, true),
        0x51f1 | 0x7a70 => so(true, d2500, true, 12000, false),
        0x7e40 => return Err("Meteor Lake (MA) adapters need the MLD firmware API, not ported yet"),
        _ => return Err("unknown adapter"),
    })
}

struct Dma { phys: u64, len: usize }

impl Dma {
    fn new(len: usize) -> Option<Dma> {
        let pages = (len.max(1) + PAGE - 1) / PAGE;
        let phys = pmm::alloc_contig(pages)?;
        Some(Dma { phys, len: pages * PAGE })
    }
    fn buf(&self) -> &'static mut [u8] { unsafe { core::slice::from_raw_parts_mut(phys_to_virt(self.phys), self.len) } }
    fn free(self) { for i in 0..self.len / PAGE { pmm::free(self.phys + (i * PAGE) as u64); } }
}

fn put8(b: &mut [u8], o: usize, v: u8) { b[o] = v; }
fn put16(b: &mut [u8], o: usize, v: u16) { b[o..o + 2].copy_from_slice(&v.to_le_bytes()); }
fn put32(b: &mut [u8], o: usize, v: u32) { b[o..o + 4].copy_from_slice(&v.to_le_bytes()); }
fn put64(b: &mut [u8], o: usize, v: u64) { b[o..o + 8].copy_from_slice(&v.to_le_bytes()); }
fn get16(b: &[u8], o: usize) -> u16 { u16::from_le_bytes([b[o], b[o + 1]]) }
fn get32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }

fn isset(bits: &[u32], n: u32) -> bool { bits.get((n / 32) as usize).map_or(false, |w| w & (1 << (n % 32)) != 0) }

/// The parsed firmware image (iwx_read_firmware).
struct Fw {
    sects: Vec<(u32, Vec<u8>)>,
    iml: Vec<u8>,
    pnvm: Vec<u8>,
    api: [u32; 8],
    capa: [u32; 8],
    cmd_ver: Vec<[u8; 4]>,
    phy_config: u32,
    n_scan_channels: u32,
    version: String,
}

fn parse_fw(raw: &[u8]) -> Result<Fw, &'static str> {
    if raw.len() < Z::TLV_UCODE_HEADER || get32(raw, 0) != 0 || get32(raw, 4) != R::TLV_UCODE_MAGIC { return Err("not an Intel firmware image"); }
    let ver = get32(raw, O::TLV_UCODE_HEADER__VER);
    let mut fw = Fw { sects: Vec::new(), iml: Vec::new(), pnvm: Vec::new(), api: [0; 8], capa: [0; 8], cmd_ver: Vec::new(), phy_config: 0, n_scan_channels: 40, version: format!("{}.{}.{}", (ver >> 24) & 0xff, (ver >> 8) & 0xff, ver & 0xff) };
    let mut p = Z::TLV_UCODE_HEADER;
    while p + 8 <= raw.len() {
        let (t, l) = (get32(raw, p), get32(raw, p + 4) as usize);
        p += 8;
        if p + l > raw.len() { return Err("firmware image truncated"); }
        let d = &raw[p..p + l];
        match t {
            R::UCODE_TLV_SEC_RT if l >= 4 => fw.sects.push((get32(d, 0), d[4..].to_vec())),
            R::UCODE_TLV_IML => fw.iml = d.to_vec(),
            R::UCODE_TLV_PNVM_DATA if fw.pnvm.is_empty() => fw.pnvm = d.to_vec(),
            R::UCODE_TLV_PHY_SKU if l == 4 => fw.phy_config = get32(d, 0),
            R::UCODE_TLV_N_SCAN_CHANNELS if l == 4 => fw.n_scan_channels = get32(d, 0).min(67),
            R::UCODE_TLV_API_CHANGES_SET if l == 8 => { let i = get32(d, 0) as usize; if i < 8 { fw.api[i] |= get32(d, 4); } }
            R::UCODE_TLV_ENABLED_CAPABILITIES if l == 8 => { let i = get32(d, 0) as usize; if i < 8 { fw.capa[i] |= get32(d, 4); } }
            R::UCODE_TLV_CMD_VERSIONS => { for c in d.chunks_exact(4) { fw.cmd_ver.push([c[0], c[1], c[2], c[3]]); } }
            R::UCODE_TLV_FW_VERSION if l == 12 => {
                let (a, b, c) = (get32(d, 0), get32(d, 4), get32(d, 8));
                fw.version = if a >= 35 { format!("{}.{:08x}.{}", a, b, c) } else { format!("{}.{}.{}", a, b, c) };
            }
            _ => {}
        }
        p += (l + 3) & !3;
    }
    if fw.sects.is_empty() { return Err("firmware image has no runtime sections"); }
    Ok(fw)
}

struct TxRing {
    desc: Dma,
    bc: Dma,
    slots: Vec<u64>, // one page per slot, allocated on first use
    cur: usize,
    cur_hw: usize,
    queued: usize,
}

impl TxRing {
    fn new(family: Family) -> Option<TxRing> {
        let bc = if family == Family::Ax210 { 2 * R::TFD_QUEUE_BC_SIZE_GEN3_AX210 as usize } else { Z::AGN_SCD_BC_TBL };
        Some(TxRing { desc: Dma::new(TX_RING * Z::TFH_TFD)?, bc: Dma::new(bc)?, slots: vec![0; TX_RING], cur: 0, cur_hw: 0, queued: 0 })
    }
    fn slot(&mut self, i: usize) -> Option<u64> {
        if self.slots[i] == 0 { self.slots[i] = pmm::alloc_zeroed()?; }
        Some(self.slots[i])
    }
    fn reset(&mut self) {
        self.desc.buf().fill(0);
        self.bc.buf().fill(0);
        self.cur = 0; self.cur_hw = 0; self.queued = 0;
    }
    fn free(self) {
        for s in self.slots { if s != 0 { pmm::free(s); } }
        self.desc.free(); self.bc.free();
    }
}

struct Rx { free: Dma, used: Dma, stat: Dma, bufs: Vec<u64>, cur: usize }

#[derive(Clone, Copy, PartialEq, Debug)]
enum St { NoFirmware, Failed, Ready }

#[derive(Default)]
struct Nvm { tx_ant: u8, rx_ant: u8, band5: bool, lar: bool }

struct Resp { idx: u8, flags: u8, data: Vec<u8> }

pub struct Iwx {
    pci: PciDevice,
    mmio: u64,
    cfg: Cfg,
    hw_rev: u32,
    hw_rf_id: u32,
    mac: [u8; 6],
    pcie_cap: u8,
    ltr_enabled: bool,
    st: St,
    why: String,
    next_try: u64,
    pending_since: u64,
    /// last "still not ready" line in the kernel log (every 30 s)
    last_report: u64,
    tries: u32,
    fw: Option<Fw>,
    /// PNVM file read before bring-up (AX210 family)
    pnvm_file: Option<Vec<u8>>,
    locks: u32,
    // DMA
    ctxt: Option<Dma>,
    scratch: Option<Dma>,
    prph_info: Option<Dma>,
    fw_dma: Vec<Dma>,
    paging: Vec<Dma>,
    iml: Option<Dma>,
    pnvm_dma: Vec<Dma>,
    rx: Option<Rx>,
    txq: Vec<TxRing>,
    // firmware state
    alive: Option<bool>,
    sku_id: [u32; 3],
    init_done: u32,
    resp: Option<Resp>,
    rate_v2: bool,
    nvm: Nvm,
    chans: Vec<(u8, bool)>,
    // association
    scanning: bool,
    scan_deadline: u64,
    phy_active: bool,
    mac_active: bool,
    binding_active: bool,
    sta_active: bool,
    queue_active: bool,
    te_active: bool,
    bssid: [u8; 6],
    channel: u8,
    beacon_int: u16,
    // traffic
    rxq: VecDeque<(Vec<u8>, i8, u8)>,
    rssi: i8,
    rx_chan: u8,
    errors: u32,
    lost: bool,
}

const INIT_COMPLETE: u32 = 1;
const PNVM_COMPLETE: u32 = 2;

fn now_ms() -> u64 { crate::arch::pit::uptime_ms() }
fn udelay(us: u64) { crate::arch::pit::udelay(us) }

fn fw_paths(name: &str) -> [String; 4] {
    [format!("{}/firmware/iwx/{}", crate::kmod::parts().unwrap_or("/lib"), name), format!("/lib/firmware/iwx/{}", name), format!("/usr/lib/firmware/iwx/{}", name), format!("/etc/firmware/{}", name)]
}

/// Firmware lookup from the timer interrupt: Err(true) while the files are
/// still being read in process context, Err(false) when none exists.
fn fw_file(name: &str) -> Result<Vec<u8>, bool> {
    let mut pending = false;
    for p in fw_paths(name).iter() {
        match crate::drivers::firmware::get(p) {
            crate::drivers::firmware::Fw::Ready(d) => { let v = (*d).clone(); crate::drivers::firmware::release(p); return Ok(v); }
            crate::drivers::firmware::Fw::Pending => pending = true,
            crate::drivers::firmware::Fw::Missing => {}
        }
    }
    Err(pending)
}


/// Set by the first wifi command: the adapter is brought up only then, so a
/// bring-up problem can never stop the machine from booting.
pub static WANTED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

pub fn attach(d: &PciDevice) -> Option<([u8; 6], Box<dyn NetDriver>)> {
    if crate::cmdline_arg("iwx").map_or(false, |v| v == "off") { crate::klog!("iwx: disabled on the command line"); return None; }
    let rd = |o: u8| pci::read32(d.bus, d.dev, d.func, o);
    let wr = |o: u8, v: u32| pci::write32(d.bus, d.dev, d.func, o, v);
    // memory space + bus master; INTx off: the driver is polled
    wr(0x04, (rd(0x04) | 0x6) | (1 << 10));
    // disable the RETRY_TIMEOUT register (0x41), as OpenBSD and Linux do
    wr(0x40, rd(0x40) & !0xff00);
    let bar0 = rd(0x10);
    let base = if bar0 & 0x6 == 0x4 { ((rd(0x14) as u64) << 32) | (bar0 & !0xf) as u64 } else { (bar0 & !0xf) as u64 };
    if base == 0 { crate::klog!("iwx: BAR0 not assigned by the firmware"); return None; }
    let mmio = map_mmio(base, 0x4000);
    // PCIe capability (for LTR)
    let mut cap = (rd(0x34) & 0xff) as u8;
    let mut pcie_cap = 0u8;
    for _ in 0..48 {
        if cap < 0x40 { break; }
        let v = rd(cap);
        if v & 0xff == 0x10 { pcie_cap = cap; break; }
        cap = ((v >> 8) & 0xfc) as u8;
    }
    let subdev = (rd(0x2c) >> 16) as u16;
    unsafe {
        w32(mmio + R::CSR_INT_MASK as u64, 0);
        w32(mmio + R::CSR_INT as u64, !0);
        w32(mmio + R::CSR_FH_INT_STATUS as u64, !0);
    }
    let raw_rev = unsafe { r32(mmio + R::CSR_HW_REV as u64) };
    if raw_rev == 0xffff_ffff { crate::klog!("iwx: device does not respond"); return None; }
    let hw_rev = (raw_rev & 0xfff0) | ((((raw_rev << 2) & 0xc) >> 2) << 2);
    let hw_rf_id = unsafe { r32(mmio + R::CSR_HW_RF_ID as u64) };
    let cfg = match pick_cfg(d.device, subdev, hw_rev_type(hw_rev) << 4 | (hw_rev & 0xf), hw_rf_id) {
        Ok(c) => c,
        Err(e) => { crate::klog!("iwx: {:04x}:{:04x} (subsystem {:04x}): {}", d.vendor, d.device, subdev, e); return None; }
    };
    let mut sc = Iwx {
        pci: *d, mmio, cfg, hw_rev, hw_rf_id, mac: [0; 6], pcie_cap, ltr_enabled: false,
        st: St::NoFirmware, why: String::new(), next_try: 0, pending_since: 0, last_report: 0, tries: 0, fw: None, pnvm_file: None, locks: 0,
        ctxt: None, scratch: None, prph_info: None, fw_dma: Vec::new(), paging: Vec::new(), iml: None, pnvm_dma: Vec::new(),
        rx: None, txq: Vec::new(), alive: None, sku_id: [0; 3], init_done: 0, resp: None, rate_v2: false,
        nvm: Nvm::default(), chans: Vec::new(), scanning: false, scan_deadline: 0,
        phy_active: false, mac_active: false, binding_active: false, sta_active: false, queue_active: false, te_active: false,
        bssid: [0; 6], channel: 0, beacon_int: 100, rxq: VecDeque::new(), rssi: -90, rx_chan: 0, errors: 0, lost: false,
    };
    // the MAC address lives in CSR registers once the clocks run
    if sc.apm_init() && sc.nic_lock() {
        let base = 0x380; // IWX_CSR_MAC_ADDR0_STRAP - 8
        let flip = |a0: u32, a1: u32| -> [u8; 6] { let (x, y) = (a0.to_le_bytes(), a1.to_le_bytes()); [x[3], x[2], x[1], x[0], y[1], y[0]] };
        let strap = flip(sc.rd(base + 8), sc.rd(base + 12));
        sc.mac = if mac_valid(&strap) { strap } else { flip(sc.rd(base), sc.rd(base + 4)) };
        sc.nic_unlock();
        sc.apm_stop();
    }
    if !mac_valid(&sc.mac) {
        // fall back to a stable locally administered address
        sc.mac = [0x02, 0x1e, 0x37, (d.device >> 8) as u8, d.device as u8, (d.bus ^ d.dev) as u8];
    }
    crate::klog!("iwx: Intel {} ({:04x}:{:04x}, hw rev {:#x}, rf {:#x}), firmware {}{}",
        model(d.device), d.vendor, d.device, hw_rev, hw_rf_id, sc.cfg.fw, sc.cfg.pnvm.map(|p| format!(" + {}", p)).unwrap_or_default());
    // the firmware is looked up later, from process context: at attach time
    // the root filesystem is not there yet
    sc.next_try = now_ms() + 3000;
    // interrupt causes (CSR_INT, masked by CSR_INT_MASK) arrive as MSI:
    // frames and command responses are processed right away; the timer
    // poll stays as the fallback
    let _ = crate::drivers::irq::request_msi(d, "iwx", |_| crate::net::poll(), 0);
    Some((sc.mac, Box::new(sc)))
}

fn model(id: u16) -> &'static str {
    match id {
        0x2723 => "Wi-Fi 6 AX200",
        0x2725 => "Wi-Fi 6E AX210",
        0x2726 | 0x51f0 | 0x51f1 | 0x54f0 | 0x7a70 | 0x7af0 | 0x7f70 => "Wi-Fi 6E AX211",
        0x7e40 => "Wi-Fi 6E AX210 (MA)",
        _ => "Wi-Fi 6 AX201 / 9560",
    }
}

fn mac_valid(a: &[u8; 6]) -> bool {
    *a != [0x02, 0xcc, 0xaa, 0xff, 0xee, 0x00] && *a != [0xff; 6] && *a != [0; 6] && a[0] & 1 == 0
}

impl Iwx {
    fn ax210(&self) -> bool { self.cfg.family >= Family::Ax210 }
    fn rd(&self, r: u32) -> u32 { unsafe { r32(self.mmio + r as u64) } }
    fn wr(&self, r: u32, v: u32) { unsafe { w32(self.mmio + r as u64, v) } }
    fn wr8(&self, r: u32, v: u8) { unsafe { w8(self.mmio + r as u64, v) } }
    fn setb(&self, r: u32, b: u32) { self.wr(r, self.rd(r) | b) }
    fn clrb(&self, r: u32, b: u32) { self.wr(r, self.rd(r) & !b) }

    fn poll_bit(&self, r: u32, bits: u32, mask: u32, mut timo: u64) -> bool {
        loop {
            if self.rd(r) & mask == bits & mask { return true; }
            if timo < 10 { return false; }
            timo -= 10;
            udelay(10);
        }
    }

    fn prph_mask(&self) -> u32 { if self.ax210() { 0x00ff_ffff } else { 0x000f_ffff } }
    fn rd_prph(&self, a: u32) -> u32 {
        self.wr(R::HBUS_TARG_PRPH_RADDR, (a & self.prph_mask()) | (3 << 24));
        crate::arch::cpu::dma_mb();
        self.rd(R::HBUS_TARG_PRPH_RDAT)
    }
    fn wr_prph(&self, a: u32, v: u32) {
        self.wr(R::HBUS_TARG_PRPH_WADDR, (a & self.prph_mask()) | (3 << 24));
        crate::arch::cpu::dma_mb();
        self.wr(R::HBUS_TARG_PRPH_WDAT, v);
    }
    fn umac_off(&self) -> u32 { if self.ax210() { 0x300000 } else { 0 } }
    fn wr_umac_prph(&self, a: u32, v: u32) { self.wr_prph(a + self.umac_off(), v) }

    fn nic_lock(&mut self) -> bool {
        if self.locks > 0 { self.locks += 1; return true; }
        self.setb(R::CSR_GP_CNTRL, R::CSR_GP_CNTRL_REG_FLAG_MAC_ACCESS_REQ);
        udelay(2);
        if self.poll_bit(R::CSR_GP_CNTRL, R::CSR_GP_CNTRL_REG_VAL_MAC_ACCESS_EN,
            R::CSR_GP_CNTRL_REG_FLAG_MAC_CLOCK_READY | R::CSR_GP_CNTRL_REG_FLAG_GOING_TO_SLEEP, 150_000) {
            self.locks += 1;
            return true;
        }
        crate::klog!("iwx: acquiring device failed");
        false
    }
    fn nic_unlock(&mut self) {
        if self.locks > 0 {
            self.locks -= 1;
            if self.locks == 0 { self.clrb(R::CSR_GP_CNTRL, R::CSR_GP_CNTRL_REG_FLAG_MAC_ACCESS_REQ); }
        }
    }
    fn set_bits_prph(&mut self, reg: u32, set: u32, keep: u32) -> bool {
        if !self.nic_lock() { return false; }
        let v = (self.rd_prph(reg) & keep) | set;
        self.wr_prph(reg, v);
        self.nic_unlock();
        true
    }

    // ---- power and reset (iwx_apm_init, iwx_start_hw, ...) ----

    fn apm_config(&mut self) {
        self.setb(R::CSR_GIO_REG, R::CSR_GIO_REG_VAL_L0S_DISABLED);
        if self.pcie_cap != 0 {
            let dcsr2 = pci::read32(self.pci.bus, self.pci.dev, self.pci.func, self.pcie_cap + 0x28);
            self.ltr_enabled = dcsr2 & (1 << 10) != 0;
        }
    }

    fn apm_init(&mut self) -> bool {
        self.setb(R::CSR_GIO_CHICKEN_BITS, R::CSR_GIO_CHICKEN_BITS_REG_BIT_L1A_NO_L0S_RX);
        self.setb(R::CSR_DBG_HPET_MEM_REG, R::CSR_DBG_HPET_MEM_REG_VAL);
        self.setb(R::CSR_HW_IF_CONFIG_REG, R::CSR_HW_IF_CONFIG_REG_BIT_HAP_WAKE_L1A);
        self.apm_config();
        self.setb(R::CSR_GP_CNTRL, R::CSR_GP_CNTRL_REG_FLAG_INIT_DONE);
        if !self.poll_bit(R::CSR_GP_CNTRL, R::CSR_GP_CNTRL_REG_FLAG_MAC_CLOCK_READY, R::CSR_GP_CNTRL_REG_FLAG_MAC_CLOCK_READY, 25_000) {
            crate::klog!("iwx: timeout waiting for clock stabilization");
            return false;
        }
        true
    }

    fn apm_stop(&mut self) {
        self.setb(R::CSR_DBG_LINK_PWR_MGMT_REG, R::CSR_RESET_LINK_PWR_MGMT_DISABLED);
        self.setb(R::CSR_HW_IF_CONFIG_REG, R::CSR_HW_IF_CONFIG_REG_PREPARE | R::CSR_HW_IF_CONFIG_REG_ENABLE_PME);
        udelay(1000);
        self.clrb(R::CSR_DBG_LINK_PWR_MGMT_REG, R::CSR_RESET_LINK_PWR_MGMT_DISABLED);
        udelay(5000);
        self.setb(R::CSR_RESET, R::CSR_RESET_REG_FLAG_STOP_MASTER);
        if !self.poll_bit(R::CSR_RESET, R::CSR_RESET_REG_FLAG_MASTER_DISABLED, R::CSR_RESET_REG_FLAG_MASTER_DISABLED, 100) {
            crate::klog!("iwx: timeout waiting for bus master to stop");
        }
        self.clrb(R::CSR_GP_CNTRL, R::CSR_GP_CNTRL_REG_FLAG_INIT_DONE);
    }

    fn set_hw_ready(&self) -> bool {
        self.setb(R::CSR_HW_IF_CONFIG_REG, R::CSR_HW_IF_CONFIG_REG_BIT_NIC_READY);
        let ok = self.poll_bit(R::CSR_HW_IF_CONFIG_REG, R::CSR_HW_IF_CONFIG_REG_BIT_NIC_READY, R::CSR_HW_IF_CONFIG_REG_BIT_NIC_READY, 50);
        if ok { self.setb(R::CSR_MBOX_SET_REG, R::CSR_MBOX_SET_REG_OS_ALIVE); }
        ok
    }

    fn prepare_card_hw(&self) -> bool {
        if self.set_hw_ready() { return true; }
        self.setb(R::CSR_DBG_LINK_PWR_MGMT_REG, R::CSR_RESET_LINK_PWR_MGMT_DISABLED);
        udelay(1000);
        let mut t = 0;
        for _ in 0..10 {
            self.setb(R::CSR_HW_IF_CONFIG_REG, R::CSR_HW_IF_CONFIG_REG_PREPARE);
            while t < 150_000 {
                if self.set_hw_ready() { return true; }
                udelay(200);
                t += 200;
            }
            udelay(25_000);
        }
        false
    }

    fn sw_reset(&self) {
        self.setb(R::CSR_RESET, R::CSR_RESET_REG_FLAG_SW_RESET);
        udelay(5000);
    }

    fn start_hw(&mut self) -> Result<(), &'static str> {
        self.step("hw: waking the card (NIC ready)");
        if !self.prepare_card_hw() { return Err("card not ready"); }
        self.step("hw: card ready, software reset");
        if self.cfg.family == Family::F22000 {
            let hpm = self.rd_prph(R::HPM_DEBUG);
            if hpm != 0xa5a5_a5a0 && hpm & R::PERSISTENCE_BIT != 0 {
                if self.rd_prph(R::PREG_PRPH_WPROT_22000) & R::PREG_WFPM_ACCESS != 0 { return Err("cannot clear the persistence bit"); }
                self.wr_prph(R::HPM_DEBUG, hpm & !R::PERSISTENCE_BIT);
            }
        }
        self.sw_reset();
        if self.cfg.family == Family::F22000 && self.cfg.integrated {
            self.setb(R::CSR_GP_CNTRL, R::CSR_GP_CNTRL_REG_FLAG_INIT_DONE);
            udelay(20);
            if !self.poll_bit(R::CSR_GP_CNTRL, R::CSR_GP_CNTRL_REG_FLAG_MAC_CLOCK_READY, R::CSR_GP_CNTRL_REG_FLAG_MAC_CLOCK_READY, 25_000) {
                return Err("timeout waiting for clock stabilization");
            }
            self.step("hw: forcing power gating (integrated CNVi)");
            // force power gating
            let all = !0u32;
            if !self.set_bits_prph(R::HPM_HIPM_GEN_CFG, R::HPM_HIPM_GEN_CFG_CR_FORCE_ACTIVE, all) { return Err("power gating"); }
            udelay(20);
            if !self.set_bits_prph(R::HPM_HIPM_GEN_CFG, R::HPM_HIPM_GEN_CFG_CR_PG_EN | R::HPM_HIPM_GEN_CFG_CR_SLP_EN, all) { return Err("power gating"); }
            udelay(20);
            if !self.set_bits_prph(R::HPM_HIPM_GEN_CFG, 0, !R::HPM_HIPM_GEN_CFG_CR_FORCE_ACTIVE) { return Err("power gating"); }
            self.sw_reset();
        }
        self.step("hw: power management init (APM)");
        if !self.apm_init() { return Err("APM init failed"); }
        self.step("hw: checking the radio switch (rfkill)");
        self.setb(R::CSR_GP_CNTRL, R::CSR_GP_CNTRL_REG_FLAG_RFKILL_WAKE_L1A_EN);
        if self.rd(R::CSR_GP_CNTRL) & R::CSR_GP_CNTRL_REG_FLAG_HW_RF_KILL_SW == 0 {
            return Err("radio is disabled by the hardware switch (rfkill); turn wireless on and it will start");
        }
        Ok(())
    }

    fn stop_device(&mut self) {
        self.wr(R::CSR_INT_MASK, 0);
        self.wr(R::CSR_INT, !0);
        self.wr(R::CSR_FH_INT_STATUS, !0);
        if self.nic_lock() {
            if self.ax210() { self.wr_umac_prph(R::RFH_RXF_DMA_CFG_GEN3, 0); } else { self.wr_prph(R::RFH_RXF_DMA_CFG, 0); }
            self.nic_unlock();
        }
        self.clrb(R::CSR_GP_CNTRL, R::CSR_GP_CNTRL_REG_FLAG_MAC_ACCESS_REQ);
        self.locks = 0;
        self.apm_stop();
        self.sw_reset();
        self.wr(R::CSR_INT_MASK, 0);
        self.wr(R::CSR_INT, !0);
        self.prepare_card_hw();
        self.free_dma();
        self.phy_active = false; self.mac_active = false; self.binding_active = false;
        self.sta_active = false; self.queue_active = false; self.te_active = false; self.scanning = false;
    }

    fn free_dma(&mut self) {
        for d in [self.ctxt.take(), self.scratch.take(), self.prph_info.take(), self.iml.take()].into_iter().flatten() { d.free(); }
        for d in self.fw_dma.drain(..).chain(self.paging.drain(..)).chain(self.pnvm_dma.drain(..)) { d.free(); }
        if let Some(rx) = self.rx.take() {
            rx.free.free(); rx.used.free(); rx.stat.free();
            for b in rx.bufs { pmm::free(b); }
        }
        for t in self.txq.drain(..) { t.free(); }
    }

    fn alloc_rings(&mut self) -> Result<(), &'static str> {
        let ax = self.ax210();
        let free = Dma::new(RX_RING * if ax { Z::RX_TRANSFER_DESC } else { 8 }).ok_or("out of memory")?;
        let used = Dma::new(RX_RING * if ax { Z::RX_COMPLETION_DESC } else { 4 }).ok_or("out of memory")?;
        let stat = Dma::new(16).ok_or("out of memory")?;
        let mut bufs = Vec::with_capacity(RX_RING);
        for _ in 0..RX_RING { bufs.push(pmm::alloc_zeroed().ok_or("out of memory")?); }
        let rx = Rx { free, used, stat, bufs, cur: 0 };
        for i in 0..RX_RING { Self::rx_desc(ax, &rx, i); }
        self.rx = Some(rx);
        for _ in 0..2 { let r = TxRing::new(self.cfg.family).ok_or("out of memory")?; self.txq.push(r); }
        self.ctxt = Some(Dma::new(if ax { Z::CONTEXT_INFO_GEN3 } else { Z::CONTEXT_INFO }).ok_or("out of memory")?);
        if ax {
            self.scratch = Some(Dma::new(Z::PRPH_SCRATCH).ok_or("out of memory")?);
            self.prph_info = Some(Dma::new(PAGE).ok_or("out of memory")?);
        }
        Ok(())
    }

    fn rx_desc(ax: bool, rx: &Rx, i: usize) {
        let b = rx.free.buf();
        if ax {
            let o = i * Z::RX_TRANSFER_DESC;
            put16(b, o + O::RX_TRANSFER_DESC__RBID, i as u16);
            put64(b, o + O::RX_TRANSFER_DESC__ADDR, rx.bufs[i]);
        } else {
            put64(b, i * 8, rx.bufs[i] | (i as u64 & 0xfff));
        }
    }

    // ---- firmware loading (iwx_ctxt_info_init, iwx_ctxt_info_gen3_init) ----

    fn init_fw_sections(&mut self, dram: &mut [u8], dram_off: usize) -> Result<(), &'static str> {
        let fw = self.fw.as_ref().ok_or("no firmware")?;
        let sep = |d: u32| d == R::CPU1_CPU2_SEPARATOR_SECTION || d == R::PAGING_SEPARATOR_SECTION;
        let count = |start: usize| fw.sects[start.min(fw.sects.len())..].iter().take_while(|s| !sep(s.0)).count();
        let lmac = count(0);
        let umac = count(lmac + 1);
        let paging = count(lmac + umac + 2);
        let mut fw_dma = Vec::new();
        let mut paging_dma = Vec::new();
        let copy = |data: &[u8]| -> Result<Dma, &'static str> {
            let d = Dma::new(data.len()).ok_or("out of memory for firmware sections")?;
            d.buf()[..data.len()].copy_from_slice(data);
            Ok(d)
        };
        for i in 0..lmac {
            let d = copy(&fw.sects[i].1)?;
            put64(dram, dram_off + O::CONTEXT_INFO_DRAM__LMAC_IMG + 8 * i, d.phys);
            fw_dma.push(d);
        }
        for i in 0..umac {
            let d = copy(&fw.sects[lmac + 1 + i].1)?;
            put64(dram, dram_off + O::CONTEXT_INFO_DRAM__UMAC_IMG + 8 * i, d.phys);
            fw_dma.push(d);
        }
        for i in 0..paging {
            let d = copy(&fw.sects[lmac + umac + 2 + i].1)?;
            put64(dram, dram_off + O::CONTEXT_INFO_DRAM__VIRTUAL_IMG + 8 * i, d.phys);
            paging_dma.push(d);
        }
        self.fw_dma = fw_dma;
        self.paging = paging_dma;
        Ok(())
    }

    fn set_ltr(&mut self) {
        let val = R::CSR_LTR_LONG_VAL_AD_NO_SNOOP_REQ
            | ((R::CSR_LTR_LONG_VAL_AD_SCALE_USEC << R::CSR_LTR_LONG_VAL_AD_NO_SNOOP_SCALE_SHIFT) & R::CSR_LTR_LONG_VAL_AD_NO_SNOOP_SCALE_MASK)
            | ((250 << R::CSR_LTR_LONG_VAL_AD_NO_SNOOP_VAL_SHIFT) & R::CSR_LTR_LONG_VAL_AD_NO_SNOOP_VAL_MASK)
            | R::CSR_LTR_LONG_VAL_AD_SNOOP_REQ
            | ((R::CSR_LTR_LONG_VAL_AD_SCALE_USEC << R::CSR_LTR_LONG_VAL_AD_SNOOP_SCALE_SHIFT) & R::CSR_LTR_LONG_VAL_AD_SNOOP_SCALE_MASK)
            | (250 & R::CSR_LTR_LONG_VAL_AD_SNOOP_VAL);
        if !self.cfg.integrated {
            self.wr(R::CSR_LTR_LONG_VAL_AD, val);
        } else if self.cfg.family == Family::F22000 {
            self.wr_prph(R::HPM_MAC_LTR_CSR, R::HPM_MAC_LRT_ENABLE_ALL);
            self.wr_prph(R::HPM_UMAC_LTR, val);
        }
    }

    fn ctxt_info_init(&mut self) -> Result<(), &'static str> {
        let ctxt = self.ctxt.as_ref().ok_or("no context")?;
        let (cphys, c) = (ctxt.phys, ctxt.buf());
        c.fill(0);
        let rx = self.rx.as_ref().ok_or("no rx ring")?;
        let (free, used, stat) = (rx.free.phys, rx.used.phys, rx.stat.phys);
        let cmdq = self.txq[CMD_QUEUE].desc.phys;
        put16(c, O::CONTEXT_INFO__VERSION__MAC_ID, self.rd(R::CSR_HW_REV) as u16);
        put16(c, O::CONTEXT_INFO__VERSION__VERSION, 0);
        put16(c, O::CONTEXT_INFO__VERSION__SIZE, (Z::CONTEXT_INFO / 4) as u16);
        let rb_cb = (R::MQ_RX_TABLE_SIZE as u32).trailing_zeros();
        put32(c, O::CONTEXT_INFO__CONTROL__CONTROL_FLAGS, R::CTXT_INFO_TFD_FORMAT_LONG | (rb_cb << R::CTXT_INFO_RB_CB_SIZE_POS) | (R::CTXT_INFO_RB_SIZE_4K << R::CTXT_INFO_RB_SIZE_POS));
        put64(c, O::CONTEXT_INFO__RBD_CFG__FREE_RBD_ADDR, free);
        put64(c, O::CONTEXT_INFO__RBD_CFG__USED_RBD_ADDR, used);
        put64(c, O::CONTEXT_INFO__RBD_CFG__STATUS_WR_PTR, stat);
        put64(c, O::CONTEXT_INFO__HCMD_CFG__CMD_QUEUE_ADDR, cmdq);
        put8(c, O::CONTEXT_INFO__HCMD_CFG__CMD_QUEUE_SIZE, (TX_RING as u32).trailing_zeros() as u8 - 3);
        self.init_fw_sections(c, O::CONTEXT_INFO__DRAM)?;
        self.wr(R::CSR_CTXT_INFO_BA, cphys as u32);
        self.wr(R::CSR_CTXT_INFO_BA + 4, (cphys >> 32) as u32);
        if !self.nic_lock() { return Err("device busy"); }
        self.set_ltr();
        self.wr_prph(R::UREG_CPU_INIT_RUN, 1);
        self.nic_unlock();
        Ok(())
    }

    fn ctxt_info_gen3_init(&mut self) -> Result<(), &'static str> {
        let iml_src = self.fw.as_ref().map(|f| f.iml.clone()).unwrap_or_default();
        if iml_src.is_empty() { return Err("no image loader in the firmware file"); }
        let iml = Dma::new(iml_src.len()).ok_or("out of memory")?;
        iml.buf()[..iml_src.len()].copy_from_slice(&iml_src);
        let scratch = self.scratch.as_ref().ok_or("no scratch")?;
        let (sphys, s) = (scratch.phys, scratch.buf());
        s.fill(0);
        let rx = self.rx.as_ref().ok_or("no rx ring")?;
        let (free, used, stat) = (rx.free.phys, rx.used.phys, rx.stat.phys);
        let info = self.prph_info.as_ref().ok_or("no prph info")?.phys;
        let cmdq = self.txq[CMD_QUEUE].desc.phys;
        put16(s, O::PRPH_SCRATCH__CTRL_CFG__VERSION__MAC_ID, self.rd(R::CSR_HW_REV) as u16);
        put16(s, O::PRPH_SCRATCH__CTRL_CFG__VERSION__SIZE, (Z::PRPH_SCRATCH / 4) as u16);
        put32(s, O::PRPH_SCRATCH__CTRL_CFG__CONTROL__CONTROL_FLAGS, R::PRPH_SCRATCH_RB_SIZE_4K | R::PRPH_SCRATCH_MTR_MODE | (R::PRPH_MTR_FORMAT_256B & R::PRPH_SCRATCH_MTR_FORMAT));
        put64(s, O::PRPH_SCRATCH__CTRL_CFG__RBD_CFG__FREE_RBD_ADDR, free);
        self.init_fw_sections(s, O::PRPH_SCRATCH__DRAM)?;
        let ctxt = self.ctxt.as_ref().ok_or("no context")?;
        let (cphys, c) = (ctxt.phys, ctxt.buf());
        c.fill(0);
        put64(c, O::CONTEXT_INFO_GEN3__PRPH_INFO_BASE_ADDR, info);
        put64(c, O::CONTEXT_INFO_GEN3__PRPH_SCRATCH_BASE_ADDR, sphys);
        put32(c, O::CONTEXT_INFO_GEN3__PRPH_SCRATCH_SIZE, Z::PRPH_SCRATCH as u32);
        put64(c, O::CONTEXT_INFO_GEN3__CR_HEAD_IDX_ARR_BASE_ADDR, stat);
        put64(c, O::CONTEXT_INFO_GEN3__TR_TAIL_IDX_ARR_BASE_ADDR, info + (PAGE / 2) as u64);
        put64(c, O::CONTEXT_INFO_GEN3__CR_TAIL_IDX_ARR_BASE_ADDR, info + (3 * PAGE / 4) as u64);
        put64(c, O::CONTEXT_INFO_GEN3__MTR_BASE_ADDR, cmdq);
        put64(c, O::CONTEXT_INFO_GEN3__MCR_BASE_ADDR, used);
        put16(c, O::CONTEXT_INFO_GEN3__MTR_SIZE, (TX_RING as u32).trailing_zeros() as u16 - 3);
        put16(c, O::CONTEXT_INFO_GEN3__MCR_SIZE, (R::MQ_RX_TABLE_SIZE as u32).trailing_zeros() as u16);
        self.wr(R::CSR_CTXT_INFO_ADDR, cphys as u32);
        self.wr(R::CSR_CTXT_INFO_ADDR + 4, (cphys >> 32) as u32);
        self.wr(R::CSR_IML_DATA_ADDR, iml.phys as u32);
        self.wr(R::CSR_IML_DATA_ADDR + 4, (iml.phys >> 32) as u32);
        self.wr(R::CSR_IML_SIZE_ADDR, iml_src.len() as u32);
        self.iml = Some(iml);
        self.setb(R::CSR_CTXT_INFO_BOOT_CTRL, R::CSR_AUTO_FUNC_BOOT_ENA);
        if !self.nic_lock() { return Err("device busy"); }
        self.set_ltr();
        self.wr_umac_prph(R::UREG_CPU_INIT_RUN, 1);
        self.nic_unlock();
        Ok(())
    }

    fn nic_config(&self) {
        let pc = self.fw.as_ref().map_or(0, |f| f.phy_config);
        let typ = (pc & R::FW_PHY_CFG_RADIO_TYPE) >> R::FW_PHY_CFG_RADIO_TYPE_POS;
        let step = (pc & R::FW_PHY_CFG_RADIO_STEP) >> R::FW_PHY_CFG_RADIO_STEP_POS;
        let dash = (pc & R::FW_PHY_CFG_RADIO_DASH) >> R::FW_PHY_CFG_RADIO_DASH_POS;
        let mut v = ((self.hw_rev & 0xc) >> 2) << R::CSR_HW_IF_CONFIG_REG_POS_MAC_STEP;
        v |= (self.hw_rev & 0x3) << R::CSR_HW_IF_CONFIG_REG_POS_MAC_DASH;
        v |= typ << R::CSR_HW_IF_CONFIG_REG_POS_PHY_TYPE;
        v |= step << R::CSR_HW_IF_CONFIG_REG_POS_PHY_STEP;
        v |= dash << R::CSR_HW_IF_CONFIG_REG_POS_PHY_DASH;
        let mask = R::CSR_HW_IF_CONFIG_REG_MSK_MAC_DASH | R::CSR_HW_IF_CONFIG_REG_MSK_MAC_STEP | R::CSR_HW_IF_CONFIG_REG_MSK_PHY_STEP
            | R::CSR_HW_IF_CONFIG_REG_MSK_PHY_DASH | R::CSR_HW_IF_CONFIG_REG_MSK_PHY_TYPE | R::CSR_HW_IF_CONFIG_REG_BIT_RADIO_SI | R::CSR_HW_IF_CONFIG_REG_BIT_MAC_SI;
        self.wr(R::CSR_HW_IF_CONFIG_REG, (self.rd(R::CSR_HW_IF_CONFIG_REG) & !mask) | v);
    }

    /// Checks the interrupt cause register (we poll it) and the RX ring.
    fn service(&mut self) {
        if self.rx.is_none() { return; }
        let r1 = self.rd(R::CSR_INT);
        if r1 == 0xffff_ffff || r1 & 0xffff_fff0 == 0xa5a5_a5a0 {
            if self.st == St::Ready { self.fail("device stopped responding (removed or powered down)"); }
            return;
        }
        if r1 != 0 {
            self.wr(R::CSR_INT, r1);
            if r1 & (R::CSR_INT_BIT_FH_RX | R::CSR_INT_BIT_SW_RX) != 0 { self.wr(R::CSR_FH_INT_STATUS, R::CSR_FH_INT_RX_MASK); }
            if r1 & R::CSR_INT_BIT_ALIVE != 0 {
                // the firmware has configured the RFH: hand it the RX buffers
                let ax = self.ax210();
                if let Some(rx) = self.rx.as_ref() { for i in 0..RX_RING { Self::rx_desc(ax, rx, i); } }
                crate::arch::cpu::dma_mb();
                self.wr(R::RFH_Q0_FRBDCB_WIDX_TRG, 8);
            }
            if r1 & R::CSR_INT_BIT_RF_KILL != 0 && self.rd(R::CSR_GP_CNTRL) & R::CSR_GP_CNTRL_REG_FLAG_HW_RF_KILL_SW == 0 && self.st == St::Ready {
                self.fail("radio switched off (rfkill)");
                return;
            }
            if r1 & R::CSR_INT_BIT_SW_ERR != 0 { self.fail("firmware error"); return; }
            if r1 & R::CSR_INT_BIT_HW_ERR != 0 { self.fail("hardware error"); return; }
        }
        self.rx_ring();
    }

    fn fail(&mut self, why: &str) {
        crate::klog!("iwx: {}, restarting the adapter", why);
        self.why = String::from(why);
        self.errors += 1;
        self.lost = true;
        self.stop_device();
        self.st = St::Failed;
        self.next_try = now_ms() + if self.errors > 5 { 60_000 } else { 2_000 };
    }

    fn rx_ring(&mut self) {
        let ax = self.ax210();
        let Some(rx) = self.rx.as_ref() else { return };
        let hw = (get16(rx.stat.buf(), 0) & 0xfff) as usize & (RX_RING - 1);
        let mut cur = rx.cur;
        if cur == hw { return; }
        while cur != hw {
            let buf = self.rx.as_ref().unwrap().bufs[cur];
            let data = unsafe { core::slice::from_raw_parts(phys_to_virt(buf), PAGE) };
            self.rx_pkts(data, ax);
            cur = (cur + 1) % RX_RING;
        }
        if let Some(rx) = self.rx.as_mut() { rx.cur = cur; }
        let w = if hw == 0 { RX_RING - 1 } else { hw - 1 };
        crate::arch::cpu::dma_mb();
        self.wr(R::RFH_Q0_FRBDCB_WIDX_TRG, (w & !7) as u32);
    }

    fn rx_pkts(&mut self, data: &[u8], ax: bool) {
        let mut off = 0;
        while off + 8 < PAGE {
            let lnf = get32(data, off);
            let (code0, group, idx, qid) = (data[off + 4], data[off + 5], data[off + 6], data[off + 7]);
            if (qid & 0x7f == 0 && idx == 0 && code0 == 0) || lnf == R::FH_RSCSR_FRAME_INVALID { break; }
            let len = 4 + (lnf & R::FH_RSCSR_FRAME_SIZE_MSK) as usize;
            if len < 8 || len > PAGE - off { break; }
            // legacy (group 0) commands are sent in LONG_GROUP: map both back
            let code = if group as u32 == R::LONG_GROUP { code0 as u32 } else { ((group as u32) << 8) | code0 as u32 };
            let payload = &data[off + 8..off + len];
            self.rx_pkt(code, group, idx, qid, payload);
            off += (len + 63) & !63;
            if ax { break; }
        }
    }

    fn rx_pkt(&mut self, code: u32, flags: u8, idx: u8, qid: u8, p: &[u8]) {
        let wide = |g: u32, c: u32| (g << 8) | c;
        match code {
            c if c == R::REPLY_RX_MPDU_CMD => self.rx_mpdu(p),
            c if c == R::ALIVE => {
                let ok = |st: u16| st == R::ALIVE_STATUS_OK as u16;
                let n = p.len();
                if n == Z::ALIVE_RESP_V6 || n == Z::ALIVE_RESP_V5 {
                    let o = if n == Z::ALIVE_RESP_V6 { O::ALIVE_RESP_V6__SKU_ID } else { O::ALIVE_RESP_V5__SKU_ID };
                    self.sku_id = [get32(p, o), get32(p, o + 4), get32(p, o + 8)];
                    self.alive = Some(ok(get16(p, 0)));
                } else if n == Z::ALIVE_RESP_V4 {
                    self.alive = Some(ok(get16(p, 0)));
                } else {
                    self.alive = Some(false);
                }
            }
            c if c == R::INIT_COMPLETE_NOTIF => self.init_done |= INIT_COMPLETE,
            c if c == wide(R::REGULATORY_AND_NVM_GROUP, R::PNVM_INIT_COMPLETE) => self.init_done |= PNVM_COMPLETE,
            c if c == R::SCAN_COMPLETE_UMAC || c == R::SCAN_ITERATION_COMPLETE_UMAC => self.scanning = false,
            c if c == R::TX_CMD => {
                if let Some(t) = self.txq.get_mut((qid & 0x7f) as usize) { t.queued = t.queued.saturating_sub(1); }
            }
            c if c == R::REPLY_ERROR => {
                crate::klog!("iwx: firmware rejected command {:#x} (error {:#x})", p.get(4).copied().unwrap_or(0), if p.len() >= 4 { get32(p, 0) } else { 0 });
            }
            c if c == R::MISSED_BEACONS_NOTIFICATION || c == wide(R::MAC_CONF_GROUP, R::MISSED_BEACONS_NOTIF) => {}
            c if c == wide(R::PHY_OPS_GROUP, R::CT_KILL_NOTIFICATION) => crate::klog!("iwx: adapter at critical temperature"),
            _ => {}
        }
        // a response to one of our commands
        if qid & 0x80 == 0 && (qid as usize) == CMD_QUEUE && code != R::REPLY_RX_MPDU_CMD {
            self.resp = Some(Resp { idx, flags, data: p.to_vec() });
            if let Some(t) = self.txq.get_mut(CMD_QUEUE) { t.queued = t.queued.saturating_sub(1); }
        }
    }

    fn rx_mpdu(&mut self, p: &[u8]) {
        let ax = self.ax210();
        let dsz = if ax { Z::RX_MPDU_DESC } else { R::RX_DESC_SIZE_V1 as usize };
        if p.len() < dsz { return; }
        let status = get32(p, O::RX_MPDU_DESC__STATUS);
        if status & R::RX_MPDU_RES_STATUS_CRC_OK == 0 || status & R::RX_MPDU_RES_STATUS_OVERRUN_OK == 0 { return; }
        let len = get16(p, O::RX_MPDU_DESC__MPDU_LEN) as usize;
        if len < 24 || len > p.len() - dsz { return; }
        let mut f = p[dsz..dsz + len].to_vec();
        let fc0 = f[0];
        let ftype = (fc0 >> 2) & 3;
        if ftype == 1 { return; } // control
        let mf2 = p[O::RX_MPDU_DESC__MAC_FLAGS2];
        if mf2 & R::RX_MPDU_MFLG2_PAD as u8 != 0 {
            let mut hl = 24;
            if ftype == 2 {
                if f[1] & 3 == 3 { hl += 6; }
                if fc0 & 0x80 != 0 { hl += 2; }
            }
            if (status & R::RX_MPDU_RES_STATUS_SEC_ENC_MSK) == R::RX_MPDU_RES_STATUS_SEC_CCM_ENC { hl += 8; }
            if f.len() >= hl + 2 { f.drain(hl..hl + 2); }
        }
        if mf2 & R::RX_MPDU_MFLG2_AMSDU as u8 != 0 && ftype == 2 && fc0 & 0x80 != 0 {
            let q = if f[1] & 3 == 3 { 30 } else { 24 };
            if f.len() > q { f[q] &= !0x80; }
        }
        let (ea, eb, ch) = if ax {
            (p[O::RX_MPDU_DESC__V3__ENERGY_A], p[O::RX_MPDU_DESC__V3__ENERGY_B], p[O::RX_MPDU_DESC__V3__CHANNEL])
        } else {
            (p[O::RX_MPDU_DESC__V1__ENERGY_A], p[O::RX_MPDU_DESC__V1__ENERGY_B], p[O::RX_MPDU_DESC__V1__CHANNEL])
        };
        let e = |x: u8| if x != 0 { -(x as i32) } else { -256 };
        let rssi = e(ea).max(e(eb)).clamp(-127, 0) as i8;
        if self.rxq.len() < 512 { self.rxq.push_back((f, rssi, ch)); }
    }

    // ---- host commands (iwx_send_cmd) ----

    fn cmd_ver(&self, group: u32, cmd: u32) -> u8 {
        self.fw.as_ref().and_then(|f| f.cmd_ver.iter().find(|e| e[1] as u32 == group && e[0] as u32 == cmd)).map_or(R::FW_CMD_VER_UNKNOWN as u8, |e| e[2])
    }
    fn notif_ver(&self, group: u32, cmd: u32) -> u8 {
        self.fw.as_ref().and_then(|f| f.cmd_ver.iter().find(|e| e[1] as u32 == group && e[0] as u32 == cmd)).map_or(R::FW_CMD_VER_UNKNOWN as u8, |e| e[3])
    }
    fn capa(&self, n: u32) -> bool { self.fw.as_ref().map_or(false, |f| isset(&f.capa, n)) }
    fn api(&self, n: u32) -> bool { self.fw.as_ref().map_or(false, |f| isset(&f.api, n)) }

    /// Queue a command; with `wait`, poll for its response (up to 1 s).
    fn cmd(&mut self, id: u32, data: &[u8], wait: bool) -> Result<Vec<u8>, &'static str> {
        let hdr_wide = Z::CMD_HEADER_WIDE;
        if data.len() + hdr_wide > PAGE { return Err("command too large"); }
        let mut code = id;
        let narrow = (code >> 8) & 0xff == 0;
        if narrow { code |= R::LONG_GROUP << 8; }
        let ring = &mut self.txq[CMD_QUEUE];
        if ring.queued >= TX_RING - 8 { return Err("command queue full"); }
        let idx = ring.cur;
        let slot = ring.slot(idx).ok_or("out of memory")?;
        let b = unsafe { core::slice::from_raw_parts_mut(phys_to_virt(slot), PAGE) };
        b[..hdr_wide + data.len()].fill(0);
        b[O::CMD_HEADER_WIDE__OPCODE] = code as u8;
        b[O::CMD_HEADER_WIDE__GROUP_ID] = (code >> 8) as u8;
        b[O::CMD_HEADER_WIDE__IDX] = idx as u8;
        b[O::CMD_HEADER_WIDE__QID] = CMD_QUEUE as u8;
        put16(b, O::CMD_HEADER_WIDE__LENGTH, data.len() as u16);
        b[O::CMD_HEADER_WIDE__VERSION] = (code >> 16) as u8;
        b[hdr_wide..hdr_wide + data.len()].copy_from_slice(data);
        let total = hdr_wide + data.len();
        let first = R::FIRST_TB_SIZE as usize;
        let d = ring.desc.buf();
        let o = idx * Z::TFH_TFD;
        d[o..o + Z::TFH_TFD].fill(0);
        let tb = |d: &mut [u8], n: usize, len: usize, addr: u64| {
            let t = o + O::TFH_TFD__TBS + n * Z::TFH_TB;
            put16(d, t + O::TFH_TB__TB_LEN, len as u16);
            put64(d, t + O::TFH_TB__ADDR, addr);
        };
        tb(d, 0, total.min(first), slot);
        if total > first { tb(d, 1, total - first, slot + first as u64); put16(d, o + O::TFH_TFD__NUM_TBS, 2); } else { put16(d, o + O::TFH_TFD__NUM_TBS, 1); }
        ring.queued += 1;
        ring.cur = (ring.cur + 1) % TX_RING;
        let max_hw = if self.cfg.family == Family::Ax210 { R::TFD_QUEUE_SIZE_MAX_GEN3 as usize } else { R::TFD_QUEUE_SIZE_MAX as usize };
        ring.cur_hw = (ring.cur_hw + 1) % max_hw;
        let cur_hw = ring.cur_hw;
        self.resp = None;
        crate::arch::cpu::dma_mb();
        self.wr(R::HBUS_TARG_WRPTR, (CMD_QUEUE as u32) << 16 | cur_hw as u32);
        if !wait { return Ok(Vec::new()); }
        let end = now_ms() + 1000;
        while now_ms() < end {
            self.service();
            if self.st == St::Failed { return Err("firmware stopped"); }
            if let Some(r) = self.resp.take() {
                if r.idx as usize == idx {
                    if r.flags & R::CMD_FAILED_MSK as u8 != 0 { return Err("command failed"); }
                    return Ok(r.data);
                }
            }
            udelay(50);
        }
        crate::klog!("iwx: no answer to command {:#x}", id);
        Err("firmware did not answer")
    }

    /// Commands answering with a status word (iwx_send_cmd_status).
    fn cmd_status(&mut self, id: u32, data: &[u8]) -> Result<u32, &'static str> {
        let r = self.cmd(id, data, true)?;
        if r.len() < 4 { return Err("short command response"); }
        Ok(get32(&r, 0))
    }

    /// Bring-up progress in the kernel log (first attempt only), so a hang on
    /// real hardware shows the step it stopped at (verbose boot / dmesg).
    fn step(&self, what: &str) { if self.tries <= 1 { crate::klog!("iwx: [{} ms] {}", now_ms(), what); } }

    fn wait_init(&mut self, flag: u32, ms: u64) -> bool {
        let end = now_ms() + ms;
        while now_ms() < end {
            self.service();
            if self.init_done & flag != 0 { return true; }
            udelay(100);
        }
        false
    }

    // ---- bring-up (iwx_init_hw) ----

    fn bringup(&mut self) -> Result<(), String> {
        // read the optional PNVM first: both files are fetched in process
        // context, and the PNVM is needed only after the firmware is alive
        if let Some(n) = self.cfg.pnvm {
            if self.pnvm_file.is_none() {
                match fw_file(n) {
                    Ok(d) => self.pnvm_file = Some(d),
                    Err(true) => return Err(String::from("firmware pending")),
                    Err(false) => {}
                }
            }
        }
        let raw = match fw_file(self.cfg.fw) {
            Ok(d) => d,
            Err(true) => return Err(String::from("firmware pending")),
            Err(false) => return Err(format!("firmware {} not installed (tpkg install iwx-firmware)", self.cfg.fw)),
        };
        let fw = parse_fw(&raw)?;
        drop(raw);
        crate::klog!("iwx: firmware {} version {}", self.cfg.fw, fw.version);
        self.fw = Some(fw);
        self.step("allocating rings");
        self.alloc_rings()?;
        self.step("starting the hardware");
        self.start_hw()?;
        // iwx_start_fw
        self.wr(R::CSR_INT, !0);
        self.wr(R::CSR_INT_MASK, 0);
        self.wr(R::CSR_UCODE_DRV_GP1_CLR, R::CSR_UCODE_SW_BIT_RFKILL);
        self.wr(R::CSR_UCODE_DRV_GP1_CLR, R::CSR_UCODE_DRV_GP1_BIT_CMD_BLOCKED);
        self.wr(R::CSR_INT, !0);
        if !self.apm_init() { return Err("APM init failed".into()); }
        if !self.ax210() { self.nic_config(); }
        self.wr8(R::CSR_INT_COALESCING, R::HOST_INT_TIMEOUT_DEF as u8);
        self.setb(R::CSR_MAC_SHADOW_REG_CTRL, 0x800f_ffff);
        self.wr(R::CSR_INT_MASK, R::CSR_INT_BIT_ALIVE | R::CSR_INT_BIT_FH_RX);
        self.alive = None;
        self.init_done = 0;
        self.step("loading the firmware into the adapter");
        if self.ax210() { self.ctxt_info_gen3_init()?; } else { self.ctxt_info_init()?; }
        self.step("waiting for the firmware to start");
        let start = now_ms();
        let mut kicked = false;
        while self.alive.is_none() && now_ms() < start + 1500 {
            self.service();
            if !kicked && now_ms() > start + 400 && self.alive.is_none() {
                // ALIVE cause bit not seen (some platforms only latch it with
                // MSI-X): hand the RX buffers over anyway, as the ISR would.
                kicked = true;
                let ax = self.ax210();
                if let Some(rx) = self.rx.as_ref() { for i in 0..RX_RING { Self::rx_desc(ax, rx, i); } }
                crate::arch::cpu::dma_mb();
                self.wr(R::RFH_Q0_FRBDCB_WIDX_TRG, 8);
            }
            udelay(200);
        }
        for d in self.fw_dma.drain(..) { d.free(); }
        if let Some(d) = self.iml.take() { d.free(); }
        match self.alive {
            Some(true) => {}
            Some(false) => return Err("firmware reported a bad ALIVE status".into()),
            None => return Err("firmware did not start (no ALIVE)".into()),
        }
        self.step("firmware started");
        if self.ax210() { self.load_pnvm()?; }
        // iwx_post_alive
        self.wr(R::CSR_INT, !0);
        self.wr(R::CSR_INT_MASK, R::CSR_INI_SET_MASK);
        let v = self.notif_ver(R::LONG_GROUP, R::TX_CMD);
        self.rate_v2 = v != R::FW_CMD_VER_UNKNOWN as u8 && v > 6;
        // iwx_run_init_mvm_ucode
        let mut b = vec![0u8; Z::INIT_EXTENDED_CFG_CMD];
        put32(&mut b, 0, R::INIT_NVM);
        self.cmd(R::SYSTEM_GROUP << 8 | R::INIT_EXTENDED_CFG_CMD, &b, true)?;
        self.cmd(R::REGULATORY_AND_NVM_GROUP << 8 | R::NVM_ACCESS_COMPLETE, &vec![0u8; Z::NVM_ACCESS_COMPLETE_CMD], true)?;
        if !self.wait_init(INIT_COMPLETE, 2000) { return Err("firmware did not complete initialization".into()); }
        self.step("reading the NVM");
        self.nvm_get()?;
        self.step("configuring the firmware");
        self.init_hw()?;
        Ok(())
    }

    fn load_pnvm(&mut self) -> Result<(), &'static str> {
        if self.sku_id == [0; 3] { return Ok(()); }
        let data = match self.fw.as_ref().filter(|f| !f.pnvm.is_empty()) {
            Some(f) => Some(f.pnvm.clone()),
            None => self.pnvm_file.clone(),
        };
        if let Some(d) = data {
            if let Some(segs) = pnvm_sections(&d, self.sku_id, self.hw_rev, self.hw_rf_id) {
                let frag = self.capa(R::UCODE_TLV_CAPA_FRAGMENTED_PNVM_IMG);
                let (base, size) = if frag {
                    let info = Dma::new(Z::PNVM_INFO_DRAM).ok_or("out of memory")?;
                    let mut total = 0;
                    for (i, s) in segs.iter().enumerate() {
                        let d = Dma::new(s.len()).ok_or("out of memory")?;
                        d.buf()[..s.len()].copy_from_slice(s);
                        put64(info.buf(), O::PNVM_INFO_DRAM__PNVM_IMG + 8 * i, d.phys);
                        total += s.len();
                        self.pnvm_dma.push(d);
                    }
                    let b = info.phys;
                    self.pnvm_dma.push(info);
                    (b, total)
                } else {
                    let total: usize = segs.iter().map(|s| s.len()).sum();
                    let d = Dma::new(total).ok_or("out of memory")?;
                    let mut o = 0;
                    for s in &segs { d.buf()[o..o + s.len()].copy_from_slice(s); o += s.len(); }
                    let b = d.phys;
                    self.pnvm_dma.push(d);
                    (b, total)
                };
                if let Some(sc) = self.scratch.as_ref() {
                    put64(sc.buf(), O::PRPH_SCRATCH__CTRL_CFG__PNVM_CFG__PNVM_BASE_ADDR, base);
                    put32(sc.buf(), O::PRPH_SCRATCH__CTRL_CFG__PNVM_CFG__PNVM_SIZE, size as u32);
                }
            } else {
                crate::klog!("iwx: no matching section in the PNVM data; continuing without it");
            }
        } else if let Some(n) = self.cfg.pnvm {
            crate::klog!("iwx: {} not found; continuing without platform NVM", n);
        }
        if !self.nic_lock() { return Err("device busy"); }
        crate::arch::cpu::dma_mb();
        self.wr_umac_prph(R::UREG_DOORBELL_TO_ISR6, R::UREG_DOORBELL_TO_ISR6_PNVM);
        let ok = self.wait_init(PNVM_COMPLETE, 2000);
        self.nic_unlock();
        if ok { Ok(()) } else { Err("firmware did not accept the platform NVM") }
    }

    fn nvm_get(&mut self) -> Result<(), &'static str> {
        let v4 = self.api(R::UCODE_TLV_API_REGULATORY_NVM_INFO);
        let r = self.cmd(R::REGULATORY_AND_NVM_GROUP << 8 | R::NVM_GET_INFO, &vec![0u8; Z::NVM_GET_INFO], true)?;
        let want = if v4 { Z::NVM_GET_INFO_RSP } else { Z::NVM_GET_INFO_RSP_V3 };
        if r.len() != want { return Err("unexpected NVM response size"); }
        let flags = get32(&r, O::NVM_GET_INFO_RSP__MAC_SKU__MAC_SKU_FLAGS);
        self.nvm.band5 = flags & R::NVM_MAC_SKU_FLAGS_BAND_5_2_ENABLED != 0;
        self.nvm.tx_ant = get32(&r, O::NVM_GET_INFO_RSP__PHY_SKU__TX_CHAINS) as u8;
        self.nvm.rx_ant = get32(&r, O::NVM_GET_INFO_RSP__PHY_SKU__RX_CHAINS) as u8;
        self.nvm.lar = get32(&r, O::NVM_GET_INFO_RSP__REGULATORY__LAR_ENABLED) != 0 && self.capa(R::UCODE_TLV_CAPA_LAR_SUPPORT);
        let prof = O::NVM_GET_INFO_RSP__REGULATORY__CHANNEL_PROFILE;
        let profiles: Vec<u32> = if v4 {
            (0..R::NUM_CHANNELS as usize).map(|i| get32(&r, prof + 4 * i)).collect()
        } else {
            (0..R::NUM_CHANNELS_V1 as usize).map(|i| get16(&r, O::NVM_GET_INFO_RSP_V3__REGULATORY__CHANNEL_PROFILE + 2 * i) as u32).collect()
        };
        self.channel_map(&profiles);
        Ok(())
    }

    fn channel_map(&mut self, profiles: &[u32]) {
        const CH: [u8; 51] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14,
            36, 40, 44, 48, 52, 56, 60, 64, 68, 72, 76, 80, 84, 88, 92, 96, 100, 104, 108, 112, 116, 120, 124, 128, 132, 136, 140, 144,
            149, 153, 157, 161, 165, 169, 173, 177, 181];
        self.chans.clear();
        for (i, &fl) in profiles.iter().enumerate().take(CH.len()) {
            let five = i >= 14;
            if five && !self.nvm.band5 { continue; }
            if fl & R::NVM_CHANNEL_VALID == 0 { continue; }
            self.chans.push((CH[i], fl & R::NVM_CHANNEL_ACTIVE != 0));
        }
    }

    fn valid_tx_ant(&self) -> u8 {
        let pc = self.fw.as_ref().map_or(0, |f| f.phy_config);
        let a = ((pc & R::FW_PHY_CFG_TX_CHAIN) >> R::FW_PHY_CFG_TX_CHAIN_POS) as u8;
        if self.nvm.tx_ant != 0 { a & self.nvm.tx_ant } else { a }
    }
    fn valid_rx_ant(&self) -> u8 {
        let pc = self.fw.as_ref().map_or(0, |f| f.phy_config);
        let a = ((pc & R::FW_PHY_CFG_RX_CHAIN) >> R::FW_PHY_CFG_RX_CHAIN_POS) as u8;
        if self.nvm.rx_ant != 0 { a & self.nvm.rx_ant } else { a }
    }

    fn init_hw(&mut self) -> Result<(), &'static str> {
        if !self.nic_lock() { return Err("device busy"); }
        let r = self.init_hw_locked();
        self.nic_unlock();
        r
    }

    fn init_hw_locked(&mut self) -> Result<(), &'static str> {
        let mut b = vec![0u8; Z::TX_ANT_CFG_CMD];
        put32(&mut b, 0, self.valid_tx_ant() as u32);
        self.cmd(R::TX_ANT_CONFIGURATION_CMD, &b, true)?;
        let mut b = vec![0u8; Z::BT_COEX_CMD];
        put32(&mut b, O::BT_COEX_CMD__MODE, R::BT_COEX_WIFI);
        self.cmd(R::BT_CONFIG, &b, true)?;
        // SOC configuration
        let mut flags = 0;
        if !self.cfg.integrated { flags = R::SOC_CONFIG_CMD_FLAGS_DISCRETE; } else {
            if self.cfg.ltr_delay != R::SOC_FLAGS_LTR_APPLY_DELAY_NONE { flags |= self.cfg.ltr_delay & R::SOC_FLAGS_LTR_APPLY_DELAY_MASK; }
            let v = self.cmd_ver(R::LONG_GROUP, R::SCAN_REQ_UMAC);
            if v != R::FW_CMD_VER_UNKNOWN as u8 && v >= 2 && self.cfg.low_latency_xtal { flags |= R::SOC_CONFIG_CMD_FLAGS_LOW_LATENCY; }
        }
        let mut b = vec![0u8; Z::SOC_CONFIGURATION_CMD];
        put32(&mut b, O::SOC_CONFIGURATION_CMD__FLAGS, flags);
        put32(&mut b, O::SOC_CONFIGURATION_CMD__LATENCY, self.cfg.xtal_latency);
        self.cmd(R::SYSTEM_GROUP << 8 | R::SOC_CONFIGURATION_CMD, &b, true)?;
        if self.capa(R::UCODE_TLV_CAPA_DQA_SUPPORT) {
            let mut b = vec![0u8; Z::DQA_ENABLE_CMD];
            put32(&mut b, 0, CMD_QUEUE as u32);
            self.cmd(R::DATA_PATH_GROUP << 8 | R::DQA_ENABLE_CMD, &b, true)?;
        }
        if self.ltr_enabled {
            let mut b = vec![0u8; Z::LTR_CONFIG_CMD];
            put32(&mut b, O::LTR_CONFIG_CMD__FLAGS, R::LTR_CFG_FLAG_FEATURE_ENABLE);
            if let Err(e) = self.cmd(R::LTR_CONFIG, &b, true) { crate::klog!("iwx: PCIe LTR configuration failed ({})", e); }
        }
        if self.capa(R::UCODE_TLV_CAPA_CT_KILL_BY_FW) {
            self.cmd(R::PHY_OPS_GROUP << 8 | R::TEMP_REPORTING_THRESHOLDS_CMD, &vec![0u8; Z::TEMP_REPORT_THS_CMD], true)?;
        }
        self.cmd(R::POWER_TABLE_CMD, &vec![0u8; Z::DEVICE_POWER_CMD], true)?;
        if self.nvm.lar {
            if let Err(e) = self.update_mcc() { crate::klog!("iwx: regulatory domain update failed ({}), using the NVM channel list", e); }
        }
        // reduced scan config
        if !self.api(R::UCODE_TLV_API_REDUCED_SCAN_CONFIG) { return Err("firmware lacks reduced scan config"); }
        let mut b = vec![0u8; Z::SCAN_CONFIG];
        let v = self.cmd_ver(R::LONG_GROUP, R::SCAN_CFG_CMD);
        if v == R::FW_CMD_VER_UNKNOWN as u8 || v < 5 { b[O::SCAN_CONFIG__BCAST_STA_ID] = 0xff; }
        put32(&mut b, O::SCAN_CONFIG__TX_CHAINS, self.valid_tx_ant() as u32);
        put32(&mut b, O::SCAN_CONFIG__RX_CHAINS, self.valid_rx_ant() as u32);
        self.cmd(R::LONG_GROUP << 8 | R::SCAN_CFG_CMD, &b, true)?;
        // no beacon filtering
        self.cmd(R::REPLY_BEACON_FILTERING_CMD, &vec![0u8; Z::BEACON_FILTER_CMD], true)?;
        Ok(())
    }

    /// LAR: ask firmware for the current regulatory domain ("ZZ" = world).
    fn update_mcc(&mut self) -> Result<(), &'static str> {
        if self.notif_ver(R::LONG_GROUP, R::MCC_UPDATE_CMD) >= 8 && self.notif_ver(R::LONG_GROUP, R::MCC_UPDATE_CMD) != R::FW_CMD_VER_UNKNOWN as u8 { return Err("unsupported MCC response version"); }
        let mut b = vec![0u8; Z::MCC_UPDATE_CMD];
        put16(&mut b, O::MCC_UPDATE_CMD__MCC, (b'Z' as u16) << 8 | b'Z' as u16);
        b[O::MCC_UPDATE_CMD__SOURCE_ID] = if self.api(R::UCODE_TLV_API_WIFI_MCC_UPDATE) || self.capa(R::UCODE_TLV_CAPA_LAR_MULTI_MCC) { R::MCC_SOURCE_GET_CURRENT as u8 } else { R::MCC_SOURCE_OLD_FW as u8 };
        let r = self.cmd(R::MCC_UPDATE_CMD, &b, true)?;
        let (hdr, nch_off) = if self.capa(R::UCODE_TLV_CAPA_MCC_UPDATE_11AX_SUPPORT) { (Z::MCC_UPDATE_RESP_V4, O::MCC_UPDATE_RESP_V4__N_CHANNELS) } else { (Z::MCC_UPDATE_RESP, O::MCC_UPDATE_RESP__N_CHANNELS) };
        if r.len() < hdr { return Err("short MCC response"); }
        let n = get32(&r, nch_off) as usize;
        if r.len() != hdr + 4 * n { return Err("bad MCC response"); }
        let prof: Vec<u32> = (0..n).map(|i| get32(&r, hdr + 4 * i)).collect();
        self.channel_map(&prof);
        Ok(())
    }

    // ---- scanning ----

    fn start_scan(&mut self, ssid: &str) -> Result<(), &'static str> {
        let v17 = self.cmd_ver(R::LONG_GROUP, R::SCAN_REQ_UMAC) == 17;
        let (size, gp, cp, pp) = if v17 {
            (Z::SCAN_REQ_UMAC_V17, O::SCAN_REQ_UMAC_V17__SCAN_PARAMS__GENERAL_PARAMS, O::SCAN_REQ_UMAC_V17__SCAN_PARAMS__CHANNEL_PARAMS, O::SCAN_REQ_UMAC_V17__SCAN_PARAMS__PROBE_PARAMS)
        } else {
            (Z::SCAN_REQ_UMAC_V14, O::SCAN_REQ_UMAC_V14__SCAN_PARAMS__GENERAL_PARAMS, O::SCAN_REQ_UMAC_V14__SCAN_PARAMS__CHANNEL_PARAMS, O::SCAN_REQ_UMAC_V14__SCAN_PARAMS__PROBE_PARAMS)
        };
        let per = if v17 { O::SCAN_REQ_UMAC_V17__SCAN_PARAMS__PERIODIC_PARAMS } else { O::SCAN_REQ_UMAC_V14__SCAN_PARAMS__PERIODIC_PARAMS };
        let mut b = vec![0u8; size];
        put32(&mut b, O::SCAN_REQ_UMAC_V14__OOC_PRIORITY, R::SCAN_PRIORITY_EXT_6);
        // general parameters (v10 and v11 share the layout we use)
        let mut gflags = R::UMAC_SCAN_GEN_FLAGS_V2_PASS_ALL | R::UMAC_SCAN_GEN_FLAGS_V2_NTFY_ITER_COMPLETE | R::UMAC_SCAN_GEN_FLAGS_V2_ADAPTIVE_DWELL;
        if ssid.is_empty() { gflags |= R::UMAC_SCAN_GEN_FLAGS_V2_FORCE_PASSIVE; }
        put16(&mut b, gp + O::SCAN_GENERAL_PARAMS_V10__FLAGS, gflags as u16);
        b[gp + O::SCAN_GENERAL_PARAMS_V10__ADWELL_DEFAULT_SOCIAL_CHN] = 10;
        b[gp + O::SCAN_GENERAL_PARAMS_V10__ADWELL_DEFAULT_2G] = 2;
        b[gp + O::SCAN_GENERAL_PARAMS_V10__ADWELL_DEFAULT_5G] = 8;
        put16(&mut b, gp + O::SCAN_GENERAL_PARAMS_V10__ADWELL_MAX_BUDGET, 300);
        put32(&mut b, gp + O::SCAN_GENERAL_PARAMS_V10__SCAN_PRIORITY, R::SCAN_PRIORITY_EXT_6);
        for l in [R::SCAN_LB_LMAC_IDX as usize, R::SCAN_HB_LMAC_IDX as usize] {
            b[gp + O::SCAN_GENERAL_PARAMS_V10__ACTIVE_DWELL + l] = 10;
            b[gp + O::SCAN_GENERAL_PARAMS_V10__PASSIVE_DWELL + l] = 110;
        }
        put16(&mut b, per + O::SCAN_PERIODIC_PARMS_V1__SCHEDULE + O::SCAN_UMAC_SCHEDULE__INTERVAL, 0);
        b[per + O::SCAN_PERIODIC_PARMS_V1__SCHEDULE + O::SCAN_UMAC_SCHEDULE__ITER_COUNT] = 1;
        // probe request template
        let pq = pp + O::SCAN_PROBE_PARAMS_V4__PREQ;
        let buf = pq + O::SCAN_PROBE_REQ__BUF;
        let mut f: Vec<u8> = vec![0x40, 0, 0, 0];
        f.extend_from_slice(&[0xff; 6]); f.extend_from_slice(&self.mac); f.extend_from_slice(&[0xff; 6]); f.extend_from_slice(&[0, 0]);
        f.extend_from_slice(&[0, 0]); // SSID element, the firmware inserts the SSID
        let mac_len = f.len();
        let b2 = f.len();
        f.extend_from_slice(&[1, 8, 0x82, 0x84, 0x8b, 0x96, 0x0c, 0x12, 0x18, 0x24, 50, 4, 0x30, 0x48, 0x60, 0x6c]);
        if self.capa(R::UCODE_TLV_CAPA_DS_PARAM_SET_IE_SUPPORT) { f.extend_from_slice(&[3, 1, 0]); }
        let b2len = f.len() - b2;
        let b5 = f.len();
        if self.nvm.band5 { f.extend_from_slice(&[1, 8, 0x8c, 0x12, 0x98, 0x24, 0xb0, 0x48, 0x60, 0x6c]); }
        let b5len = f.len() - b5;
        let common = f.len();
        b[buf..buf + f.len()].copy_from_slice(&f);
        let seg = |b: &mut [u8], o: usize, off: usize, len: usize| { put16(b, o + O::SCAN_PROBE_SEGMENT__OFFSET, off as u16); put16(b, o + O::SCAN_PROBE_SEGMENT__LEN, len as u16); };
        seg(&mut b, pq + O::SCAN_PROBE_REQ__MAC_HEADER, 0, mac_len);
        seg(&mut b, pq + O::SCAN_PROBE_REQ__BAND_DATA, b2, b2len);
        if self.nvm.band5 { seg(&mut b, pq + O::SCAN_PROBE_REQ__BAND_DATA + Z::SCAN_PROBE_SEGMENT, b5, b5len); }
        seg(&mut b, pq + O::SCAN_PROBE_REQ__COMMON_DATA, common, 0);
        let mut ssid_bitmap = 0;
        if !ssid.is_empty() {
            let ds = pp + O::SCAN_PROBE_PARAMS_V4__DIRECT_SCAN;
            let s = &ssid.as_bytes()[..ssid.len().min(32)];
            b[ds + O::SSID_IE__ID] = 0;
            b[ds + O::SSID_IE__LEN] = s.len() as u8;
            b[ds + O::SSID_IE__SSID..ds + O::SSID_IE__SSID + s.len()].copy_from_slice(s);
            ssid_bitmap = 1;
        }
        // channels
        b[cp + O::SCAN_CHANNEL_PARAMS_V6__FLAGS] = R::SCAN_CHANNEL_FLAG_ENABLE_CHAN_ORDER as u8;
        b[cp + O::SCAN_CHANNEL_PARAMS_V6__N_APS_OVERRIDE] = 10;
        b[cp + O::SCAN_CHANNEL_PARAMS_V6__N_APS_OVERRIDE + 1] = 2;
        let maxn = self.fw.as_ref().map_or(40, |f| f.n_scan_channels as usize).min(67);
        let ext = self.api(R::UCODE_TLV_API_SCAN_EXT_CHAN_VER);
        let chans = self.chans.clone();
        let mut n = 0;
        for &(ch, _) in chans.iter().take(maxn) {
            let band = if ch <= 14 { R::PHY_BAND_24 } else { R::PHY_BAND_5 };
            if v17 {
                let o = cp + O::SCAN_CHANNEL_PARAMS_V7__CHANNEL_CONFIG + n * Z::SCAN_CHANNEL_CFG_UMAC_V5;
                put32(&mut b, o + O::SCAN_CHANNEL_CFG_UMAC_V5__FLAGS, ssid_bitmap | (band << R::CHAN_CFG_FLAGS_BAND_POS));
                b[o + O::SCAN_CHANNEL_CFG_UMAC_V5__CHANNEL_NUM] = ch;
                b[o + O::SCAN_CHANNEL_CFG_UMAC_V5__PSD_20] = 0x80;
                b[o + O::SCAN_CHANNEL_CFG_UMAC_V5__ITER_COUNT] = 1;
            } else {
                let o = cp + O::SCAN_CHANNEL_PARAMS_V6__CHANNEL_CONFIG + n * Z::SCAN_CHANNEL_CFG_UMAC;
                put32(&mut b, o + O::SCAN_CHANNEL_CFG_UMAC__FLAGS, ssid_bitmap);
                if ext {
                    b[o + O::SCAN_CHANNEL_CFG_UMAC__V2__CHANNEL_NUM] = ch;
                    b[o + O::SCAN_CHANNEL_CFG_UMAC__V2__BAND] = band as u8;
                    b[o + O::SCAN_CHANNEL_CFG_UMAC__V2__ITER_COUNT] = 1;
                } else {
                    b[o + O::SCAN_CHANNEL_CFG_UMAC__V1__CHANNEL_NUM] = ch;
                    b[o + O::SCAN_CHANNEL_CFG_UMAC__V1__ITER_COUNT] = 1;
                }
            }
            n += 1;
        }
        b[cp + O::SCAN_CHANNEL_PARAMS_V6__COUNT] = n as u8;
        self.cmd(R::LONG_GROUP << 8 | R::SCAN_REQ_UMAC, &b, true)?;
        self.scanning = true;
        self.scan_deadline = now_ms() + 15_000;
        Ok(())
    }

    // ---- joining a BSS (iwx_auth / iwx_run / iwx_deauth) ----

    fn phy_ctxt(&mut self, action: u32) -> Result<(), &'static str> {
        let ch = self.channel;
        let band = if ch <= 14 { R::PHY_BAND_24 } else { R::PHY_BAND_5 };
        let cdb = self.capa(R::UCODE_TLV_CAPA_CDB_SUPPORT);
        let lmac = if ch <= 14 || !cdb { R::LMAC_24G_INDEX } else { R::LMAC_5G_INDEX };
        let rlc2 = self.cmd_ver(R::DATA_PATH_GROUP, R::RLC_CONFIG_CMD) == 2;
        let uhb = self.capa(R::UCODE_TLV_CAPA_ULTRA_HB_CHANNELS);
        let v = self.cmd_ver(R::LONG_GROUP, R::PHY_CONTEXT_CMD);
        if v != 3 && v != 4 { return Err("firmware lacks phy-context-cmd v3/v4"); }
        let rxchain = ((self.valid_rx_ant() as u32) << R::PHY_RX_CHAIN_VALID_POS) | (1 << R::PHY_RX_CHAIN_CNT_POS) | (1 << R::PHY_RX_CHAIN_MIMO_CNT_POS);
        let b = if uhb {
            let mut b = vec![0u8; Z::PHY_CONTEXT_CMD_UHB];
            put32(&mut b, O::PHY_CONTEXT_CMD_UHB__ACTION, action);
            put32(&mut b, O::PHY_CONTEXT_CMD_UHB__LMAC_ID, lmac);
            let ci = O::PHY_CONTEXT_CMD_UHB__CI;
            put32(&mut b, ci + O::FW_CHANNEL_INFO__CHANNEL, ch as u32);
            b[ci + O::FW_CHANNEL_INFO__BAND] = band as u8;
            b[ci + O::FW_CHANNEL_INFO__WIDTH] = R::PHY_VHT_CHANNEL_MODE20 as u8;
            b[ci + O::FW_CHANNEL_INFO__CTRL_POS] = R::PHY_VHT_CTRL_POS_1_BELOW as u8;
            if !rlc2 { put32(&mut b, O::PHY_CONTEXT_CMD_UHB__RXCHAIN_INFO, rxchain); }
            b
        } else {
            let mut b = vec![0u8; Z::PHY_CONTEXT_CMD];
            put32(&mut b, O::PHY_CONTEXT_CMD__ACTION, action);
            put32(&mut b, O::PHY_CONTEXT_CMD__LMAC_ID, lmac);
            let ci = O::PHY_CONTEXT_CMD__CI;
            b[ci + O::FW_CHANNEL_INFO_V1__CHANNEL] = ch;
            b[ci + O::FW_CHANNEL_INFO_V1__BAND] = band as u8;
            b[ci + O::FW_CHANNEL_INFO_V1__WIDTH] = R::PHY_VHT_CHANNEL_MODE20 as u8;
            b[ci + O::FW_CHANNEL_INFO_V1__CTRL_POS] = R::PHY_VHT_CTRL_POS_1_BELOW as u8;
            if !rlc2 { put32(&mut b, O::PHY_CONTEXT_CMD__RXCHAIN_INFO, rxchain); }
            b
        };
        self.cmd(R::PHY_CONTEXT_CMD, &b, true)?;
        if rlc2 && action != R::FW_CTXT_ACTION_REMOVE {
            let mut b = vec![0u8; Z::RLC_CONFIG_CMD];
            put32(&mut b, O::RLC_CONFIG_CMD__RLC + O::RLC_PROPERTIES__RX_CHAIN_INFO, rxchain);
            self.cmd(R::DATA_PATH_GROUP << 8 | R::RLC_CONFIG_CMD | 2 << 16, &b, true)?;
        }
        Ok(())
    }

    fn mac_ctxt(&mut self, action: u32, assoc: Option<(u16, u8)>) -> Result<(), &'static str> {
        let mut b = vec![0u8; Z::MAC_CTX_CMD];
        put32(&mut b, O::MAC_CTX_CMD__ACTION, action);
        if action != R::FW_CTXT_ACTION_REMOVE {
            put32(&mut b, O::MAC_CTX_CMD__MAC_TYPE, R::FW_MAC_TYPE_BSS_STA);
            put32(&mut b, O::MAC_CTX_CMD__TSF_ID, R::TSF_ID_A);
            b[O::MAC_CTX_CMD__NODE_ADDR..O::MAC_CTX_CMD__NODE_ADDR + 6].copy_from_slice(&self.mac);
            b[O::MAC_CTX_CMD__BSSID_ADDR..O::MAC_CTX_CMD__BSSID_ADDR + 6].copy_from_slice(&self.bssid);
            // mandatory ACK rates: 1/2/5.5/11 CCK, 6/12/24 OFDM
            put32(&mut b, O::MAC_CTX_CMD__CCK_RATES, if self.channel <= 14 { 0xf } else { 0 });
            put32(&mut b, O::MAC_CTX_CMD__OFDM_RATES, 0x15);
            put32(&mut b, O::MAC_CTX_CMD__SHORT_SLOT, R::MAC_FLG_SHORT_SLOT);
            // default EDCA parameters for BE, BK, VI, VO
            let edca: [(u32, u16, u16, u8, u16); 4] = [
                (R::GEN2_EDCA_TX_FIFO_BE, 15, 1023, 3, 0),
                (R::GEN2_EDCA_TX_FIFO_BK, 15, 1023, 7, 0),
                (R::GEN2_EDCA_TX_FIFO_VI, 7, 15, 2, 94 * 32),
                (R::GEN2_EDCA_TX_FIFO_VO, 3, 7, 2, 47 * 32),
            ];
            for (txf, cwmin, cwmax, aifsn, txop) in edca {
                let o = O::MAC_CTX_CMD__AC + txf as usize * Z::AC_QOS;
                put16(&mut b, o + O::AC_QOS__CW_MIN, cwmin);
                put16(&mut b, o + O::AC_QOS__CW_MAX, cwmax);
                b[o + O::AC_QOS__AIFSN] = aifsn;
                b[o + O::AC_QOS__FIFOS_MASK] = 1 << txf;
                put16(&mut b, o + O::AC_QOS__EDCA_TXOP, txop);
            }
            let mut filt = R::MAC_FILTER_ACCEPT_GRP;
            if assoc.map_or(true, |(_, dtim)| dtim == 0) { filt |= R::MAC_FILTER_IN_BEACON; }
            put32(&mut b, O::MAC_CTX_CMD__FILTER_FLAGS, filt);
            let s = O::MAC_CTX_CMD__STA;
            let bi = self.beacon_int.max(1) as u32;
            put32(&mut b, s + O::MAC_DATA_STA__IS_ASSOC, assoc.is_some() as u32);
            put32(&mut b, s + O::MAC_DATA_STA__BI, bi);
            put32(&mut b, s + O::MAC_DATA_STA__DTIM_INTERVAL, bi * assoc.map_or(1, |(_, d)| d.max(1) as u32));
            put32(&mut b, s + O::MAC_DATA_STA__LISTEN_INTERVAL, 10);
            put32(&mut b, s + O::MAC_DATA_STA__ASSOC_ID, assoc.map_or(0, |(a, _)| a as u32 & 0x3fff));
        }
        self.cmd(R::MAC_CONTEXT_CMD, &b, true)?;
        Ok(())
    }

    fn binding(&mut self, action: u32) -> Result<(), &'static str> {
        let mut b = vec![0u8; Z::BINDING_CMD];
        put32(&mut b, O::BINDING_CMD__ACTION, action);
        put32(&mut b, O::BINDING_CMD__PHY, 0);
        put32(&mut b, O::BINDING_CMD__MACS, 0);
        for i in 1..R::MAX_MACS_IN_BINDING as usize { put32(&mut b, O::BINDING_CMD__MACS + 4 * i, R::FW_CTXT_INVALID); }
        let cdb = self.capa(R::UCODE_TLV_CAPA_CDB_SUPPORT);
        put32(&mut b, O::BINDING_CMD__LMAC_ID, if self.channel <= 14 || !cdb { R::LMAC_24G_INDEX } else { R::LMAC_5G_INDEX });
        if self.cmd_status(R::BINDING_CONTEXT_CMD, &b)? != 0 { return Err("binding rejected"); }
        Ok(())
    }

    fn add_sta(&mut self, update: bool) -> Result<(), &'static str> {
        let mut b = vec![0u8; Z::ADD_STA_CMD];
        b[O::ADD_STA_CMD__STA_ID] = R::STATION_ID as u8;
        b[O::ADD_STA_CMD__STATION_TYPE] = R::STA_LINK as u8;
        b[O::ADD_STA_CMD__ADD_MODIFY] = update as u8;
        if !update { b[O::ADD_STA_CMD__ADDR..O::ADD_STA_CMD__ADDR + 6].copy_from_slice(&self.bssid); }
        put32(&mut b, O::ADD_STA_CMD__STATION_FLAGS_MSK, R::STA_FLG_FAT_EN_MSK | R::STA_FLG_MIMO_EN_MSK);
        let st = self.cmd_status(R::ADD_STA, &b)?;
        if st & R::ADD_STA_STATUS_MASK != R::ADD_STA_SUCCESS { return Err("station rejected"); }
        Ok(())
    }

    fn rm_sta(&mut self) -> Result<(), &'static str> {
        let mut b = vec![0u8; Z::RM_STA_CMD];
        b[O::RM_STA_CMD__STA_ID] = R::STATION_ID as u8;
        self.cmd(R::REMOVE_STA, &b, true)?;
        Ok(())
    }

    fn txq_cfg(&mut self, enable: bool) -> Result<(), &'static str> {
        let v = self.cmd_ver(R::DATA_PATH_GROUP, R::SCD_QUEUE_CONFIG_CMD);
        let (desc, bc) = { let r = &mut self.txq[MGMT_QUEUE]; r.reset(); (r.desc.phys, r.bc.phys) };
        let cb = (TX_RING as u32).trailing_zeros() - 3;
        let r = if v == 0 || v == R::FW_CMD_VER_UNKNOWN as u8 {
            let mut b = vec![0u8; Z::TX_QUEUE_CFG_CMD];
            b[O::TX_QUEUE_CFG_CMD__STA_ID] = R::STATION_ID as u8;
            b[O::TX_QUEUE_CFG_CMD__TID] = R::MGMT_TID as u8;
            if enable {
                put16(&mut b, O::TX_QUEUE_CFG_CMD__FLAGS, R::TX_QUEUE_CFG_ENABLE_QUEUE as u16);
                put32(&mut b, O::TX_QUEUE_CFG_CMD__CB_SIZE, cb);
                put64(&mut b, O::TX_QUEUE_CFG_CMD__BYTE_CNT_ADDR, bc);
                put64(&mut b, O::TX_QUEUE_CFG_CMD__TFDQ_ADDR, desc);
            }
            self.cmd(R::SCD_QUEUE_CFG, &b, true)?
        } else if v == 3 {
            let mut b = vec![0u8; Z::SCD_QUEUE_CFG_CMD];
            if enable {
                put32(&mut b, O::SCD_QUEUE_CFG_CMD__OPERATION, R::SCD_QUEUE_ADD);
                put64(&mut b, O::SCD_QUEUE_CFG_CMD__U__ADD__TFDQ_DRAM_ADDR, desc);
                put64(&mut b, O::SCD_QUEUE_CFG_CMD__U__ADD__BC_DRAM_ADDR, bc);
                put32(&mut b, O::SCD_QUEUE_CFG_CMD__U__ADD__CB_SIZE, cb);
                put32(&mut b, O::SCD_QUEUE_CFG_CMD__U__ADD__STA_MASK, 1 << R::STATION_ID);
                b[O::SCD_QUEUE_CFG_CMD__U__ADD__TID] = R::MGMT_TID as u8;
            } else {
                put32(&mut b, O::SCD_QUEUE_CFG_CMD__OPERATION, R::SCD_QUEUE_REMOVE);
                put32(&mut b, O::SCD_QUEUE_CFG_CMD__U__REMOVE__STA_MASK, 1 << R::STATION_ID);
                put32(&mut b, O::SCD_QUEUE_CFG_CMD__U__REMOVE__TID, R::MGMT_TID);
            }
            self.cmd(R::DATA_PATH_GROUP << 8 | R::SCD_QUEUE_CONFIG_CMD, &b, true)?
        } else {
            return Err("unsupported SCD_QUEUE_CFG version");
        };
        if enable {
            if r.len() != Z::TX_QUEUE_CFG_RSP { return Err("bad queue config response"); }
            let q = get16(&r, O::TX_QUEUE_CFG_RSP__QUEUE_NUMBER) as usize;
            let wp = get16(&r, O::TX_QUEUE_CFG_RSP__WRITE_POINTER) as usize;
            if q != MGMT_QUEUE || wp != 0 { return Err("firmware assigned an unexpected TX queue"); }
        }
        Ok(())
    }

    fn session_protect(&mut self, on: bool) -> Result<(), &'static str> {
        if !on && !self.te_active { return Ok(()); }
        let mut b = vec![0u8; Z::SESSION_PROT_CMD];
        put32(&mut b, O::SESSION_PROT_CMD__ACTION, if on { R::FW_CTXT_ACTION_ADD } else { R::FW_CTXT_ACTION_REMOVE });
        put32(&mut b, O::SESSION_PROT_CMD__CONF_ID, R::SESSION_PROTECT_CONF_ASSOC);
        if on { put32(&mut b, O::SESSION_PROT_CMD__DURATION_TU, self.beacon_int.max(100) as u32 * 9); }
        self.cmd(R::MAC_CONF_GROUP << 8 | R::SESSION_PROTECTION_CMD, &b, true)?;
        self.te_active = on;
        Ok(())
    }

    fn auth_setup(&mut self) -> Result<(), &'static str> {
        self.phy_ctxt(R::FW_CTXT_ACTION_ADD)?; self.phy_active = true;
        self.mac_ctxt(R::FW_CTXT_ACTION_ADD, None)?; self.mac_active = true;
        self.binding(R::FW_CTXT_ACTION_ADD)?; self.binding_active = true;
        self.add_sta(false)?; self.sta_active = true;
        self.txq_cfg(true)?; self.queue_active = true;
        self.session_protect(true)?;
        Ok(())
    }

    fn teardown(&mut self) {
        let _ = self.session_protect(false);
        if self.queue_active {
            let v = self.cmd_ver(R::DATA_PATH_GROUP, R::SCD_QUEUE_CONFIG_CMD);
            if v == 3 { let _ = self.txq_cfg(false); }
            self.queue_active = false;
        }
        if self.sta_active { let _ = self.rm_sta(); self.sta_active = false; }
        if self.binding_active { let _ = self.binding(R::FW_CTXT_ACTION_REMOVE); self.binding_active = false; }
        if self.mac_active { let _ = self.mac_ctxt(R::FW_CTXT_ACTION_REMOVE, None); self.mac_active = false; }
        if self.phy_active { let _ = self.phy_ctxt(R::FW_CTXT_ACTION_REMOVE); self.phy_active = false; }
        if let Some(r) = self.txq.get_mut(MGMT_QUEUE) { r.reset(); }
    }

    fn run_setup(&mut self, aid: u16) -> Result<(), &'static str> {
        self.add_sta(true)?;
        self.mac_ctxt(R::FW_CTXT_ACTION_MODIFY, Some((aid, 1)))?;
        // smart FIFO: only when the firmware does not handle it itself
        if !self.api(R::UCODE_TLV_API_SMART_FIFO_OFFLOAD) {
            let mut b = vec![0u8; Z::SF_CFG_CMD];
            put32(&mut b, O::SF_CFG_CMD__STATE, R::SF_FULL_ON);
            put32(&mut b, O::SF_CFG_CMD__WATERMARK + 4 * R::SF_LONG_DELAY_ON as usize, R::SF_W_MARK_SCAN);
            put32(&mut b, O::SF_CFG_CMD__WATERMARK + 4 * R::SF_FULL_ON as usize, R::SF_W_MARK_LEGACY);
            let n = (R::SF_NUM_SCENARIO * R::SF_NUM_TIMEOUT_TYPES) as usize;
            for i in 0..n {
                put32(&mut b, O::SF_CFG_CMD__LONG_DELAY_TIMEOUTS + 4 * i, R::SF_LONG_DELAY_AGING_TIMER);
                // aging / idle timers (iwx_sf_full_timeout)
                put32(&mut b, O::SF_CFG_CMD__FULL_ON_TIMEOUTS + 4 * i, if i % 2 == 0 { 160 } else { 320 });
            }
            self.cmd(R::REPLY_SF_CFG_CMD, &b, false)?;
        }
        // multicast from our BSS
        let mut b = vec![0u8; (Z::MCAST_FILTER_CMD + 3) & !3];
        b[O::MCAST_FILTER_CMD__FILTER_OWN] = 1;
        b[O::MCAST_FILTER_CMD__PASS_ALL] = 1;
        b[O::MCAST_FILTER_CMD__BSSID..O::MCAST_FILTER_CMD__BSSID + 6].copy_from_slice(&self.bssid);
        self.cmd(R::MCAST_FILTER_CMD, &b, true)?;
        // power: constantly awake (CAM), with keep-alive
        self.cmd(R::POWER_TABLE_CMD, &vec![0u8; Z::DEVICE_POWER_CMD], true)?;
        let mut b = vec![0u8; Z::MAC_POWER_CMD];
        put16(&mut b, O::MAC_POWER_CMD__KEEP_ALIVE_SECONDS, (R::POWER_KEEP_ALIVE_PERIOD_SEC as u16).max(1));
        self.cmd(R::MAC_PM_POWER_TABLE, &b, true)?;
        self.rate_init()?;
        let _ = self.session_protect(false);
        Ok(())
    }

    /// Firmware rate control for legacy (non-HT) rates.
    fn rate_init(&mut self) -> Result<(), &'static str> {
        // iwx rate indices: 0-3 CCK 1/2/5.5/11, 4-11 OFDM 6..54
        let rates: u16 = if self.channel <= 14 { 0x0fff } else { 0x0ff0 };
        let v4 = self.cmd_ver(R::DATA_PATH_GROUP, R::TLC_MNG_CONFIG_CMD) == 4;
        let chains = match self.valid_tx_ant() & 3 { 0 => R::TLC_MNG_CHAIN_A_MSK as u8, a => a };
        let b = if v4 {
            let mut b = vec![0u8; Z::TLC_CONFIG_CMD_V4];
            b[O::TLC_CONFIG_CMD_V4__STA_ID] = R::STATION_ID as u8;
            b[O::TLC_CONFIG_CMD_V4__MAX_CH_WIDTH] = R::TLC_MNG_CH_WIDTH_20MHZ as u8;
            b[O::TLC_CONFIG_CMD_V4__MODE] = R::TLC_MNG_MODE_NON_HT as u8;
            b[O::TLC_CONFIG_CMD_V4__CHAINS] = chains;
            put16(&mut b, O::TLC_CONFIG_CMD_V4__NON_HT_RATES, rates);
            put16(&mut b, O::TLC_CONFIG_CMD_V4__MAX_MPDU_LEN, 2346);
            b
        } else {
            let mut b = vec![0u8; Z::TLC_CONFIG_CMD_V3];
            b[O::TLC_CONFIG_CMD_V3__STA_ID] = R::STATION_ID as u8;
            b[O::TLC_CONFIG_CMD_V3__MAX_CH_WIDTH] = R::TLC_MNG_CH_WIDTH_20MHZ as u8;
            b[O::TLC_CONFIG_CMD_V3__MODE] = R::TLC_MNG_MODE_NON_HT as u8;
            b[O::TLC_CONFIG_CMD_V3__CHAINS] = chains;
            put16(&mut b, O::TLC_CONFIG_CMD_V3__NON_HT_RATES, rates);
            put16(&mut b, O::TLC_CONFIG_CMD_V3__MAX_MPDU_LEN, 2346);
            b
        };
        self.cmd(R::DATA_PATH_GROUP << 8 | R::TLC_MNG_CONFIG_CMD, &b, false)?;
        Ok(())
    }

    // ---- transmit (iwx_tx) ----

    fn tx(&mut self, f: &[u8]) -> bool {
        if self.st != St::Ready || !self.queue_active || f.len() < 24 || f.len() > 2400 { return false; }
        let ax = self.ax210();
        let fc0 = f[0];
        let ftype = (fc0 >> 2) & 3;
        let mut hl = 24;
        if ftype == 2 { if f[1] & 3 == 3 { hl += 6; } if fc0 & 0x80 != 0 { hl += 2; } }
        let mcast = f[4] & 1 != 0;
        let mut flags = R::TX_FLAGS_ENCRYPT_DIS;
        let mut rate = 0u32;
        if mcast || ftype != 2 {
            flags |= R::TX_FLAGS_CMD_RATE;
            // lowest basic rate: CCK 1 Mbps on 2.4 GHz, OFDM 6 Mbps on 5 GHz
            let ant = self.valid_tx_ant();
            let first = if ant == 0 { 1 } else { ant & ant.wrapping_neg() } as u32;
            rate = first * R::RATE_MCS_ANT_A_MSK;
            if self.channel <= 14 {
                rate |= if self.rate_v2 { R::RATE_MCS_CCK_MSK } else { R::RATE_MCS_CCK_MSK_V1 | 10 };
            } else if self.rate_v2 {
                rate |= R::RATE_MCS_LEGACY_OFDM_MSK;
            } else {
                rate |= 13;
            }
        }
        if f.len() > hl + 8 && f[hl + 6] == 0x88 && f[hl + 7] == 0x8e { flags |= R::TX_FLAGS_HIGH_PRI; }
        let max_hw = if ax { R::TFD_QUEUE_SIZE_MAX_GEN3 as usize } else { R::TFD_QUEUE_SIZE_MAX as usize };
        let ring = &mut self.txq[MGMT_QUEUE];
        if ring.queued >= TX_RING - 16 { return false; }
        let idx = ring.cur;
        let Some(slot) = ring.slot(idx) else { return false };
        let b = unsafe { core::slice::from_raw_parts_mut(phys_to_virt(slot), PAGE) };
        let pad = if hl & 3 != 0 { 4 - (hl & 3) } else { 0 };
        let mut offload = ((hl / 2) as u32 & R::TX_CMD_OFFLD_MH_MASK) << 8;
        if pad != 0 { offload |= R::TX_CMD_OFFLD_PAD; }
        // command header (narrow) + TX command + 802.11 header + pad
        b[..256].fill(0);
        b[0] = R::TX_CMD as u8; b[1] = 0; b[2] = idx as u8; b[3] = MGMT_QUEUE as u8;
        let t = Z::CMD_HEADER;
        let txcmd = if ax {
            put16(b, t + O::TX_CMD_GEN3__LEN, f.len() as u16);
            put32(b, t + O::TX_CMD_GEN3__OFFLOAD_ASSIST, offload);
            put16(b, t + O::TX_CMD_GEN3__FLAGS, flags as u16);
            put32(b, t + O::TX_CMD_GEN3__RATE_N_FLAGS, rate);
            Z::TX_CMD_GEN3
        } else {
            put16(b, t + O::TX_CMD_GEN2__LEN, f.len() as u16);
            put16(b, t + O::TX_CMD_GEN2__OFFLOAD_ASSIST, offload as u16);
            put32(b, t + O::TX_CMD_GEN2__FLAGS, flags);
            put32(b, t + O::TX_CMD_GEN2__RATE_N_FLAGS, rate);
            Z::TX_CMD_GEN2
        };
        let h = t + txcmd;
        b[h..h + hl].copy_from_slice(&f[..hl]);
        let first_len = h + hl + pad;
        let body = 512;
        let blen = f.len() - hl;
        b[body..body + blen].copy_from_slice(&f[hl..]);
        let first = R::FIRST_TB_SIZE as usize;
        let d = ring.desc.buf();
        let o = idx * Z::TFH_TFD;
        d[o..o + Z::TFH_TFD].fill(0);
        let tb = |d: &mut [u8], n: usize, len: usize, addr: u64| {
            let p = o + O::TFH_TFD__TBS + n * Z::TFH_TB;
            put16(d, p + O::TFH_TB__TB_LEN, len as u16);
            put64(d, p + O::TFH_TB__ADDR, addr);
        };
        tb(d, 0, first, slot);
        tb(d, 1, first_len - first, slot + first as u64);
        let mut ntb = 2;
        if blen > 0 { tb(d, 2, blen, slot + body as u64); ntb = 3; }
        put16(d, o + O::TFH_TFD__NUM_TBS, ntb as u16);
        // byte count table
        let filled = O::TFH_TFD__TBS + ntb * Z::TFH_TB;
        let chunks = ((filled + 63) / 64 - 1) as u16;
        let bc = ring.bc.buf();
        if ax { put16(bc, idx * 2, f.len() as u16 | (chunks << 14)); }
        else { put16(bc, idx * 2, ((f.len() + 3) / 4) as u16 | (chunks << 12)); }
        ring.cur = (ring.cur + 1) % TX_RING;
        ring.cur_hw = (ring.cur_hw + 1) % max_hw;
        ring.queued += 1;
        let cur_hw = ring.cur_hw;
        crate::arch::cpu::dma_mb();
        self.wr(R::HBUS_TARG_WRPTR, (MGMT_QUEUE as u32) << 16 | cur_hw as u32);
        true
    }

    fn try_bringup(&mut self) {
        if crate::arch::pit::tsc_mhz() <= 1 {
            if self.tries == 0 { crate::klog!("iwx: no calibrated TSC, cannot time the firmware start; adapter left off"); }
            self.tries = 1; self.next_try = u64::MAX; self.why = String::from("no calibrated TSC");
            self.st = St::Failed;
            return;
        }
        self.tries += 1;
        if self.tries == 1 && self.why != "firmware pending" { crate::klog!("iwx: starting the adapter (firmware {})", self.cfg.fw); }
        match self.bringup() {
            Ok(()) => {
                self.st = St::Ready;
                self.why.clear();
                let five = self.chans.iter().filter(|c| c.0 > 14).count();
                crate::klog!("iwx: ready, {} channels ({} at 5 GHz), MAC {}", self.chans.len(), five, crate::net::addr::fmt_mac(&self.mac));
            }
            Err(e) => {
                if e == "firmware pending" {
                    // being read from disk in process context: retry soon
                    if self.why != "firmware pending" { self.pending_since = now_ms(); }
                    else if self.pending_since != 0 && now_ms() > self.pending_since + 15_000 {
                        crate::klog!("iwx: the firmware files have not been read after 15 s (still waiting)");
                        self.pending_since = 0;
                    }
                    self.why = e;
                    self.tries -= 1;
                    self.next_try = now_ms() + 200;
                    return;
                }
                let missing = e.contains("not installed");
                if !missing || self.tries == 1 { crate::klog!("iwx: {}", e); }
                self.why = e;
                self.stop_device();
                self.st = if missing { St::NoFirmware } else { St::Failed };
                self.next_try = now_ms() + if missing { 5_000 } else if self.tries < 4 { 5_000 } else { 120_000 };
            }
        }
    }
}

/// Pick the PNVM sections for this SKU and radio (iwx_pnvm_parse).
fn pnvm_sections(d: &[u8], sku: [u32; 3], hw_rev: u32, rf_id: u32) -> Option<Vec<Vec<u8>>> {
    let tlvs = |b: &[u8]| -> Vec<(u32, usize, usize)> {
        let mut v = Vec::new();
        let mut p = 0;
        while p + 8 <= b.len() {
            let (t, l) = (get32(b, p), get32(b, p + 4) as usize);
            if p + 8 + l > b.len() { break; }
            v.push((t, p + 8, l));
            p += 8 + ((l + 3) & !3);
        }
        v
    };
    let all = tlvs(d);
    for (k, &(t, off, l)) in all.iter().enumerate() {
        if t != R::UCODE_TLV_PNVM_SKU || l < 12 { continue; }
        if [get32(d, off), get32(d, off + 4), get32(d, off + 8)] != sku { continue; }
        let mut segs = Vec::new();
        let mut hw_match = false;
        for &(t2, o2, l2) in &all[k + 1..] {
            match t2 {
                x if x == R::UCODE_TLV_PNVM_SKU => break,
                x if x == R::UCODE_TLV_HW_TYPE && l2 >= 4 => {
                    if get16(d, o2) as u32 == hw_rev_type(hw_rev) && get16(d, o2 + 2) as u32 == rf_type(rf_id) { hw_match = true; }
                }
                x if x == R::UCODE_TLV_SEC_RT && l2 >= 4 => {
                    if get32(d, o2) == 0xddddeeee { continue; }
                    segs.push(d[o2 + Z::PNVM_SECTION..o2 + l2].to_vec());
                }
                _ => {}
            }
        }
        if hw_match && !segs.is_empty() { return Some(segs); }
    }
    None
}

impl NetDriver for Iwx {
    fn transmit(&mut self, _frame: &[u8]) -> bool { false }
    fn receive(&mut self) -> Option<Vec<u8>> {
        if self.st == St::Ready && self.rxq.is_empty() { self.service(); }
        let (f, rssi, ch) = self.rxq.pop_front()?;
        self.rssi = rssi;
        self.rx_chan = ch;
        Some(f)
    }
    fn link_up(&self) -> bool { self.st == St::Ready && self.sta_active }
    fn suspend(&mut self) {
        if self.st != St::Ready { return; }
        self.lost = true;
        self.stop_device();
        self.st = St::Failed;
        self.why = String::from("asleep");
        self.next_try = u64::MAX;
    }
    fn resume(&mut self) {
        // (without counting it as a fault: those make the next try wait)
        if self.why == "asleep" { self.why.clear(); self.tries = 0; self.next_try = 0; }
    }
    fn poll_link(&mut self) {
        let now = now_ms();
        if self.st != St::Ready {
            if !WANTED.load(core::sync::atomic::Ordering::Relaxed) { return; }
            if self.last_report == 0 { self.last_report = now; crate::klog!("iwx: bring-up scheduler running"); }
            else if now > self.last_report + 30_000 && self.st != St::Failed {
                self.last_report = now;
                crate::klog!("iwx: not ready after {} s: {} (tries {}, next in {} ms)", now / 1000,
                    if self.why.is_empty() { "no attempt finished yet" } else { self.why.as_str() }, self.tries, self.next_try.saturating_sub(now));
            }
            if now >= self.next_try { self.try_bringup(); }
            return;
        }
        if self.scanning && now > self.scan_deadline { crate::klog!("iwx: scan timed out"); self.scanning = false; }
    }
    fn describe(&self) -> String {
        format!("Intel {} (iwx), firmware {}{}", model(self.pci.device), self.cfg.fw,
            match self.st { St::Ready => String::new(),
                St::NoFirmware if !WANTED.load(core::sync::atomic::Ordering::Relaxed) => String::from(", starting"),
                St::NoFirmware if self.why == "firmware pending" || self.tries == 0 => String::from(", starting"), St::NoFirmware => String::from(", waiting for iwx-firmware"), St::Failed => format!(", stopped: {}", self.why) })
    }
    fn wlan(&mut self) -> Option<&mut dyn WlanDriver> { Some(self) }
    fn speed_mbps(&self) -> u32 { 54 }
}

impl WlanDriver for Iwx {
    fn tx80211(&mut self, frame: &[u8]) -> bool { self.tx(frame) }
    fn set_channel(&mut self, _ch: u8) -> bool { true }
    fn channels(&self) -> Vec<u8> { self.chans.iter().map(|c| c.0).collect() }
    fn last_rssi(&self) -> i8 { self.rssi }
    fn last_channel(&self) -> u8 { self.rx_chan }
    fn hw_scan(&mut self, ssid: &str) -> Option<bool> {
        if self.st != St::Ready { return Some(false); }
        if self.scanning { return Some(true); }
        if self.sta_active { self.teardown(); }
        match self.start_scan(ssid) {
            Ok(()) => Some(true),
            Err(e) => { crate::klog!("iwx: scan failed: {}", e); Some(false) }
        }
    }
    fn scanning(&self) -> bool { self.scanning }
    fn ready(&self) -> bool { self.st == St::Ready }
    fn join_bss(&mut self, bssid: &[u8; 6], channel: u8, beacon_int: u16) -> bool {
        if self.st != St::Ready || channel == 0 { return false; }
        if self.sta_active || self.phy_active { self.teardown(); }
        self.bssid = *bssid;
        self.channel = channel;
        self.beacon_int = if beacon_int == 0 { 100 } else { beacon_int };
        match self.auth_setup() {
            Ok(()) => true,
            Err(e) => { crate::klog!("iwx: cannot join channel {}: {}", channel, e); self.teardown(); false }
        }
    }
    fn assoc_done(&mut self, aid: u16) {
        if self.st != St::Ready || !self.sta_active { return; }
        if let Err(e) = self.run_setup(aid) { crate::klog!("iwx: post-association setup failed: {}", e); }
    }
    fn leave_bss(&mut self) {
        if self.st == St::Ready { self.teardown(); }
    }
    fn lost(&mut self) -> bool { core::mem::take(&mut self.lost) }
}
