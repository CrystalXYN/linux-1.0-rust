#!/usr/bin/env python3
"""组装 1994 年风格、同时符合 Linux bzImage 协议的 zImage 镜像。

布局（扇区 512 字节）：
  文件 0x000   引导扇区（512B，含 bzImage HdrS 头，BIOS 载入 0x7C00）
  文件 0x200   setup 桩（8 扇区 = 4KiB，载入 0x90200）
  文件 0x1200  保护模式部分：Rust 解压器（链接基址 0x100000）+ 压缩载荷
               - qemu -kernel / GRUB linux：加载器按 HdrS 协议放到 0x100000
               - 软盘：引导扇区把它读到 0x10000，setup 在保护模式搬到 0x100000

两种引导方式共用同一个文件，和当年的 bzImage 一样。
"""
import os
import struct
import sys
import zlib

BUILD = "build"
BOOTSECT = os.path.join(BUILD, "bootsect.bin")
STAGE2_ASM = os.path.join(BUILD, "stage2.asm.bin")
STAGE2_RUST = os.path.join(BUILD, "stage2.rust.bin")
KERNEL_FLAT = os.path.join(BUILD, "kernel.flat")
OUTPUT = os.path.join(BUILD, "zImage")

SETUP_OFFSET = 0x200
RUST_OFFSET = 0x1200
IMAGE_SIZE = 1474560
PAYLOAD_MAGIC = 0x5A53524C  # "LRSZ"
SECTORS_LOADED_BY_BOOTSECT = 320
SYSSIZE_OFFSET = 0x1F4
LOADED_LIMIT = SECTORS_LOADED_BY_BOOTSECT * 512  # 0x28000


def read(path):
    with open(path, "rb") as handle:
        return handle.read()


def align(value, alignment):
    return (value + alignment - 1) & ~(alignment - 1)


def main():
    bootsect = bytearray(read(BOOTSECT))
    stage2_asm = read(STAGE2_ASM)
    stage2_rust = read(STAGE2_RUST)
    kernel = read(KERNEL_FLAT)

    assert len(bootsect) == 512, f"bootsect 必须是 512 字节，实际 {len(bootsect)}"
    # header 后半段由 boot16.nasm 提供（文件偏移 0x202）
    assert stage2_asm[2:6] == b"HdrS", "setup 桩缺少 HdrS 头"
    assert struct.unpack("<H", bootsect[0x1FE:0x200])[0] == 0xAA55, "缺少引导扇区签名"
    assert len(stage2_asm) <= 0x1000, f"setup 桩超过 4KiB: {len(stage2_asm)}"

    compressor = zlib.compressobj(9, zlib.DEFLATED, -15)
    compressed = compressor.compress(kernel) + compressor.flush()
    payload = struct.pack("<II", PAYLOAD_MAGIC, len(kernel)) + compressed

    rust_end = RUST_OFFSET + len(stage2_rust)
    payload_offset = align(rust_end, 512)
    end = payload_offset + len(payload)
    protected_size = end - RUST_OFFSET

    assert protected_size <= LOADED_LIMIT, (
        f"保护模式部分 {protected_size} 字节，超过引导扇区载入上限 {LOADED_LIMIT}"
    )

    image = bytearray(IMAGE_SIZE)
    image[0:512] = bootsect
    image[SETUP_OFFSET:SETUP_OFFSET + len(stage2_asm)] = stage2_asm
    image[RUST_OFFSET:rust_end] = stage2_rust
    image[payload_offset:end] = payload

    # bzImage header：syssize 以 16 字节为单位
    image[SYSSIZE_OFFSET:SYSSIZE_OFFSET + 4] = struct.pack("<I", protected_size // 16)

    with open(OUTPUT, "wb") as handle:
        handle.write(image)

    print(
        f"zImage: 解压器 {len(stage2_rust)} B, 内核 {len(kernel)} B -> 压缩 {len(compressed)} B, "
        f"保护模式部分 {protected_size} B, 镜像 {IMAGE_SIZE} B"
    )


if __name__ == "__main__":
    sys.exit(main())
