#!/usr/bin/env python3
"""通过 QEMU monitor 向虚拟机发送按键，验证 shell 命令，并抓取 VGA 截图。

用法:
    python3 tools/drive_qemu.py            # 从 ISO(GRUB/Multiboot2) 启动
    python3 tools/drive_qemu.py --zimage   # 从 zImage(自写引导扇区) 启动
    python3 tools/drive_qemu.py --kernel   # 从 zImage(qemu -kernel, bzImage 协议) 启动
"""
import os
import socket
import subprocess
import sys
import time

from PIL import Image

KERNEL = "--kernel" in sys.argv
ZIMAGE = "--zimage" in sys.argv
BUILD = "/workspace/linux-rs/build"
if KERNEL:
    BOOT_ARGS = ["-kernel", f"{BUILD}/zImage"]
elif ZIMAGE:
    BOOT_ARGS = ["-drive", f"file={BUILD}/zImage,format=raw,if=floppy"]
else:
    BOOT_ARGS = ["-cdrom", f"{BUILD}/linux-rs.iso"]
TAG = "kernel" if KERNEL else ("zimage" if ZIMAGE else "iso")
SERIAL = f"/tmp/linux-rs-{TAG}.log"
SHOT_RAW = f"/tmp/linux-rs-{TAG}.pbm"
SHOT_PNG = f"{BUILD}/screenshot-{TAG}.png"
MON = f"/tmp/linux-rs-{TAG}-monitor.sock"

for path in (SERIAL, MON, SHOT_RAW):
    if os.path.exists(path):
        os.remove(path)

qemu = subprocess.Popen([
    "qemu-system-x86_64", *BOOT_ARGS, "-display", "none",
    "-serial", f"file:{SERIAL}", "-monitor", f"unix:{MON},server,nowait",
    "-no-reboot", "-no-shutdown", "-m", "256M",
])


def connect():
    for _ in range(60):
        try:
            sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            sock.connect(MON)
            sock.settimeout(1.0)
            time.sleep(0.3)
            try:
                sock.recv(4096)
            except socket.timeout:
                pass
            return sock
        except OSError:
            time.sleep(0.2)
    raise RuntimeError("cannot connect to QEMU monitor")


sock = connect()

KEYMAP = {" ": "spc", "/": "slash", ".": "dot", "-": "minus", "\n": "ret",
          ">": "shift-dot", "_": "shift-minus"}


def key_name(ch):
    if ch in KEYMAP:
        return KEYMAP[ch]
    if ch.isupper():
        return "shift-" + ch.lower()
    return ch


def send(cmd):
    sock.sendall((cmd + "\n").encode())
    time.sleep(0.04)


def type_text(text):
    for ch in text:
        send(f"sendkey {key_name(ch)}")
        time.sleep(0.015)


time.sleep(12)  # 等启动完成
for line in ["ls /", "cat /proc/meminfo", "free", "ps", "uptime",
             "uname", "write /home/big.txt hello from a Rust kernel",
             "cat /home/big.txt", "help"]:
    type_text(line + "\n")
    time.sleep(1.2)

time.sleep(1.0)
send(f"screendump {SHOT_RAW}")
time.sleep(1.5)
send("quit")
time.sleep(0.5)
try:
    qemu.wait(timeout=5)
except subprocess.TimeoutExpired:
    qemu.kill()

if os.path.exists(SHOT_RAW):
    Image.open(SHOT_RAW).convert("L").resize((1440, 800), Image.NEAREST).save(SHOT_PNG)

print(f"=== serial log ({TAG}) ===")
with open(SERIAL, "r", errors="replace") as handle:
    print(handle.read())
print("screenshot:", SHOT_PNG, os.path.exists(SHOT_PNG))
