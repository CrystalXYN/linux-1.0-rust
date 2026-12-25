//! VFS 与 ramfs（对应 Linux 1.0 的 fs/ 与 fs/minix）。
//!
//! 这里实现一个内存文件系统：目录树 + 普通文件 + 设备节点 + /proc 动态文件。

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::ptr::addr_of_mut;

pub enum Device {
    Tty,
    Null,
}

pub enum Proc {
    MemInfo,
    Uptime,
    Version,
}

pub enum NodeKind {
    File(Vec<u8>),
    Dir(Vec<(String, usize)>),
    Device(Device),
    Proc(Proc),
}

pub struct Inode {
    pub name: String,
    pub kind: NodeKind,
}

pub struct Fs {
    pub inodes: Vec<Inode>,
}

static mut FS: Option<Fs> = None;

fn path_components(path: &str) -> Vec<&str> {
    path.split('/').filter(|part| !part.is_empty() && *part != ".").collect()
}

impl Fs {
    fn new() -> Self {
        Fs {
            inodes: alloc::vec![Inode {
                name: "/".to_string(),
                kind: NodeKind::Dir(Vec::new()),
            }],
        }
    }

    fn add_child(&mut self, parent: usize, name: &str, kind: NodeKind) -> usize {
        let index = self.inodes.len();
        self.inodes.push(Inode {
            name: name.to_string(),
            kind,
        });
        if let NodeKind::Dir(children) = &mut self.inodes[parent].kind {
            children.push((name.to_string(), index));
        }
        index
    }

    fn lookup_child(&self, dir: usize, name: &str) -> Option<usize> {
        match &self.inodes[dir].kind {
            NodeKind::Dir(children) => children
                .iter()
                .find(|(child_name, _)| child_name == name)
                .map(|(_, index)| *index),
            _ => None,
        }
    }

    fn resolve(&self, path: &str) -> Option<usize> {
        let mut current = 0usize;
        for component in path_components(path) {
            if component == ".." {
                // 简化处理：回到根
                current = 0;
                continue;
            }
            current = self.lookup_child(current, component)?;
        }
        Some(current)
    }
}

pub fn init() {
    let mut fs = Fs::new();

    let dev = fs.add_child(0, "dev", NodeKind::Dir(Vec::new()));
    fs.add_child(dev, "tty", NodeKind::Device(Device::Tty));
    fs.add_child(dev, "null", NodeKind::Device(Device::Null));

    let proc_dir = fs.add_child(0, "proc", NodeKind::Dir(Vec::new()));
    fs.add_child(proc_dir, "meminfo", NodeKind::Proc(Proc::MemInfo));
    fs.add_child(proc_dir, "uptime", NodeKind::Proc(Proc::Uptime));
    fs.add_child(proc_dir, "version", NodeKind::Proc(Proc::Version));

    let etc = fs.add_child(0, "etc", NodeKind::Dir(Vec::new()));
    fs.add_child(
        etc,
        "motd",
        NodeKind::File(b"Welcome to linux-rs 1.0 - a Rust re-implementation of Linux 1.0\n".to_vec()),
    );
    fs.add_child(
        etc,
        "issue",
        NodeKind::File(b"linux-rs 1.0 (i686->x86_64) tty0\n".to_vec()),
    );

    let home = fs.add_child(0, "home", NodeKind::Dir(Vec::new()));
    fs.add_child(
        home,
        "readme.txt",
        NodeKind::File(b"Try: ls, cat /proc/meminfo, ps, free, uname\n".to_vec()),
    );

    unsafe {
        (*addr_of_mut!(FS)) = Some(fs);
    }
}

fn with_fs<R>(f: impl FnOnce(&mut Fs) -> R) -> Option<R> {
    unsafe { (*addr_of_mut!(FS)).as_mut().map(f) }
}

fn proc_content(which: &Proc) -> Vec<u8> {
    let text = match which {
        Proc::MemInfo => {
            let (allocated, available) = crate::mm::frame::stats();
            alloc::format!(
                "MemTotal:      {} kB\nMemAvailable:  {} kB\nMemAllocated:  {} kB\nHeapUsed:      {} kB\nHeapTotal:     {} kB\n",
                available / 1024,
                (available - allocated) / 1024,
                allocated / 1024,
                crate::mm::heap::used() / 1024,
                crate::mm::heap::capacity() / 1024
            )
        }
        Proc::Uptime => {
            let ms = crate::kernel::timer::uptime_ms();
            alloc::format!("{}.{:02} {:.2}\n", ms / 1000, (ms % 1000) / 10, 0.0)
        }
        Proc::Version => alloc::string::String::from(
            "linux-rs version 1.0.0\nRust rewrite of the Linux 1.0 architecture\n",
        ),
    };
    text.into_bytes()
}

