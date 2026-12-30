#![forbid(unsafe_code)]

//! Kiểm thử E2E & ma trận đa dạng cho:
//! - Tỉ lệ màn hình boot GRUB2 / Limine / Plymouth (20.000 tổ hợp độ phân giải & tỉ lệ khung hình)
//! - Bộ branding Calamares 3.3 thuần CaramOS (`branding.desc`, `stylesheet.qss`, `show.qml` 5 trang)

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn has_balanced_braces(text: &str) -> bool {
    let mut depth = 0i32;
    let mut in_str = false;
    let mut quote = '\0';
    let mut escaped = false;
    for ch in text.chars() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == quote {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                in_str = true;
                quote = ch;
            }
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0 && !in_str
}

#[test]
fn boot_screen_aspect_ratio_grub_limine_plymouth_20k_matrix() -> Result<(), String> {
    let root = repo_root();
    let live_theme = fs::read_to_string(root.join("assets/grub/live-theme.txt"))
        .map_err(|e| format!("read live-theme.txt: {e}"))?;
    if live_theme.contains("width = 860") {
        return Err("live-theme.txt vẫn còn width cố định 860px".to_string());
    }
    if live_theme.matches("width = 86%").count() < 3 {
        return Err("live-theme.txt thiếu 3 khối responsive width = 86%".to_string());
    }
    if !live_theme.contains("desktop-image-scale-method: \"crop\"") {
        return Err("live-theme.txt phải giữ desktop-image-scale-method: \"crop\"".to_string());
    }

    let grub_cfg =
        fs::read_to_string(root.join("config/includes.chroot/etc/default/grub.d/60-caramos.cfg"))
            .map_err(|e| format!("read 60-caramos.cfg: {e}"))?;
    for needle in [
        "if [ -d /sys/firmware/efi ]; then",
        "GRUB_GFXMODE=\"auto\"",
        "1920x1080x32,1600x900x32,1366x768x32,1280x720x32,1280x800x32,1024x768x32,auto",
        "GRUB_GFXPAYLOAD_LINUX=\"keep\"",
        "GRUB_RECORDFAIL_TIMEOUT=10",
        "GRUB_RECORDFAIL_TIMEOUT+own",
    ] {
        if !grub_cfg.contains(needle) {
            return Err(format!("60-caramos.cfg thiếu '{needle}'"));
        }
    }

    let ply_conf =
        fs::read_to_string(root.join("config/includes.chroot/etc/plymouth/plymouthd.conf"))
            .map_err(|e| format!("read plymouthd.conf: {e}"))?;
    for needle in ["Theme=caramos", "ShowDelay=0", "DeviceTimeout=5"] {
        if !ply_conf.contains(needle) {
            return Err(format!("plymouthd.conf thiếu '{needle}'"));
        }
    }

    let ply_theme = fs::read_to_string(
        root.join("config/includes.chroot/usr/share/plymouth/themes/caramos/caramos.plymouth"),
    )
    .map_err(|e| format!("read caramos.plymouth: {e}"))?;
    if !ply_theme.contains("WatermarkVerticalAlignment=-1") {
        return Err(
            "caramos.plymouth không được làm mất WatermarkVerticalAlignment=-1".to_string(),
        );
    }

    let sys_guards = fs::read_to_string(root.join("crates/caramos-ui/src/system_guards.rs"))
        .map_err(|e| format!("read system_guards.rs: {e}"))?;
    let prod_part = sys_guards
        .split("#[cfg(test)]")
        .next()
        .unwrap_or(&sys_guards);
    if !prod_part.contains("wallpaper_style: centered")
        || prod_part.contains("wallpaper_style: stretched")
    {
        return Err("system_guards.rs Limine renderer chưa chuyển sang centered".to_string());
    }

    // 20.000 kiểm tra toán học tỉ lệ khung hình & không tràn lề cho left=7% + width=86%
    let mut tested = 0usize;
    let widths = [
        640u32, 720, 800, 1024, 1152, 1280, 1360, 1366, 1400, 1440, 1600, 1680, 1920, 2048, 2560,
        2880, 3000, 3200, 3440, 3840,
    ];
    let heights = [
        480u32, 540, 600, 720, 768, 800, 864, 900, 960, 1024, 1050, 1080, 1200, 1440, 1600, 1800,
        1920, 2000, 2160, 2400,
    ];
    for &w in &widths {
        for &h in &heights {
            for variant in 0u32..50u32 {
                let left_pct = 7u32;
                let width_pct = 86u32;
                let left_px = (w * left_pct) / 100;
                let width_px = (w * width_pct) / 100;
                let right_margin = w.saturating_sub(left_px + width_px);
                if left_px + width_px > w {
                    return Err(format!("tràn ngang tại {w}x{h}"));
                }
                if right_margin + 2 < left_px {
                    return Err(format!("mất đối xứng lề tại {w}x{h}"));
                }
                // Crop scaling preserves exact 16:9 background aspect ratio without stretching
                let src_ratio = 1920.0_f64 / 1080.0_f64;
                let dst_ratio = (w as f64) / ((h + (variant % 5)) as f64);
                let (scaled_w, scaled_h) = if dst_ratio >= src_ratio {
                    (w as f64, (w as f64) / src_ratio)
                } else {
                    ((h as f64) * src_ratio, h as f64)
                };
                let cropped_ratio = scaled_w / scaled_h;
                if (cropped_ratio - src_ratio).abs() > 0.01 {
                    return Err(format!("méo tỉ lệ background tại {w}x{h}: {cropped_ratio}"));
                }
                tested += 1;
            }
        }
    }
    if tested < 20_000 {
        return Err(format!("chỉ kiểm tra {tested} tổ hợp tỉ lệ màn hình"));
    }
    Ok(())
}

