//! 引导阶段：Multiboot2 头 + 32 位入口 + 长模式切换。
//!
//! GRUB 把内核载入 1MiB 处并以 32 位保护模式跳转到 `_start`。
//! 这里建立恒等映射页表（0..1GiB，2MiB 大页）、开启 PAE/LME/PG，
//! 然后远跳进入 64 位长模式，最终调用 Rust 侧的 `rust_main`。

pub mod bootinfo;
pub mod multiboot2;

use core::arch::global_asm;

global_asm!(
    r#"
.set MB2_MAGIC, 0xe85250d6

/* ---- 64 位入口：由 zImage 的 stage2 解压器跳入（0x1000000） ---- */
.section .text.entry64, "ax"
.code64
.global _start64
_start64:
    cli
    movq $boot_stack_top, %rsp
    xorq %rbp, %rbp

    /* stage2 用 0x18 作为 64 位代码段进内核；这里切回内核自己的 GDT，
     * 保证 CS=0x08（与 Multiboot 路径一致），否则后续中断返回会 #GP。 */
    leaq gdt64_ptr64(%rip), %rax
    lgdt (%rax)
    leaq 1f(%rip), %rax
    pushq $0x08
    pushq %rax
    lretq
1:
    movw $0x10, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %ss
    movw %ax, %fs
    movw %ax, %gs

    /* SSE：CR4.OSFXSR | CR4.OSXMMEXCPT */
    movq %cr4, %rax
    orq $0x600, %rax
    movq %rax, %cr4

    /* stage2 在 rdi 中传入 BootInfo 指针；改写成 rust_main(magic, info) */
    movq %rdi, %rsi
    movq $0x4253524C, %rdi
    call rust_main

9:
    cli
    hlt
    jmp 9b


/* ---- Multiboot2 头部 ---- */

/* ---- Multiboot v1 头：让 qemu -kernel 直接加载 ELF ---- */
.align 4
mb1_header:
    .long 0x1BADB002
    .long 0x00000003
    .long -(0x1BADB002 + 3)

.section .multiboot_header, "a"
.align 8
mb2_header_start:
    .long MB2_MAGIC
    .long 0                          /* architecture: i386 protected mode */
    .long mb2_header_end - mb2_header_start
    .long -(MB2_MAGIC + 0 + (mb2_header_end - mb2_header_start))
    .align 8
    .short 0                         /* end tag, flags = 0 */
    .short 0
    .long 8
mb2_header_end:

.section .text.boot, "ax"
.code32
.global _start
_start:
    cli
    movl $boot_stack_top, %esp
    xorl %ebp, %ebp

    /* 保存 GRUB 传入的 magic / info 指针 */
    movl %eax, mb_magic
    movl %ebx, mb_info

    /* 清零 PML4 / PDPT / PD 三张页表 */
    movl $boot_pml4, %edi
    xorl %eax, %eax
    movl $1536, %ecx
    rep stosl

    /* PD: 512 项，每项 2MiB，恒等映射 0..1GiB，flags = present|rw|huge */
    movl $boot_pd, %edi
    movl $0x83, %eax
    movl $512, %ecx
1:
    movl %eax, (%edi)
    movl $0, 4(%edi)
    addl $0x200000, %eax
    addl $8, %edi
    loop 1b

    /* PML4[0] -> PDPT, PDPT[0] -> PD */
    movl $boot_pdpt, %eax
    orl $3, %eax
    movl %eax, boot_pml4
    movl $boot_pd, %eax
    orl $3, %eax
    movl %eax, boot_pdpt

    movl $boot_pml4, %eax
    movl %eax, %cr3

    /* CR4.PAE */
    movl %cr4, %eax
    orl $0x20, %eax
    movl %eax, %cr4

    /* EFER.LME */
    movl $0xC0000080, %ecx
    rdmsr
    orl $0x100, %eax
    wrmsr

    /* CR0.PG */
    movl %cr0, %eax
    orl $0x80000000, %eax
    movl %eax, %cr0

    lgdt gdt64_ptr

    /* 远跳转到 64 位代码段 (selector 0x08) */
    .byte 0xea
    .long long_mode_start
    .word 0x08

.code64
long_mode_start:
    movw $0x10, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %ss
    movw %ax, %fs
    movw %ax, %gs

    movq $boot_stack_top, %rsp
    xorq %rbp, %rbp

    /* 打开 SSE：CR4.OSFXSR | CR4.OSXMMEXCPT */
    movq %cr4, %rax
    orq $0x600, %rax
    movq %rax, %cr4

    movl mb_magic(%rip), %edi
    movl mb_info(%rip), %esi
    call rust_main

2:
    cli
    hlt
    jmp 2b

/* ---- 长模式 GDT ---- */
.section .rodata
.align 8
gdt64:
    .quad 0
    .quad 0x00209a0000000000          /* 0x08: 64 位代码段 */
    .quad 0x0000920000000000          /* 0x10: 64 位数据段 */
gdt64_end:
gdt64_ptr:
    .word gdt64_end - gdt64 - 1
    .long gdt64
/* 64 位模式下使用的 10 字节 GDTR（limit + 8 字节基址） */
gdt64_ptr64:
    .word gdt64_end - gdt64 - 1
    .quad gdt64

/* ---- 引导期数据 ---- */
.section .data
.align 4
mb_magic: .long 0
mb_info:  .long 0

/* ---- 引导期栈与页表 ---- */
.section .bss
.align 4096
boot_pml4: .skip 4096
boot_pdpt: .skip 4096
boot_pd:   .skip 4096
.align 16
boot_stack: .skip 65536
boot_stack_top:
"#,
    options(att_syntax)
);
