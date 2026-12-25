//! 内核核心（对应 Linux 1.0 的 kernel/）：时钟、调度、shell、panic。

pub mod exec;
pub mod panic;
pub mod sched;
pub mod shell;
pub mod syscall;
pub mod timer;
