//! IDT、异常与中断分发。
//!
//! 中断入口是一组汇编桩：统一把 (vector, error_code) 压栈、保存通用寄存器，
//! 然后调用 Rust 侧的 `interrupt_dispatch`，返回时 `iretq`。

use core::arch::global_asm;
use core::mem::size_of;

use crate::kprintln;

/// 中断现场（栈布局与 isr_common 中的保存顺序严格对应）
#[repr(C)]
pub struct InterruptFrame {
    pub r15: u64,
    pub r14: u64,
    pub r13: u64,
    pub r12: u64,
    pub r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    pub rbp: u64,
    pub rdi: u64,
    pub rsi: u64,
    pub rdx: u64,
    pub rcx: u64,
    pub rbx: u64,
    pub rax: u64,
    pub vector: u64,
    pub error: u64,
    pub rip: u64,
    pub cs: u64,
    pub rflags: u64,
    pub rsp: u64,
    pub ss: u64,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct IdtEntry {
    offset_low: u16,
    selector: u16,
    ist: u8,
    type_attr: u8,
    offset_mid: u16,
    offset_high: u32,
    reserved: u32,
}

impl IdtEntry {
    const fn empty() -> Self {
        IdtEntry {
            offset_low: 0,
            selector: 0,
            ist: 0,
            type_attr: 0,
            offset_mid: 0,
            offset_high: 0,
            reserved: 0,
        }
    }

    fn new(handler: u64, selector: u16, ist: u8, dpl: u8) -> Self {
        IdtEntry {
            offset_low: (handler & 0xFFFF) as u16,
            selector,
            ist,
            type_attr: 0x8E | (dpl << 5), // 存在 + 64 位中断门
            offset_mid: ((handler >> 16) & 0xFFFF) as u16,
            offset_high: (handler >> 32) as u32,
            reserved: 0,
        }
    }
}

#[repr(C, packed)]
struct Idtr {
    limit: u16,
    base: u64,
}

static mut IDT: [IdtEntry; 256] = [IdtEntry::empty(); 256];

macro_rules! declare_isrs {
    ($($name:ident),* $(,)?) => {
        extern "C" {
            $(fn $name();)*
        }
    };
}

declare_isrs!(
    isr0, isr1, isr2, isr3, isr4, isr5, isr6, isr7, isr8, isr9, isr10, isr11, isr12, isr13, isr14,
    isr15, isr16, isr17, isr18, isr19, isr20, isr21, isr22, isr23, isr24, isr25, isr26, isr27,
    isr28, isr29, isr30, isr31, isr32, isr33, isr34, isr35, isr36, isr37, isr38, isr39, isr40,
    isr41, isr42, isr43, isr44, isr45, isr46, isr47, isr128,
);

static ISR_TABLE: [unsafe extern "C" fn(); 48] = [
    isr0, isr1, isr2, isr3, isr4, isr5, isr6, isr7, isr8, isr9, isr10, isr11, isr12, isr13, isr14,
    isr15, isr16, isr17, isr18, isr19, isr20, isr21, isr22, isr23, isr24, isr25, isr26, isr27,
    isr28, isr29, isr30, isr31, isr32, isr33, isr34, isr35, isr36, isr37, isr38, isr39, isr40,
    isr41, isr42, isr43, isr44, isr45, isr46, isr47,
];

global_asm!(
    r#"

.macro ISR_NOERR num
.global isr\num
isr\num:
    pushq $0
    pushq $\num
    jmp isr_common
.endm

.macro ISR_ERR num
.global isr\num
isr\num:
    pushq $\num
    jmp isr_common
.endm

.section .text
/* CPU 异常 0..31（其中 8/10..14/17/21/29/30 自带错误码） */
ISR_NOERR 0
ISR_NOERR 1
ISR_NOERR 2
ISR_NOERR 3
ISR_NOERR 4
ISR_NOERR 5
ISR_NOERR 6
ISR_NOERR 7
ISR_ERR   8
ISR_NOERR 9
ISR_ERR   10
ISR_ERR   11
ISR_ERR   12
ISR_ERR   13
ISR_ERR   14
ISR_NOERR 15
ISR_NOERR 16
ISR_ERR   17
ISR_NOERR 18
ISR_NOERR 19
ISR_NOERR 20
ISR_ERR   21
ISR_NOERR 22
ISR_NOERR 23
ISR_NOERR 24
ISR_NOERR 25
ISR_NOERR 26
ISR_NOERR 27
ISR_NOERR 28
ISR_ERR   29
ISR_ERR   30
ISR_NOERR 31
/* IRQ 0..15 重映射后为 32..47 */
ISR_NOERR 32
ISR_NOERR 33
ISR_NOERR 34
ISR_NOERR 35
ISR_NOERR 36
ISR_NOERR 37
ISR_NOERR 38
ISR_NOERR 39
ISR_NOERR 40
ISR_NOERR 41
ISR_NOERR 42
ISR_NOERR 43
ISR_NOERR 44
ISR_NOERR 45
ISR_NOERR 46
ISR_NOERR 47
/* 系统调用门：int 0x80（DPL=3，用户态可直接触发） */
ISR_NOERR 128

isr_common:
    pushq %rax
    pushq %rbx
    pushq %rcx
    pushq %rdx
    pushq %rsi
    pushq %rdi
    pushq %rbp
    pushq %r8
    pushq %r9
    pushq %r10
    pushq %r11
    pushq %r12
    pushq %r13
    pushq %r14
    pushq %r15

    movq %rsp, %rdi
    movq %rsp, %rbx
    andq $-16, %rsp
    call interrupt_dispatch
    movq %rbx, %rsp

    popq %r15
    popq %r14
    popq %r13
    popq %r12
    popq %r11
    popq %r10
    popq %r9
    popq %r8
    popq %rbp
    popq %rdi
    popq %rsi
    popq %rdx
    popq %rcx
    popq %rbx
    popq %rax

    addq $16, %rsp
    iretq
"#,
    options(att_syntax)
);

fn exception_name(vector: u64) -> &'static str {
    match vector {
        0 => "Divide error (#DE)",
        1 => "Debug (#DB)",
        2 => "Non-maskable interrupt (NMI)",
        3 => "Breakpoint (#BP)",
        4 => "Overflow (#OF)",
        5 => "Bound range exceeded (#BR)",
        6 => "Invalid opcode (#UD)",
        7 => "Device not available (#NM)",
        8 => "Double fault (#DF)",
        10 => "Invalid TSS (#TS)",
        11 => "Segment not present (#NP)",
        12 => "Stack-segment fault (#SS)",
        13 => "General protection (#GP)",
        14 => "Page fault (#PF)",
        16 => "x87 floating-point error (#MF)",
        17 => "Alignment check (#AC)",
        18 => "Machine check (#MC)",
        19 => "SIMD floating-point error (#XM)",
        20 => "Virtualization exception (#VE)",
        21 => "Control protection (#CP)",
        29 => "VMM communication (#VC)",
        30 => "Security exception (#SX)",
        _ => "Unknown exception",
    }
}

