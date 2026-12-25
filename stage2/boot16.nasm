; stage2 汇编桩，对应 Linux 1.0 的 boot/setup.S
;
; 三种启动方式都从这里继续：
;   - 软盘：bootsect 已把本桩放到 0x90200，保护模式部分放在 0x10000，并置标记 0x7E00=0xA5
;   - qemu -kernel / GRUB linux（bzImage 协议 >= 0x202）：加载器把本桩放到 0x10200
;     （setup 区 0x10000 + 0x200），保护模式部分直接放 0x100000
;
; 职责：
;   1) 若当前不在 0x90200（qemu -kernel 的情形），先把本桩整体搬到 0x90200
;   2) E820 内存探测 → BootInfo@0x8000
;   3) 打开 A20，进 32 位保护模式；软盘路径下把 0x10000 的 160KiB 搬到 0x100000
;   4) 建恒等映射页表（0..1GiB），开 PAE/LME/PG，进 64 位
;   5) 跳到 0x100000（Rust 解压器）
;
; 内存布局：PML4=0x4000, PDPT=0x5000, PD=0x6000, GDT=0x7800, 栈 0x7C00 向下,
;           BootInfo=0x8000

[BITS 16]
[ORG 0x90200]

; 文件偏移 0x200：bzImage 旧式跳转字段，同时跳过 header 后半段
jmp short stage2_start

; ---- bzImage setup header（后半，0x202 起） ----
header:           dd 0x53726448    ; 'HdrS'
version:          dw 0x0206
realmode_swtch:   dd 0
start_sys_seg:    dw 0
kernel_version:   dw 0
type_of_loader:   db 0xFF
loadflags:        db 0x01          ; LOADED_HIGH：保护模式部分放 0x100000
setup_move_size:  dw 0x8000
code32_start:     dd 0x100000
ramdisk_image:    dd 0
ramdisk_size:     dd 0
bootsect_kludge:  dd 0
heap_end_ptr:     dw 0
ext_loader_ver:   db 0
ext_loader_type:  db 0
cmd_line_ptr:     dd 0

; header 后半共 0x2A 字节，补齐到偏移 0x232 再放代码
times 4 db 0
times 4 db 0

BOOTINFO        equ 0x8000
PML4            equ 0x4000
PDPT            equ 0x5000
PD              equ 0x6000
MARKER          equ 0x7E00
COPY_SRC        equ 0x10000
COPY_DST        equ 0x100000
COPY_DWORDS     equ 320 * 512 / 4
STACK_TOP       equ 0x138000
RUST_ENTRY      equ 0x100000
BOOTINFO_MAGIC  equ 0x4253524C          ; "LRSB"

stage2_start:
    cli
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 0x7C00

    ; ---------------- 位置无关：对齐到 0x90200 ----------------
    ; qemu -kernel 按协议 >= 0x202 把 setup 装到 0x10000（代码在 0x10200），
    ; 本桩的所有标号都按 ORG 0x90200 计算，因此先把自己搬过去再继续。
    mov ax, cs
    cmp ax, 0x9020
    je .in_place
    mov ds, ax
    xor si, si
    mov ax, 0x9020
    mov es, ax
    xor di, di
    mov cx, 0x1000 / 2
    rep movsw
    jmp 0x9020:0x0000

.in_place:
    xor ax, ax
    mov ds, ax
    mov es, ax

    ; ---------------- E820 内存探测 ----------------
    mov dword [BOOTINFO + 4], 0
    xor ebx, ebx
    mov di, BOOTINFO + 8
.e820_loop:
    mov eax, 0xE820
    mov edx, 0x534D4150
    mov ecx, 24
    int 0x15
    jc .e820_done
    cmp eax, 0x534D4150
    jne .e820_done

    mov eax, [di + 8]
    or eax, [di + 12]
    jz .e820_next

    inc dword [BOOTINFO + 4]
    cmp dword [BOOTINFO + 4], 32
    jae .e820_done
    add di, 24
.e820_next:
    test ebx, ebx
    jnz .e820_loop
.e820_done:
    mov dword [BOOTINFO], BOOTINFO_MAGIC

    cmp dword [BOOTINFO + 4], 0
    jne .a20
    mov dword [BOOTINFO + 8], 0
    mov dword [BOOTINFO + 12], 0
    mov dword [BOOTINFO + 16], 0x04000000
    mov dword [BOOTINFO + 20], 0
    mov dword [BOOTINFO + 24], 1
    mov dword [BOOTINFO + 28], 0
    mov dword [BOOTINFO + 4], 1

.a20:
    in al, 0x92
    or al, 2
    and al, 0xFE
    out 0x92, al

    ; ---------------- 在 0x7800 就地构造 GDT ----------------
    ; 静态数据可能被加载器写入的 boot params 覆盖，这里运行时重建
    mov di, 0x7800
    mov cx, 20
    xor ax, ax
    rep stosw
    mov word [0x7808], 0xFFFF
    mov word [0x780A], 0x0000
    mov word [0x780C], 0x9A00
    mov word [0x780E], 0x00CF
    mov word [0x7810], 0xFFFF
    mov word [0x7812], 0x0000
    mov word [0x7814], 0x9200
    mov word [0x7816], 0x00CF
    mov word [0x7818], 0x0000
    mov word [0x781A], 0x0000
    mov word [0x781C], 0x9A00
    mov word [0x781E], 0x0020
    mov word [0x7820], 0x0000
    mov word [0x7822], 0x0000
    mov word [0x7824], 0x9200
    mov word [0x7826], 0x0000
    mov word [0x7828], 39
    mov word [0x782A], 0x7800
    mov word [0x782C], 0x0000

    lgdt [dword 0x7828]
    mov eax, cr0
    or eax, 1
    mov cr0, eax
    jmp dword 0x08:protected_mode

[BITS 32]
protected_mode:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov fs, ax
    mov gs, ax
    mov esp, 0x7C00

    ; 软盘路径：把保护模式部分从 0x10000 搬到 0x100000
    cmp byte [MARKER], 0xA5
    jne .no_copy
    mov esi, COPY_SRC
    mov edi, COPY_DST
    mov ecx, COPY_DWORDS
    rep movsd
.no_copy:

    ; 清零 PML4/PDPT/PD
    mov edi, PML4
    xor eax, eax
    mov ecx, 3 * 1024
    rep stosd

    ; PD：512 个 2MiB 大页，恒等映射 0..1GiB
    mov edi, PD
    mov eax, 0x83
    mov ecx, 512
.pd_loop:
    mov [edi], eax
    mov dword [edi + 4], 0
    add eax, 0x200000
    add edi, 8
    loop .pd_loop

    mov eax, PDPT
    or eax, 3
    mov [PML4], eax
    mov dword [PML4 + 4], 0
    mov eax, PD
    or eax, 3
    mov [PDPT], eax
    mov dword [PDPT + 4], 0

    mov eax, PML4
    mov cr3, eax

    mov eax, cr4
    or eax, 0x20
    mov cr4, eax

    mov ecx, 0xC0000080
    rdmsr
    or eax, 0x100
    wrmsr

    mov eax, cr0
    or eax, 0x80000000
    mov cr0, eax
    jmp 0x18:long_mode

[BITS 64]
long_mode:
    mov ax, 0x20
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov fs, ax
    mov gs, ax
    mov rsp, STACK_TOP
    xor rbp, rbp

    mov rax, cr4
    or rax, 0x600
    mov cr4, rax

    jmp RUST_ENTRY

times 0x1000-($-$$) db 0
