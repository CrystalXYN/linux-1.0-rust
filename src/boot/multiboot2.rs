//! Multiboot2 信息结构解析（内存图、基本内存信息）。

#[derive(Clone, Copy)]
pub struct MemoryRegion {
    pub base: u64,
    pub length: u64,
    pub kind: u32,
}

pub const MEMORY_AVAILABLE: u32 = 1;

const TAG_END: u32 = 0;
const TAG_BASIC_MEMINFO: u32 = 4;
const TAG_MMAP: u32 = 6;

pub struct Tag {
    pub typ: u32,
    pub data: usize,
    pub size: u32,
}

pub struct TagIter {
    cursor: usize,
    end: usize,
}

impl Iterator for TagIter {
    type Item = Tag;

    fn next(&mut self) -> Option<Tag> {
        if self.cursor + 8 > self.end {
            return None;
        }
        unsafe {
            let typ = read_u32(self.cursor);
            let size = read_u32(self.cursor + 4);
            if typ == TAG_END || size < 8 {
                return None;
            }
            let tag = Tag {
                typ,
                data: self.cursor + 8,
                size: size - 8,
            };
            self.cursor = (self.cursor + size as usize + 7) & !7;
            Some(tag)
        }
    }
}

unsafe fn read_u32(addr: usize) -> u32 {
    (addr as *const u32).read_unaligned()
}

unsafe fn read_u64(addr: usize) -> u64 {
    (addr as *const u64).read_unaligned()
}

pub fn tags(info: usize) -> TagIter {
    let total_size = unsafe { read_u32(info) } as usize;
    TagIter {
        cursor: info + 8,
        end: info + total_size,
    }
}

pub fn basic_memory(info: usize) -> Option<(u32, u32)> {
    for tag in tags(info) {
        if tag.typ == TAG_BASIC_MEMINFO {
            unsafe {
                return Some((read_u32(tag.data), read_u32(tag.data + 4)));
            }
        }
    }
    None
}

/// 遍历 Multiboot2 提供的物理内存图（不依赖堆分配）
pub fn for_each_memory_region(info: usize, mut f: impl FnMut(MemoryRegion)) {
    for tag in tags(info) {
        if tag.typ == TAG_MMAP {
            let entry_size = unsafe { read_u32(tag.data) } as usize;
            if entry_size == 0 {
                return;
            }
            let count = tag.size as usize / entry_size;
            let mut cursor = tag.data + 8;
            for _ in 0..count {
                unsafe {
                    let base = read_u64(cursor);
                    let length = read_u64(cursor + 8);
                    let kind = read_u32(cursor + 16);
                    if length > 0 {
                        f(MemoryRegion { base, length, kind });
                    }
                }
                cursor += entry_size;
            }
            return;
        }
    }
}
