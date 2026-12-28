use core::alloc::{GlobalAlloc, Layout};
use core::ptr::{self, NonNull};
use spin::Mutex;

/// 32 MiB static BSS kernel heap (supports up to 1080p/1440p double-buffered FB + apps + RAMFS).
const HEAP_SIZE: usize = 32 * 1024 * 1024;

#[repr(C, align(16))]
struct HeapBacking([u8; HEAP_SIZE]);

static mut HEAP_MEMORY: HeapBacking = HeapBacking([0; HEAP_SIZE]);

struct FreeBlock {
    size: usize,
    next: Option<NonNull<FreeBlock>>,
}

struct FreeListHeap {
    head: Option<NonNull<FreeBlock>>,
}

// SAFETY: Access to `FreeListHeap` is serialized by `KernelHeap`'s `spin::Mutex`.
unsafe impl Send for FreeListHeap {}

impl FreeListHeap {
    const fn empty() -> Self {
        Self { head: None }
    }

    unsafe fn init(&mut self, start: *mut u8, size: usize) {
        let block = start as *mut FreeBlock;
        ptr::write(block, FreeBlock { size, next: None });
        self.head = NonNull::new(block);
    }

    fn alloc(&mut self, layout: Layout) -> *mut u8 {
        let align = layout.align().max(core::mem::align_of::<FreeBlock>());
        let req_size = layout
            .size()
            .max(core::mem::size_of::<FreeBlock>())
            .next_multiple_of(align);

        let mut prev: Option<NonNull<FreeBlock>> = None;
        let mut cur = self.head;

        while let Some(mut node_ptr) = cur {
            // SAFETY: All nodes in the free list are valid aligned `FreeBlock` headers inside `HEAP_MEMORY`.
            let node = unsafe { node_ptr.as_mut() };
            let addr = node_ptr.as_ptr() as usize;
            let aligned_addr = addr.next_multiple_of(align);
            let padding = aligned_addr - addr;
            let total_needed = padding + req_size;

            if node.size >= total_needed {
                let remaining = node.size - total_needed;
                if remaining >= core::mem::size_of::<FreeBlock>() + 16 {
                    let next_addr = aligned_addr + req_size;
                    let next_block = next_addr as *mut FreeBlock;
                    // SAFETY: `next_addr` is within `node`'s bounds and properly aligned.
                    unsafe {
                        ptr::write(
                            next_block,
                            FreeBlock {
                                size: remaining,
                                next: node.next,
                            },
                        );
                    }
                    let new_next = NonNull::new(next_block);
                    match prev {
                        Some(mut p) => unsafe { p.as_mut().next = new_next },
                        None => self.head = new_next,
                    }
                } else {
                    match prev {
                        Some(mut p) => unsafe { p.as_mut().next = node.next },
                        None => self.head = node.next,
                    }
                }
                return aligned_addr as *mut u8;
            }
            prev = cur;
            cur = node.next;
        }
        ptr::null_mut()
    }

    unsafe fn dealloc(&mut self, ptr_to_free: *mut u8, layout: Layout) {
        let align = layout.align().max(core::mem::align_of::<FreeBlock>());
        let size = layout
            .size()
            .max(core::mem::size_of::<FreeBlock>())
            .next_multiple_of(align);
        let block = ptr_to_free as *mut FreeBlock;
        ptr::write(
            block,
            FreeBlock {
                size,
                next: self.head,
            },
        );
        self.head = NonNull::new(block);
    }
}

pub struct KernelHeap(Mutex<FreeListHeap>);

#[global_allocator]
static ALLOCATOR: KernelHeap = KernelHeap(Mutex::new(FreeListHeap::empty()));

unsafe impl GlobalAlloc for KernelHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        self.0.lock().alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        self.0.lock().dealloc(ptr, layout);
    }
}

pub fn init() {
    // SAFETY: Called once during single-core kernel init before any `alloc` calls.
    unsafe {
        let start = core::ptr::addr_of_mut!(HEAP_MEMORY.0) as *mut u8;
        ALLOCATOR.0.lock().init(start, HEAP_SIZE);
    }
}
