//! PS/2 键盘驱动（扫描码集 1）。对应 Linux 1.0 的 drivers/char/keyboard.c。
//!
//! 中断上下文与 shell 任务之间通过环形缓冲传递字符，因此下标必须用原子量：
//! 若用 `static mut` 直接读写，编译器会把值缓存在寄存器里，看不到对端写入。

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::arch::io::inb;

const BUFFER_SIZE: usize = 256;

struct Ring {
    data: UnsafeCell<[u8; BUFFER_SIZE]>,
}

unsafe impl Sync for Ring {}

static BUFFER: Ring = Ring {
    data: UnsafeCell::new([0; BUFFER_SIZE]),
};
static HEAD: AtomicUsize = AtomicUsize::new(0);
static TAIL: AtomicUsize = AtomicUsize::new(0);
static SHIFT: AtomicBool = AtomicBool::new(false);
static CAPS: AtomicBool = AtomicBool::new(false);

pub fn handle_irq() {
    let scancode = unsafe { inb(0x60) };

    match scancode {
        0x2A | 0x36 => SHIFT.store(true, Ordering::Relaxed),
        0xAA | 0xB6 => SHIFT.store(false, Ordering::Relaxed),
        0x3A => CAPS.store(!CAPS.load(Ordering::Relaxed), Ordering::Relaxed),
        _ => {
            if scancode & 0x80 == 0 {
                if let Some(byte) = translate(scancode) {
                    let uppercase = SHIFT.load(Ordering::Relaxed) ^ CAPS.load(Ordering::Relaxed);
                    push(if uppercase { byte.to_ascii_uppercase() } else { byte });
                }
            }
        }
    }
}

fn push(byte: u8) {
    let head = HEAD.load(Ordering::Relaxed);
    let next = (head + 1) % BUFFER_SIZE;
    if next != TAIL.load(Ordering::Acquire) {
        unsafe {
            (*BUFFER.data.get())[head] = byte;
        }
        HEAD.store(next, Ordering::Release);
    }
}

pub fn read_char() -> Option<u8> {
    let tail = TAIL.load(Ordering::Relaxed);
    if HEAD.load(Ordering::Acquire) == tail {
        return None;
    }
    let byte = unsafe { (*BUFFER.data.get())[tail] };
    TAIL.store((tail + 1) % BUFFER_SIZE, Ordering::Release);
    Some(byte)
}

fn translate(scancode: u8) -> Option<u8> {
    const MAP: [u8; 58] = [
        0, 27, b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'0', b'-', b'=', 0x08,
        b'\t', b'q', b'w', b'e', b'r', b't', b'y', b'u', b'i', b'o', b'p', b'[', b']', b'\n', 0,
        b'a', b's', b'd', b'f', b'g', b'h', b'j', b'k', b'l', b';', b'\'', b'`', 0, b'\\', b'z',
        b'x', b'c', b'v', b'b', b'n', b'm', b',', b'.', b'/', 0, b'*', 0, b' ',
    ];
    if (scancode as usize) < MAP.len() && MAP[scancode as usize] != 0 {
        Some(MAP[scancode as usize])
    } else {
        None
    }
}
