//! 初始化流程（对应 Linux 1.0 的 init/main.c）

use crate::arch::{cpu, gdt, idt, pic, pit};
use crate::boot::multiboot2;
use crate::kernel::{sched, shell, timer};
use crate::mm::{frame, heap, paging};
use crate::{fs, kprintln};

const HEAP_SIZE: usize = 8 * 1024 * 1024;

pub fn banner() {
    kprintln!();
    kprintln!("  _     _                    _____  ____  ");
    kprintln!(" | |   (_)_ __  _   ___  __ |  ___||  _ \\ ");
    kprintln!(" | |   | | '_ \\| | | \\ \\/ / | |_   | |_) |");
    kprintln!(" | |___| | | | | |_| |>  <  |  _|  |  _ < ");
    kprintln!(" |_____|_|_| |_|\\__,_/_/\\_\\ |_|    |_| \\_\\");
    kprintln!();
    kprintln!("  Rust rewrite of the Linux 1.0 kernel core, version 1.0.0");
    kprintln!("  Reference: Linux 1.0 (1994-03, Linus Torvalds)");
    kprintln!();
}

/// 内核主初始化：banner 之后由 main 调用。
pub enum BootSource {
    Multiboot(u64),
    BootInfo(u64),
}

pub fn kernel_init(source: BootSource) -> ! {
    kprintln!("[init] Setting up GDT / TSS ...");
    gdt::init();

    kprintln!("[init] Setting up IDT / exception handlers ...");
    idt::init();

    kprintln!("[init] Remapping 8259A PIC, starting PIT at {} Hz ...", timer::HZ);
    pic::init();
    pit::init(timer::HZ as u32);

    cpu::enable_interrupts();
    kprintln!("[init] Interrupts enabled");

    match source {
        BootSource::Multiboot(info) => {
            if let Some((lower, upper)) = multiboot2::basic_memory(info as usize) {
                kprintln!("[mem] Low memory {} KB, high memory {} KB", lower, upper);
            }
            kprintln!("[init] Scanning Multiboot2 memory map ...");
            frame::init_multiboot(info);
        }
        BootSource::BootInfo(info) => {
            let boot_info = match unsafe { crate::boot::bootinfo::load(info) } {
                Some(boot_info) => boot_info,
                None => {
                    kprintln!("[mem] Invalid zImage boot info at {:#x}", info);
                    crate::halt_loop();
                }
            };
            kprintln!("[init] Scanning E820 memory map from zImage stage2 ...");
            kprintln!("[mem] {} memory regions reported", boot_info.count);
            frame::init_bootinfo(boot_info);
        }
    }

    let (allocated, available) = frame::stats();
    kprintln!(
        "[mem] Available physical memory {} KB, allocated {} KB",
        available / 1024,
        allocated / 1024
    );

    kprintln!("[init] Initializing kernel heap ({} MiB) ...", HEAP_SIZE / 1024 / 1024);
    let heap_start = match frame::alloc_contiguous(HEAP_SIZE as u64) {
        Some(start) => start,
        None => {
            kprintln!("[mem] Cannot reserve contiguous heap, halting");
            crate::halt_loop();
        }
    };
    heap::init(heap_start, HEAP_SIZE);
    kprintln!("[mem] Heap at {:#x}, capacity {} KB", heap_start, heap::capacity() / 1024);

    if paging::self_test() {
        kprintln!("[mm] Paging self-test passed (new mapping + TLB flush)");
    } else {
        kprintln!("[mm] Paging self-test FAILED");
    }

    fs::init();
    kprintln!("[fs] ramfs mounted on / (dev, proc, etc, home)");

    sched::init();
    timer::wait_ticks(10);
    kprintln!("[timer] Timer IRQ OK, {} ticks elapsed", timer::ticks());

    match sched::spawn("sh", shell::shell_task) {
        Some(id) => kprintln!("[sched] Shell task created (#{})", id),
        None => kprintln!("[sched] Cannot create shell task"),
    }
    sched::enable_preempt();
    kprintln!("[sched] Preemptive round-robin enabled ({} Hz)", timer::HZ);

    kprintln!("[init] Entering swapper idle loop");
    loop {
        cpu::hlt();
    }
}
