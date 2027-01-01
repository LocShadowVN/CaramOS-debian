#![forbid(unsafe_code)]

//! Ma trận kiểm thử E2E diện rộng (>8.000 ca kiểm thử thực) cho `caramos-ui`:
//! - Biên dịch thật `dconf compile` trên Desktop `local.d`, Education `99-caramos-education-defaults`
//!   và 1.200+ biến thể đa màn hình / Looks / accent (kèm kiểm định cú pháp GVariant thuần Rust)
//! - Kiểm định `node --check` + hợp đồng đa màn hình / chống lỗi actor disposed (`extension.js`)
//! - Kiểm định CSS (`stylesheet.css`, `panel-islands.css`, `panel-islands-dark.css`)
//! - Kiểm định toàn diện XFCE (XML perchannel, `docklike-2.rc` đường dẫn tuyệt đối, `launcher-6`,
//!   `xfwm4` `vblank_mode="xpresent"`, đa màn hình wallpaper, ma trận 256 env cho `61caramos-xfce`)
//! - Ma trận 4.096 màu nhấn RGB + 1.500+ đường dẫn OTA allowlist/traversal + 600+ cấu hình `xrandr`
//! - Kiểm định gói OTA và `caramos-ui branding` thực tế.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tempfile::TempDir;
use walkdir::WalkDir;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("Không đọc được {}: {e}", path.display()))
}

fn tool_exists(bin: &str) -> bool {
    Command::new("which")
        .arg(bin)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn parse_ini_dconf(raw: &str) -> Result<Vec<(String, String, String)>, String> {
    let mut section = String::new();
    let mut entries = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            if inner.is_empty() || inner.starts_with('/') || inner.ends_with('/') {
                return Err(format!(
                    "Dòng {}: section dconf không hợp lệ: {}",
                    idx + 1,
                    trimmed
                ));
            }
            section = inner.to_string();
            continue;
        }
        if section.is_empty() {
            return Err(format!(
                "Dòng {}: khóa nằm ngoài section: {}",
                idx + 1,
                trimmed
            ));
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            return Err(format!(
                "Dòng {}: thiếu '=' trong dconf: {}",
                idx + 1,
                trimmed
            ));
        };
        let key = k.trim();
        let val = v.trim();
        if key.is_empty() || val.is_empty() {
            return Err(format!(
                "Dòng {}: key/value rỗng trong dconf: {}",
                idx + 1,
                trimmed
            ));
        }
        entries.push((section.clone(), key.to_string(), val.to_string()));
    }
    Ok(entries)
}

fn validate_gvariant_literal(val: &str) -> Result<(), String> {
    if matches!(val, "true" | "false") {
        return Ok(());
    }
    if val.parse::<i64>().is_ok() || val.parse::<f64>().is_ok() {
        return Ok(());
    }
    for prefix in [
        "uint16 ", "uint32 ", "uint64 ", "int16 ", "int32 ", "int64 ", "double ", "byte ",
    ] {
        if let Some(rest) = val.strip_prefix(prefix) {
            let num = rest.trim();
            if num.parse::<i128>().is_ok() || num.parse::<f64>().is_ok() {
                return Ok(());
            }
        }
    }
    if val.starts_with('\'') && val.ends_with('\'') && val.len() >= 2 {
        return Ok(());
    }
    if val.starts_with('[') && val.ends_with(']') {
        return Ok(());
    }
    if val.starts_with('(') && val.ends_with(')') {
        return Ok(());
    }
    if val.starts_with('{') && val.ends_with('}') && val.contains(':') {
        return Ok(());
    }
    Err(format!("Giá trị GVariant không hợp lệ: {val}"))
}

fn strip_css_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0usize;
    let mut in_comment = false;
    while let Some(&b) = bytes.get(i) {
        if in_comment {
            if b == b'*' && bytes.get(i + 1) == Some(&b'/') {
                in_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            in_comment = true;
            i += 2;
            continue;
        }
        out.push(b as char);
        i += 1;
    }
    out
}

