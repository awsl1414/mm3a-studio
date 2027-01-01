//! 轻量 Tauri IPC DTO JSON Schema 导出器（仅在 `--features dto-schema` 下编译）。
//!
//! 供 `scripts/generate_studio_types.mjs` 调用，将全部共享给前端的 Rust DTO 导出为
//! 确定性、按 key 稳定排序的 JSON Schema，作为 `apps/studio/src/lib/types.generated.ts` 唯一真相源。

use std::io::{self, Write as _};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let json = mm3a_studio_lib::export_studio_dto_schema_json()?;
    let mut stdout = io::stdout().lock();
    stdout.write_all(json.as_bytes())?;
    stdout.write_all(b"\n")?;
    stdout.flush()?;
    Ok(())
}
