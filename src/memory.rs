//! Conservative physical frame allocator: conventional memory below 4 GiB.
//! No firmware/loader/runtime/MMIO reclamation. Single CPU, interrupts off.
use crate::{boot::BootInfo, cpu};
use core::ptr;
const PAGE: u64 = 4096;
const LIMIT: u64 = 1<<32;
const WORDS: usize = (LIMIT/PAGE/64) as usize;
pub struct Allocator {
    managed: [u64; WORDS],
    free: [u64; WORDS],
    pub total: u64,
    pub available: u64,
    cursor: usize,
}
static mut ALLOCATOR: Allocator = Allocator {
    managed: [0; WORDS], free: [0; WORDS], total: 0, available: 0, cursor: 0,
};
impl Allocator {
    fn add_range(&mut self, start: u64, end: u64) -> Result<(), &'static str> {
        let mut first = (start/PAGE) as usize;
        let last = (end/PAGE) as usize;
        while first < last {
            let w = first/64;
            let bit = first%64;
            let count = (64-bit).min(last-first);
            let mask = if count == 64 { u64::MAX } else { ((1u64<<count)-1)<<bit };
            if self.managed[w] & mask != 0 { return Err("OVERLAPPING_CONVENTIONAL_MEMORY"); }
            self.managed[w] |= mask;
            self.free[w] |= mask;
            self.total += count as u64;
            self.available += count as u64;
            first += count;
        }
        Ok(())
    }
    /// Permanently reserve a contiguous region for the kernel heap, never
    /// return its frames from allocate() or accept them in release().
    pub fn reserve_contiguous(&mut self, pages: usize) -> Option<u64> {
        if pages==0 || pages as u64>self.available || pages>WORDS*64{return None;}
        let mut run=0usize;
        for (w,bits) in self.free.iter().copied().enumerate(){
            if bits==0{run=0;continue;}
            for bit in 0..64{if bits&(1u64<<bit)==0{run=0;continue;}run+=1;
                if run==pages{
                    let first=w*64+bit+1-pages;
                    let base=first as u64*PAGE;
                    if !(0..pages).all(|i|cpu::writable_identity(base+i as u64*PAGE)){return None;}
                    for frame in first..first+pages{
                        let mask=1u64<<(frame%64);
                        self.free[frame/64]&=!mask;
                        self.managed[frame/64]&=!mask;
                    }
                    self.available-=pages as u64;self.total-=pages as u64;
                    return Some(base);
                }
            }
        }
        None
    }
    /// Exact low image aperture: only conventional, currently free frames.
    /// Exclude it permanently from both allocation and release before heap init.
    pub fn reserve_fixed_window(&mut self,base:u64,pages:usize)->bool{
        if base%PAGE!=0||pages==0{return false;}
        let Some(end)=base.checked_add((pages as u64).saturating_mul(PAGE))else{return false;};
        if end>LIMIT||pages as u64>self.available{return false;}
        let first=(base/PAGE)as usize;
        if !(first..first+pages).all(|n|{
            let bit=1u64<<(n%64);
            self.free[n/64]&bit!=0&&self.managed[n/64]&bit!=0&&cpu::writable_identity(n as u64*PAGE)
        }){return false;}
        for n in first..first+pages{
            let mask=!(1u64<<(n%64));self.free[n/64]&=mask;self.managed[n/64]&=mask;
        }
        self.available-=pages as u64;self.total-=pages as u64;true
    }
    // Reserve a contiguous 16 MiB low window, separate from all kernel frames.
    // Keep the entire window within one 1 GiB PDPT slot for safe restoration.
    pub fn reserve_x86_window(&mut self)->Option<u64>{
        const WORD_COUNT:usize=64;
        const PAGES:u64=4096;
        for w in (24..=(0x80000000u64/PAGE/64)as usize-WORD_COUNT).step_by(8){
            let base=w as u64*64*PAGE;
            if base>>30!=(base+PAGES*PAGE-1)>>30{continue;}
            if self.free[w..w+WORD_COUNT].iter().any(|v|*v!=u64::MAX){continue;}
            if !(0..PAGES).all(|i|cpu::writable_identity(base+i*PAGE)){continue;}
            for j in w..w+WORD_COUNT{self.free[j]=0;self.managed[j]=0;}
            self.available-=PAGES;self.total-=PAGES;return Some(base);
        }None
    }
    pub fn allocate(&mut self) -> Option<u64> {
        for i in self.cursor..WORDS {
            let bits = self.free[i];
            if bits != 0 {
                let bit = bits.trailing_zeros() as usize;
                self.free[i] &= !(1u64<<bit);
                self.available -= 1;
                self.cursor = i;
                return Some(((i*64+bit) as u64)*PAGE);
            }
        }
        None
    }
    pub fn release(&mut self, address: u64) -> bool {
        if address >= LIMIT || address%PAGE != 0 { return false; }
        let n = (address/PAGE) as usize;
        let w = n/64;
        let mask = 1u64<<(n%64);
        if self.managed[w]&mask == 0 || self.free[w]&mask != 0 { return false; }
        self.free[w] |= mask;
        self.available += 1;
        self.cursor = self.cursor.min(w);
        true
    }
}
pub fn init(info: &BootInfo) -> Result<&'static mut Allocator, &'static str> {
    // One call during bootstrap, no concurrency; exclusive ownership thereafter.
    let a = unsafe { &mut *ptr::addr_of_mut!(ALLOCATOR) };
    if a.total != 0 { return Err("ALLOCATOR_ALREADY_INITIALISED"); }
    let reserved_fb = info.framebuffer.map(|fb| {
        let start = (fb.base as u64) & !(PAGE-1);
        let end = (fb.base as u64).saturating_add(fb.size as u64).saturating_add(PAGE-1) & !(PAGE-1);
        (start,end)
    });
    for offset in (0..info.map_size).step_by(info.descriptor_size) {
        let (kind,start,pages) = unsafe {
            let p = info.map.add(offset);
            (ptr::read_unaligned(p.cast::<u32>()), ptr::read_unaligned(p.add(8).cast::<u64>()), ptr::read_unaligned(p.add(24).cast::<u64>()))
        };
        if kind != 7 { continue; }
        if start%PAGE != 0 { return Err("UNALIGNED_MEMORY_RANGE"); }
        let end = pages.checked_mul(PAGE).and_then(|n|start.checked_add(n)).ok_or("INVALID_MEMORY_RANGE")?;
        let lo = start.max(0x100000);
        let hi = end.min(LIMIT);
        if lo >= hi { continue; }
        if let Some((fb_lo,fb_hi)) = reserved_fb {
            if lo < fb_hi && fb_lo < hi {
                if lo < fb_lo { a.add_range(lo,fb_lo.min(hi))?; }
                if fb_hi < hi { a.add_range(fb_hi.max(lo),hi)?; }
                continue;
            }
        }
        a.add_range(lo,hi)?;
    }
    if a.total < 16 { return Err("INSUFFICIENT_CONVENTIONAL_MEMORY"); }
    Ok(a)
}
pub fn self_test(a: &mut Allocator) -> Result<(), &'static str> {
    let before = a.available;
    let mut frames = [0u64; 8];
    for i in 0..frames.len() {
        let p = a.allocate().ok_or("ALLOC_FAILED")?;
        if p%PAGE != 0 || frames[..i].contains(&p) || !cpu::writable_identity(p) { return Err("BAD_FRAME"); }
        frames[i] = p;
        // Distinct patterns across frames reveal aliases; entire pages tested.
        for j in 0..512usize {
            unsafe { ptr::write_volatile((p as *mut u64).add(j), 0x4835_4b00_0000_0000 | ((i as u64)<<16) | j as u64); }
        }
    }
    for (i,p) in frames.iter().enumerate() {
        for j in 0..512usize {
            let value = unsafe { ptr::read_volatile((*p as *const u64).add(j)) };
            if value != (0x4835_4b00_0000_0000 | ((i as u64)<<16) | j as u64) { return Err("FRAME_DATA_MISMATCH"); }
            unsafe { ptr::write_volatile((*p as *mut u64).add(j),0); }
        }
    }
    if a.release(0) || a.release(frames[0]+1) || a.available != before-8 { return Err("INVALID_FREE_ACCEPTED"); }
    for p in frames { if !a.release(p) { return Err("FREE_FAILED"); } }
    if a.release(frames[0]) || a.available != before { return Err("DOUBLE_FREE_OR_ACCOUNTING"); }
    let reused = a.allocate().ok_or("REUSE_FAILED")?;
    if reused != frames[0] || !a.release(reused) || a.available != before { return Err("REUSE_ACCOUNTING"); }
    Ok(())
}

/// Snapshot of allocatable physical RAM, including the reserved kernel heap.
/// Called on the single kernel CPU; no concurrent frame allocator mutation.
/// Excludes firmware, MMIO and other permanently reserved physical ranges.
pub fn managed_bytes()->(u64,u64){
    let (total,free)=unsafe{(ptr::addr_of!(ALLOCATOR.total).read(),ptr::addr_of!(ALLOCATOR.available).read())};
    let heap=crate::heap::capacity() as u64;
    (total*PAGE+heap,free*PAGE+heap.saturating_sub(crate::heap::used_bytes() as u64))
}
