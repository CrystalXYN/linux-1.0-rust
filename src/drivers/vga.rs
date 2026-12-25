//! VGA 文本模式驱动：80x25，位于 0xB8000。对应 Linux 1.0 的 console.c。

use core::arch::asm;

const VGA_BUF: usize = 0xB8000;
const WIDTH: usize = 80;
const HEIGHT: usize = 25;
const DEFAULT_COLOR: u8 = 0x0F; // 白字黑底
const BLANK: u16 = 0x0720; // 空格 + 黑底

static mut ROW: usize = 0;
static mut COL: usize = 0;

fn vga_mem() -> *mut u16 {
    VGA_BUF as *mut u16
}

fn hardware_cursor(row: usize, col: usize) {
    let pos = (row * WIDTH + col) as u16;
    unsafe {
        outb(0x3D4, 0x0F);
        outb(0x3D5, (pos & 0xFF) as u8);
        outb(0x3D4, 0x0E);
        outb(0x3D5, (pos >> 8) as u8);
    }
}

unsafe fn outb(port: u16, value: u8) {
    asm!("out dx, al", in("dx") port, in("al") value, options(nostack, preserves_flags));
}

pub fn init() {
    unsafe {
        ROW = 0;
        COL = 0;
        clear();
    }
    hardware_cursor(0, 0);
}

pub fn clear() {
    unsafe {
        for i in 0..WIDTH * HEIGHT {
            vga_mem().add(i).write_volatile(BLANK);
        }
        ROW = 0;
        COL = 0;
    }
    hardware_cursor(0, 0);
}

unsafe fn put_char(row: usize, col: usize, byte: u8, color: u8) {
    let cell = ((byte as u16) | ((color as u16) << 8)) as u16;
    vga_mem().add(row * WIDTH + col).write_volatile(cell);
}

fn newline() {
    unsafe {
        COL = 0;
        ROW += 1;
        if ROW >= HEIGHT {
            scroll();
            ROW = HEIGHT - 1;
        }
    }
}

fn scroll() {
    unsafe {
        // 整体上移一行
        for row in 1..HEIGHT {
            for col in 0..WIDTH {
                let cell = vga_mem().add(row * WIDTH + col).read_volatile();
                vga_mem().add((row - 1) * WIDTH + col).write_volatile(cell);
            }
        }
        for col in 0..WIDTH {
            vga_mem().add((HEIGHT - 1) * WIDTH + col).write_volatile(BLANK);
        }
    }
}

pub fn write_str(s: &str) {
    for byte in s.bytes() {
        match byte {
            b'\n' => newline(),
            b'\r' => unsafe { COL = 0 },
            0x08 => unsafe {
                if COL > 0 {
                    COL -= 1;
                } else if ROW > 0 {
                    ROW -= 1;
                    COL = WIDTH - 1;
                }
                put_char(ROW, COL, b' ', DEFAULT_COLOR);
            },
            _ => unsafe {
                // VGA 文本模式只有 CP437 字符集，非 ASCII 字节直接跳过
                if byte >= 0x80 {
                    continue;
                }
                put_char(ROW, COL, byte, DEFAULT_COLOR);
                COL += 1;
                if COL >= WIDTH {
                    newline();
                }
            },
        }
    }
    unsafe { hardware_cursor(ROW, COL) }
}

/// 直接往显存某行写一行文本（供 shell 状态栏等使用）
pub fn write_at(row: usize, col: usize, s: &str, color: u8) {
    if row >= HEIGHT {
        return;
    }
    unsafe {
        let mut c = col;
        for byte in s.bytes() {
            if c >= WIDTH {
                break;
            }
            put_char(row, c, byte, color);
            c += 1;
        }
    }
}
