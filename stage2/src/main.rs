//! zImage stage2 解压器（对应 Linux 1.0 的 zBoot/head.S + inflate.c）。
//!
//! 由 boot16.nasm 在长模式下跳入 0x11000。职责只有两件事：
//!   1) 把 0x30000 处的 deflate 载荷解压到 0x1000000（内核链接基址）；
//!   2) 带着 BootInfo 指针（rdi = 0x8000）跳进内核 64 位入口。
//!
//! 内存中没有任何 GRUB 参与，这就是 1994 年 zImage 的自举方式。

#![no_std]
#![no_main]

use core::arch::{asm, global_asm};
use core::panic::PanicInfo;

global_asm!(
    r#"
.section .text.entry64, "ax"
.code64
.global stage2_entry
stage2_entry:
    jmp stage2_main
"#,
    options(att_syntax)
);

/// 载荷紧跟在解压器映像之后，按 512 字节对齐（由 tools/mkzimage.py 保证）
const PAYLOAD_MAGIC: u32 = 0x5A53_524C; // "LRSZ"
const BOOTINFO_ADDR: u64 = 0x8000;
const KERNEL_ENTRY: u64 = 0x100_0000;
/// 保护模式部分最大 160KiB（引导扇区固定读 320 个扇区）
const LOADED_END: usize = 0x128000;

extern "C" {
    static __image_end: u8;
}

fn payload_addr() -> usize {
    let end = unsafe { core::ptr::addr_of!(__image_end) as usize };
    (end + 511) & !511
}

#[no_mangle]
pub extern "C" fn stage2_main() -> ! {
    unsafe {
        let payload = payload_addr();
        let header = payload as *const u32;
        let magic = header.read_unaligned();
        let raw_size = header.add(1).read_unaligned() as usize;

        if magic != PAYLOAD_MAGIC || raw_size == 0 {
            halt();
        }

        let compressed_len = LOADED_END.saturating_sub(payload + 8);
        let input = core::slice::from_raw_parts(header.add(2) as *const u8, compressed_len);
        let output = core::slice::from_raw_parts_mut(KERNEL_ENTRY as *mut u8, raw_size);

        let decompressed = miniz_oxide::inflate::decompress_slice_iter_to_slice(
            output,
            [input].into_iter(),
            false,
            true,
        );

        match decompressed {
            Ok(size) if size == raw_size => {}
            _ => halt(),
        }

        // rdi 传 BootInfo 指针，跳进内核的 64 位入口
        asm!(
            "jmp rax",
            in("rax") KERNEL_ENTRY,
            in("rdi") BOOTINFO_ADDR,
            options(noreturn)
        );
    }
}

fn halt() -> ! {
    loop {
        unsafe { asm!("cli", "hlt") }
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    halt()
}
