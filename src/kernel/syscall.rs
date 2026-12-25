//! 系统调用（对应 Linux 1.0 的 kernel/sys.c）。
//!
//! 用户程序用 `int 0x80` 进内核：RAX 为调用号，RDI/RSI/RDX 为参数，RAX 返回结果。
//! 门是 DPL=3 的 64 位中断门，进入时 CPU 自动切换到 TSS.rsp0 指向的内核栈。
//!
//! 因为一次只运行一个用户程序，这里用“保存内核调用现场 + iretq 进 ring3 +
//! 退出时 longjmp 回内核”的朴素方式，不涉及每个进程独立的页表。

use core::arch::global_asm;
use core::ptr::{addr_of, addr_of_mut};

use crate::arch::gdt;
use crate::arch::idt::InterruptFrame;
use crate::mm::{USER_BASE, USER_STACK_TOP};
use crate::kprint;

pub const SYS_EXIT: u64 = 0;
pub const SYS_WRITE: u64 = 1;
pub const SYS_GETPID: u64 = 2;
pub const SYS_YIELD: u64 = 3;

/// 用户态传入的指针必须在用户区内，避免内核替用户乱读内存
fn user_buffer_ok(pointer: u64, length: u64) -> bool {
    let limit = USER_STACK_TOP - USER_BASE;
    pointer >= USER_BASE && length <= limit && pointer - USER_BASE <= limit - length
}

/// enter_user 保存的内核栈指针，退出时用来跳回内核
static mut KERNEL_RSP: u64 = 0;
/// 用户程序的退出码（由 SYS_EXIT 或异常终止写入）
static mut EXIT_STATUS: i64 = -1;

extern "C" {
    /// 保存内核调用现场（被调用者保存寄存器 + 返回地址 + rsp）后 iretq 进入 ring3
    fn enter_user(entry: u64, user_stack: u64, ctx: *mut u64);
    /// 丢弃当前内核调用栈，直接回到 enter_user 的调用点
    fn user_return(ctx: u64) -> !;
}

global_asm!(
    r#"
.section .text
.global enter_user
enter_user:
    /* 保存内核侧现场：r15 r14 r13 r12 rbx rbp | ret | ... */
    pushq %rbp
    pushq %rbx
    pushq %r12
    pushq %r13
    pushq %r14
    pushq %r15
    movq %rsp, (%rdx)

    /* 构造 iretq 帧：SS, RSP, RFLAGS(IF=1), CS, RIP */
    pushq $0x23
    pushq %rsi
    pushq $0x202
    pushq $0x1B
    pushq %rdi

    /* 数据段切到用户数据段，并清空通用寄存器 */
    movw $0x23, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %fs
    movw %ax, %gs

    xorl %eax, %eax
    xorl %ebx, %ebx
    xorl %ecx, %ecx
    xorl %edx, %edx
    xorl %esi, %esi
    xorl %edi, %edi
    xorl %ebp, %ebp
    xorl %r8d, %r8d
    xorl %r9d, %r9d
    xorl %r10d, %r10d
    xorl %r11d, %r11d
    xorl %r12d, %r12d
    xorl %r13d, %r13d
    xorl %r14d, %r14d
    xorl %r15d, %r15d
    iretq

.global user_return
user_return:
    movq %rdi, %rsp
    popq %r15
    popq %r14
    popq %r13
    popq %r12
    popq %rbx
    popq %rbp
    sti
    ret
"#,
    options(att_syntax)
);

/// 进入用户态执行 entry，直到用户程序退出，返回退出码。
pub fn enter(entry: u64) -> i64 {
    unsafe {
        core::ptr::write_volatile(addr_of_mut!(EXIT_STATUS), -1);
        core::ptr::write_volatile(addr_of_mut!(KERNEL_RSP), 0);
        gdt::set_kernel_stack(gdt::kernel_stack_top());
        enter_user(entry, USER_STACK_TOP, addr_of_mut!(KERNEL_RSP));
        core::ptr::read_volatile(addr_of!(EXIT_STATUS))
    }
}

/// 终止当前用户进程，回到 enter_user 的调用点（不返回）。
pub fn terminate(status: i64) -> ! {
    unsafe {
        core::ptr::write_volatile(addr_of_mut!(EXIT_STATUS), status);
        let ctx = core::ptr::read_volatile(addr_of!(KERNEL_RSP));
        user_return(ctx);
    }
}

/// int 0x80 的分发入口（在中断上下文中执行）
pub fn dispatch(frame: &mut InterruptFrame) {
    frame.rax = match frame.rax {
        SYS_EXIT => terminate(frame.rdi as i64),
        SYS_WRITE => sys_write(frame.rdi, frame.rsi, frame.rdx),
        SYS_GETPID => crate::kernel::sched::current_id(),
        SYS_YIELD => 0,
        _ => u64::MAX,
    };
}

/// write(fd, buf, len)：fd 1/2 都走控制台（VGA + 串口）
fn sys_write(fd: u64, buffer: u64, length: u64) -> u64 {
    if (fd != 1 && fd != 2) || !user_buffer_ok(buffer, length) {
        return u64::MAX;
    }
    let bytes =
        unsafe { core::slice::from_raw_parts(buffer as *const u8, length as usize) };
    match core::str::from_utf8(bytes) {
        Ok(text) => {
            kprint!("{}", text);
            length
        }
        Err(_) => u64::MAX,
    }
}

/// 供 shell 打印系统调用表
pub fn names() -> &'static str {
    "0 exit(status)  1 write(fd, buf, len)  2 getpid()  3 yield()"
}
