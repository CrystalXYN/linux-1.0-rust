/* linux-rs 内核链接脚本
 * 基址 16MiB：与 1994 年 Linux 1.0 的 zImage 一致（自解压后内核落在 0x1000000）。
 * 0x1000000 处先是 64 位入口（stage2 解压完成后直接跳入），然后是 Multiboot2 的 32 位入口。
 */
ENTRY(_start)

SECTIONS
{
    . = 0x1000000;
    __kernel_start = .;

    .text.entry64 : {
        KEEP(*(.text.entry64))
    }

    .boot : {
        KEEP(*(.multiboot_header))
    }

    .text : ALIGN(4096) {
        *(.text.boot)
        *(.text .text.*)
    }

    .rodata : ALIGN(4096) {
        *(.rodata .rodata.*)
    }

    .data : ALIGN(4096) {
        *(.data .data.*)
    }

    .bss : ALIGN(4096) {
        __bss_start = .;
        *(.bss .bss.*)
        *(COMMON)
        __bss_end = .;
    }

    __kernel_end = .;

    /DISCARD/ : {
        *(.eh_frame)
        *(.eh_frame_hdr)
        *(.comment)
        *(.note .note.*)
    }
}