pub fn init() {
    unsafe {
        let idt = core::ptr::addr_of_mut!(IDT);
        for (vector, entry) in (*idt).iter_mut().enumerate() {
            *entry = IdtEntry::empty();
            if vector < ISR_TABLE.len() {
                *entry = IdtEntry::new(ISR_TABLE[vector] as u64, 0x08, 0, 0);
            }
        }
        // 双重故障使用 IST1，避免栈损坏时无法进入处理函数
        (*idt)[8].ist = 1;

        let idtr = Idtr {
            limit: (size_of::<[IdtEntry; 256]>() - 1) as u16,
            base: idt as u64,
        };
        core::arch::asm!("lidt [{}]", in(reg) &idtr, options(nostack));
    }
    // int 0x80：系统调用门，允许 ring3 触发
    set_user_gate(0x80, isr128 as u64);
}

/// 允许某个向量从用户态触发（DPL=3），用于系统调用
pub fn set_user_gate(vector: usize, handler: u64) {
    unsafe {
        let idt = core::ptr::addr_of_mut!(IDT);
        (*idt)[vector] = IdtEntry::new(handler, 0x08, 0, 3);
    }
}

#[no_mangle]
pub extern "C" fn interrupt_dispatch(frame: &mut InterruptFrame) {
    match frame.vector {
        0..=31 => handle_exception(frame),
        32..=47 => {
            crate::arch::pic::eoi((frame.vector - 32) as u8);
            match frame.vector - 32 {
                0 => crate::kernel::timer::tick(frame),
                1 => crate::drivers::keyboard::handle_irq(),
                _ => {}
            }
        }
        _ => {
            if frame.vector == 0x80 {
                crate::kernel::syscall::dispatch(frame);
            }
        }
    }
}

fn handle_exception(frame: &mut InterruptFrame) -> ! {
    // 用户态（ring3）里的异常不拖垮内核：打印现场后终止该用户进程，回到 shell。
    if frame.cs & 3 == 3 {
        kprintln!();
        kprintln!(
            "*** USER PROCESS FAULT: {} (vector {}) ***",
            exception_name(frame.vector),
            frame.vector
        );
        kprintln!(
            "  rip={:#018x} rsp={:#018x} error={:#x}",
            frame.rip,
            frame.rsp,
            frame.error
        );
        crate::kernel::syscall::terminate(128 + frame.vector as i64);
    }
    kprintln!();
    kprintln!("*** KERNEL EXCEPTION: {} (vector {}) ***", exception_name(frame.vector), frame.vector);
    kprintln!("  error={:#x} rip={:#018x} cs={:#x} rflags={:#x}", frame.error, frame.rip, frame.cs, frame.rflags);
    kprintln!("  rsp={:#018x} ss={:#x} rax={:#x} rbx={:#x} rcx={:#x} rdx={:#x}", frame.rsp, frame.ss, frame.rax, frame.rbx, frame.rcx, frame.rdx);
    if frame.vector == 14 {
        let cr2 = crate::arch::cpu::read_cr2();
        kprintln!(
            "  fault address CR2={:#018x} ({}), {} access in {} mode",
            cr2,
            if frame.error & 1 == 0 { "not present" } else { "protection violation" },
            if frame.error & 2 != 0 { "write" } else { "read" },
            if frame.error & 4 != 0 { "user" } else { "kernel" }
        );
    }
    kprintln!("System halted.");
    crate::halt_loop();
}