pub fn list(path: &str) -> Option<Vec<String>> {
    with_fs(|fs| {
        let index = fs.resolve(path)?;
        match &fs.inodes[index].kind {
            NodeKind::Dir(children) => Some(children.iter().map(|(name, _)| name.clone()).collect()),
            _ => None,
        }
    })?
}

pub fn read(path: &str) -> Option<Vec<u8>> {
    with_fs(|fs| {
        let index = fs.resolve(path)?;
        match &fs.inodes[index].kind {
            NodeKind::File(data) => Some(data.clone()),
            NodeKind::Proc(which) => Some(proc_content(which)),
            NodeKind::Device(Device::Tty) => Some(Vec::new()),
            NodeKind::Device(Device::Null) => Some(Vec::new()),
            NodeKind::Dir(_) => None,
        }
    })?
}

pub fn write(path: &str, data: &[u8]) -> bool {
    if !exists(path) && !create(path) {
        return false;
    }
    with_fs(|fs| {
        let index = match fs.resolve(path) {
            Some(index) => index,
            None => return false,
        };
        match &mut fs.inodes[index].kind {
            NodeKind::File(buffer) => {
                buffer.clear();
                buffer.extend_from_slice(data);
                true
            }
            NodeKind::Device(Device::Tty) => {
                let text = core::str::from_utf8(data).unwrap_or("");
                crate::kprint!("{}", text);
                true
            }
            NodeKind::Device(Device::Null) => true,
            _ => false,
        }
    })
    .unwrap_or(false)
}

pub fn append(path: &str, data: &[u8]) -> bool {
    with_fs(|fs| {
        let index = match fs.resolve(path) {
            Some(index) => index,
            None => return false,
        };
        match &mut fs.inodes[index].kind {
            NodeKind::File(buffer) => {
                buffer.extend_from_slice(data);
                true
            }
            _ => false,
        }
    })
    .unwrap_or(false)
}

pub fn create(path: &str) -> bool {
    with_fs(|fs| {
        let components = path_components(path);
        if components.is_empty() {
            return false;
        }
        let (name, parents) = components.split_last().unwrap();
        let mut current = 0usize;
        for component in parents {
            current = match fs.lookup_child(current, component) {
                Some(index) => index,
                None => return false,
            };
        }
        if fs.lookup_child(current, name).is_some() {
            return false;
        }
        fs.add_child(current, name, NodeKind::File(Vec::new()));
        true
    })
    .unwrap_or(false)
}

pub fn mkdir(path: &str) -> bool {
    with_fs(|fs| {
        let components = path_components(path);
        if components.is_empty() {
            return false;
        }
        let (name, parents) = components.split_last().unwrap();
        let mut current = 0usize;
        for component in parents {
            current = match fs.lookup_child(current, component) {
                Some(index) => index,
                None => return false,
            };
        }
        if fs.lookup_child(current, name).is_some() {
            return false;
        }
        fs.add_child(current, name, NodeKind::Dir(Vec::new()));
        true
    })
    .unwrap_or(false)
}

pub fn remove(path: &str) -> bool {
    with_fs(|fs| {
        let components = path_components(path);
        if components.is_empty() {
            return false;
        }
        let (name, parents) = components.split_last().unwrap();
        let mut current = 0usize;
        for component in parents {
            current = match fs.lookup_child(current, component) {
                Some(index) => index,
                None => return false,
            };
        }
        if let NodeKind::Dir(children) = &mut fs.inodes[current].kind {
            if let Some(position) = children.iter().position(|(child, _)| child == name) {
                children.remove(position);
                return true;
            }
        }
        false
    })
    .unwrap_or(false)
}

pub fn is_dir(path: &str) -> bool {
    with_fs(|fs| {
        fs.resolve(path)
            .map(|index| matches!(fs.inodes[index].kind, NodeKind::Dir(_)))
    })
    .flatten()
    .unwrap_or(false)
}

pub fn exists(path: &str) -> bool {
    with_fs(|fs| fs.resolve(path).is_some()).unwrap_or(false)
}
