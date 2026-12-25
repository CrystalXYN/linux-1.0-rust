//! 端口 I/O 原语，供串口、VGA、PIC、PIT、键盘共用。

use core::arch::asm;

#[inline]
pub unsafe fn outb(port: u16, value: u8) {
    asm!("out dx, al", in("dx") port, in("al") value, options(nostack, preserves_flags));
}

#[inline]
pub unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    asm!("in al, dx", out("al") value, in("dx") port, options(nostack, preserves_flags));
    value
}

/// 短延时：向 0x80 端口写 0，用于等待 PIC/PIT 生效
#[inline]
pub unsafe fn io_wait() {
    outb(0x80, 0);
}
