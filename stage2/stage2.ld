/* stage2 解压器链接脚本
 * 0x100000..0x110000：代码/只读数据/可写数据（≤64KiB），其后紧跟压缩载荷
 * 0x128000..0x138000：.bss 与栈（由汇编桩固定，栈顶 0x138000）
 */
ENTRY(stage2_entry)

SECTIONS
{
    . = 0x100000;

    .text : {
        KEEP(*(.text.entry64))
        *(.text .text.*)
    }

    .rodata : ALIGN(16) {
        *(.rodata .rodata.*)
    }

    .data : ALIGN(16) {
        *(.data .data.*)
    }

    __image_end = .;

    .bss 0x128000 (NOLOAD) : {
        *(.bss .bss.*)
        *(COMMON)
    }

    /DISCARD/ : {
        *(.eh_frame)
        *(.eh_frame_hdr)
        *(.comment)
        *(.note .note.*)
    }
}
