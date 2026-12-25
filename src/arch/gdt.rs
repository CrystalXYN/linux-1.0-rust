//! GDT 与 TSS。
//!
//! 选择子布局与引导汇编一致：
//!   0x08 内核代码 / 0x10 内核数据 / 0x18 用户代码 / 0x20 用户数据 / 0x28 TSS

use core::arch::asm;
use core::ptr::addr_of_mut;

/// 64 位 TSS（104 字节）
#[repr(C, packed)]
pub struct Tss {
    reserved1: u32,
    pub rsp0: u64,
    pub rsp1: u64,
    pub rsp2: u64,
    reserved2: u64,
    pub ist: [u64; 7],
    reserved3: u64,
    reserved4: u16,
    pub iomap_base: u16,
}

static mut GDT: [u64; 7] = [0; 7];
static mut TSS: Tss = Tss {
    reserved1: 0,
    rsp0: 0,
    rsp1: 0,
    rsp2: 0,
    reserved2: 0,
    ist: [0; 7],
    reserved3: 0,
    reserved4: 0,
    iomap_base: 104,
};

/// 双重故障专用栈（IST1）
static mut DOUBLE_FAULT_STACK: [u8; 4096 * 4] = [0; 4096 * 4];
/// 系统调用 / 中断进入内核态时使用的栈顶（TSS.rsp0）
static mut PRIVILEGED_STACK: [u8; 4096 * 16] = [0; 4096 * 16];

#[repr(C, packed)]
struct Gdtr {
    limit: u16,
    base: u64,
}

const KERNEL_CODE: u64 = 0x0020_9A00_0000_0000;
const KERNEL_DATA: u64 = 0x0000_9200_0000_0000;
const USER_CODE: u64 = 0x0020_FA00_0000_0000;
const USER_DATA: u64 = 0x0000_F200_0000_0000;

pub const KERNEL_CS: u16 = 0x08;
pub const KERNEL_DS: u16 = 0x10;
pub const USER_CS: u16 = 0x18 | 3;
pub const USER_DS: u16 = 0x20 | 3;
pub const TSS_SEL: u16 = 0x28;

fn tss_descriptor(base: u64, limit: u32) -> (u64, u64) {
    let mut low: u64 = 0;
    low |= (limit as u64) & 0xFFFF;
    low |= (base & 0xFFFF_FFFF) << 16;
    low |= 0x89u64 << 40; // 64 位可用 TSS，DPL=0，存在
    low |= ((limit as u64 >> 16) & 0xF) << 48;
    low |= ((base >> 24) & 0xFF) << 56;
    let high = base >> 32;
    (low, high)
}

pub fn init() {
    unsafe {
        let tss = addr_of_mut!(TSS);
        (*tss).iomap_base = core::mem::size_of::<Tss>() as u16;
        (*tss).ist[0] = addr_of_mut!(DOUBLE_FAULT_STACK) as u64 + 4096 * 4;

        let gdt = addr_of_mut!(GDT);
        (*gdt)[0] = 0;
        (*gdt)[1] = KERNEL_CODE;
        (*gdt)[2] = KERNEL_DATA;
        (*gdt)[3] = USER_CODE;
        (*gdt)[4] = USER_DATA;
        let (low, high) = tss_descriptor(tss as u64, (core::mem::size_of::<Tss>() - 1) as u32);
        (*gdt)[5] = low;
        (*gdt)[6] = high;

        let gdtr = Gdtr {
            limit: (core::mem::size_of::<[u64; 7]>() - 1) as u16,
            base: gdt as u64,
        };
        asm!("lgdt [{}]", in(reg) &gdtr, options(nostack));

        asm!(
            "mov ax, 0x10",
            "mov ds, ax",
            "mov es, ax",
            "mov ss, ax",
            "mov fs, ax",
            "mov gs, ax",
            "mov ax, 0x28",
            "ltr ax",
            out("ax") _,
        );
    }
}

/// 设置内核态栈顶（进入特权级 0 时使用）
pub fn set_kernel_stack(top: u64) {
    unsafe {
        (*addr_of_mut!(TSS)).rsp0 = top;
    }
}

pub fn kernel_stack_top() -> u64 {
    addr_of_mut!(PRIVILEGED_STACK) as u64 + 4096 * 16
}
