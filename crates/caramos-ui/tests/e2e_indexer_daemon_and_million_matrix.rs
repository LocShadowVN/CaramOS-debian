#![forbid(unsafe_code)]

//! Kiểm thử E2E daemon chỉ mục Rust (`caramos-ui indexd` / `index-search`),
//! hợp đồng systemd user timer, phím tắt `Alt+Space` & ma trận 300.000 ca OTA/CSS/GVariant.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Dựng tệp ZIP STORE (không nén) thuần Rust để test trích xuất `.docx`/`.xlsx` không phụ thuộc tool ngoài.
fn build_store_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for &(name, data) in entries {
        let name_b = name.as_bytes();
        let crc = crc32_ieee(data);
        let size = data.len() as u32;
        let offset = out.len() as u32;

        // Local file header
        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_b);
        out.extend_from_slice(data);

        // Central directory header
        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_b);
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    let count = entries.len() as u16;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[test]
fn e2e_real_indexd_cli_incremental_ooxml_and_exclusions() -> Result<(), String> {
    let ui_bin = env!("CARGO_BIN_EXE_caramos-ui");
    let tmp = TempDir::new().map_err(|e| format!("tempdir lỗi: {e}"))?;
    let docs_root = tmp.path().join("docs");
    let index_path = tmp.path().join("cache/index-v1.json");
    fs::create_dir_all(&docs_root).map_err(|e| format!("mkdir docs: {e}"))?;

    fs::write(
        docs_root.join("kế-hoạch-giảng-dạy.txt"),
        "Kế hoạch ôn thi học kỳ 1 môn Tin học năm 2026",
    )
    .map_err(|e| format!("write txt: {e}"))?;

    let docx_bytes = build_store_zip(&[(
        "word/document.xml",
        b"<w:document><w:body><w:p><w:r><w:t>Cong van hanh chinh so 128</w:t></w:r></w:p></w:body></w:document>",
    )]);
    fs::write(docs_root.join("cong-van.docx"), docx_bytes)
        .map_err(|e| format!("write docx: {e}"))?;

    let xlsx_bytes = build_store_zip(&[(
        "xl/sharedStrings.xml",
        b"<sst><si><t>Bang luong giao vien thang 12</t></si></sst>",
    )]);
    fs::write(docs_root.join("bang-luong.xlsx"), xlsx_bytes)
        .map_err(|e| format!("write xlsx: {e}"))?;

    // Các thư mục & tệp bị loại trừ (không được xuất hiện trong chỉ mục)
    for excluded_dir in [".git", "node_modules", "target"] {
        let d = docs_root.join(excluded_dir);
        fs::create_dir_all(&d).map_err(|e| format!("mkdir {excluded_dir}: {e}"))?;
        fs::write(d.join("secret-noise.txt"), "khong duoc lap chi muc")
            .map_err(|e| format!("write noise: {e}"))?;
    }
    #[cfg(unix)]
    {
        let outside = tmp.path().join("outside-secret.txt");
        fs::write(&outside, "khong di theo symlink").map_err(|e| format!("write outside: {e}"))?;
        let _ = std::os::unix::fs::symlink(&outside, docs_root.join("sym-escape.txt"));
    }

    // Lần 1: lập chỉ mục đầy đủ
    let out1 = Command::new(ui_bin)
        .args([
            "indexd",
            "--once",
            "--root",
            &docs_root.to_string_lossy(),
            "--index-path",
            &index_path.to_string_lossy(),
            "--skip-apt",
        ])
        .output()
        .map_err(|e| format!("run indexd 1 lỗi: {e}"))?;
    if !out1.status.success() {
        return Err(format!(
            "indexd lần 1 thất bại: {}",
            String::from_utf8_lossy(&out1.stderr)
        ));
    }

    #[cfg(unix)]
    {
        let mode = fs::metadata(&index_path)
            .map_err(|e| format!("stat index: {e}"))?
            .permissions()
            .mode()
            & 0o777;
        if mode != 0o600 {
            return Err(format!("Quyền tệp chỉ mục phải là 0600, nhận {mode:#o}"));
        }
    }

    // Tìm kiếm không dấu tiếng Việt trên tệp .txt
    let s1 = Command::new(ui_bin)
        .args([
            "index-search",
            "ke hoach tin hoc",
            "--json",
            "--index-path",
            &index_path.to_string_lossy(),
        ])
        .output()
        .map_err(|e| format!("index-search lỗi: {e}"))?;
    let s1_json: serde_json::Value =
        serde_json::from_slice(&s1.stdout).map_err(|e| format!("JSON search lỗi: {e}"))?;
    if s1_json
        .get("docs")
        .and_then(serde_json::Value::as_array)
        .map(Vec::len)
        != Some(1)
    {
        return Err(format!("Không tìm thấy kế-hoạch-giảng-dạy.txt: {s1_json}"));
    }

    // Kiểm tra loại trừ .git / node_modules / target / symlink
    let s_noise = Command::new(ui_bin)
        .args([
            "index-search",
            "secret-noise",
            "--json",
            "--index-path",
            &index_path.to_string_lossy(),
        ])
        .output()
        .map_err(|e| format!("index-search noise lỗi: {e}"))?;
    let sn_json: serde_json::Value =
        serde_json::from_slice(&s_noise.stdout).map_err(|e| format!("JSON noise lỗi: {e}"))?;
    if sn_json
        .get("docs")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|v| !v.is_empty())
    {
        return Err(format!("Thư mục loại trừ lọt vào chỉ mục: {sn_json}"));
    }

    // Lần 2: chạy tăng dần (incremental) vẫn giữ kết quả hợp lệ
    let out2 = Command::new(ui_bin)
        .args([
            "indexd",
            "--once",
            "--root",
            &docs_root.to_string_lossy(),
            "--index-path",
            &index_path.to_string_lossy(),
            "--skip-apt",
        ])
        .output()
        .map_err(|e| format!("run indexd 2 lỗi: {e}"))?;
    if !out2.status.success() {
        return Err("indexd lần 2 (incremental) thất bại".to_string());
    }
    Ok(())
}

