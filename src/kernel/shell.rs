//! 内核 shell：作为普通内核线程运行，从 PS/2 键盘或串口读取命令行。
//!
//! 支持的命令见 `help`。对标 Linux 1.0 时代的简陋交互。
//! 注意：VGA 文本模式只支持 CP437 字符集，因此所有面向屏幕的文案保持 ASCII。

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::drivers::vga;
use crate::{console, fs, kprint, kprintln};

const PROMPT: &str = "linux-rs:/$ ";

pub extern "C" fn shell_task() {
    crate::arch::cpu::enable_interrupts();
    kprintln!("[shell] Interactive shell started. Type 'help' for commands.");
    kprint!("{}", PROMPT);

    loop {
        let line = read_line();
        let line = line.trim().to_string();
        if !line.is_empty() {
            execute(&line);
        }
        kprint!("{}", PROMPT);
    }
}

fn read_line() -> String {
    let mut line: Vec<u8> = Vec::new();
    loop {
        match console::try_read_char() {
            Some(b'\n') => {
                kprintln!();
                return String::from_utf8_lossy(&line).to_string();
            }
            Some(0x08) => {
                if line.pop().is_some() {
                    kprint!("\u{8} \u{8}");
                }
            }
            Some(byte @ 0x20..=0x7E) => {
                line.push(byte);
                kprint!("{}", byte as char);
            }
            Some(_) => {}
            None => crate::arch::cpu::hlt(),
        }
    }
}

fn execute(line: &str) {
    let mut parts = line.split_whitespace();
    let command = match parts.next() {
        Some(command) => command,
        None => return,
    };
    let args: Vec<&str> = parts.collect();

    match command {
        "help" => {
            kprintln!("Commands:");
            kprintln!("  help                show this help");
            kprintln!("  ls [dir]            list directory");
            kprintln!("  cat <file>          print file contents");
            kprintln!("  echo <text>         print text");
            kprintln!("  write <file> <text> overwrite file");
            kprintln!("  append <file> <text> append to file");
            kprintln!("  touch <file>        create empty file");
            kprintln!("  mkdir <dir>         create directory");
            kprintln!("  rm <file>           remove file");
            kprintln!("  ps                  list tasks");
            kprintln!("  run                 run the built-in user-mode ELF program");
            kprintln!("  syscalls            list system calls");
            kprintln!("  free                memory usage");
            kprintln!("  uptime              time since boot");
            kprintln!("  uname               system information");
            kprintln!("  clear               clear screen");
            kprintln!("  halt                stop the machine");
        }
        "ls" => {
            let path = args.first().copied().unwrap_or("/");
            match fs::list(path) {
                Some(mut names) => {
                    names.sort();
                    if names.is_empty() {
                        kprintln!("(empty)");
                    } else {
                        kprintln!("{}", names.join("  "));
                    }
                }
                None => kprintln!("ls: {}: not a directory", path),
            }
        }
        "cat" => match args.first() {
            Some(path) => match fs::read(path) {
                Some(data) => {
                    let text = String::from_utf8_lossy(&data);
                    kprint!("{}", text);
                    if !text.ends_with('\n') {
                        kprintln!();
                    }
                }
                None => kprintln!("cat: {}: cannot read", path),
            },
            None => kprintln!("usage: cat <file>"),
        },
        "echo" => {
            kprintln!("{}", args.join(" "));
        }
        "write" | "append" => {
            if args.len() < 2 {
                kprintln!("usage: {} <file> <text>", command);
                return;
            }
            let path = args[0];
            let text = args[1..].join(" ");
            let payload = format!("{}\n", text);
            let ok = if command == "write" {
                fs::write(path, payload.as_bytes())
            } else {
                fs::append(path, payload.as_bytes())
            };
            if !ok {
                kprintln!("{}: {}: write failed", command, path);
            }
        }
        "touch" => {
            let path = args.first().copied().unwrap_or("");
            if path.is_empty() || !fs::create(path) {
                kprintln!("touch: cannot create {}", path);
            }
        }
        "mkdir" => {
            let path = args.first().copied().unwrap_or("");
            if path.is_empty() || !fs::mkdir(path) {
                kprintln!("mkdir: cannot create {}", path);
            }
        }
        "rm" => {
            let path = args.first().copied().unwrap_or("");
            if path.is_empty() || !fs::remove(path) {
                kprintln!("rm: cannot remove {}", path);
            }
        }
        "ps" => {
            kprintln!("  PID  STATE    TICKS  COMMAND");
            for (id, name, state, ticks) in crate::kernel::sched::snapshot() {
                kprintln!("  {:<4} {:<8} {:<6} {}", id, state, ticks, name);
            }
            kprintln!(
                "current: {} (#{})",
                crate::kernel::sched::current_name(),
                crate::kernel::sched::current_id()
            );
        }
        "run" => {
            let status = crate::kernel::exec::exec(crate::kernel::exec::INIT_IMAGE);
            kprintln!("[exec] process exited with status {}", status);
        }
        "syscalls" => {
            kprintln!("int 0x80 ABI: rax=nr, rdi/rsi/rdx=args, rax=result");
            kprintln!("  {}", crate::kernel::syscall::names());
        }
        "free" => {
            let (allocated, available) = crate::mm::frame::stats();
            kprintln!("              TOTAL       USED       FREE");
            kprintln!(
                "Phys memory: {:>9} KB {:>9} KB {:>9} KB",
                available / 1024,
                allocated / 1024,
                (available - allocated) / 1024
            );
            kprintln!(
                "Kernel heap: {:>9} KB {:>9} KB {:>9} KB",
                crate::mm::heap::capacity() / 1024,
                crate::mm::heap::used() / 1024,
                (crate::mm::heap::capacity() - crate::mm::heap::used()) / 1024
            );
        }
        "uptime" => {
            let ms = crate::kernel::timer::uptime_ms();
            kprintln!(
                "up {} seconds ({} ticks at {} Hz)",
                ms / 1000,
                crate::kernel::timer::ticks(),
                crate::kernel::timer::HZ
            );
        }
        "uname" => {
            kprintln!("{}", version_line());
            kprintln!("Linux linux-rs 1.0.0 #1 x86_64 GNU/Rust");
            kprintln!("Rust rewrite of the Linux 1.0 (1994) architecture");
        }
        "clear" => vga::clear(),
        "halt" => {
            kprintln!("System halted. You can close QEMU now.");
            crate::halt_loop();
        }
        _ => kprintln!("{}: command not found (try 'help')", command),
    }
}

/// 供启动信息使用
pub fn version_line() -> &'static str {
    "linux-rs 1.0.0 (Rust re-implementation of Linux 1.0)"
}
