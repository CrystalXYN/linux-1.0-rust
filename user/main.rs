//! 用户态示例程序：运行在 ring3，只能通过 `int 0x80` 请求内核服务。
//!
//! 系统调用约定：RAX = 调用号，RDI/RSI/RDX = 参数，返回值在 RAX。
//!   0 exit(status)          1 write(fd, buf, len)
//!   2 getpid()              3 yield()

#![no_std]
#![no_main]

use core::arch::asm;

const SYS_EXIT: u64 = 0;
const SYS_WRITE: u64 = 1;
const SYS_GETPID: u64 = 2;

fn syscall(number: u64, a: u64, b: u64, c: u64) -> u64 {
    let result: u64;
    unsafe {
        asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            in("rdx") c,
            lateout("rcx") _,
            lateout("r11") _,
        );
    }
    result
}

fn write_str(text: &str) {
    syscall(SYS_WRITE, 1, text.as_ptr() as u64, text.len() as u64);
}

fn write_u64(mut value: u64) {
    let mut buffer = [0u8; 20];
    let mut index = buffer.len();
    loop {
        index -= 1;
        buffer[index] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    syscall(
        SYS_WRITE,
        1,
        buffer[index..].as_ptr() as u64,
        (buffer.len() - index) as u64,
    );
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    write_str("hello from ring 3 (CPL=3, own address space below 8 MiB)\n");

    write_str("[init] getpid() = ");
    write_u64(syscall(SYS_GETPID, 0, 0, 0));
    write_str("\n");

    let mut sum = 0u64;
    let mut i = 1u64;
    while i <= 100 {
        sum += i;
        i += 1;
    }
    write_str("[init] sum(1..100) computed in user space = ");
    write_u64(sum);
    write_str("\n");

    write_str("[init] calling exit(0)\n");
    syscall(SYS_EXIT, 0, 0, 0);

    loop {}
}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    write_str("[init] panic in user mode, exit(1)\n");
    syscall(SYS_EXIT, 1, 0, 0);
    loop {}
}
