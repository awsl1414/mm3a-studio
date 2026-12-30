// 本插件仅通过 Rust 侧 `IosTabBarHandle::run_mobile_plugin` 内部调用，不向前端直接暴露 plugin:* IPC，
// 因此保持 `COMMANDS` 为空以避免在源码目录生成未使用的 ACL 权限文件。
const COMMANDS: &[&str] = &[];

fn main() {
    println!("cargo:rerun-if-changed=ios/Package.swift");
    println!("cargo:rerun-if-changed=ios/Sources");
    tauri_plugin::Builder::new(COMMANDS).ios_path("ios").build();
}
