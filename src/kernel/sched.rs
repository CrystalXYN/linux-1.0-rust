//! 进程/任务与轮转调度（对应 Linux 1.0 的 kernel/sched.c）。
//!
//! 所有任务都是内核线程，各自拥有独立栈；时钟中断里做抢占式轮转，
//! 切换由 `context_switch` 完成（保存/恢复被调用者保存寄存器）。

use core::arch::global_asm;
use core::ptr::addr_of_mut;

use crate::arch::idt::InterruptFrame;

const MAX_TASKS: usize = 8;
const STACK_SIZE: usize = 16 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Ready,
    Running,
    Exited,
}

pub struct Task {
    pub id: u64,
    pub name: &'static str,
    pub rsp: u64,
    pub stack: *mut u8,
    pub state: TaskState,
    pub ticks: u64,
}

static mut TASKS: [Option<Task>; MAX_TASKS] = [const { None }; MAX_TASKS];
static mut CURRENT: usize = 0;
static mut NEXT_ID: u64 = 0;
static mut PREEMPT_ENABLED: bool = false;
static mut TOTAL_TICKS: u64 = 0;

extern "C" {
    fn context_switch(old_rsp: *mut u64, new_rsp: u64);
}

global_asm!(
    r#"
.section .text
.global context_switch
context_switch:
    pushq %rbp
    pushq %rbx
    pushq %r12
    pushq %r13
    pushq %r14
    pushq %r15
    movq %rsp, (%rdi)
    movq %rsi, %rsp
    popq %r15
    popq %r14
    popq %r13
    popq %r12
    popq %rbx
    popq %rbp
    ret
"#,
    options(att_syntax)
);

/// 初始化：把当前执行流注册为 0 号任务（swapper）。
pub fn init() {
    unsafe {
        let tasks = addr_of_mut!(TASKS);
        (*tasks)[0] = Some(Task {
            id: 0,
            name: "swapper",
            rsp: 0,
            stack: core::ptr::null_mut(),
            state: TaskState::Running,
            ticks: 0,
        });
        NEXT_ID = 1;
        CURRENT = 0;
    }
}

pub fn enable_preempt() {
    unsafe { PREEMPT_ENABLED = true }
}

pub fn disable_preempt() {
    unsafe { PREEMPT_ENABLED = false }
}

pub fn current_id() -> u64 {
    unsafe { (*addr_of_mut!(TASKS))[CURRENT].as_ref().map(|t| t.id).unwrap_or(0) }
}

pub fn current_name() -> &'static str {
    unsafe { (*addr_of_mut!(TASKS))[CURRENT].as_ref().map(|t| t.name).unwrap_or("?") }
}

/// 创建一个内核线程，返回任务 id。
pub fn spawn(name: &'static str, entry: extern "C" fn()) -> Option<u64> {
    unsafe {
        let tasks = addr_of_mut!(TASKS);
        let slot = (*tasks).iter().position(|t| t.is_none())?;

        let layout = core::alloc::Layout::from_size_align(STACK_SIZE, 16).ok()?;
        let stack = alloc::alloc::alloc(layout);
        if stack.is_null() {
            return None;
        }

        let top = stack as u64 + STACK_SIZE as u64;
        // 新栈布局（低地址 -> 高地址）：
        //   r15 r14 r13 r12 rbx rbp | entry | 对齐填充
        let frame_start = top - 64;
        let mut cursor = frame_start;
        for _ in 0..6 {
            (cursor as *mut u64).write(0);
            cursor += 8;
        }
        // entry 必须落在 16 字节对齐处，ret 之后 rsp % 16 == 8，符合 SysV
        (cursor as *mut u64).write(entry as usize as u64);

        let id = NEXT_ID;
        NEXT_ID += 1;
        (*tasks)[slot] = Some(Task {
            id,
            name,
            rsp: frame_start,
            stack,
            state: TaskState::Ready,
            ticks: 0,
        });
        Some(id)
    }
}

fn pick_next(current: usize) -> Option<usize> {
    unsafe {
        let tasks = addr_of_mut!(TASKS);
        for offset in 1..=MAX_TASKS {
            let index = (current + offset) % MAX_TASKS;
            if let Some(task) = (*tasks)[index].as_ref() {
                if task.state == TaskState::Ready || task.state == TaskState::Running {
                    return Some(index);
                }
            }
        }
    }
    None
}

fn switch_to(next: usize) {
    unsafe {
        let tasks = addr_of_mut!(TASKS);
        let current = CURRENT;
        if current == next {
            return;
        }

        let old_rsp_ptr = match (*tasks)[current].as_mut() {
            Some(task) => &mut task.rsp as *mut u64,
            None => return,
        };
        let new_rsp = match (*tasks)[next].as_ref() {
            Some(task) => task.rsp,
            None => return,
        };
        if new_rsp == 0 {
            return;
        }

        if let Some(task) = (*tasks)[current].as_mut() {
            if task.state == TaskState::Running {
                task.state = TaskState::Ready;
            }
        }
        if let Some(task) = (*tasks)[next].as_mut() {
            task.state = TaskState::Running;
        }
        CURRENT = next;

        context_switch(old_rsp_ptr, new_rsp);
    }
}

/// 时钟中断里的抢占点
pub fn preempt(_frame: &mut InterruptFrame) {
    unsafe {
        TOTAL_TICKS += 1;
        if !PREEMPT_ENABLED {
            return;
        }
        if let Some(task) = (*addr_of_mut!(TASKS))[CURRENT].as_mut() {
            task.ticks += 1;
        }
        if let Some(next) = pick_next(CURRENT) {
            switch_to(next);
        }
    }
}

/// 主动让出 CPU
pub fn yield_now() {
    unsafe {
        if !PREEMPT_ENABLED {
            return;
        }
        if let Some(next) = pick_next(CURRENT) {
            switch_to(next);
        }
    }
}

/// 当前任务退出
pub fn exit_current() -> ! {
    unsafe {
        (*addr_of_mut!(TASKS))[CURRENT].as_mut().map(|t| t.state = TaskState::Exited);
    }
    loop {
        crate::arch::cpu::hlt();
        unsafe {
            if let Some(next) = pick_next(CURRENT) {
                switch_to(next);
            }
        }
    }
}

/// 供 `ps` 打印：返回 (任务快照数量)
pub fn snapshot() -> alloc::vec::Vec<(u64, &'static str, &'static str, u64)> {
    use alloc::vec::Vec;
    let mut out = Vec::new();
    unsafe {
        let tasks = addr_of_mut!(TASKS);
        for (index, slot) in (*tasks).iter().enumerate() {
            if let Some(task) = slot {
                let state = match task.state {
                    TaskState::Ready => "ready",
                    TaskState::Running => {
                        if index == CURRENT {
                            "running"
                        } else {
                            "ready"
                        }
                    }
                    TaskState::Exited => "exited",
                };
                out.push((task.id, task.name, state, task.ticks));
            }
        }
    }
    out
}

pub fn total_ticks() -> u64 {
    unsafe { TOTAL_TICKS }
}
