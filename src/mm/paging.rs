//! 分页：在引导期恒等映射之上，支持按页映射新的虚拟地址（4 级页表）。

use crate::arch::cpu;
use crate::mm::frame;

pub const PRESENT: u64 = 1 << 0;
pub const WRITABLE: u64 = 1 << 1;
pub const USER: u64 = 1 << 2;

const ADDR_MASK: u64 = 0x000F_FFFF_FFFF_F000;
const HUGE: u64 = 1 << 7;

fn table(phys: u64) -> &'static mut [u64; 512] {
    unsafe { &mut *((phys & ADDR_MASK) as *mut [u64; 512]) }
}

/// 建立 virt -> phys 的 4KiB 映射，必要时分配中间页表
pub fn map(virt: u64, phys: u64, flags: u64) -> bool {
    let mut current = table(cpu::read_cr3());
    let indices = [
        ((virt >> 39) & 0x1FF) as usize,
        ((virt >> 30) & 0x1FF) as usize,
        ((virt >> 21) & 0x1FF) as usize,
    ];

    for index in indices {
        let entry = current[index];
        if entry & PRESENT == 0 {
            let next = match frame::alloc_frame() {
                Some(frame) => frame,
                None => return false,
            };
            current[index] = next | flags | PRESENT;
            current = table(next);
        } else if entry & HUGE != 0 {
            return false; // 与已有的 2MiB 大页冲突
        } else {
            current = table(entry);
        }
    }

    let last = ((virt >> 12) & 0x1FF) as usize;
    current[last] = (phys & ADDR_MASK) | flags | PRESENT;

    unsafe { core::arch::asm!("invlpg [{}]", in(reg) virt, options(nostack)) }
    true
}

/// 把 [start,end) 覆盖的 2MiB 大页标记为用户可访问。
///
/// U/S 位在 PML4/PDPT/PD 每一级都要置位，缺一级 ring3 访问就会 #PF。
/// 只支持 1GiB 以内的区间（本内核的恒等映射范围）。
pub fn allow_user_range(start: u64, end: u64) -> bool {
    if end <= start || end > 0x4000_0000 {
        return false;
    }

    let pml4 = table(cpu::read_cr3());
    let pml4_entry = pml4[0];
    if pml4_entry & PRESENT == 0 || pml4_entry & HUGE != 0 {
        return false;
    }
    pml4[0] = pml4_entry | USER;

    let pdpt = table(pml4_entry);
    let pdpt_entry = pdpt[0];
    if pdpt_entry & PRESENT == 0 || pdpt_entry & HUGE != 0 {
        return false;
    }
    pdpt[0] = pdpt_entry | USER;

    let pd = table(pdpt_entry);
    let mut addr = start & !(0x20_0000 - 1);
    while addr < end {
        let index = ((addr >> 21) & 0x1FF) as usize;
        if pd[index] & PRESENT == 0 || pd[index] & HUGE == 0 {
            return false;
        }
        pd[index] |= USER;
        addr += 0x20_0000;
    }

    // 重载 CR3 刷新 TLB，让新权限立刻生效
    cpu::write_cr3(cpu::read_cr3());
    true
}

/// 查询虚拟地址对应的物理地址
pub fn translate(virt: u64) -> Option<u64> {
    let mut current = table(cpu::read_cr3());
    let indices = [39u64, 30, 21];
    for (level, shift) in indices.iter().enumerate() {
        let entry = current[((virt >> shift) & 0x1FF) as usize];
        if entry & PRESENT == 0 {
            return None;
        }
        if entry & HUGE != 0 {
            if level == 2 {
                return Some((entry & !0x1F_FFFF) + (virt & 0x1F_FFFF));
            }
            return None;
        }
        current = table(entry);
    }
    let entry = current[((virt >> 12) & 0x1FF) as usize];
    if entry & PRESENT == 0 {
        None
    } else {
        Some((entry & ADDR_MASK) + (virt & 0xFFF))
    }
}

/// 启动自检：映射一个新页、写入魔数并读回
pub fn self_test() -> bool {
    const TEST_VIRT: u64 = 0x4000_0000; // 1GiB，位于恒等映射之外
    const MAGIC: u64 = 0x1EAF_1EAF_0000_0001;

    let frame = match frame::alloc_frame() {
        Some(frame) => frame,
        None => return false,
    };
    if !map(TEST_VIRT, frame, PRESENT | WRITABLE) {
        return false;
    }
    unsafe {
        (TEST_VIRT as *mut u64).write_volatile(MAGIC);
        (TEST_VIRT as *mut u64).read_volatile() == MAGIC
            && translate(TEST_VIRT) == Some(frame)
    }
}
