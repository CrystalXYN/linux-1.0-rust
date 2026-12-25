//! zImage 引导信息：由 stage2（16 位实模式内存探测 + 解压器）填在物理地址 0x8000。
//!
//! 布局与 Linux 1.0 的 setup 传递的 `drive_info`/内存表思路一致：
//! 引导器把 E820 内存图直接放在固定地址，内核按 magic 校验后接管。

pub const MAGIC: u32 = 0x4253_524C; // "LRSB"
pub const MAX_ENTRIES: usize = 32;
pub const ADDRESS: u64 = 0x8000;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MemEntry {
    pub base: u64,
    pub length: u64,
    pub kind: u32,
    pub _pad: u32,
}

#[repr(C)]
pub struct BootInfo {
    pub magic: u32,
    pub count: u32,
    pub entries: [MemEntry; MAX_ENTRIES],
}

impl BootInfo {
    pub fn entries(&self) -> impl Iterator<Item = &MemEntry> {
        self.entries[..(self.count as usize).min(MAX_ENTRIES)].iter()
    }
}

/// 从物理地址读取并校验引导信息
pub unsafe fn load(ptr: u64) -> Option<&'static BootInfo> {
    let info = &*(ptr as *const BootInfo);
    if info.magic == MAGIC {
        Some(info)
    } else {
        None
    }
}
