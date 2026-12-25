//! 系统时钟（对应 Linux 1.0 的 kernel/sched.c 中的 do_timer）。

use core::sync::atomic::{AtomicU64, Ordering};

use crate::arch::idt::InterruptFrame;

pub const HZ: u64 = 100;

static TICKS: AtomicU64 = AtomicU64::new(0);

pub fn tick(frame: &mut InterruptFrame) {
    TICKS.fetch_add(1, Ordering::Relaxed);
    crate::kernel::sched::preempt(frame);
}

pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

pub fn uptime_ms() -> u64 {
    ticks() * 1000 / HZ
}

/// 忙等 `count` 个时钟 tick（通过 hlt 让出 CPU）
pub fn wait_ticks(count: u64) {
    let target = ticks() + count;
    while ticks() < target {
        crate::arch::cpu::hlt();
    }
}
