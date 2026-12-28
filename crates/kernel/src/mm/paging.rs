use core::arch::asm;

use bitflags::bitflags;

use crate::boot::hhdm_offset;
use crate::mm::frame::FRAME_ALLOCATOR;

bitflags! {
    #[derive(Clone, Copy)]
    pub struct PageFlags: u64 {
        const PRESENT  = 1 << 0;
        const WRITABLE = 1 << 1;
        const USER     = 1 << 2;
        const NO_EXEC  = 1 << 63;
    }
}

const ADDR_MASK: u64 = 0x000F_FFFF_FFFF_F000;

#[repr(C, align(4096))]
struct PageTable {
    entries: [u64; 512],
}

#[inline]
fn active_pml4_phys() -> u64 {
    let cr3: u64;
    // SAFETY: Reading CR3 in ring 0 returns the active PML4 physical address.
    unsafe {
        asm!("mov {}, cr3", out(reg) cr3, options(nomem, nostack, preserves_flags));
    }
    cr3 & ADDR_MASK
}

unsafe fn get_or_create_next(table: &mut PageTable, idx: usize, flags: PageFlags) -> Option<&'static mut PageTable> {
    let entry = table.entries[idx];
    if (entry & PageFlags::PRESENT.bits()) != 0 {
        let phys = entry & ADDR_MASK;
        return Some(&mut *((phys + hhdm_offset()) as *mut PageTable));
    }
    let phys = FRAME_ALLOCATOR.lock().alloc_frame()?;
    let virt = (phys + hhdm_offset()) as *mut PageTable;
    core::ptr::write_bytes(virt, 0, 1);
    let table_flags = PageFlags::PRESENT | PageFlags::WRITABLE | (flags & PageFlags::USER);
    table.entries[idx] = phys | table_flags.bits();
    Some(&mut *virt)
}

/// Maps a 4 KiB virtual page to a physical frame in the active 4-level page table.
pub fn map_page(virt: u64, phys: u64, flags: PageFlags) -> Result<(), &'static str> {
    let hhdm = hhdm_offset();
    let pml4_idx = ((virt >> 39) & 0x1FF) as usize;
    let pdpt_idx = ((virt >> 30) & 0x1FF) as usize;
    let pd_idx = ((virt >> 21) & 0x1FF) as usize;
    let pt_idx = ((virt >> 12) & 0x1FF) as usize;

    // SAFETY: PML4 and intermediate page tables are accessed via Limine's HHDM linear map.
    unsafe {
        let pml4 = &mut *((active_pml4_phys() + hhdm) as *mut PageTable);
        let pdpt = get_or_create_next(pml4, pml4_idx, flags).ok_or("OOM pdpt")?;
        let pd = get_or_create_next(pdpt, pdpt_idx, flags).ok_or("OOM pd")?;
        let pt = get_or_create_next(pd, pd_idx, flags).ok_or("OOM pt")?;
        pt.entries[pt_idx] = (phys & ADDR_MASK) | flags.bits();
        asm!("invlpg [{}]", in(reg) virt, options(nostack, preserves_flags));
    }
    Ok(())
}

/// Unmaps a 4 KiB virtual page and invalidates its TLB entry.
pub fn unmap_page(virt: u64) -> Option<u64> {
    let hhdm = hhdm_offset();
    let pml4_idx = ((virt >> 39) & 0x1FF) as usize;
    let pdpt_idx = ((virt >> 30) & 0x1FF) as usize;
    let pd_idx = ((virt >> 21) & 0x1FF) as usize;
    let pt_idx = ((virt >> 12) & 0x1FF) as usize;

    // SAFETY: Traverses active page tables via HHDM.
    unsafe {
        let pml4 = &*((active_pml4_phys() + hhdm) as *const PageTable);
        let e4 = pml4.entries[pml4_idx];
        if (e4 & 1) == 0 { return None; }
        let pdpt = &*(((e4 & ADDR_MASK) + hhdm) as *const PageTable);
        let e3 = pdpt.entries[pdpt_idx];
        if (e3 & 1) == 0 { return None; }
        let pd = &*(((e3 & ADDR_MASK) + hhdm) as *const PageTable);
        let e2 = pd.entries[pd_idx];
        if (e2 & 1) == 0 { return None; }
        let pt = &mut *(((e2 & ADDR_MASK) + hhdm) as *mut PageTable);
        let e1 = pt.entries[pt_idx];
        if (e1 & 1) == 0 { return None; }
        pt.entries[pt_idx] = 0;
        asm!("invlpg [{}]", in(reg) virt, options(nostack, preserves_flags));
        Some(e1 & ADDR_MASK)
    }
}
