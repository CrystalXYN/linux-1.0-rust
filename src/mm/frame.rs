//! 物理帧分配器：以 Multiboot2 内存图为依据，管理 4KiB 物理页。
//!
//! 引导期页表把 0..1GiB 恒等映射，因此这里返回的物理地址可以直接解引用。

use crate::boot::multiboot2::{self, MEMORY_AVAILABLE};

const PAGE_SIZE: u64 = 4096;
const MAX_REGIONS: usize = 32;
const MAX_RESERVED: usize = 16;

#[derive(Clone, Copy)]
struct Region {
    start: u64,
    end: u64,
}

const EMPTY: Region = Region { start: 0, end: 0 };

static mut FREE_REGIONS: [Region; MAX_REGIONS] = [EMPTY; MAX_REGIONS];
static mut FREE_COUNT: usize = 0;
static mut RESERVED: [Region; MAX_RESERVED] = [EMPTY; MAX_RESERVED];
static mut RESERVED_COUNT: usize = 0;
static mut REGION_CURSOR: usize = 0;
static mut NEXT_ADDR: u64 = 0;
static mut ALLOCATED_BYTES: u64 = 0;
static mut AVAILABLE_BYTES: u64 = 0;

extern "C" {
    static __kernel_start: u8;
    static __kernel_end: u8;
}

fn align_up(value: u64, align: u64) -> u64 {
    (value + align - 1) & !(align - 1)
}

fn reserve(start: u64, end: u64) {
    unsafe {
        if RESERVED_COUNT < MAX_RESERVED && end > start {
            RESERVED[RESERVED_COUNT] = Region { start, end };
            RESERVED_COUNT += 1;
        }
    }
}

fn push_free(start: u64, end: u64) {
    unsafe {
        if FREE_COUNT < MAX_REGIONS && end > start {
            FREE_REGIONS[FREE_COUNT] = Region { start, end };
            FREE_COUNT += 1;
            AVAILABLE_BYTES += end - start;
        }
    }
}

/// 从 [start,end) 中扣除所有保留区间后加入空闲表
fn add_available(mut start: u64, end: u64) {
    let mut index = 0;
    while index < unsafe { RESERVED_COUNT } && start < end {
        let reserved = unsafe { RESERVED[index] };
        if reserved.end <= start || reserved.start >= end {
            index += 1;
            continue;
        }
        if reserved.start > start {
            push_free(start, reserved.start.min(end));
        }
        start = start.max(reserved.end);
        index += 1;
    }
    if start < end {
        push_free(start, end);
    }
}

/// 公共保留区间：低端 1MiB（BIOS/VGA/实模式）、用户进程区（0x400000..0x800000）
/// 与内核镜像本身
fn reserve_common() {
    reserve(0, 0x10_0000);
    // 用户区由 ELF 加载器直接使用：必须从空闲表里扣掉，
    // 否则堆会分配到这里和用户进程撞车。
    reserve(crate::mm::USER_BASE, crate::mm::USER_STACK_TOP);
    let kernel_start = core::ptr::addr_of!(__kernel_start) as u64;
    let kernel_end = align_up(core::ptr::addr_of!(__kernel_end) as u64, PAGE_SIZE);
    reserve(kernel_start, kernel_end);
}

/// 从 GRUB(Multiboot2) 提供的内存图初始化
pub fn init_multiboot(info_ptr: u64) {
    begin();

    unsafe {
        let info = info_ptr as usize;
        let total_size = (info as *const u32).read_unaligned() as u64;
        reserve(info_ptr, align_up(info_ptr + total_size, PAGE_SIZE));

        // GRUB 载入的模块（本内核暂不使用，但要避开）
        for tag in multiboot2::tags(info) {
            if tag.typ == 3 && tag.size >= 8 {
                let mod_start = (tag.data as *const u32).read_unaligned() as u64;
                let mod_end = (tag.data as *const u32).add(1).read_unaligned() as u64;
                reserve(mod_start, align_up(mod_end, PAGE_SIZE));
            }
        }

        multiboot2::for_each_memory_region(info, |region| {
            if region.kind == MEMORY_AVAILABLE {
                add_available(region.base, region.base + region.length);
            }
        });
    }
}

/// 从 zImage stage2 写好的 BootInfo（物理 0x8000）初始化
pub fn init_bootinfo(info: &crate::boot::bootinfo::BootInfo) {
    begin();
    for entry in info.entries() {
        if entry.kind == MEMORY_AVAILABLE {
            add_available(entry.base, entry.base + entry.length);
        }
    }
}

fn begin() {
    unsafe {
        FREE_COUNT = 0;
        RESERVED_COUNT = 0;
        REGION_CURSOR = 0;
        NEXT_ADDR = 0;
        ALLOCATED_BYTES = 0;
        AVAILABLE_BYTES = 0;
    }
    reserve_common();
}

/// 分配一个清零的 4KiB 物理页
pub fn alloc_frame() -> Option<u64> {
    unsafe {
        while REGION_CURSOR < FREE_COUNT {
            let region = FREE_REGIONS[REGION_CURSOR];
            if NEXT_ADDR < region.start {
                NEXT_ADDR = align_up(region.start, PAGE_SIZE);
            }
            if NEXT_ADDR + PAGE_SIZE <= region.end {
                let frame = NEXT_ADDR;
                NEXT_ADDR += PAGE_SIZE;
                ALLOCATED_BYTES += PAGE_SIZE;
                core::ptr::write_bytes(frame as *mut u8, 0, PAGE_SIZE as usize);
                return Some(frame);
            }
            REGION_CURSOR += 1;
            NEXT_ADDR = 0;
        }
    }
    None
}

/// 分配一段连续的物理内存（按页对齐），供堆使用
pub fn alloc_contiguous(size: u64) -> Option<u64> {
    let size = align_up(size, PAGE_SIZE);
    unsafe {
        while REGION_CURSOR < FREE_COUNT {
            let region = FREE_REGIONS[REGION_CURSOR];
            if NEXT_ADDR < region.start {
                NEXT_ADDR = align_up(region.start, PAGE_SIZE);
            }
            if NEXT_ADDR + size <= region.end {
                let frame = NEXT_ADDR;
                NEXT_ADDR += size;
                ALLOCATED_BYTES += size;
                core::ptr::write_bytes(frame as *mut u8, 0, size as usize);
                return Some(frame);
            }
            REGION_CURSOR += 1;
            NEXT_ADDR = 0;
        }
    }
    None
}

pub fn stats() -> (u64, u64) {
    unsafe { (ALLOCATED_BYTES, AVAILABLE_BYTES) }
}

pub fn total_available() -> u64 {
    unsafe { AVAILABLE_BYTES }
}
