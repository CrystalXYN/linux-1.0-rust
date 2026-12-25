//! 内核堆：基于侵入式空闲链表的分配器，实现 `GlobalAlloc`，为 alloc 提供后端。
//!
//! 每个块以 16 字节头部开始（size + next），用户指针位于头部之后。
//! 块大小始终是 16 的倍数，因此 16 字节以内的对齐请求无需额外填充。

use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicBool, Ordering};

use crate::arch::cpu;

const ALIGN: usize = 16;
const HEADER: usize = 16;
const MIN_BLOCK: usize = HEADER + ALIGN;

#[repr(C)]
struct FreeBlock {
    size: usize,
    next: *mut FreeBlock,
}

static mut HEAP_START: usize = 0;
static mut HEAP_END: usize = 0;
static mut FREE_LIST: *mut FreeBlock = core::ptr::null_mut();
static mut USED_BYTES: usize = 0;

struct Lock(AtomicBool);

impl Lock {
    /// 关中断 + 自旋：单核下既能防抢占也能防重入
    fn acquire(&self) -> u64 {
        let flags = cpu::save_and_disable();
        while self.0.swap(true, Ordering::Acquire) {
            core::hint::spin_loop();
        }
        flags
    }

    fn release(&self, flags: u64) {
        self.0.store(false, Ordering::Release);
        cpu::restore_flags(flags);
    }
}

static LOCK: Lock = Lock(AtomicBool::new(false));

fn align_up(value: usize, align: usize) -> usize {
    (value + align - 1) & !(align - 1)
}

pub fn init(start: u64, size: usize) {
    unsafe {
        HEAP_START = start as usize;
        HEAP_END = start as usize + size;
        let block = HEAP_START as *mut FreeBlock;
        (*block).size = size;
        (*block).next = core::ptr::null_mut();
        FREE_LIST = block;
        USED_BYTES = 0;
    }
}

unsafe fn allocate(layout: Layout) -> *mut u8 {
    let payload = align_up(layout.size().max(1), ALIGN);
    let align = layout.align().max(ALIGN);

    let mut prev: *mut FreeBlock = core::ptr::null_mut();
    let mut current = FREE_LIST;

    while !current.is_null() {
        let block_addr = current as usize;
        let block_size = (*current).size;
        let block_end = block_addr + block_size;
        let start = align_up(block_addr + HEADER, align);
        let needed = HEADER + payload;

        if start + needed <= block_end {
            let next = (*current).next;
            let tail_start = start + needed;

            if block_end - tail_start >= MIN_BLOCK {
                let tail = tail_start as *mut FreeBlock;
                (*tail).size = block_end - tail_start;
                (*tail).next = next;
                if prev.is_null() {
                    FREE_LIST = tail;
                } else {
                    (*prev).next = tail;
                }
            } else if prev.is_null() {
                FREE_LIST = next;
            } else {
                (*prev).next = next;
            }

            let block = start as *mut FreeBlock;
            (*block).size = needed;
            USED_BYTES += needed;
            return (start + HEADER) as *mut u8;
        }

        prev = current;
        current = (*current).next;
    }

    core::ptr::null_mut()
}

unsafe fn release(ptr: *mut u8, _layout: Layout) {
    let block = (ptr as usize - HEADER) as *mut FreeBlock;
    USED_BYTES = USED_BYTES.saturating_sub((*block).size);

    // 按地址有序插入并合并
    let mut prev: *mut FreeBlock = core::ptr::null_mut();
    let mut current = FREE_LIST;
    while !current.is_null() && (current as usize) < (block as usize) {
        prev = current;
        current = (*current).next;
    }
    (*block).next = current;
    if prev.is_null() {
        FREE_LIST = block;
    } else {
        (*prev).next = block;
    }

    // 与后继合并
    if !current.is_null() && block as usize + (*block).size == current as usize {
        (*block).size += (*current).size;
        (*block).next = (*current).next;
    }
    // 与前驱合并
    if !prev.is_null() && prev as usize + (*prev).size == block as usize {
        (*prev).size += (*block).size;
        (*prev).next = (*block).next;
    }
}

pub struct KernelAllocator;

unsafe impl GlobalAlloc for KernelAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let flags = LOCK.acquire();
        let result = allocate(layout);
        LOCK.release(flags);
        result
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let flags = LOCK.acquire();
        release(ptr, layout);
        LOCK.release(flags);
    }
}

#[global_allocator]
static ALLOCATOR: KernelAllocator = KernelAllocator;

pub fn used() -> usize {
    unsafe { USED_BYTES }
}

pub fn capacity() -> usize {
    unsafe { HEAP_END - HEAP_START }
}