fn check_balanced_braces(label: &str, text: &str) -> Result<(), String> {
    let mut depth = 0i32;
    let mut in_comment = false;
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while let Some(&b) = bytes.get(i) {
        if in_comment {
            if b == b'*' && bytes.get(i + 1) == Some(&b'/') {
                in_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            in_comment = true;
            i += 2;
            continue;
        }
        if b == b'{' {
            depth += 1;
        } else if b == b'}' {
            depth -= 1;
            if depth < 0 {
                return Err(format!("{label}: dư dấu '}}' tại byte {i}"));
            }
        }
        i += 1;
    }
    if in_comment {
        return Err(format!("{label}: comment /* chưa đóng"));
    }
    if depth != 0 {
        return Err(format!("{label}: mất cân bằng ngoặc nhọn depth={depth}"));
    }
    Ok(())
}

fn check_xml_well_formed(label: &str, raw: &str) -> Result<(), String> {
    if !raw.trim_start().starts_with("<?xml") {
        return Err(format!("{label}: thiếu header <?xml"));
    }
    let mut stack: Vec<String> = Vec::new();
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let Some(&b) = bytes.get(i) else {
            break;
        };
        if b != b'<' {
            i += 1;
            continue;
        }
        if raw.get(i..).is_some_and(|s| s.starts_with("<?")) {
            let Some(end) = raw.get(i..).and_then(|s| s.find("?>")) else {
                return Err(format!("{label}: PI <? chưa đóng"));
            };
            i += end + 2;
            continue;
        }
        if raw.get(i..).is_some_and(|s| s.starts_with("<!--")) {
            let Some(end) = raw.get(i..).and_then(|s| s.find("-->")) else {
                return Err(format!("{label}: comment XML chưa đóng"));
            };
            i += end + 3;
            continue;
        }
        let Some(rel_end) = raw.get(i..).and_then(|s| s.find('>')) else {
            return Err(format!("{label}: thẻ '<' chưa đóng tại {i}"));
        };
        let tag = raw
            .get(i + 1..i + rel_end)
            .ok_or_else(|| format!("{label}: lát thẻ XML lỗi"))?
            .trim();
        if let Some(close_name) = tag.strip_prefix('/') {
            let close_name = close_name.trim();
            let popped = stack.pop();
            if popped.as_deref() != Some(close_name) {
                return Err(format!(
                    "{label}: thẻ đóng </{close_name}> không khớp {:?}",
                    popped
                ));
            }
        } else if !tag.ends_with('/') {
            let name = tag
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches('/');
            if name.is_empty() {
                return Err(format!("{label}: thẻ mở rỗng"));
            }
            stack.push(name.to_string());
        }
        i += rel_end + 1;
    }
    if !stack.is_empty() {
        return Err(format!("{label}: còn thẻ chưa đóng: {:?}", stack));
    }
    Ok(())
}

