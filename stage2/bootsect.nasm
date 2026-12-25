; 引导扇区（512 字节），对应 Linux 1.0 的 boot/bootsect.S
;
; 同时承担两个角色：
;   1) BIOS 从软盘启动时：把 8 个 setup 扇区读到 0x90000、把保护模式部分
;      （解压器 + 压缩内核）读到 0x10000，然后跳 0x9020:0；
;   2) Linux bzImage 协议：文件里带 HdrS 头（0x1F1 起）。QEMU -kernel 按该协议
;      把 setup 放到 0x10000（代码在 0x10200）、保护模式部分放到 0x100000；
;      setup 桩会先把自己搬到 0x90200 再按原布局运行。
;
; 0x7E00 处的标记字节告诉 setup：是否需要把 0x10000 的内容搬到 0x100000。

[BITS 16]
[ORG 0x7C00]

SETUP_SECTORS   equ 8
KERNEL_SECTORS  equ 320         ; 160KiB 上限，足够容纳解压器 + 压缩内核
KERNEL_LOAD_SEG equ 0x1000      ; 0x10000
MARKER          equ 0x7E00

start:
    cli
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 0x7C00
    sti

    mov [boot_drive], dl
    mov byte [MARKER], 0xA5     ; 软盘路径标记

    ; 1) setup -> 0x90000
    mov word [lba], 1
    mov word [dest_seg], 0x9020
    mov cx, SETUP_SECTORS
    call load_sectors

    ; 2) 保护模式部分 -> 0x10000
    mov word [lba], 1 + SETUP_SECTORS
    mov word [dest_seg], KERNEL_LOAD_SEG
    mov cx, KERNEL_SECTORS
    call load_sectors

    mov dl, [boot_drive]
    jmp 0x9020:0x0000

; 逐扇区读取：cx=扇区数，[lba] 起始逻辑扇区，[dest_seg] 目标段
load_sectors:
    push cx
.next:
    mov ax, [lba]
    xor dx, dx
    mov bx, 18
    div bx                      ; ax = lba/18, dx = lba%18
    inc dx
    mov cl, dl                  ; 扇区号
    xor dx, dx
    mov bx, 2
    div bx                      ; ax = 柱面, dx = 磁头
    mov ch, al
    mov dh, dl
    mov dl, [boot_drive]
    mov ax, 0x0201
    mov bx, 0
    mov es, [dest_seg]
    int 0x13
    jc .error
    add word [dest_seg], 0x20
    inc word [lba]
    pop cx
    loop load_sectors
    ret
.error:
    mov si, msg_error
.print:
    lodsb
    test al, al
    jz .hang
    mov ah, 0x0E
    mov bx, 0x0007
    int 0x10
    jmp .print
.hang:
    cli
    hlt
    jmp .hang

boot_drive: db 0
lba:        dw 1
dest_seg:   dw 0
msg_error:  db "Disk read error", 0

; ---- Linux bzImage setup header（前半，0x1F1 起，止于扇区末尾） ----
; 注意：0x200 开始的 header 后半段由 boot16.nasm 提供（那里以一条 jmp 跳过）
times 0x1F1 - ($ - $$) db 0
setup_sects:      db SETUP_SECTORS
root_flags:       dw 0
syssize:          dd 0             ; 由 tools/mkzimage.py 回填（16 字节为一单位）
ram_size:         dw 0
vid_mode:         dw 0
root_dev:         dw 0
boot_flag:        dw 0xAA55

times 512 - ($ - $$) db 0
