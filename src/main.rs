//! linux-rs：用 Rust 重写的 Linux 1.0 内核架构核心。
//!
//! 目录划分对应 1994 年的 Linux 1.0：
//!   boot/    引导与长模式切换        （对应 boot/、zBoot/）
//!   drivers/ 字符设备与体系结构相关驱动（对应 drivers/char、drivers/block）
//!   kernel/  进程调度、时钟、系统调用 （对应 kernel/）
//!   mm/      物理页、堆、页表         （对应 mm/）
//!   fs/      VFS 与 ramfs            （对应 fs/）
//!   init/    内核初始化与 shell       （对应 init/、kernel/sys.c）

#![no_std]
#![no_main]
// 部分函数（如用户态门、CR3 读写、PIC 掩码）属于内核接口面，当前阶段尚未全部调用
#![allow(dead_code)]

extern crate alloc;

mod arch;
mod boot;
mod console;
mod drivers;
mod fs;
mod init;
mod kernel;
mod mm;

use core::arch::asm;

const MULTIBOOT2_MAGIC: u64 = 0x36d7_6289;
const BOOTINFO_MAGIC: u64 = boot::bootinfo::MAGIC as u64;

/// 引导入口：
///   - 0x36d76289：GRUB 以 Multiboot2 协议载入，`info` 指向 Multiboot2 信息结构；
///   - 0x4253524c：zImage 的 stage2 解压完成，`info` 指向 BootInfo（物理 0x8000）。
#[no_mangle]
pub extern "C" fn rust_main(magic: u64, info: u64) -> ! {
    console::init();
    init::banner();

    match magic {
        MULTIBOOT2_MAGIC => {
            kprintln!("[boot] Multiboot2 info structure at {:#x}", info);
            init::kernel_init(init::BootSource::Multiboot(info));
        }
        BOOTINFO_MAGIC => {
            kprintln!("[boot] linux-rs zImage boot info at {:#x}", info);
            init::kernel_init(init::BootSource::BootInfo(info));
        }
        other => {
            kprintln!("[boot] unknown boot magic {:#x}, halting", other);
            halt_loop();
        }
    }
}

pub fn halt_loop() -> ! {
    loop {
        unsafe { asm!("cli", "hlt") }
    }
}
