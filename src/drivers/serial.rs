//! 串口驱动：COM1，115200 8N1。串口既是 QEMU 无头调试的输出，也是无头环境的键盘。

use core::arch::asm;
use core::sync::atomic::{AtomicU8, Ordering};

const COM1: u16 = 0x3F8;

/// ESC 序列状态机：0=普通，1=刚收到 ESC，2=正在 CSI 序列中（方向键等直接丢弃）
static ESC_STATE: AtomicU8 = AtomicU8::new(0);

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

/// 非阻塞读取一个字符：没有数据时返回 None。
///
/// 终端回车发的是 CR、退格发的是 DEL，这里统一成内核内部使用的 LF / BS；
/// 方向键等功能键的 ESC 序列会被吞掉，避免 `[A` 之类混进命令行。
pub fn try_read() -> Option<u8> {
    let ready = unsafe { inb(COM1 + 5) } & 0x01 != 0;
    if !ready {
        return None;
    }
    let byte = unsafe { inb(COM1) };

    match ESC_STATE.load(Ordering::Relaxed) {
        0 => match byte {
            0x1B => {
                ESC_STATE.store(1, Ordering::Relaxed);
                None
            }
            b'\r' => Some(b'\n'),
            0x7F => Some(0x08),
            other => Some(other),
        },
        1 => {
            // ESC 之后：`[` 或 `O` 表示进入功能键序列，否则这一下就是孤立的 ESC
            if byte == b'[' || byte == b'O' {
                ESC_STATE.store(2, Ordering::Relaxed);
            } else if byte != 0x1B {
                ESC_STATE.store(0, Ordering::Relaxed);
            }
            None
        }
        _ => {
            // CSI 序列以 0x40..=0x7E 的终结字节结束
            if (0x40..=0x7E).contains(&byte) {
                ESC_STATE.store(0, Ordering::Relaxed);
            }
            None
        }
    }
}