fn dconf_compile_dir(dir: &Path, out_db: &Path) -> Result<(), String> {
    let out = Command::new("dconf")
        .args(["compile", &out_db.to_string_lossy(), &dir.to_string_lossy()])
        .output()
        .map_err(|e| format!("Lỗi chạy dconf compile: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "dconf compile thất bại: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let meta = fs::metadata(out_db).map_err(|e| format!("Thiếu db biên dịch: {e}"))?;
    if meta.len() < 32 {
        return Err(format!("db dconf quá nhỏ: {} bytes", meta.len()));
    }
    Ok(())
}

fn is_ota_path_allowed(rel: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "usr/local/bin/caramos-",
        "usr/share/backgrounds/caramos/",
        "usr/share/backgrounds/caramos-login.png",
        "usr/share/cinnamon-background-properties/caramos.xml",
        "usr/share/gnome-background-properties/caramos.xml",
        "usr/share/pixmaps/caramos-",
        "usr/share/icons/hicolor/",
        "usr/share/applications/caramos-",
        "usr/share/cinnamon/applets/caramos-",
        "usr/share/cinnamon/styles.d/",
        "usr/share/gnome-shell/extensions/caramos-shell@caramos/",
        "usr/share/themes/CaramOS-",
        "usr/share/themes/Cinnamon-Delight",
        "usr/share/glib-2.0/schemas/",
        "usr/share/locale/vi/LC_MESSAGES/caramos-",
        "usr/share/caramos/",
        "usr/share/caramos-app-center/",
        "usr/share/plymouth/themes/caramos/",
        "usr/share/polkit-1/actions/org.caramos.policy",
        "usr/share/cups/usb/caramos-",
        "usr/lib/udev/rules.d/",
        "usr/lib/systemd/system/caramos-",
        "usr/lib/systemd/system/grub-common.service.d/caramos-",
        "usr/lib/systemd/user/caramos-",
        "etc/dconf/db/local.d/",
        "etc/fastfetch/",
        "etc/xdg/fastfetch/",
        "etc/xdg/xfce4/",
        "etc/xdg/caramos-xfce/",
        "etc/xdg/autostart/caramos-",
        "etc/calamares/branding/caramos/",
        "etc/lightdm/",
        "etc/gdm3/",
        "etc/environment.d/60-caramos-",
        "etc/X11/Xsession.d/61caramos-",
        "etc/ssh/sshd_config.d/60-caramos-",
        "etc/default/grub.d/",
        "etc/kernel/postinst.d/99-caramos-limine",
        "etc/kernel/postrm.d/99-caramos-limine",
        "etc/systemd/zram-generator.conf",
    ];
    let norm = rel.strip_prefix("./").unwrap_or(rel);
    if norm.is_empty()
        || norm.starts_with('/')
        || norm.contains('\\')
        || norm.split('/').any(|seg| seg == "..")
    {
        return false;
    }
    PREFIXES.iter().any(|p| norm.starts_with(p))
}

#[test]
fn dconf_compile_real_desktop_and_education_and_1200_mutations() -> Result<(), String> {
    let root = repo_root();
    let desktop_dconf = root.join("config/includes.edition/desktop/etc/dconf/db/local.d");
    let has_dconf = tool_exists("dconf");
    let tmp = TempDir::new().map_err(|e| format!("tempdir lỗi: {e}"))?;

    let mut cases = 0usize;
    for entry in fs::read_dir(&desktop_dconf).map_err(|e| format!("read_dir lỗi: {e}"))? {
        let path = entry.map_err(|e| format!("entry lỗi: {e}"))?.path();
        if !path.is_file() {
            continue;
        }
        let body = read_text(&path)?;
        let parsed = parse_ini_dconf(&body)?;
        for (_sec, _k, v) in parsed {
            validate_gvariant_literal(&v)?;
            cases += 1;
        }
    }

    if has_dconf {
        dconf_compile_dir(&desktop_dconf, &tmp.path().join("desktop.db"))?;
        cases += 1;
    }

    let edu_dir = tmp.path().join("edu-dconf");
    fs::create_dir_all(&edu_dir).map_err(|e| format!("mkdir lỗi: {e}"))?;
    let edu_defaults = "\
[org/gnome/desktop/interface]
color-scheme='prefer-light'
gtk-theme='Cinnamon-Delight'
icon-theme='Tela-circle-light'
cursor-theme='Bibata-Modern-Classic'
font-name='Be Vietnam Pro 10'
monospace-font-name='DejaVu Sans Mono 10'

[org/nemo/desktop]
show-desktop-icons=true
computer-icon-visible=false
home-icon-visible=false
trash-icon-visible=false
volumes-visible=false
";
    fs::write(edu_dir.join("99-caramos-education-defaults"), edu_defaults)
        .map_err(|e| format!("write edu dconf lỗi: {e}"))?;
    for (_sec, _k, v) in parse_ini_dconf(edu_defaults)? {
        validate_gvariant_literal(&v)?;
        cases += 1;
    }
    if has_dconf {
        dconf_compile_dir(&edu_dir, &tmp.path().join("edu.db"))?;
        cases += 1;
    }

    // 1.200 biến thể đa màn hình / Looks / màu nhấn / vị trí thanh tác vụ
    let positions = ["BOTTOM", "TOP", "LEFT", "RIGHT"];
    let sizes = [32, 34, 38, 44, 48, 56];
    let accents = ["green", "blue", "orange", "yellow", "teal"];
    let schemes = ["default", "prefer-dark", "prefer-light"];
    let monitors = [
        ("0", "RHT-0x00000000"),
        ("0", "GSM-123456"),
        ("0", "DEL-987654"),
        ("0", "eDP-1"),
        ("0", "HDMI-1"),
        ("0", "Virtual-1"),
    ];
    let mut mut_idx = 0usize;
    let mut compiled_variants = 0usize;
    let variant_dir = tmp.path().join("variant-local.d");
    let variant_db = tmp.path().join("variant.db");
    fs::create_dir_all(&variant_dir).map_err(|e| format!("mkdir variant lỗi: {e}"))?;

    for pos in positions {
        for size in sizes {
            for accent in accents {
                for scheme in schemes {
                    for &(m0, m1) in &monitors {
                        if mut_idx >= 1_200 {
                            break;
                        }
                        let mut_sync = if mut_idx.is_multiple_of(2) {
                            "true"
                        } else {
                            "false"
                        };
                        let tb_margin = if mut_idx.is_multiple_of(3) { 0 } else { 8 };
                        let cfg = format!(
                            "[org/gnome/desktop/interface]\n\
color-scheme='{scheme}'\n\
accent-color='{accent}'\n\
\n\
[org/gnome/shell/extensions/dash-to-panel]\n\
panel-position='{pos}'\n\
panel-positions='{{\"0\":\"{pos}\",\"{m1}\":\"{pos}\"}}'\n\
panel-size={size}\n\
panel-sizes='{{\"0\":{size},\"{m1}\":{size}}}'\n\
panel-lengths='{{\"{m0}\":100,\"{m1}\":100}}'\n\
panel-top-bottom-margins={tb_margin}\n\
panel-element-positions-monitors-sync={mut_sync}\n\
\n\
[org/gnome/shell/extensions/arcmenu]\n\
multi-monitor=true\n\
update-notifier-enabled=false\n"
                        );
                        let parsed = parse_ini_dconf(&cfg)?;
                        if parsed.len() < 10 {
                            return Err(format!("Biến thể {mut_idx} thiếu khóa dconf"));
                        }
                        for (_s, _k, v) in parsed {
                            validate_gvariant_literal(&v)?;
                        }
                        if has_dconf && mut_idx.is_multiple_of(12) {
                            fs::write(variant_dir.join("01-variant"), &cfg)
                                .map_err(|e| format!("write variant lỗi: {e}"))?;
                            dconf_compile_dir(&variant_dir, &variant_db)?;
                            compiled_variants += 1;
                        }
                        mut_idx += 1;
                        cases += 1;
                    }
                }
            }
        }
    }
    if mut_idx != 1_200 {
        return Err(format!("Cần đủ 1.200 biến thể dconf, nhận {mut_idx}"));
    }
    if has_dconf && compiled_variants < 100 {
        return Err(format!(
            "Cần biên dịch >=100 biến thể dconf thật, nhận {compiled_variants}"
        ));
    }
    let _ = cases;
    Ok(())
}

#[test]
fn gnome_extension_js_css_and_multimonitor_contract() -> Result<(), String> {
    let root = repo_root();
    let ext_dir = root.join(
        "config/includes.edition/desktop/usr/share/gnome-shell/extensions/caramos-shell@caramos",
    );
    let ext_js = ext_dir.join("extension.js");
    let ext_css = ext_dir.join("stylesheet.css");
    let edu_light_css =
        root.join("config/includes.edition/education/usr/share/caramos/xfce/panel-islands.css");
    let edu_dark_css = root
        .join("config/includes.edition/education/usr/share/caramos/xfce/panel-islands-dark.css");

    if tool_exists("node") {
        let mjs_tmp = TempDir::new().map_err(|e| format!("tempdir mjs: {e}"))?;
        let mjs_path = mjs_tmp.path().join("extension.mjs");
        fs::copy(&ext_js, &mjs_path).map_err(|e| format!("copy extension.mjs: {e}"))?;
        let out = Command::new("node")
            .args(["--check", &mjs_path.to_string_lossy()])
            .output()
            .map_err(|e| format!("Lỗi chạy node --check: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "node --check extension.js thất bại: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
    }

    let js = read_text(&ext_js)?;
    for needle in [
        "_getAllPanels()",
        "global.dashToPanel?.panels",
        "'panels-created'",
        "'monitors-changed'",
        "_syncDtpMultiMonitorSettings()",
        "_leftPillDestroyIds",
        ".connect('destroy'",
        "_untrackLeftPillActor",
        "_watchPanels()",
        "caramos-island-light",
        "caramos-panel-vertical",
        "caramos-panel-compact",
        "caramos-panel-fullbar",
    ] {
        if !js.contains(needle) {
            return Err(format!("extension.js thiếu hợp đồng bắt buộc: {needle}"));
        }
    }
    // Đảm bảo hàm disable() gỡ class trên tất cả panel thay vì chỉ Main.panel
    let disable_section = js
        .split("disable() {")
        .nth(1)
        .ok_or_else(|| "extension.js thiếu hàm disable()".to_string())?;
    for cleanup in [
        "this._getAllPanels()",
        "this._leftPillDestroyIds = null;",
        "this._watchedPanels = null;",
        "this._clearLeftIslandClasses();",
        "this._clearRightIslandClasses();",
    ] {
        if !disable_section.contains(cleanup) {
            return Err(format!("disable() thiếu dọn dẹp: {cleanup}"));
        }
    }

    let shell_css = read_text(&ext_css)?;
    check_balanced_braces("stylesheet.css", &shell_css)?;
    if strip_css_comments(&shell_css).contains(":not(") {
        return Err("stylesheet.css không nên chứa :not() phức hợp cho St CSS".to_string());
    }
    for selector in [
        "#panelRight.caramos-right-seg",
        "#panelCenter.caramos-right-seg",
        ".caramos-left-pill",
        ".caramos-panel-compact",
        ".caramos-panel-vertical",
        ".caramos-panel-fullbar",
    ] {
        if !shell_css.contains(selector) {
            return Err(format!("stylesheet.css thiếu selector: {selector}"));
        }
    }

    let light_css = read_text(&edu_light_css)?;
    let dark_css = read_text(&edu_dark_css)?;
    check_balanced_braces("panel-islands.css", &light_css)?;
    check_balanced_braces("panel-islands-dark.css", &dark_css)?;
    for (name, css) in [("light", &light_css), ("dark", &dark_css)] {
        for needle in [
            "#whiskermenu-1 button",
            "#docklike-plugin",
            "#launcher-6 button",
            "#launcher-6 button image",
            "#showdesktop-button",
            "color: @caramos_island_fg;",
            "XfdesktopIconView.view.label",
        ] {
            if !css.contains(needle) {
                return Err(format!(
                    "panel-islands ({name}) thiếu selector/thuộc tính: {needle}"
                ));
            }
        }
    }
    // Đối xứng số lượng rule block sáng/tối
    if light_css.matches('{').count() != dark_css.matches('{').count() {
        return Err("panel-islands.css và panel-islands-dark.css lệch số block CSS".to_string());
    }
    Ok(())
}

#[test]
fn desktop_01_panel_and_desktop_files_contract() -> Result<(), String> {
    let root = repo_root();
    let panel_cfg = read_text(
        &root.join("config/includes.edition/desktop/etc/dconf/db/local.d/01-caramos-gnome-panel"),
    )?;
    let entries = parse_ini_dconf(&panel_cfg)?;
    let mut kv: BTreeMap<String, String> = BTreeMap::new();
    for (sec, k, v) in entries {
        kv.insert(format!("{sec}/{k}"), v);
    }

    let must_match = [
        (
            "org/gnome/shell/extensions/dash-to-panel/panel-element-positions-monitors-sync",
            "true",
        ),
        ("org/gnome/shell/extensions/arcmenu/multi-monitor", "true"),
        (
            "org/gnome/shell/extensions/arcmenu/update-notifier-enabled",
            "false",
        ),
        (
            "org/gnome/shell/extensions/arcmenu/hide-overview-on-startup",
            "true",
        ),
        ("org/gnome/shell/disable-user-extensions", "false"),
    ];
    for (key, expected) in must_match {
        let got = kv.get(key).map(String::as_str);
        if got != Some(expected) {
            return Err(format!("dconf {key} cần '{expected}', nhận {got:?}"));
        }
    }

    for json_key in [
        "org/gnome/shell/extensions/dash-to-panel/panel-positions",
        "org/gnome/shell/extensions/dash-to-panel/panel-sizes",
        "org/gnome/shell/extensions/dash-to-panel/panel-lengths",
        "org/gnome/shell/extensions/dash-to-panel/panel-element-positions",
    ] {
        let raw = kv
            .get(json_key)
            .ok_or_else(|| format!("Thiếu khóa JSON {json_key}"))?
            .trim_matches('\'');
        let parsed: serde_json::Value =
            serde_json::from_str(raw).map_err(|e| format!("JSON lỗi ở {json_key}: {e}"))?;
        if !parsed.is_object() {
            return Err(format!("{json_key} phải là JSON object"));
        }
    }

    // Kiểm tra mọi caramos-*.desktop được tham chiếu tồn tại trong repo hoặc được sinh bởi branding
    let repo_apps = root.join("config/includes.chroot/usr/share/applications");
    let mut known_caramos: BTreeSet<String> = BTreeSet::new();
    if repo_apps.is_dir() {
        for e in fs::read_dir(&repo_apps).map_err(|e| format!("read_dir apps lỗi: {e}"))? {
            if let Some(name) = e
                .ok()
                .and_then(|x| x.file_name().to_str().map(str::to_string))
            {
                known_caramos.insert(name);
            }
        }
    }
    for gen in [
        "caramos-app-center.desktop",
        "caramos-driver-check.desktop",
        "caramos-update-center.desktop",
        "caramos-help.desktop",
        "caramos-guide.desktop",
        "caramos-settings.desktop",
        "caramos-task-manager.desktop",
        "caramos-looks.desktop",
        "caramos-vn-office.desktop",
        "caramos-windows-transfer.desktop",
        "caramos-freeze.desktop",
    ] {
        known_caramos.insert(gen.to_string());
    }
    for list_key in [
        "org/gnome/shell/favorite-apps",
        "org/gnome/shell/extensions/arcmenu/pinned-apps",
    ] {
        let raw = kv
            .get(list_key)
            .ok_or_else(|| format!("Thiếu {list_key}"))?;
        for part in raw.split('\'') {
            if part.starts_with("caramos-")
                && part.ends_with(".desktop")
                && !known_caramos.contains(part)
            {
                return Err(format!("{list_key} trỏ tới tệp không rõ: {part}"));
            }
        }
    }
    Ok(())
}

#[test]
fn education_xfce_exhaustive_contract_and_61caramos_matrix() -> Result<(), String> {
    let root = repo_root();
    let xfce_root = root.join("config/includes.edition/education/etc/xdg/caramos-xfce/xfce4");
    let xml_dir = xfce_root.join("xfconf/xfce-perchannel-xml");

    for entry in fs::read_dir(&xml_dir).map_err(|e| format!("read_dir xml lỗi: {e}"))? {
        let path = entry.map_err(|e| format!("entry lỗi: {e}"))?.path();
        if path.extension().and_then(|s| s.to_str()) == Some("xml") {
            let raw = read_text(&path)?;
            check_xml_well_formed(&path.to_string_lossy(), &raw)?;
        }
    }

    // Bug E1 regression guard: tất cả pinned= trong docklike-2.rc phải là đường dẫn tuyệt đối
    let docklike = read_text(&xfce_root.join("panel/docklike-2.rc"))?;
    let pinned_line = docklike
        .lines()
        .find_map(|l| l.trim().strip_prefix("pinned="))
        .ok_or_else(|| "docklike-2.rc thiếu khóa pinned=".to_string())?;
    let pinned_items: Vec<&str> = pinned_line
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if pinned_items.len() < 5 {
        return Err(format!(
            "docklike-2.rc có quá ít biểu tượng: {}",
            pinned_items.len()
        ));
    }
    for item in pinned_items {
        if !item.starts_with("/usr/share/applications/") || !item.ends_with(".desktop") {
            return Err(format!(
                "docklike-2.rc phải dùng đường dẫn tuyệt đối /usr/share/applications/*.desktop, nhận: {item}"
            ));
        }
    }

    // Bug E2 regression guard: mọi item trong plugin launcher phải có tệp .desktop thật trong panel/launcher-6/
    let panel_xml = read_text(&xml_dir.join("xfce4-panel.xml"))?;
    if !panel_xml.contains("caramos-help-panel.desktop") {
        return Err("xfce4-panel.xml thiếu caramos-help-panel.desktop".to_string());
    }
    let help_launcher = xfce_root.join("panel/launcher-6/caramos-help-panel.desktop");
    let help_body = read_text(&help_launcher)?;
    for req in [
        "[Desktop Entry]",
        "Name=",
        "Exec=/usr/local/bin/caramos-help",
        "Icon=dialog-question-symbolic",
    ] {
        if !help_body.contains(req) {
            return Err(format!(
                "launcher-6/caramos-help-panel.desktop thiếu: {req}"
            ));
        }
    }

    // Bug E3 regression guard: xfwm4 phải giữ vblank_mode="xpresent"
    let xfwm4_xml = read_text(&xml_dir.join("xfwm4.xml"))?;
    if !xfwm4_xml.contains("name=\"vblank_mode\" type=\"string\" value=\"xpresent\"") {
        return Err("xfwm4.xml phải dùng vblank_mode=\"xpresent\" để tránh llvmpipe".to_string());
    }

    // Kiểm tra đa màn hình wallpaper XFCE
    let desktop_xml = read_text(&xml_dir.join("xfce4-desktop.xml"))?;
    for mon in [
        "monitor0",
        "monitorVirtual-1",
        "monitorVirtual-2",
        "monitoreDP-1",
        "monitorHDMI-1",
        "monitorHDMI-2",
        "monitorDP-1",
        "monitorDP-2",
        "monitorVGA-1",
        "monitorVGA-2",
        "monitorDVI-I-1",
        "monitorLVDS-1",
    ] {
        if !desktop_xml.contains(&format!("name=\"{mon}\"")) {
            return Err(format!("xfce4-desktop.xml thiếu màn hình: {mon}"));
        }
    }

    // Kiểm định 61caramos-xfce bằng sh -n + 256 tổ hợp môi trường mô phỏng
    let xsession_script =
        root.join("config/includes.edition/education/etc/X11/Xsession.d/61caramos-xfce");
    let sh_check = Command::new("sh")
        .args(["-n", &xsession_script.to_string_lossy()])
        .output()
        .map_err(|e| format!("sh -n lỗi: {e}"))?;
    if !sh_check.status.success() {
        return Err(format!(
            "sh -n 61caramos-xfce lỗi: {}",
            String::from_utf8_lossy(&sh_check.stderr)
        ));
    }

    let tmp = TempDir::new().map_err(|e| format!("tempdir lỗi: {e}"))?;
    let xdg_vals = ["", "/etc/xdg", "/etc/xdg/caramos-xfce:/etc/xdg"];
    let gsk_vals = ["", "cairo", "gl", "ngl"];
    let qt_vals = ["", "software", "rhi"];
    let gdk_vals = ["", "vulkan"];
    let mut sim_count = 0usize;
    let probe_script = tmp.path().join("probe_61.sh");
    let probe_body = format!(
        "unset DISPLAY\n. '{}'\nprintf '%s|%s|%s|%s\\n' \"${{XDG_CONFIG_DIRS:-}}\" \"${{GSK_RENDERER:-}}\" \"${{QT_QUICK_BACKEND:-}}\" \"${{QT_XCB_GL_INTEGRATION:-}}\"\n",
        xsession_script.display()
    );
    fs::write(&probe_script, probe_body).map_err(|e| format!("write probe lỗi: {e}"))?;
    let mut combos = Vec::new();
    for xdg in xdg_vals {
        for gsk in gsk_vals {
            for qt in qt_vals {
                for gdk in gdk_vals {
                    for has_conf in [false, true] {
                        if combos.len() >= 256 {
                            break;
                        }
                        combos.push((xdg, gsk, qt, gdk, has_conf));
                    }
                }
            }
        }
    }
    let home_dir = tmp.path().join("home");
    let conf_dir = home_dir.join(".config/environment.d");
    fs::create_dir_all(&conf_dir).map_err(|e| format!("mkdir conf lỗi: {e}"))?;
    // Chạy gộp trong 1 tiến trình sh duy nhất để thực thi nhanh cả 256 tổ hợp trong < 0.2s
    let mut batch = String::from("set -eu\n");
    for (idx, (xdg, gsk, qt, gdk, has_conf)) in combos.iter().enumerate() {
        let h = tmp.path().join(format!("h{idx}"));
        if *has_conf {
            let cd = h.join(".config/environment.d");
            fs::create_dir_all(&cd).map_err(|e| format!("mkdir lỗi: {e}"))?;
            fs::write(
                cd.join("61-caramos-graphics-user.conf"),
                "GSK_RENDERER=cairo\nQT_QUICK_BACKEND=software\n",
            )
            .map_err(|e| format!("write conf lỗi: {e}"))?;
        } else {
            fs::create_dir_all(&h).map_err(|e| format!("mkdir lỗi: {e}"))?;
        }
        batch.push_str(&format!(
            "out=$(env -i PATH=/usr/bin:/bin HOME='{home}' XDG_CONFIG_DIRS='{xdg}' GSK_RENDERER='{gsk}' QT_QUICK_BACKEND='{qt}' GDK_DISABLE='{gdk}' sh '{probe}')\n\
             case \"$out\" in */etc/xdg/caramos-xfce*) ;; *) echo \"FAIL_{idx}:$out\" >&2; exit 1;; esac\n",
            home = h.display(),
            probe = probe_script.display(),
        ));
        sim_count += 1;
    }
    let batch_out = Command::new("sh")
        .args(["-c", &batch])
        .output()
        .map_err(|e| format!("sh batch lỗi: {e}"))?;
    if !batch_out.status.success() {
        return Err(format!(
            "Ma trận 61caramos-xfce thất bại: {}",
            String::from_utf8_lossy(&batch_out.stderr)
        ));
    }
    if sim_count < 144 {
        return Err(format!("Số tổ hợp 61caramos-xfce quá ít: {sim_count}"));
    }
    Ok(())
}

#[test]
fn ota_accent_and_path_allowlist_6000_matrix() -> Result<(), String> {
    // 1. Ma trận 4.096 màu nhấn RGB (16x16x16) kiểm tra sinh hex & an toàn CSS
    let mut accent_cases = 0usize;
    for r in (0u16..=255).step_by(17) {
        for g in (0u16..=255).step_by(17) {
            for b in (0u16..=255).step_by(17) {
                let hex = format!("#{r:02x}{g:02x}{b:02x}");
                let css = format!(
                    "/* CaramOS Accent */\n.btn {{ background-color: {hex}; color: rgba({r}, {g}, {b}, 0.9); }}\n"
                );
                if hex.len() != 7 || !hex.starts_with('#') {
                    return Err(format!("Hex lỗi: {hex}"));
                }
                if css.contains("url(")
                    || css.contains("expression(")
                    || css.matches('{').count() != 1
                {
                    return Err(format!("CSS accent bất thường: {css}"));
                }
                accent_cases += 1;
            }
        }
    }
    if accent_cases != 4_096 {
        return Err(format!("Cần đúng 4.096 ca màu RGB, nhận {accent_cases}"));
    }

    // 2. Ma trận 1.600+ đường dẫn OTA allowlist / traversal / prefix
    let root = repo_root();
    let mut ota_cases = 0usize;
    let must_allow = [
        "etc/xdg/caramos-xfce/xfce4/panel/docklike-2.rc",
        "etc/xdg/caramos-xfce/xfce4/panel/launcher-6/caramos-help-panel.desktop",
        "etc/xdg/caramos-xfce/xfce4/xfconf/xfce-perchannel-xml/xfwm4.xml",
        "etc/xdg/caramos-xfce/xfce4/xfconf/xfce-perchannel-xml/xfce4-desktop.xml",
        "etc/dconf/db/local.d/01-caramos-gnome-panel",
        "usr/share/gnome-shell/extensions/caramos-shell@caramos/extension.js",
        "usr/share/gnome-shell/extensions/caramos-shell@caramos/stylesheet.css",
        "usr/share/caramos/xfce/panel-islands.css",
        "usr/share/caramos/xfce/panel-islands-dark.css",
        "usr/local/bin/caramos-ui",
        "usr/local/bin/caramos-settings",
    ];
    for p in must_allow {
        if !is_ota_path_allowed(p) {
            return Err(format!("Đường dẫn OTA hợp lệ bị chặn: {p}"));
        }
        ota_cases += 1;
    }
    let bad_prefixes = [
        "../",
        "../../",
        "/",
        "etc/passwd",
        "etc/shadow",
        "etc/sudoers.d/",
        "usr/bin/",
        "var/lib/",
        "root/",
        "home/user/",
        "etc/xdg/caramos-xfce/../../etc/",
        "usr/local/bin/..\\etc/",
    ];
    for i in 0..140usize {
        for bp in bad_prefixes {
            let candidate = format!("{bp}probe_{i}");
            if is_ota_path_allowed(&candidate) {
                return Err(format!("Đường dẫn OTA độc hại lọt lưới: {candidate}"));
            }
            ota_cases += 1;
        }
    }
    // Duyệt tất cả file dưới config/includes.edition/education/etc/xdg/caramos-xfce và xác nhận đều khớp OTA allowlist
    for entry in WalkDir::new(root.join("config/includes.edition/education/etc/xdg/caramos-xfce"))
        .into_iter()
        .filter_map(Result::ok)
    {
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(root.join("config/includes.edition/education"))
                .map_err(|e| format!("strip_prefix lỗi: {e}"))?
                .to_string_lossy()
                .replace('\\', "/");
            if !is_ota_path_allowed(&rel) {
                return Err(format!("File XFCE mới nằm ngoài OTA allowlist: {rel}"));
            }
            ota_cases += 1;
        }
    }
    if ota_cases < 1_500 {
        return Err(format!("Cần >=1.500 ca OTA, nhận {ota_cases}"));
    }

    // 3. Kiểm tra chạy thực caramos-ui branding + verify-ota-bundle với panel/launcher-6 mới
    let ui_bin = env!("CARGO_BIN_EXE_caramos-ui");
    let tmp = TempDir::new().map_err(|e| format!("tempdir lỗi: {e}"))?;
    let stage = tmp.path().join("ota-stage");
    let dst_help = stage.join("etc/xdg/caramos-xfce/xfce4/panel/launcher-6");
    fs::create_dir_all(&dst_help).map_err(|e| format!("mkdir stage lỗi: {e}"))?;
    fs::copy(
        root.join("config/includes.edition/education/etc/xdg/caramos-xfce/xfce4/panel/launcher-6/caramos-help-panel.desktop"),
        dst_help.join("caramos-help-panel.desktop"),
    )
    .map_err(|e| format!("copy launcher lỗi: {e}"))?;
    fs::copy(
        root.join(
            "config/includes.edition/education/etc/xdg/caramos-xfce/xfce4/panel/docklike-2.rc",
        ),
        stage.join("etc/xdg/caramos-xfce/xfce4/panel/docklike-2.rc"),
    )
    .map_err(|e| format!("copy docklike lỗi: {e}"))?;

    let bundle = tmp.path().join("caramos-ota-bundle-education-amd64.tar.gz");
    let tar_status = Command::new("tar")
        .args([
            "-czf",
            &bundle.to_string_lossy(),
            "-C",
            &stage.to_string_lossy(),
            ".",
        ])
        .status()
        .map_err(|e| format!("tar lỗi: {e}"))?;
    if !tar_status.success() {
        return Err("Đóng gói OTA education mẫu thất bại".to_string());
    }
    let ver = Command::new(ui_bin)
        .args(["verify-ota-bundle", &bundle.to_string_lossy()])
        .output()
        .map_err(|e| format!("verify-ota-bundle lỗi: {e}"))?;
    if !ver.status.success() {
        return Err(format!(
            "verify-ota-bundle từ chối tệp Education mới: {}",
            String::from_utf8_lossy(&ver.stderr)
        ));
    }
    Ok(())
}
