//! 控制台：把输出同时送到串口（COM1）与 VGA 文本模式。

use core::fmt::{self, Write};

use crate::drivers::{serial, vga};

static mut LOCKED: bool = false;

pub fn init() {
    serial::init();
    vga::init();
}

/// 读取一个按键：优先 PS/2 键盘，其次串口（无头环境）。
pub fn try_read_char() -> Option<u8> {
    crate::drivers::keyboard::read_char().or_else(serial::try_read)
}

pub fn _print(args: fmt::Arguments) {
    // 关中断 + 自旋：避免在输出过程中被抢占导致输出交错或死锁
    let flags = crate::arch::cpu::save_and_disable();
    unsafe {
        while LOCKED {
            core::hint::spin_loop();
        }
        LOCKED = true;
    }

    let mut out = Console;
    let _ = out.write_fmt(args);

    unsafe { LOCKED = false }
    crate::arch::cpu::restore_flags(flags);
}

struct Console;

impl Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        serial::write_str(s);
        vga::write_str(s);
        Ok(())
    }
}

#[macro_export]
macro_rules! kprint {
    ($($arg:tt)*) => {
        $crate::console::_print(format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! kprintln {
    () => {
        $crate::kprint!("\n")
    };
    ($fmt:expr) => {
        $crate::kprint!(concat!($fmt, "\n"))
    };
    ($fmt:expr, $($arg:tt)*) => {
        $crate::kprint!(concat!($fmt, "\n"), $($arg)*)
    };
}
