//! CPU 基本操作：中断开关、停机、读取控制寄存器。

use core::arch::asm;

pub fn enable_interrupts() {
    unsafe { asm!("sti", options(nomem, nostack, preserves_flags)) }
}

pub fn disable_interrupts() {
    unsafe { asm!("cli", options(nomem, nostack, preserves_flags)) }
}

/// 关闭中断并返回原 RFLAGS，配合 `restore_flags` 使用。
pub fn save_and_disable() -> u64 {
    let flags: u64;
    unsafe {
        asm!("pushfq", "pop {}", "cli", out(reg) flags, options(nomem));
    }
    flags
}

pub fn restore_flags(flags: u64) {
    unsafe {
        asm!("push {}", "popfq", in(reg) flags, options(nomem));
    }
}

pub fn hlt() {
    unsafe { asm!("hlt", options(nomem, nostack, preserves_flags)) }
}

pub fn read_cr2() -> u64 {
    let value: u64;
    unsafe { asm!("mov {}, cr2", out(reg) value) }
    value
}

pub fn read_cr3() -> u64 {
    let value: u64;
    unsafe { asm!("mov {}, cr3", out(reg) value) }
    value
}

pub fn write_cr3(value: u64) {
    unsafe { asm!("mov cr3, {}", in(reg) value) }
}

pub fn read_tsc() -> u64 {
    let lo: u32;
    let hi: u32;
    unsafe { asm!("rdtsc", out("eax") lo, out("edx") hi) }
    ((hi as u64) << 32) | lo as u64
}
