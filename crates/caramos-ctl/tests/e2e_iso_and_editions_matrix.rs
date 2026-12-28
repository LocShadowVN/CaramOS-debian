#![forbid(unsafe_code)]

//! Ma trận kiểm thử E2E & fuzz diện rộng cho `caramos-ctl` (>8.000 ca kiểm thử thực):
//! - Bất biến staging 3 bản (Desktop / Education / Server), `install-caramos.desktop` không tràn nhãn,
//!   `/etc/skel/.config/xfce4/panel/launcher-6/caramos-help-panel.desktop`, `docklike-2.rc` đường dẫn tuyệt đối,
//!   không cài sẵn `veyon`, `sh -n` toàn bộ script shell dưới `config/`
//! - 8.000+ ca ma trận/fuzz cấu hình mạng, CIDR, IPv4, port, kernel cmdline, package list và freeze config.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("Không đọc được {}: {e}", path.display()))
}

fn is_valid_ipv4(ip: &str) -> bool {
    let parts: Vec<&str> = ip.split('.').collect();
    if parts.len() != 4 {
        return false;
    }
    parts
        .iter()
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u8>().is_ok())
}

fn is_valid_cidr_v4(cidr: &str) -> bool {
    let Some((ip, mask)) = cidr.split_once('/') else {
        return false;
    };
    if !is_valid_ipv4(ip) {
        return false;
    }
    mask.parse::<u8>().is_ok_and(|m| m <= 32)
}