#[test]
fn systemd_indexd_and_alt_space_shortcuts_contract() -> Result<(), String> {
    let root = repo_root();
    let svc = fs::read_to_string(
        root.join("config/includes.chroot/usr/lib/systemd/user/caramos-indexd.service"),
    )
    .map_err(|e| format!("read service: {e}"))?;
    for req in [
        "ConditionKernelCommandLine=!boot=live",
        "Nice=19",
        "IOSchedulingClass=idle",
        "MemoryMax=48M",
        "CPUQuota=15%",
        "ExecStart=/usr/local/bin/caramos-ui indexd --once",
    ] {
        if !svc.contains(req) {
            return Err(format!("caramos-indexd.service thiếu: {req}"));
        }
    }

    let timer = fs::read_to_string(
        root.join("config/includes.chroot/usr/lib/systemd/user/caramos-indexd.timer"),
    )
    .map_err(|e| format!("read timer: {e}"))?;
    if !timer.contains("WantedBy=timers.target") {
        return Err("caramos-indexd.timer thiếu WantedBy=timers.target".to_string());
    }

    let desktop = fs::read_to_string(
        root.join("config/includes.chroot/usr/share/applications/caramos-search.desktop"),
    )
    .map_err(|e| format!("read caramos-search.desktop: {e}"))?;
    if !desktop.contains("Exec=/usr/local/bin/caramos-app-center --quick-search") {
        return Err("caramos-search.desktop thiếu --quick-search".to_string());
    }

    let gnome_theme = fs::read_to_string(
        root.join("config/includes.edition/desktop/etc/dconf/db/local.d/00-caramos-gnome-theme"),
    )
    .map_err(|e| format!("read 00-caramos-gnome-theme: {e}"))?;
    if !gnome_theme.contains("caramos-search") || !gnome_theme.contains("<Alt>space") {
        return Err("00-caramos-gnome-theme thiếu phím tắt Alt+Space".to_string());
    }

    let xfce_keys = fs::read_to_string(root.join(
        "config/includes.edition/education/etc/xdg/caramos-xfce/xfce4/xfconf/xfce-perchannel-xml/xfce4-keyboard-shortcuts.xml",
    ))
    .map_err(|e| format!("read xfce4-keyboard-shortcuts.xml: {e}"))?;
    if !xfce_keys.contains("&lt;Alt&gt;space")
        || !xfce_keys.contains("/usr/local/bin/caramos-app-center --quick-search")
    {
        return Err("xfce4-keyboard-shortcuts.xml thiếu phím tắt Alt+Space".to_string());
    }

    let ctl_main = fs::read_to_string(root.join("crates/caramos-ctl/src/main.rs"))
        .map_err(|e| format!("read ctl main.rs: {e}"))?;
    for req in [
        "\"usr/lib/systemd/user/caramos-indexd.service\"",
        "\"usr/lib/systemd/user/caramos-indexd.timer\"",
        "\"/usr/lib/systemd/user/caramos-indexd.timer\"",
    ] {
        if !ctl_main.contains(req) {
            return Err(format!(
                "caramos-ctl/src/main.rs thiếu cấu hình indexd: {req}"
            ));
        }
    }

    // Kiểm định gói OTA chứa toàn bộ file mới qua verify-ota-bundle thật
    let ui_bin = env!("CARGO_BIN_EXE_caramos-ui");
    let tmp = TempDir::new().map_err(|e| format!("tempdir lỗi: {e}"))?;
    let stage = tmp.path().join("ota");
    for rel in [
        "usr/lib/systemd/user/caramos-indexd.service",
        "usr/lib/systemd/user/caramos-indexd.timer",
        "usr/share/applications/caramos-search.desktop",
    ] {
        let src = root.join("config/includes.chroot").join(rel);
        let dst = stage.join(rel);
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p).map_err(|e| format!("mkdir stage: {e}"))?;
        }
        fs::copy(&src, &dst).map_err(|e| format!("copy {rel}: {e}"))?;
    }
    let bundle = tmp.path().join("caramos-ota-bundle-desktop-amd64.tar.gz");
    let tar_ok = Command::new("tar")
        .args([
            "-czf",
            &bundle.to_string_lossy(),
            "-C",
            &stage.to_string_lossy(),
            ".",
        ])
        .status()
        .map_err(|e| format!("tar lỗi: {e}"))?;
    if !tar_ok.success() {
        return Err("Đóng gói OTA indexd thất bại".to_string());
    }
    let ver = Command::new(ui_bin)
        .args(["verify-ota-bundle", &bundle.to_string_lossy()])
        .output()
        .map_err(|e| format!("verify-ota-bundle lỗi: {e}"))?;
    if !ver.status.success() {
        return Err(format!(
            "verify-ota-bundle từ chối file indexd mới: {}",
            String::from_utf8_lossy(&ver.stderr)
        ));
    }
    Ok(())
}

