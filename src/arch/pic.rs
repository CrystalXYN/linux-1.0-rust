//! 8259A PIC 重映射：IRQ0..15 -> 向量 0x20..0x2F，当前只放行时钟、键盘与级联。

use crate::arch::io::{inb, io_wait, outb};

const PIC1: u16 = 0x20;
const PIC2: u16 = 0xA0;

const ICW1_INIT: u8 = 0x11;
const ICW4_8086: u8 = 0x01;

pub fn init() {
    unsafe {
        outb(PIC1, ICW1_INIT);
        io_wait();
        outb(PIC2, ICW1_INIT);
        io_wait();

        outb(PIC1 + 1, 0x20); // 主片偏移 0x20
        io_wait();
        outb(PIC2 + 1, 0x28); // 从片偏移 0x28
        io_wait();

        outb(PIC1 + 1, 0x04); // 从片接在 IRQ2
        io_wait();
        outb(PIC2 + 1, 0x02);
        io_wait();

        outb(PIC1 + 1, ICW4_8086);
        io_wait();
        outb(PIC2 + 1, ICW4_8086);
        io_wait();

        // 屏蔽除 IRQ0(时钟)、IRQ1(键盘)、IRQ2(级联) 外的所有中断
        outb(PIC1 + 1, 0xF8);
        outb(PIC2 + 1, 0xFF);
    }
}

pub fn eoi(irq: u8) {
    unsafe {
        if irq >= 8 {
            outb(PIC2, 0x20);
        }
        outb(PIC1, 0x20);
    }
}

pub fn mask(irq: u8) {
    unsafe {
        let (port, bit) = if irq < 8 { (PIC1 + 1, irq) } else { (PIC2 + 1, irq - 8) };
        let value = inb(port) | (1 << bit);
        outb(port, value);
    }
}

pub fn unmask(irq: u8) {
    unsafe {
        let (port, bit) = if irq < 8 { (PIC1 + 1, irq) } else { (PIC2 + 1, irq - 8) };
        let value = inb(port) & !(1 << bit);
        outb(port, value);
    }
}