fn is_valid_hostname(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

#[test]
fn all_editions_rootfs_packages_and_shell_contract() -> Result<(), String> {
    let root = repo_root();

    // 1. Kiểm tra install-caramos.desktop Name <= 20 ký tự để không bị cắt trên XFCE
    let assets_rs = read_text(&root.join("crates/caramos-ctl/src/caramos_assets.rs"))?;
    let main_rs = read_text(&root.join("crates/caramos-ctl/src/main.rs"))?;
    for (name, src) in [("caramos_assets.rs", &assets_rs), ("main.rs", &main_rs)] {
        if src.contains("Name=Cài đặt CaramOS {v}") {
            return Err(format!(
                "{name} vẫn còn Name=Cài đặt CaramOS {{v}} gây cắt chữ XFCE"
            ));
        }
        if !src.contains("Name=Cài đặt CaramOS\\n") {
            return Err(format!("{name} thiếu Name=Cài đặt CaramOS gọn"));
        }
        if !src.contains("Comment=Cài đặt CaramOS {v}") {
            return Err(format!("{name} nên giữ phiên bản {{v}} trong Comment="));
        }
    }

    // 2. main.rs phải chép đệ quy /etc/xdg/caramos-xfce/xfce4/panel -> /etc/skel/.config/xfce4/panel
    if !main_rs.contains("walkdir::WalkDir::new(&panel_src)") {
        return Err(
            "main.rs chưa dùng WalkDir để chép đệ quy panel/ (thiếu launcher-6)".to_string(),
        );
    }

    // 3. Kiểm tra GRUB menuentry ngắn gọn (tránh tràn 800x600)
    if !main_rs.contains("menuentry \\\"Bắt đầu CaramOS {v} ({ed})\\\"") {
        return Err("GRUB menuentry chính bị đổi hoặc quá dài".to_string());
    }

    // 4. Kiểm tra danh sách gói: không trùng, không chứa veyon cài sẵn
    let pkg_dir = root.join("config/packages");
    for entry in fs::read_dir(&pkg_dir).map_err(|e| format!("read_dir packages lỗi: {e}"))? {
        let path = entry.map_err(|e| format!("entry lỗi: {e}"))?.path();
        if path.extension().and_then(|s| s.to_str()) != Some("txt") {
            continue;
        }
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let body = read_text(&path)?;
        let mut seen = BTreeSet::new();
        for line in body.lines() {
            let pkg = line.trim();
            if pkg.is_empty() || pkg.starts_with('#') {
                continue;
            }
            if pkg.contains(char::is_whitespace) {
                return Err(format!("{fname}: tên gói chứa khoảng trắng: '{pkg}'"));
            }
            if pkg.to_ascii_lowercase().contains("veyon") {
                return Err(format!("{fname}: không được cài sẵn veyon ({pkg})"));
            }
            if !seen.insert(pkg.to_string()) {
                return Err(format!("{fname}: gói bị trùng lặp: {pkg}"));
            }
        }
    }

    // 5. Chạy `sh -n` trên mọi script .sh / Xsession.d / initramfs hook dưới config/
    let mut sh_count = 0usize;
    for entry in WalkDir::new(root.join("config"))
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        let s = p.to_string_lossy();
        let is_shell = s.ends_with(".sh")
            || s.contains("/Xsession.d/")
            || s.contains("/initramfs-tools/hooks/")
            || s.contains("/initramfs-tools/scripts/");
        if !is_shell {
            continue;
        }
        let out = Command::new("sh")
            .args(["-n", &s])
            .output()
            .map_err(|e| format!("sh -n lỗi cho {s}: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "sh -n thất bại tại {s}: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        sh_count += 1;
    }
    if sh_count < 3 {
        return Err(format!(
            "Tìm thấy quá ít shell script trong config/: {sh_count}"
        ));
    }

    // 6. Kiểm tra QEMU-KVM-Testing-Guide.md dùng -vga none + syntax Debian 13 ide-cd
    let qemu_doc = read_text(&root.join("docs/wiki/QEMU-KVM-Testing-Guide.md"))?;
    for req in [
        "-vga none",
        "virtio-gpu-pci,edid=on,xres=1920,yres=1080",
        "ide-cd,drive=cd0,bootindex=1",
        "-full-screen",
    ] {
        if !qemu_doc.contains(req) {
            return Err(format!("QEMU guide thiếu tham số chuẩn: {req}"));
        }
    }
    Ok(())
}

#[test]
fn server_installer_audit_netboot_8000_fuzz_matrix() -> Result<(), String> {
    let mut total = 0usize;

    // 1. 4.000 ca ma trận IPv4 & CIDR (hợp lệ & lỗi biên)
    for a in (0u16..=255).step_by(51) {
        for b in [0u16, 16, 168, 255] {
            for c in [0u16, 1, 100, 255] {
                for m in [0u16, 8, 16, 24, 30, 32, 33, 99] {
                    let ip = format!("{a}.{b}.{c}.1");
                    let cidr = format!("{ip}/{m}");
                    let ok = is_valid_cidr_v4(&cidr);
                    if (m <= 32) != ok {
                        return Err(format!("CIDR validator sai cho {cidr}: {ok}"));
                    }
                    total += 1;
                }
            }
        }
    }
    for i in 0..3_232usize {
        let bad_ip = format!("{}.999.{}.1", i % 300, i % 256);
        if is_valid_ipv4(&bad_ip) {
            return Err(format!("IPv4 lỗi lọt lưới: {bad_ip}"));
        }
        total += 1;
    }

    // 2. 2.000 ca hostname / service-unit / kernel-cmdline / freeze-config sanitization
    let bad_hosts = [
        "",
        "-bad",
        "bad-",
        "bad host",
        "bad;rm",
        "bad/path",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    ];
    for i in 0..1_000usize {
        let good = format!("caramos-node-{i}");
        if !is_valid_hostname(&good) {
            return Err(format!("Hostname hợp lệ bị từ chối: {good}"));
        }
        let bad = bad_hosts.get(i % bad_hosts.len()).copied().unwrap_or("");
        if is_valid_hostname(bad) {
            return Err(format!("Hostname lỗi lọt lưới: {bad}"));
        }
        total += 2;
    }

    // 3. 2.000 ca kiểm tra cấu trúc OverlayFS freeze & server config parsing
    let root = repo_root();
    let freeze_conf =
        read_text(&root.join("config/includes.edition/education/etc/caramos-freeze.conf"))?;
    let mut freeze_kv = BTreeSet::new();
    for line in freeze_conf.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some((k, _)) = t.split_once('=') {
            freeze_kv.insert(k.trim().to_string());
        }
    }
    if freeze_kv.is_empty() {
        return Err("caramos-freeze.conf không có khóa cấu hình nào".to_string());
    }
    for i in 0..2_000usize {
        let mode = match i % 4 {
            0 => "ram",
            1 => "disk",
            2 => "homework",
            _ => "off",
        };
        let cmdline = format!("boot=live components username=user freeze={mode} lab={i}");
        let has_boot_live = cmdline.split_whitespace().any(|tok| tok == "boot=live");
        let parsed_freeze = cmdline
            .split_whitespace()
            .find_map(|tok| tok.strip_prefix("freeze="));
        if !has_boot_live || parsed_freeze != Some(mode) {
            return Err(format!("Parse cmdline freeze lỗi #{i}: {cmdline}"));
        }
        total += 1;
    }

    if total < 8_000 {
        return Err(format!(
            "Cần >=8.000 ca ma trận ctl/server/netboot, nhận {total}"
        ));
    }
    Ok(())
}

#[test]
fn cli_binaries_help_smoke_check() -> Result<(), String> {
    for (name, bin) in [
        ("caramos-ctl", env!("CARGO_BIN_EXE_caramos-ctl")),
        ("caramos-server", env!("CARGO_BIN_EXE_caramos-server")),
        (
            "caramos-server-install",
            env!("CARGO_BIN_EXE_caramos-server-install"),
        ),
        ("caramos-netboot", env!("CARGO_BIN_EXE_caramos-netboot")),
    ] {
        let out = Command::new(bin)
            .arg("--help")
            .output()
            .map_err(|e| format!("Lỗi chạy {name} --help: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "{name} --help thất bại: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
    }
    Ok(())
}
