//! 8253/8254 PIT：通道 0 方波模式，作为系统时钟中断源。

use crate::arch::io::outb;

pub const BASE_FREQUENCY: u32 = 1_193_182;

/// 以 `hz` 频率触发 IRQ0
pub fn init(hz: u32) {
    let divisor = (BASE_FREQUENCY / hz) as u16;
    unsafe {
        outb(0x43, 0x36); // 通道0, 先低后高, 模式3, 二进制
        outb(0x40, (divisor & 0xFF) as u8);
        outb(0x40, (divisor >> 8) as u8);
    }
}
