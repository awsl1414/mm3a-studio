// 在 Windows Release 构建下禁止弹出额外控制台窗口，请勿移除。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    mm3a_studio_lib::run();
}
