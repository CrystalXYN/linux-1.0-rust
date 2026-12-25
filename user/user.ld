/* 用户态程序链接脚本：固定装载在 0x400000（低于内核的 16MiB 基址），
 * 栈由内核在 iretq 时提供（0x800000 向下增长）。 */
ENTRY(_start)

SECTIONS
{
    . = 0x400000;

    .text : {
        *(.text .text.*)
    }

    .rodata : ALIGN(16) {
        *(.rodata .rodata.*)
    }

    .data : ALIGN(16) {
        *(.data .data.*)
    }

    .bss : ALIGN(16) {
        *(.bss .bss.*)
        *(COMMON)
    }
}
