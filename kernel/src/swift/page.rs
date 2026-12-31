//! A page of a program that is not there yet: given without the kernel lock,
//! if it is fresh memory or a page of a file that is in memory already.
//!
//! The mapping is held (`vmas`) from the look at it to the entry in the table.
//! Whoever takes a mapping away or changes it does that to the list first and
//! to the tables then, so nothing given here is overlooked. Only entries that
//! are empty are written, at one go (Pte::fill): of two that give a page to
//! the same place one comes too late, and takes his back.
use super::{ask, grab, Quick, KNOWN};
use crate::arch::idt::TrapFrame;
use crate::arch::{cpu, smp};
use crate::mm::paging::{self, AddressSpace, Backing, Vma, PROT_EXEC, PROT_WRITE};
use crate::mm::{pmm, PAGE_SIZE};
use core::sync::atomic::Ordering::{Relaxed, SeqCst};

/// True: it is there now.
pub fn page(tf: &TrapFrame) -> bool {
    let c = smp::this();
    let q = &mut c.quick;
    if q.state.load(Relaxed) != KNOWN && !ask(q) { return false; }
    q.inside = true;
    let r = give(q, cpu::read_cr2(), tf.error & 2 != 0, tf.error & 16 != 0).is_some();
    q.inside = false;
    if r { c.minor += 1; q.pages += 1; }
    r
}

fn give(q: &Quick, addr: u64, write: bool, run: bool) -> Option<()> {
    if addr >= paging::USER_TOP || crate::cgroup::watches_memory() { return None; }
    let (page, sp) = (addr & !0xfff, q.space);
    // (who writes wants a page of its own: that takes the longest, and is done
    // before anything is held)
    let own = if write { Some(Fresh(pmm::alloc_zeroed()?)) } else { None };
    if sp.is_null() || q.state.load(SeqCst) != KNOWN { return None; }
    let sp = unsafe { &*sp };
    if sp.trapped.load(Relaxed) { return None; }
    let list = grab(&sp.vmas)?;
    let m = list.at(addr)?;
    if m.prot == 0 || write && m.prot & PROT_WRITE == 0 || run && m.prot & PROT_EXEC == 0 { return None; }
    let flags = paging::prot_flags(m.prot);
    match &m.backing {
        Backing::Anon => {
            let f = match own { Some(f) => f.keep(), None => pmm::alloc_zeroed()? };
            sp.fill(page, f, flags, true)?;
            if write { sp.ahead(m, page, flags); }
            Some(())
        }
        Backing::Shm { obj, offset, shared } => {
            let at = (offset + (page - m.start)) / PAGE_SIZE;
            if write && !*shared {
                let f = own?;
                obj.copy_now(at, f.0)?;
                return sp.fill(page, f.keep(), flags, true);
            }
            let flags = if *shared { flags | paging::SHM } else { flags & !paging::W | paging::COW };
            around(sp, m, page, at, obj, flags)
        }
        _ => None,
    }
}

/// The page of the file and its neighbours that are in memory too.
fn around(sp: &AddressSpace, m: &Vma, page: u64, at: u64, obj: &crate::mm::shm::ShmObj, flags: u64) -> Option<()> {
    const N: u64 = 16;
    let from = (page & !(N * PAGE_SIZE - 1)).max(m.start);
    let to = ((page & !(N * PAGE_SIZE - 1)) + N * PAGE_SIZE).min(m.end);
    let (n, me) = (((to - from) / PAGE_SIZE) as usize, ((page - from) / PAGE_SIZE) as usize);
    let mut near = [0u64; N as usize];
    // (which the tables have already is not asked for)
    let want = sp.empty(from, n)?;
    if want >> me & 1 == 0 { return None; }
    obj.near_now(at - me as u64, &mut near[..n], me, want, m.prot & PROT_WRITE != 0 && flags & paging::SHM != 0)?;
    sp.fill(page, near[me], flags, true)?;
    for i in (0..n).filter(|i| *i != me && near[*i] != 0) { sp.fill(from + i as u64 * PAGE_SIZE, near[i], flags, true); }
    Some(())
}

/// A frame that goes back if nobody wants it.
struct Fresh(u64);
impl Fresh { fn keep(self) -> u64 { let f = self.0; core::mem::forget(self); f } }
impl Drop for Fresh { fn drop(&mut self) { pmm::free(self.0); } }
