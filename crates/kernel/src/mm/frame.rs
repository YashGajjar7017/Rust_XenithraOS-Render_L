use core::ptr::NonNull;
use spin::Mutex;

use ai_policy::{TelemetryEventKind, TelemetrySample, TELEMETRY_RING};

use crate::boot::{hhdm_offset, MEMMAP_REQUEST, MEMMAP_USABLE};
use crate::serial::rdtsc;

pub const PAGE_SIZE: usize = 4096;
/// Supports up to 512 MiB of physical RAM via a 16 KiB static bitmap (131,072 frames).
const MAX_FRAMES: usize = 131_072;
const BITMAP_WORDS: usize = MAX_FRAMES / 64;

pub struct BitmapFrameAllocator {
    bitmap: [u64; BITMAP_WORDS],
    total_usable_frames: usize,
    used_frames: usize,
    next_hint: usize,
}

impl BitmapFrameAllocator {
    const fn new_all_used() -> Self {
        Self {
            bitmap: [u64::MAX; BITMAP_WORDS],
            total_usable_frames: 0,
            used_frames: 0,
            next_hint: 0,
        }
    }

    fn mark_free(&mut self, frame: usize) {
        if frame >= MAX_FRAMES {
            return;
        }
        let word = frame / 64;
        let bit = frame % 64;
        if (self.bitmap[word] & (1 << bit)) != 0 {
            self.bitmap[word] &= !(1 << bit);
            self.total_usable_frames += 1;
        }
    }

    fn mark_used(&mut self, frame: usize) {
        if frame >= MAX_FRAMES {
            return;
        }
        let word = frame / 64;
        let bit = frame % 64;
        if (self.bitmap[word] & (1 << bit)) == 0 {
            self.bitmap[word] |= 1 << bit;
            self.used_frames += 1;
        }
    }

    pub fn alloc_frame(&mut self) -> Option<u64> {
        let t0 = rdtsc();
        for offset in 0..BITMAP_WORDS {
            let w_idx = (self.next_hint + offset) % BITMAP_WORDS;
            let word = self.bitmap[w_idx];
            if word != u64::MAX {
                let bit = word.trailing_ones() as usize;
                let frame = w_idx * 64 + bit;
                if frame < MAX_FRAMES {
                    self.mark_used(frame);
                    self.next_hint = w_idx;
                    let dt = rdtsc().saturating_sub(t0);
                    TELEMETRY_RING.push(TelemetrySample {
                        timestamp_tsc: t0,
                        value: dt,
                        aux: 0,
                        kind: TelemetryEventKind::AllocLatencyNs,
                        cpu_id: 0,
                    });
                    return Some((frame * PAGE_SIZE) as u64);
                }
            }
        }
        None
    }

    pub fn free_frame(&mut self, phys_addr: u64) {
        let frame = (phys_addr as usize) / PAGE_SIZE;
        if frame < MAX_FRAMES {
            let word = frame / 64;
            let bit = frame % 64;
            if (self.bitmap[word] & (1 << bit)) != 0 {
                self.bitmap[word] &= !(1 << bit);
                self.used_frames = self.used_frames.saturating_sub(1);
            }
        }
    }

    pub fn zeroed_frame_virt(&mut self) -> Option<*mut u8> {
        let phys = self.alloc_frame()?;
        let virt = (phys + hhdm_offset()) as *mut u8;
        // SAFETY: `phys` is a newly allocated 4 KiB frame mapped via Limine HHDM.
        unsafe {
            core::ptr::write_bytes(virt, 0, PAGE_SIZE);
        }
        Some(virt)
    }
}

pub static FRAME_ALLOCATOR: Mutex<BitmapFrameAllocator> =
    Mutex::new(BitmapFrameAllocator::new_all_used());

pub fn init() {
    let mut alloc = FRAME_ALLOCATOR.lock();
    // SAFETY: Limine populates `MEMMAP_REQUEST.response` before `_start`.
    let resp = unsafe {
        let Some(r) = NonNull::new(MEMMAP_REQUEST.response as *mut crate::boot::MemmapResponse)
        else {
            return;
        };
        r.as_ref()
    };

    for i in 0..resp.entry_count as usize {
        // SAFETY: `entries` has `entry_count` valid pointers from Limine.
        let entry = unsafe { &*(*resp.entries.add(i)) };
        if entry.kind == MEMMAP_USABLE {
            let start_frame = ((entry.base as usize) + PAGE_SIZE - 1) / PAGE_SIZE;
            let end_frame = ((entry.base + entry.length) as usize) / PAGE_SIZE;
            for f in start_frame..end_frame.min(MAX_FRAMES) {
                if f > 0 {
                    alloc.mark_free(f);
                }
            }
        }
    }
}
