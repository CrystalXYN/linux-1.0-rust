# linux-rs

用 Rust 重写 Linux 1.0（1994-03，Linus Torvalds）的内核核心，并且能真正构建、真正启动。

不是把 C 代码逐行翻译：这里按 1.0 的架构分层（引导 → 内存 → 中断 → 调度 → 文件系统 → shell）
用 `no_std` Rust 重新实现，引导链也与当年一致——自写引导扇区 + setup 内存探测 + 压缩内核 + 自解压，
产物是一个 1.44MB 软盘镜像，同时符合 Linux bzImage 协议，可以直接被 `qemu -kernel` 加载。

![shell](docs/screenshots/kernel.png)

## 特性

- **三种启动方式，同一个构建产物**
  - 软盘：`qemu -fda build/zImage`（自写引导扇区，不依赖任何 bootloader）
  - bzImage 协议：`qemu -kernel build/zImage`
  - GRUB / Multiboot2：`qemu -cdrom build/linux-rs.iso`
- **引导链**：BIOS → 512B 引导扇区 → setup 桩（E820 探测、A20、GDT、保护模式）
  → 自建恒等映射页表（0..1GiB 2MiB 大页，PAE/LME/PG）→ 64 位 → deflate 自解压到 16MiB → 内核
- **内存管理**：E820 物理帧分配器 + 侵入式空闲链表堆分配器（8MiB），支持 `alloc`
- **中断与调度**：GDT/TSS（含 IST 双故障栈）、48 项 IDT、8259A 重映射、100Hz PIT、
  PS/2 键盘、抢占式轮转调度与上下文切换
- **文件系统**：ramfs（`/dev/tty`、`/dev/null`、`/proc/meminfo|uptime|version`、`/etc/motd|issue`）
- **内置 shell**：`help ls cat echo write append touch mkdir rm ps free uptime uname clear halt`

## 目录结构

```
src/
  main.rs            入口：按 magic 区分 Multiboot2 / BootInfo
  init/              初始化顺序（GDT→IDT→PIC/PIT→内存→堆→分页→fs→调度→shell）
  boot/              64 位入口、Multiboot2 头、引导信息结构
  arch/              gdt / idt / pic / pit / io / cpu
  mm/                物理帧、堆、分页
  drivers/           vga 文本终端、串口、键盘
  kernel/            调度器、定时器、shell、panic
  fs/                ramfs
stage2/
  bootsect.nasm      512 字节引导扇区（含 bzImage 头前半）
  boot16.nasm        setup 桩：E820 / A20 / GDT / 保护模式 / 进 64 位
  src/main.rs        Rust 解压器（链接基址 0x100000）
tools/
  mkzimage.py        组装 zImage 并回填 bzImage 头字段
  elf2bin.py         ELF64 → 裸二进制（替代 objcopy，可跨架构构建）
  drive_qemu.py      通过 QEMU monitor 注入按键验证 shell、抓 VGA 截图
```

## 构建与运行

需要：Rust（stable 即可）+ `x86_64-unknown-none` target、`nasm`、`python3`；
ISO 另需 `grub-mkrescue`；运行需要 `qemu-system-x86_64`。
导出裸二进制走 `tools/elf2bin.py`，不需要 objcopy/llvm-objcopy。

```bash
rustup target add x86_64-unknown-none

make            # cargo build --release --workspace
make zimage     # 生成 build/zImage（1.44MB 软盘镜像）
make iso        # 生成 build/linux-rs.iso（GRUB / Multiboot2）

make run-kernel # qemu -kernel build/zImage
make run-zimage # qemu -fda build/zImage
make run        # qemu -cdrom build/linux-rs.iso

python3 tools/drive_qemu.py --kernel   # 自动打字 + 截图（也支持 --zimage / 默认 ISO）
```

### 在 Android / Termux 上

Termux 装不了 rustup（`aarch64-linux-android` 不是 rustup 支持的 host），
`pkg install rust` 自带的工具链也没有 `x86_64-unknown-none` 的 `core`，
所以手机上无法原生交叉编译本项目。可行做法：

1. push 到 GitHub 后由 [.github/workflows/build.yml](.github/workflows/build.yml)
   在 Actions 里构建，下载 `linux-rs-bootable` artifact（含 `zImage` 和 ISO）；
2. 或在任一 PC（Linux/WSL/macOS）上 `make zimage`，把产物拷到手机；
3. 手机上运行：

```bash
pkg install x11-repo
pkg install qemu-system-x86-64-headless
qemu-system-x86-64 -kernel zImage -m 256M          # 需要 Termux:X11 之类的显示
qemu-system-x86-64 -kernel zImage -m 256M -display none -serial stdio   # 只看日志，不能打字
```

注意内核的键盘输入走 PS/2，`-display none` 下只能看串口日志；
要在纯终端里操作，需要给内核加串口控制台（尚未实现）。


## zImage 布局（与 1.0 对应）

| 文件偏移 | 内容 | 说明 |
|---|---|---|
| 0x000 | 512B 引导扇区 | 含 `setup_sects`(0x1F1)、`syssize`(0x1F4)、`0xAA55` |
| 0x200 | setup 桩（4KiB） | 载入 0x90200；`HdrS` 头后半在 0x202 |
| 0x1200 | 保护模式部分 | Rust 解压器（0x100000）+ `LRSZ` 头 + deflate 载荷 |

内核基址 0x1000000（16MiB），对齐 1.0 的 `code32_start`；
setup 在 0x90200 运行，若被加载器放到别处（QEMU 协议 ≥0x202 会装到 0x10000）会先自我搬运。

## 与 Linux 1.0 的对应关系

| Linux 1.0 | 本项目 |
|---|---|
| `boot/bootsect.S` | `stage2/bootsect.nasm` |
| `boot/setup.S` | `stage2/boot16.nasm` |
| `boot/head.S` | `src/boot/mod.rs` 的 `_start64` |
| `init/main.c` | `src/init/mod.rs` |
| `mm/` | `src/mm/` |
| `kernel/` | `src/kernel/` |
| `fs/` | `src/fs/` |

## 限制

- 单 CPU、无用户态、无 ELF 加载器，shell 命令全部内置
- ramfs 全在内存里，重启即丢
- 面向屏幕的文案为 ASCII（VGA 文本模式是 CP437），串口日志为英文
