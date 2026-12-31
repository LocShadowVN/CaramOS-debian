#![forbid(unsafe_code)]

//! Kiểm thử hồi quy E2E cho các lỗi ẩn của `caramos-ui` (`indexd` đường dẫn tiếng Việt + XML entities
//! + quyền `0600`) và hợp đồng `init-bottom/caramos-freeze` (`PERSIST_HOMEWORK=1`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn indexd_vietnamese_path_and_numeric_entities_e2e() -> Result<(), String> {
    let bin = env!("CARGO_BIN_EXE_caramos-ui");
    let tmp = TempDir::new().map_err(|e| format!("tempdir: {e}"))?;
    let docs_root = tmp.path().join("Tài liệu học tập");
    fs::create_dir_all(&docs_root).map_err(|e| format!("mkdir docs: {e}"))?;
    fs::write(
        docs_root.join("ghi-chu.txt"),
        "Điều&#160;1 &#x2013; Tài liệu kiểm định",
    )
    .map_err(|e| format!("write note: {e}"))?;

    let xml_path = docs_root.join("bao-cao.xml");
    fs::write(
        &xml_path,
        "<w:t>Quyết&#160;định &#x2013; AT&T CaramOS</w:t>",
    )
    .map_err(|e| format!("write xml: {e}"))?;

    let idx_path = tmp.path().join("index.json");
    let run = Command::new(bin)
        .args([
            "indexd",
            "--once",
            "--skip-apt",
            "--root",
            &docs_root.to_string_lossy(),
            "--index-path",
            &idx_path.to_string_lossy(),
        ])
        .output()
        .map_err(|e| format!("spawn indexd: {e}"))?;
    if !run.status.success() {
        return Err(format!(
            "indexd failed: {}",
            String::from_utf8_lossy(&run.stderr)
        ));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&idx_path)
            .map_err(|e| format!("stat idx: {e}"))?
            .permissions()
            .mode()
            & 0o777;
        if mode != 0o600 {
            return Err(format!("expected 0600 on index.json, got {mode:o}"));
        }
    }

    let search = Command::new(bin)
        .args([
            "index-search",
            "--json",
            "--index-path",
            &idx_path.to_string_lossy(),
            "tai lieu hoc tap",
        ])
        .output()
        .map_err(|e| format!("spawn index-search: {e}"))?;
    if !search.status.success() {
        return Err(format!(
            "index-search failed: {}",
            String::from_utf8_lossy(&search.stderr)
        ));
    }
    let out_txt = String::from_utf8_lossy(&search.stdout);
    if !out_txt.contains("ghi-chu.txt") {
        return Err(format!(
            "Vietnamese path search missed ghi-chu.txt: {out_txt}"
        ));
    }

    Ok(())
}

#[test]
fn freeze_init_bottom_persists_homework_safely() -> Result<(), String> {
    let script_path = repo_root().join(
        "config/includes.edition/education/etc/initramfs-tools/scripts/init-bottom/caramos-freeze",
    );
    let sh_check = Command::new("sh")
        .args(["-n", &script_path.to_string_lossy()])
        .output()
        .map_err(|e| format!("spawn sh -n: {e}"))?;
    if !sh_check.status.success() {
        return Err(format!(
            "sh -n failed: {}",
            String::from_utf8_lossy(&sh_check.stderr)
        ));
    }

    let text = fs::read_to_string(&script_path).map_err(|e| format!("read script: {e}"))?;
    for needle in [
        "if [ \"$ACTIVE_BACKEND\" = \"disk-partition\" ]; then",
        "HW_ROOT=\"/run/caramos-freeze/upper_fs/caramos-homework\"",
        "elif [ \"$ACTIVE_BACKEND\" = \"disk-image\" ] && [ \"$LOWER_RO\" = \"0\" ]; then",
    ] {
        if !text.contains(needle) {
            return Err(format!("caramos-freeze script missing '{needle}'"));
        }
    }
    Ok(())
}
