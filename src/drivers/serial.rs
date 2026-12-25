//! 串口驱动：COM1，115200 8N1。串口是 QEMU 无头调试的主要出口。

use core::arch::asm;

const COM1: u16 = 0x3F8;

#[inline]
unsafe fn outb(port: u16, value: u8) {
    asm!("out dx, al", in("dx") port, in("al") value, options(nostack, preserves_flags));
}

#[inline]
unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    asm!("in al, dx", out("al") value, in("dx") port, options(nostack, preserves_flags));
    value
}

pub fn init() {
    unsafe {
        outb(COM1 + 1, 0x00); // 关闭串口中断
        outb(COM1 + 3, 0x80); // 打开 DLAB
        outb(COM1 + 0, 0x01); // 除数 1 => 115200 bps
        outb(COM1 + 1, 0x00);
        outb(COM1 + 3, 0x03); // 8 位、无校验、1 停止位
        outb(COM1 + 2, 0xC7); // 使能 FIFO
        outb(COM1 + 4, 0x0B); // IRQs 使能、RTS/DSR 置位
    }
}

fn send(byte: u8) {
    unsafe {
        while inb(COM1 + 5) & 0x20 == 0 {
            core::hint::spin_loop();
        }
        outb(COM1, byte);
    }
}

pub fn write_str(s: &str) {
    for byte in s.bytes() {
        if byte == b'\n' {
            send(b'\r');
        }
        send(byte);
    }
}
