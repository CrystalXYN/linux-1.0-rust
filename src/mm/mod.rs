//! 内存管理（对应 Linux 1.0 的 mm/）

pub mod frame;
pub mod heap;
pub mod paging;

/// 用户进程地址空间布局（单地址空间，一次只运行一个用户程序）：
///   0x400000..0x600000  代码与数据（ELF 映像）
///   0x600000..0x800000  用户栈（栈顶 0x800000，向下增长）
pub const USER_BASE: u64 = 0x40_0000;
pub const USER_IMAGE_END: u64 = 0x60_0000;
pub const USER_STACK_TOP: u64 = 0x80_0000;
