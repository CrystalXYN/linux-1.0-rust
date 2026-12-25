# linux-rs —— Rust 重写的 Linux 1.0 内核架构核心
#
# 目标:
#   make            构建内核 ELF (cargo build --release)
#   make iso        生成 GRUB + Multiboot2 可引导 ISO
#   make zimage     生成 1994 年风格的 zImage 软盘镜像（自写引导扇区 + 自解压）
#   make run        在 QEMU 中启动 ISO
#   make run-zimage 在 QEMU 中以软盘方式启动 zImage
#   make run-kernel 在 QEMU 中以 -kernel 方式启动 zImage（bzImage 协议）
#   make run-nographic 无头启动，直接在终端里用 shell（串口控制台）
#   make clean      清理产物

NAME      := linux-rs
TARGET    := x86_64-unknown-none
KERNEL    := target/$(TARGET)/release/$(NAME)
ISO       := build/$(NAME).iso
ISO_DIR   := build/iso
ZIMAGE    := build/zImage
OBJCOPY   := $(shell command -v llvm-objcopy 2>/dev/null || command -v objcopy)

.PHONY: all build iso zimage run run-zimage run-kernel run-nographic clean

all: build

build:
	cargo build --release --workspace
	@ls -lh $(KERNEL) target/$(TARGET)/release/stage2

iso: build
	@mkdir -p $(ISO_DIR)/boot/grub
	@cp $(KERNEL) $(ISO_DIR)/boot/kernel.elf
	@printf 'set timeout=0\nset default=0\n\nmenuentry "linux-rs 1.0" {\n    multiboot2 /boot/kernel.elf\n    boot\n}\n' > $(ISO_DIR)/boot/grub/grub.cfg
	grub-mkrescue -o $(ISO) $(ISO_DIR) 2>/dev/null
	@ls -lh $(ISO)

zimage: build
	@mkdir -p build
	nasm -f bin -o build/bootsect.bin stage2/bootsect.nasm
	nasm -f bin -o build/stage2.asm.bin stage2/boot16.nasm
	$(OBJCOPY) -O binary target/$(TARGET)/release/stage2 build/stage2.rust.bin
	$(OBJCOPY) -O binary $(KERNEL) build/kernel.flat
	python3 tools/mkzimage.py
	@ls -lh $(ZIMAGE)

run: iso
	timeout 30 qemu-system-x86_64 -cdrom $(ISO) -display none -serial stdio \
		-monitor none -no-reboot -no-shutdown -m 256M || true

run-zimage: zimage
	timeout 30 qemu-system-x86_64 -fda $(ZIMAGE) -display none -serial stdio \
		-monitor none -no-reboot -no-shutdown -m 256M || true

run-kernel: zimage
	timeout 30 qemu-system-x86_64 -kernel $(ZIMAGE) -display none -serial stdio \
		-monitor none -no-reboot -no-shutdown -m 256M || true

run-nographic: zimage
	qemu-system-x86_64 -kernel $(ZIMAGE) -nographic -monitor none -m 256M

clean:
	cargo clean
	rm -rf build
