use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let script = dir.join("link.ld");

    println!("cargo:rustc-link-arg=-T{}", script.display());
    println!("cargo:rustc-link-arg=-nostdlib");
    println!("cargo:rustc-link-arg=--no-dynamic-linker");
    println!("cargo:rerun-if-changed=link.ld");

    let user_elf = build_user_program(&dir);
    println!("cargo:rustc-env=USER_ELF={}", user_elf.display());
}

/// 用 rustc 把 user/main.rs 编译成静态 ELF64，供内核 include_bytes! 嵌入。
/// 用户程序不是 workspace 成员：它要在 0x400000 链接，与内核的链接参数互不干扰。
fn build_user_program(dir: &Path) -> PathBuf {
    let source = dir.join("user/main.rs");
    let script = dir.join("user/user.ld");
    let output = PathBuf::from(env::var("OUT_DIR").unwrap()).join("init");

    println!("cargo:rerun-if-changed={}", source.display());
    println!("cargo:rerun-if-changed={}", script.display());

    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let target = env::var("TARGET").unwrap_or_else(|_| "x86_64-unknown-none".to_string());

    let status = Command::new(rustc)
        .arg("--edition=2021")
        .arg("--crate-name=init")
        .arg("--crate-type=bin")
        .arg("--target")
        .arg(&target)
        .arg("-C")
        .arg("opt-level=2")
        .arg("-C")
        .arg("panic=abort")
        .arg("-C")
        .arg("strip=symbols")
        .arg("-C")
        .arg("relocation-model=static")
        .arg("-C")
        .arg("no-redzone=yes")
        .arg("-C")
        .arg(format!("link-arg=-T{}", script.display()))
        .arg("-C")
        .arg("link-arg=-nostdlib")
        .arg("-C")
        .arg("link-arg=-static")
        .arg("-C")
        .arg("link-arg=--no-dynamic-linker")
        .arg("-o")
        .arg(&output)
        .arg(&source)
        .status()
        .expect("failed to spawn rustc for the user program");
    if !status.success() {
        panic!("building the user program failed: {status}");
    }

    output
}