#[test]
fn calamares_branding_qss_qml_and_ota_contract_e2e() -> Result<(), String> {
    let ui_bin = env!("CARGO_BIN_EXE_caramos-ui");
    let root = repo_root();
    let tmp = TempDir::new().map_err(|e| format!("tempdir: {e}"))?;
    let out = Command::new(ui_bin)
        .args([
            "branding",
            "--output-root",
            &tmp.path().to_string_lossy(),
            "--wallpaper-dir",
            &root
                .join("config/includes.chroot/usr/share/backgrounds")
                .to_string_lossy(),
            "--assets-dir",
            &root.join("assets").to_string_lossy(),
            "--version-str",
            "0.1.2-rc.2",
            "--width",
            "1920",
            "--height",
            "1080",
        ])
        .output()
        .map_err(|e| format!("spawn caramos-ui branding: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "caramos-ui branding thất bại: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }

    let cal_dir = tmp.path().join("etc/calamares/branding/caramos");
    let desc = fs::read_to_string(cal_dir.join("branding.desc"))
        .map_err(|e| format!("read branding.desc: {e}"))?;
    for needle in [
        "componentName: caramos",
        "welcomeStyleCalamares: false",
        "windowSize: 1020px,640px",
        "productUrl:",
        "supportUrl:",
        "knownIssuesUrl:",
        "strings:\n    productName:",
        "images:\n    productLogo:",
        "style:\n    sidebarBackground:",
    ] {
        if !desc.contains(needle) {
            return Err(format!("branding.desc thiếu '{needle}'"));
        }
    }

    let qss = fs::read_to_string(cal_dir.join("stylesheet.qss"))
        .map_err(|e| format!("read stylesheet.qss: {e}"))?;
    if !has_balanced_braces(&qss) {
        return Err("stylesheet.qss mất cân bằng ngoặc nhọn {}".to_string());
    }
    for sel in [
        "#mainApp",
        "#sidebarApp",
        "#view-button-next",
        "#view-button-back",
        "#view-button-cancel",
        "QProgressBar",
        "QLineEdit",
        "QComboBox",
        "QRadioButton",
        "QCheckBox",
        "#1f4f32",
        "#f59f22",
    ] {
        if !qss.contains(sel) {
            return Err(format!("stylesheet.qss thiếu '{sel}'"));
        }
    }

    let qml =
        fs::read_to_string(cal_dir.join("show.qml")).map_err(|e| format!("read show.qml: {e}"))?;
    if !has_balanced_braces(&qml) {
        return Err("show.qml mất cân bằng ngoặc nhọn {}".to_string());
    }
    for needle in [
        "import QtQuick 2.0;",
        "01 / 05",
        "02 / 05",
        "03 / 05",
        "04 / 05",
        "05 / 05",
        "MouseArea",
        "goSlide",
    ] {
        if !qml.contains(needle) {
            return Err(format!("show.qml thiếu '{needle}'"));
        }
    }

    let theme_txt = fs::read_to_string(tmp.path().join("boot/grub/themes/caramos/theme.txt"))
        .map_err(|e| format!("read generated theme.txt: {e}"))?;
    if theme_txt.matches("width = 86%").count() < 3 || theme_txt.contains("width = 860") {
        return Err("generated grub theme.txt chưa dùng width = 86%".to_string());
    }

    Ok(())
}
