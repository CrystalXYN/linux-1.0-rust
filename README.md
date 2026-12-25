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
- **用户态**：GDT 里已有 ring3 段，`int 0x80` 系统调用门（DPL=3）、ELF64 加载器、
  嵌入内核的用户程序（构建期由 rustc 编译并链接到 0x400000），`run` 从 shell 启动它
- **内置 shell**：`help ls cat echo write append touch mkdir rm ps run syscalls free uptime uname clear halt`，
  输入来自 PS/2 键盘或 COM1 串口，因此 `-nographic` 下也能完整交互

## 目录结构

```
src/
  main.rs            入口：按 magic 区分 Multiboot2 / BootInfo
  init/              初始化顺序（GDT→IDT→PIC/PIT→内存→堆→分页→fs→调度→shell）
  boot/              64 位入口、Multiboot2 头、引导信息结构
  arch/              gdt / idt / pic / pit / io / cpu
  mm/                物理帧、堆、分页
  drivers/           vga 文本终端、串口、键盘
  kernel/            调度器、定时器、shell、panic、系统调用、ELF 加载
  fs/                ramfs
user/
  main.rs            用户态示例程序（no_std，通过 int 0x80 请求内核服务）
  user.ld            链接到 0x400000 的用户程序链接脚本
stage2/
  bootsect.nasm      512 字节引导扇区（含 bzImage 头前半）
  boot16.nasm        setup 桩：E820 / A20 / GDT / 保护模式 / 进 64 位
  src/main.rs        Rust 解压器（链接基址 0x100000）
tools/
  mkzimage.py        组装 zImage 并回填 bzImage 头字段
  drive_qemu.py      通过 QEMU monitor 注入按键验证 shell、抓 VGA 截图
```

## 构建与运行

需要：Rust nightly/stable + `x86_64-unknown-none` target、`nasm`、`llvm-objcopy`、
`grub-mkrescue`（仅 ISO）、`qemu-system-x86_64`。

```bash
rustup target add x86_64-unknown-none

make            # cargo build --release --workspace
make zimage     # 生成 build/zImage（1.44MB 软盘镜像）
make iso        # 生成 build/linux-rs.iso（GRUB / Multiboot2）

make run-kernel # qemu -kernel build/zImage
make run-zimage # qemu -fda build/zImage
make run        # qemu -cdrom build/linux-rs.iso
make run-nographic # 无头启动，直接在终端里敲命令（串口控制台）

python3 tools/drive_qemu.py --kernel   # 自动打字 + 截图（也支持 --zimage / 默认 ISO）
```

## zImage 布局（与 1.0 对应）

| 文件偏移 | 内容 | 说明 |
|---|---|---|
| 0x000 | 512B 引导扇区 | 含 `setup_sects`(0x1F1)、`syssize`(0x1F4)、`0xAA55` |
| 0x200 | setup 桩（4KiB） | 载入 0x90200；`HdrS` 头后半在 0x202 |
| 0x1200 | 保护模式部分 | Rust 解压器（0x100000）+ `LRSZ` 头 + deflate 载荷 |

内核基址 0x1000000（16MiB），对齐 1.0 的 `code32_start`；
setup 在 0x90200 运行，若被加载器放到别处（QEMU 协议 ≥0x202 会装到 0x10000）会先自我搬运。

## 用户态与系统调用

`run` 会把内嵌的用户程序装进 4–8MiB 的用户区，然后用 `iretq` 切到 ring3（CPL=3）执行；
用户程序只能通过 `int 0x80` 请求内核服务，退出（或触发异常）后回到 shell。

| 地址 | 用途 |
|---|---|
| 0x400000..0x600000 | 用户程序映像（ELF 的 PT_LOAD 段） |
| 0x600000..0x800000 | 用户栈，栈顶 0x800000 |

| RAX | 调用 | 参数 | 返回 |
|---|---|---|---|
| 0 | `exit(status)` | RDI = 退出码 | 不返回 |
| 1 | `write(fd, buf, len)` | RDI=fd（1/2 走控制台）、RSI=buf、RDX=len | 写入字节数或 -1 |
| 2 | `getpid()` | — | 任务号 |
| 3 | `yield()` | — | 0 |

某个用户程序非法访问内存（例如写内核区）时，内核只打印现场并回收该进程（退出码 128+向量），
不会拖垮系统。用户程序不是 workspace 成员：`build.rs` 用 rustc 直接把它编译到 0x400000，
再以 `include_bytes!` 嵌入内核镜像。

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
| `fs/exec.c`（binfmt_elf.c） | `src/kernel/exec.rs` |
| `kernel/sys.c`（sys_call_table） | `src/kernel/syscall.rs` |
| 用户态程序的 `_start` | `user/main.rs` |

## 限制

- 单 CPU；一次只运行一个用户程序，且与内核共用同一套页表（没有 fork，也没有按进程独立的
  页表/地址空间），文件系统里还不能存放可执行文件，用户程序在构建期嵌入内核
- 用户态执行期间关闭内核抢占（时钟中断照常走），这样返回路径不会被切走
- ramfs 全在内存里，重启即丢
- 面向屏幕的文案为 ASCII（VGA 文本模式是 CP437），串口日志为英文
