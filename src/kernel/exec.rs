//! ELF64 加载器（对应 Linux 1.0 的 fs/exec.c / binfmt_elf.c）。
//!
//! 用户程序在构建期被编译成静态 ELF64 并嵌入内核镜像，运行时把各 PT_LOAD 段
//! 原样拷到 0x400000 起的用户区，然后切入 ring3 执行，直到它 exit 或出错。

use crate::kernel::syscall;
use crate::mm::{USER_BASE, USER_IMAGE_END, USER_STACK_TOP};
use crate::kprintln;

/// build.rs 编译出的用户态程序
pub const INIT_IMAGE: &[u8] = include_bytes!(env!("USER_ELF"));

const PT_LOAD: u32 = 1;
const ELF_HEADER_SIZE: usize = 64;
const PROGRAM_HEADER_SIZE: u64 = 56;

fn u16_at(image: &[u8], offset: u64) -> Option<u16> {
    let offset = usize::try_from(offset).ok()?;
    let bytes = image.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn u32_at(image: &[u8], offset: u64) -> Option<u32> {
    let offset = usize::try_from(offset).ok()?;
    let bytes = image.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn u64_at(image: &[u8], offset: u64) -> Option<u64> {
    let offset = usize::try_from(offset).ok()?;
    let bytes = image.get(offset..offset.checked_add(8)?)?;
    let mut value = [0u8; 8];
    value.copy_from_slice(bytes);
    Some(u64::from_le_bytes(value))
}

/// 解析 ELF64 并把各段装入用户区，返回入口地址
fn load(image: &[u8]) -> Option<u64> {
    if image.len() < ELF_HEADER_SIZE || &image[0..4] != b"\x7fELF" || image[4] != 2 {
        return None;
    }

    let entry = u64_at(image, 24)?;
    let phoff = u64_at(image, 32)?;
    let phentsize = u16_at(image, 54)? as u64;
    let phnum = u16_at(image, 56)? as u64;
    if phentsize < PROGRAM_HEADER_SIZE {
        return None;
    }

    // 清空整个用户区（映像 + 栈），多次 run 之间不留残影
    unsafe {
        core::ptr::write_bytes(
            USER_BASE as *mut u8,
            0,
            (USER_STACK_TOP - USER_BASE) as usize,
        );
    }

    for index in 0..phnum {
        let header = phoff + index * phentsize;
        if u32_at(image, header)? != PT_LOAD {
            continue;
        }
        let offset = u64_at(image, header + 8)?;
        let vaddr = u64_at(image, header + 16)?;
        let filesz = u64_at(image, header + 32)?;
        let memsz = u64_at(image, header + 40)?;
        if memsz < filesz || vaddr < USER_BASE || vaddr.checked_add(memsz)? > USER_IMAGE_END {
            return None;
        }

        let start = usize::try_from(offset).ok()?;
        let source = image.get(start..start.checked_add(filesz as usize)?)?;
        unsafe {
            core::ptr::copy_nonoverlapping(source.as_ptr(), vaddr as *mut u8, filesz as usize);
            // BSS 段：文件里没有，加载时清零
            core::ptr::write_bytes(
                (vaddr + filesz) as *mut u8,
                0,
                (memsz - filesz) as usize,
            );
        }
    }

    if entry < USER_BASE || entry >= USER_IMAGE_END {
        return None;
    }
    Some(entry)
}

/// 执行一段内嵌的 ELF 映像，返回用户进程的退出码
pub fn exec(image: &[u8]) -> i64 {
    let entry = match load(image) {
        Some(entry) => entry,
        None => {
            kprintln!("[exec] not a valid ELF64 image for the user area");
            return -1;
        }
    };

    if !crate::mm::paging::allow_user_range(USER_BASE, USER_STACK_TOP) {
        kprintln!("[exec] cannot mark user pages accessible from ring3");
        return -1;
    }

    kprintln!(
        "[exec] ELF image {} bytes, entry {:#x}, user stack top {:#x}",
        image.len(),
        entry,
        USER_STACK_TOP
    );

    // ring3 执行期间不允许抢占：否则时钟中断会在用户栈上切走 shell 任务，
    // 返回路径（enter_user 保存的现场）就乱了。
    crate::kernel::sched::disable_preempt();
    let status = syscall::enter(entry);
    crate::kernel::sched::enable_preempt();
    status
}