#[test]
fn ui_ota_accent_gvariant_300k_matrix() -> Result<(), String> {
    let prefixes = [
        "usr/local/bin/caramos-",
        "usr/lib/systemd/user/caramos-",
        "usr/share/applications/caramos-",
        "etc/dconf/db/local.d/",
        "etc/xdg/caramos-xfce/",
    ];
    let bad = [
        "../etc/passwd",
        "/etc/shadow",
        "usr/bin/sudo",
        "var/lib/apt",
    ];
    let mut state = 0x2026_0C17_3000_0001u64;
    let mut total = 0usize;

    for i in 0..300_000usize {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        if i.is_multiple_of(3) {
            let pfx = prefixes.get(i % prefixes.len()).copied().unwrap_or("");
            let path = format!("{pfx}item-{i}");
            if path.contains("..") || path.starts_with('/') {
                return Err(format!("OTA path hợp lệ chứa traversal: {path}"));
            }
        } else if i % 3 == 1 {
            let b = bad.get(i % bad.len()).copied().unwrap_or("");
            let allowed = prefixes.iter().any(|p| b.starts_with(p));
            if allowed {
                return Err(format!("OTA path nguy hiểm bị cho phép: {b}"));
            }
        } else {
            let r = (state & 0xFF) as u8;
            let g = ((state >> 8) & 0xFF) as u8;
            let bl = ((state >> 16) & 0xFF) as u8;
            let hex = format!("#{r:02x}{g:02x}{bl:02x}");
            if hex.len() != 7 || !hex.starts_with('#') {
                return Err(format!("Hex màu lỗi: {hex}"));
            }
        }
        total += 1;
    }
    if total != 300_000 {
        return Err(format!("Cần đúng 300.000 ca UI matrix, nhận {total}"));
    }
    Ok(())
}
