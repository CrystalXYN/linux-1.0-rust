#!/usr/bin/env python3
"""把 ELF64 可执行文件转成裸二进制，替代 `llvm-objcopy -O binary`。

只保留 SHF_ALLOC 且非 SHT_NOBITS 的段，按地址排序拼接，空洞补 0，
起点是最低段地址——输出与 `objcopy -O binary` 一致，但不依赖 binutils，
方便在 arm64 / Termux 这类没有 x86_64 objcopy 的机器上构建。

用法：python3 tools/elf2bin.py <input.elf> <output.bin>
"""
import struct
import sys

SHT_NOBITS = 8
SHF_ALLOC = 0x2


def main():
    if len(sys.argv) != 3:
        print("用法: elf2bin.py <input.elf> <output.bin>", file=sys.stderr)
        return 2

    src, dst = sys.argv[1], sys.argv[2]
    with open(src, "rb") as handle:
        data = handle.read()

    if data[:4] != b"\x7fELF" or data[4] != 2:
        print(f"{src}: 不是 ELF64 文件", file=sys.stderr)
        return 1

    shoff, = struct.unpack_from("<Q", data, 0x28)
    shentsize, shnum = struct.unpack_from("<HH", data, 0x3A)

    pieces = []
    for index in range(shnum):
        off = shoff + index * shentsize
        sh_type, = struct.unpack_from("<I", data, off + 4)
        sh_flags, sh_addr, sh_offset, sh_size = struct.unpack_from("<QQQQ", data, off + 8)
        if sh_type == SHT_NOBITS or not (sh_flags & SHF_ALLOC) or sh_size == 0:
            continue
        pieces.append((sh_addr, data[sh_offset:sh_offset + sh_size]))

    if not pieces:
        print(f"{src}: 没有可导出的段", file=sys.stderr)
        return 1

    base = min(addr for addr, _ in pieces)
    end = max(addr + len(blob) for addr, blob in pieces)
    image = bytearray(end - base)
    for addr, blob in pieces:
        image[addr - base:addr - base + len(blob)] = blob

    with open(dst, "wb") as handle:
        handle.write(image)

    print(f"elf2bin: {src} -> {dst} ({len(image)} B, base 0x{base:x})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
