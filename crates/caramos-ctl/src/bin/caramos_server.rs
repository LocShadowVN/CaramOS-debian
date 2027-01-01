#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    unreachable_patterns,
    unused_must_use
)]

//! CaramOS Server Admin CLI (`caramos-server`) — 100% Pure Rust.
//!
//! Bộ công cụ quản trị tập trung cho **CaramOS Server (Debian 13 Headless)**:
//! - `status [--json]`: Tổng quan sức khỏe máy chủ (CPU load, RAM, Ổ đĩa, IP, SSH/Cockpit/UFW/Fail2ban/Podman).
//! - `firewall <status|allow-web|allow-lan-pxe|lockdown>`: Hồ sơ tường lửa UFW an toàn 1 lệnh.
//! - `storage`: Kiểm tra ổ đĩa, phân vùng & tình trạng SMART/NVMe.
//! - `backup <init|run|snapshots>`: Sao lưu mã hóa chống trùng lặp qua `restic`.
//! - `ota`: Kiểm tra cập nhật OTA của bản Server.

use clap::{Parser, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::process::{Command, ExitCode};
use std::time::Duration;

const SYS_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";
const OTA_RELEASES_API: &str =
    "https://api.github.com/repos/LocShadowVN/CaramOS-debian/releases?per_page=10";
const OTA_BACKUP_DIR: &str = "/var/lib/caramos/ota-backup/latest";
const MAX_OTA_BUNDLE_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, Parser)]
#[command(
    name = "caramos-server",
    version,
    about = "Trình quản trị máy chủ CaramOS Server (Debian 13 — 100% Rust)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Hiển thị bảng tổng quan sức khỏe máy chủ (CPU, RAM, Đĩa, Mạng, Dịch vụ)
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Áp dụng nhanh hồ sơ tường lửa UFW an toàn
    Firewall {
        #[arg(value_enum)]
        profile: FirewallProfile,
    },
    /// Kiểm tra danh sách ổ đĩa & sức khỏe SMART/NVMe
    Storage,
    /// Sao lưu dữ liệu mã hóa bằng Restic (`init`, `run`, `snapshots`)
    Backup {
        #[arg(value_enum)]
        action: BackupAction,
        /// Đường dẫn kho lưu trữ Restic (ví dụ `/mnt/backup/caramos`)
        #[arg(long)]
        repo: String,
        /// Các thư mục cần sao lưu (dùng với `run`)
        #[arg(long, default_values_t = vec!["/etc".to_string(), "/home".to_string(), "/var/lib/containers".to_string()])]
        paths: Vec<String>,
    },
    /// Kiểm tra, áp dụng hoặc hoàn tác OTA headless cho CaramOS Server
    Ota {
        #[arg(value_enum, default_value_t = OtaAction::Check)]
        action: OtaAction,
    },
    /// Kiểm toán bảo mật & sức khỏe hệ thống máy chủ (điểm 0–100, tùy chọn --fix / --json)
    Audit {
        #[arg(long)]
        json: bool,
        #[arg(long)]
        fix: bool,
    },
    /// In bảng chào đăng nhập SSH/Console thuần Rust (thay thế logic shell trong profile.d)
    Motd,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum OtaAction {
    Check,
    Apply,
    Rollback,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum FirewallProfile {
    /// Xem trạng thái UFW hiện tại
    Status,
    /// Mở thêm HTTP (80/tcp) & HTTPS (443/tcp) bên cạnh SSH/Cockpit
    AllowWeb,
    /// Mở cổng LAN PXE/iPXE (67,69,4011/udp & 8088/tcp) phục vụ `caramos-netboot`
    AllowLanPxe,
    /// Siết chặt về mặc định: chỉ cho phép SSH (22/tcp) và Cockpit (9090/tcp)
    Lockdown,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum BackupAction {
    Init,
    Run,
    Snapshots,
}

#[derive(Debug, Serialize)]
struct ServiceHealth {
    name: String,
    active: bool,
}

#[derive(Debug, Serialize)]
struct ServerStatusReport {
    version: String,
    edition: String,
    hostname: String,
    kernel: String,
    uptime_secs: u64,
    load_avg: String,
    mem_used_mib: u64,
    mem_total_mib: u64,
    ipv4_addrs: Vec<String>,
    services: Vec<ServiceHealth>,
}

fn cmd_stdout(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin)
        .env("PATH", SYS_PATH)
        .env("LC_ALL", "C")
        .env("LANGUAGE", "C")
        .args(args)
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    }
}

fn parse_meminfo_mib(raw: &str) -> (u64, u64) {
    let mut total_kib = 0u64;
    let mut avail_kib = 0u64;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kib = rest
                .split_whitespace()
                .next()
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kib = rest
                .split_whitespace()
                .next()
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(0);
        }
    }
    let used_kib = total_kib.saturating_sub(avail_kib);
    (used_kib / 1024, total_kib / 1024)
}

fn parse_uptime_secs(raw: &str) -> u64 {
    raw.split_whitespace()
        .next()
        .and_then(|v| v.parse::<f64>().ok())
        .map(|s| s.max(0.0) as u64)
        .unwrap_or(0)
}

fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3600;
    let mins = (secs % 3600) / 60;
    if days > 0 {
        format!("{} ngày {} giờ {} phút", days, hours, mins)
    } else if hours > 0 {
        format!("{} giờ {} phút", hours, mins)
    } else {
        format!("{} phút", mins)
    }
}

fn parse_primary_ipv4() -> Vec<String> {
    if let Some(route) = cmd_stdout("ip", &["-4", "route", "get", "1.1.1.1"]) {
        let mut iter = route.split_whitespace();
        while let Some(tok) = iter.next() {
            if tok == "src" {
                if let Some(ip) = iter.next() {
                    if ip.contains('.') && !ip.starts_with("127.") {
                        return vec![ip.to_string()];
                    }
                }
            }
        }
    }
    if let Some(json_raw) = cmd_stdout("ip", &["-j", "-4", "addr", "show"]) {
        if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(&json_raw) {
            let mut out = Vec::new();
            for item in arr {
                let ifname = item.get("ifname").and_then(|v| v.as_str()).unwrap_or("");
                if ifname == "lo"
                    || ifname.starts_with("cni")
                    || ifname.starts_with("podman")
                    || ifname.starts_with("docker")
                    || ifname.starts_with("veth")
                    || ifname.starts_with("virbr")
                {
                    continue;
                }
                if let Some(addrs) = item.get("addr_info").and_then(|v| v.as_array()) {
                    for a in addrs {
                        if let Some(ip) = a.get("local").and_then(|v| v.as_str()) {
                            if ip.contains('.') && !ip.starts_with("127.") {
                                out.push(ip.to_string());
                            }
                        }
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
    }
    cmd_stdout("hostname", &["-I"])
        .unwrap_or_default()
        .split_whitespace()
        .filter(|ip| ip.contains('.') && !ip.starts_with("127."))
        .map(ToString::to_string)
        .collect()
}

fn is_euid_root() -> bool {
    if let Ok(raw) = fs::read_to_string("/proc/self/status") {
        for line in raw.lines() {
            if let Some(rest) = line.strip_prefix("Uid:") {
                if let Some(euid) = rest.split_whitespace().nth(1) {
                    return euid == "0";
                }
            }
        }
    }
    false
}

fn detect_ssh_ports() -> Vec<u16> {
    let mut ports: Vec<u16> = Vec::new();
    if let Some(out) = cmd_stdout("sshd", &["-T"]) {
        for line in out.lines() {
            if let Some(rest) = line.trim().strip_prefix("port ") {
                if let Ok(p) = rest.trim().parse::<u16>() {
                    if p > 0 && !ports.contains(&p) {
                        ports.push(p);
                    }
                }
            }
        }
    }
    if ports.is_empty() {
        ports.push(22);
    }
    ports
}

fn collect_status() -> ServerStatusReport {
    let version = fs::read_to_string("/etc/caramos-version")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    let edition = fs::read_to_string("/etc/caramos-edition")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "server".to_string());
    let hostname = fs::read_to_string("/etc/hostname")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "caramos-server".to_string());
    let kernel = cmd_stdout("uname", &["-r"]).unwrap_or_else(|| "unknown".to_string());
    let uptime_secs = fs::read_to_string("/proc/uptime")
        .map(|s| parse_uptime_secs(&s))
        .unwrap_or(0);
    let load_avg = fs::read_to_string("/proc/loadavg")
        .ok()
        .map(|s| s.split_whitespace().take(3).collect::<Vec<_>>().join(" "))
        .unwrap_or_else(|| "0.00 0.00 0.00".to_string());
    let (mem_used_mib, mem_total_mib) = fs::read_to_string("/proc/meminfo")
        .map(|s| parse_meminfo_mib(&s))
        .unwrap_or((0, 0));
    let ipv4_addrs = parse_primary_ipv4();

    let watched = [
        "ssh.service",
        "cockpit.socket",
        "ufw.service",
        "fail2ban.service",
        "podman.socket",
        "unattended-upgrades.service",
    ];
    let services = watched
        .into_iter()
        .map(|unit| {
            let active = cmd_stdout("systemctl", &["is-active", unit])
                .map(|s| s == "active")
                .unwrap_or(false);
            ServiceHealth {
                name: unit.to_string(),
                active,
            }
        })
        .collect();

    ServerStatusReport {
        version,
        edition,
        hostname,
        kernel,
        uptime_secs,
        load_avg,
        mem_used_mib,
        mem_total_mib,
        ipv4_addrs,
        services,
    }
}

fn run_inherit(bin: &str, args: &[&str]) -> ExitCode {
    match Command::new(bin).env("PATH", SYS_PATH).args(args).status() {
        Ok(st) if st.success() => ExitCode::SUCCESS,
        Ok(st) => {
            eprintln!(
                "[caramos-server] Lệnh '{}' thoát với mã {}",
                bin,
                st.code().unwrap_or(1)
            );
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("[caramos-server] Không thể chạy '{}': {}", bin, e);
            ExitCode::FAILURE
        }
    }
}

fn render_ufw_commands_for_profile(profile: FirewallProfile) -> Vec<Vec<&'static str>> {
    match profile {
        FirewallProfile::Status => vec![vec!["status", "verbose"]],
        FirewallProfile::AllowWeb => vec![
            vec!["allow", "80/tcp", "comment", "HTTP"],
            vec!["allow", "443/tcp", "comment", "HTTPS"],
            vec!["status", "numbered"],
        ],
        FirewallProfile::AllowLanPxe => vec![
            vec!["allow", "67/udp", "comment", "CaramOS PXE DHCP"],
            vec!["allow", "69/udp", "comment", "CaramOS PXE TFTP"],
            vec!["allow", "4011/udp", "comment", "CaramOS Proxy-DHCP"],
            vec!["allow", "8088/tcp", "comment", "CaramOS Netboot HTTP"],
            vec!["status", "numbered"],
        ],
        FirewallProfile::Lockdown => vec![
            vec!["--force", "reset"],
            vec!["default", "deny", "incoming"],
            vec!["default", "allow", "outgoing"],
            vec!["allow", "22/tcp", "comment", "OpenSSH"],
            vec!["allow", "9090/tcp", "comment", "Cockpit Web UI"],
            vec!["--force", "enable"],
            vec!["status", "verbose"],
        ],
    }
}

fn run_firewall(profile: FirewallProfile) -> ExitCode {
    if !matches!(profile, FirewallProfile::Status) && !is_euid_root() {
        eprintln!("[caramos-server] Cần quyền root (sudo) để thay đổi cấu hình tường lửa UFW.");
        return ExitCode::FAILURE;
    }
    if matches!(profile, FirewallProfile::Lockdown) {
        let ssh_ports = detect_ssh_ports();
        let mut seq: Vec<Vec<String>> = vec![
            vec!["--force".into(), "reset".into()],
            vec!["default".into(), "deny".into(), "incoming".into()],
            vec!["default".into(), "allow".into(), "outgoing".into()],
        ];
        for p in ssh_ports {
            seq.push(vec![
                "allow".into(),
                format!("{}/tcp", p),
                "comment".into(),
                "OpenSSH".into(),
            ]);
        }
        seq.push(vec![
            "allow".into(),
            "9090/tcp".into(),
            "comment".into(),
            "Cockpit Web UI".into(),
        ]);
        seq.push(vec!["--force".into(), "enable".into()]);
        seq.push(vec!["status".into(), "verbose".into()]);
        for step in &seq {
            let refs: Vec<&str> = step.iter().map(String::as_str).collect();
            if run_inherit("ufw", &refs) != ExitCode::SUCCESS {
                return ExitCode::FAILURE;
            }
        }
        return ExitCode::SUCCESS;
    }
    for args in render_ufw_commands_for_profile(profile) {
        if run_inherit("ufw", &args) != ExitCode::SUCCESS {
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn run_storage() -> ExitCode {
    println!("\n=== Danh sách ổ đĩa & phân vùng ===");
    let _ = run_inherit(
        "lsblk",
        &["-o", "NAME,SIZE,FSTYPE,FSUSED,FSUSE%,MOUNTPOINTS,MODEL"],
    );
    if Path::new("/usr/sbin/smartctl").is_file() || Path::new("/usr/bin/smartctl").is_file() {
        println!("\n=== Quét nhanh sức khỏe SMART ===");
        if let Some(scan) = cmd_stdout("smartctl", &["--scan"]) {
            for line in scan.lines() {
                if let Some(dev) = line.split_whitespace().next() {
                    let health = cmd_stdout("smartctl", &["-H", dev])
                        .and_then(|out| {
                            out.lines()
                                .find(|l| {
                                    l.contains("overall-health") || l.contains("SMART Health")
                                })
                                .map(str::trim)
                                .map(ToString::to_string)
                        })
                        .unwrap_or_else(|| "Không đọc được (cần sudo)".to_string());
                    println!("  • {}: {}", dev, health);
                }
            }
        }
    }
    ExitCode::SUCCESS
}

fn validate_repo_arg(repo: &str) -> bool {
    let t = repo.trim();
    !t.is_empty() && !t.starts_with('-') && !t.contains('\0') && !t.contains('\n')
}

fn run_backup(action: BackupAction, repo: &str, paths: &[String]) -> ExitCode {
    if !validate_repo_arg(repo) {
        eprintln!("[caramos-server] Đường dẫn kho Restic không hợp lệ.");
        return ExitCode::FAILURE;
    }
    let mut args: Vec<String> = vec!["-r".to_string(), repo.trim().to_string()];
    match action {
        BackupAction::Init => args.push("init".to_string()),
        BackupAction::Snapshots => args.push("snapshots".to_string()),
        BackupAction::Run => {
            args.push("backup".to_string());
            args.push("--".to_string());
            let mut added = 0usize;
            for p in paths {
                if !p.contains('\0') && Path::new(p).exists() {
                    args.push(p.clone());
                    added += 1;
                }
            }
            if added == 0 {
                eprintln!("[caramos-server] Không có thư mục nguồn hợp lệ để sao lưu.");
                return ExitCode::FAILURE;
            }
        }
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run_inherit("restic", &refs)
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

fn sha256_file_hex(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(buf.get(..n)?);
    }
    Some(hex::encode(hasher.finalize()))
}

fn download_capped(
    agent: &ureq::Agent,
    url: &str,
    dst: &Path,
    max_bytes: u64,
) -> Result<(), String> {
    let resp = agent
        .get(url)
        .set("User-Agent", "caramos-server-ota/0.1")
        .call()
        .map_err(|e| format!("Tải {} thất bại: {}", url, e))?;
    let mut out = File::create(dst).map_err(|e| format!("Tạo {}: {}", dst.display(), e))?;
    let mut reader = resp.into_reader().take(max_bytes.saturating_add(1));
    let copied = std::io::copy(&mut reader, &mut out)
        .map_err(|e| format!("Ghi {}: {}", dst.display(), e))?;
    if copied > max_bytes {
        let _ = fs::remove_file(dst);
        return Err(format!("Tệp {} vượt giới hạn {} byte", url, max_bytes));
    }
    Ok(())
}

fn atomic_copy_executable(src: &Path, dst: &Path) -> Result<(), String> {
    let Some(parent) = dst.parent() else {
        return Err(format!("Đường dẫn đích không hợp lệ: {}", dst.display()));
    };
    let name = dst.file_name().and_then(|n| n.to_str()).unwrap_or("bin");
    let tmp = parent.join(format!(".{}.ota-tmp-{}", name, std::process::id()));
    let copy_res = fs::copy(src, &tmp).map_err(|e| format!("Sao chép '{}': {}", tmp.display(), e));
    if let Err(e) = copy_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(e) = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755)) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("Đặt quyền '{}': {}", tmp.display(), e));
        }
    }
    if let Err(e) = fs::rename(&tmp, dst) {
        let _ = fs::remove_file(&tmp);
        return Err(format!(
            "Đổi tên '{}' -> '{}': {}",
            tmp.display(),
            dst.display(),
            e
        ));
    }
    Ok(())
}

fn copy_dir_files_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dst).map_err(|e| format!("Tạo '{}': {}", dst.display(), e))?;
    let rd = fs::read_dir(src).map_err(|e| format!("Đọc '{}': {}", src.display(), e))?;
    for entry in rd.flatten() {
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if let Ok(meta) = fs::symlink_metadata(&p) {
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                copy_dir_files_recursive(&p, &target)?;
            } else if meta.is_file() {
                fs::copy(&p, &target).map_err(|e| format!("Sao lưu '{}': {}", p.display(), e))?;
            }
        }
    }
    Ok(())
}

fn backup_current_caramos_files() -> Result<(), String> {
    let backup = Path::new(OTA_BACKUP_DIR);
    let staging = Path::new("/var/lib/caramos/ota-backup/latest.new");
    let _ = fs::remove_dir_all(staging);
    let bin_bkp = staging.join("usr/local/bin");
    let etc_bkp = staging.join("etc");
    let ota_sys_bkp = staging.join("usr/share/caramos/ota-sys");
    fs::create_dir_all(&bin_bkp).map_err(|e| e.to_string())?;
    fs::create_dir_all(&etc_bkp).map_err(|e| e.to_string())?;
    if let Ok(rd) = fs::read_dir("/usr/local/bin") {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("caramos-") && entry.path().is_file() {
                if let Err(e) = fs::copy(entry.path(), bin_bkp.join(&name)) {
                    let _ = fs::remove_dir_all(staging);
                    return Err(format!("Sao lưu '{}': {}", name, e));
                }
            }
        }
    }
    for meta in ["caramos-version", "caramos-edition", "caramos-channel"] {
        let src = Path::new("/etc").join(meta);
        if src.is_file() {
            if let Err(e) = fs::copy(&src, etc_bkp.join(meta)) {
                let _ = fs::remove_dir_all(staging);
                return Err(format!("Sao lưu '{}': {}", meta, e));
            }
        }
    }
    if let Err(e) = copy_dir_files_recursive(Path::new("/usr/share/caramos/ota-sys"), &ota_sys_bkp)
    {
        let _ = fs::remove_dir_all(staging);
        return Err(e);
    }
    let old = Path::new("/var/lib/caramos/ota-backup/latest.old");
    let _ = fs::remove_dir_all(old);
    if backup.exists() {
        let _ = fs::rename(backup, old);
    }
    if let Err(e) = fs::rename(staging, backup) {
        if old.exists() {
            let _ = fs::rename(old, backup);
        }
        return Err(format!("Hoán đổi bản sao lưu OTA: {}", e));
    }
    let _ = fs::remove_dir_all(old);
    Ok(())
}

fn run_ota(action: OtaAction) -> ExitCode {
    match action {
        OtaAction::Check => run_inherit("/usr/local/bin/caramos-ui", &["ota"]),
        OtaAction::Rollback => {
            if !is_euid_root() {
                eprintln!("[caramos-server] Cần quyền root (sudo) để hoàn tác OTA.");
                return ExitCode::FAILURE;
            }
            let backup = Path::new(OTA_BACKUP_DIR);
            if !backup.is_dir() {
                eprintln!(
                    "[caramos-server] Chưa có bản sao lưu OTA nào tại {}",
                    OTA_BACKUP_DIR
                );
                return ExitCode::FAILURE;
            }
            let src_bin = backup.join("usr/local/bin");
            if let Ok(rd) = fs::read_dir(&src_bin) {
                for entry in rd.flatten() {
                    let dst = Path::new("/usr/local/bin").join(entry.file_name());
                    if let Err(e) = atomic_copy_executable(&entry.path(), &dst) {
                        eprintln!(
                            "[caramos-server] Khôi phục '{}' thất bại: {}",
                            dst.display(),
                            e
                        );
                        return ExitCode::FAILURE;
                    }
                }
            }
            for meta in ["caramos-version", "caramos-edition", "caramos-channel"] {
                let src = backup.join("etc").join(meta);
                if src.is_file() {
                    let _ = fs::copy(&src, Path::new("/etc").join(meta));
                }
            }
            let src_ota_sys = backup.join("usr/share/caramos/ota-sys");
            if src_ota_sys.is_dir() {
                let _ =
                    copy_dir_files_recursive(&src_ota_sys, Path::new("/usr/share/caramos/ota-sys"));
            }
            let _ = run_inherit("/usr/local/bin/caramos-ui", &["sync-ota-sys"]);
            let _ = run_inherit("systemctl", &["daemon-reload"]);
            println!("✔ Đã hoàn tác bản CaramOS Server trước đó.");
            ExitCode::SUCCESS
        }
        OtaAction::Apply => {
            if !is_euid_root() {
                eprintln!("[caramos-server] Cần quyền root (sudo) để áp dụng OTA.");
                return ExitCode::FAILURE;
            }
            let channel = fs::read_to_string("/etc/caramos-channel")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "testing".to_string());
            let want_stable = channel.eq_ignore_ascii_case("stable");
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(15))
                .timeout_read(Duration::from_secs(60))
                .build();
            let raw = match agent
                .get(OTA_RELEASES_API)
                .set("User-Agent", "caramos-server-ota/0.1")
                .set("Accept", "application/vnd.github+json")
                .call()
            {
                Ok(resp) => match resp.into_string() {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("[caramos-server] Lỗi đọc phản hồi API OTA: {}", e);
                        return ExitCode::FAILURE;
                    }
                },
                Err(e) => {
                    eprintln!("[caramos-server] Lỗi kết nối API OTA: {}", e);
                    return ExitCode::FAILURE;
                }
            };
            let releases: Vec<GhRelease> = match serde_json::from_str(&raw) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("[caramos-server] JSON OTA không hợp lệ: {}", e);
                    return ExitCode::FAILURE;
                }
            };
            let Some(rel) = releases
                .into_iter()
                .find(|r| !r.draft && (!want_stable || !r.prerelease))
            else {
                eprintln!(
                    "[caramos-server] Không tìm thấy bản phát hành cho kênh '{}'.",
                    channel
                );
                return ExitCode::FAILURE;
            };
            let bundle_name = "caramos-ota-bundle-server-amd64.tar.gz";
            let sha_name = "caramos-ota-bundle-server-amd64.tar.gz.sha256";
            let Some(bundle_asset) = rel.assets.iter().find(|a| a.name == bundle_name) else {
                eprintln!(
                    "[caramos-server] Bản {} chưa có gói {}.",
                    rel.tag_name, bundle_name
                );
                return ExitCode::FAILURE;
            };
            let Some(sha_asset) = rel.assets.iter().find(|a| a.name == sha_name) else {
                eprintln!(
                    "[caramos-server] Bản {} thiếu tệp kiểm tra {}.",
                    rel.tag_name, sha_name
                );
                return ExitCode::FAILURE;
            };
            let Ok(tmp) = tempfile::tempdir() else {
                eprintln!("[caramos-server] Không tạo được thư mục tạm OTA.");
                return ExitCode::FAILURE;
            };
            let bundle_path = tmp.path().join(bundle_name);
            let sha_path = tmp.path().join(sha_name);
            if let Err(e) = download_capped(
                &agent,
                &sha_asset.browser_download_url,
                &sha_path,
                64 * 1024,
            )
            .and_then(|()| {
                download_capped(
                    &agent,
                    &bundle_asset.browser_download_url,
                    &bundle_path,
                    MAX_OTA_BUNDLE_BYTES,
                )
            }) {
                eprintln!("[caramos-server] {}", e);
                return ExitCode::FAILURE;
            }
            let expected = fs::read_to_string(&sha_path)
                .ok()
                .and_then(|s| s.split_whitespace().next().map(|h| h.to_ascii_lowercase()))
                .unwrap_or_default();
            let actual = sha256_file_hex(&bundle_path).unwrap_or_default();
            if expected.len() != 64 || expected != actual {
                eprintln!(
                    "[caramos-server] Sai SHA-256 cho gói OTA (kỳ vọng {}, thực tế {}).",
                    expected, actual
                );
                return ExitCode::FAILURE;
            }
            let bundle_s = bundle_path.to_string_lossy().to_string();
            if run_inherit(
                "/usr/local/bin/caramos-ui",
                &["verify-ota-bundle", &bundle_s],
            ) != ExitCode::SUCCESS
            {
                return ExitCode::FAILURE;
            }
            let _ = run_inherit(
                "/usr/local/bin/caramos-ui",
                &["snapshot", "create", "--label", "pre-ota"],
            );
            if let Err(e) = backup_current_caramos_files() {
                eprintln!("[caramos-server] Không sao lưu được bản hiện tại: {}", e);
                return ExitCode::FAILURE;
            }
            if run_inherit(
                "tar",
                &[
                    "--no-same-owner",
                    "--unlink-first",
                    "-xzf",
                    &bundle_s,
                    "-C",
                    "/",
                ],
            ) != ExitCode::SUCCESS
            {
                eprintln!("[caramos-server] Giải nén OTA thất bại — có thể chạy `sudo caramos-server ota rollback`.");
                return ExitCode::FAILURE;
            }
            let _ = run_inherit("/usr/local/bin/caramos-ui", &["sync-ota-sys"]);
            let _ = run_inherit("systemctl", &["daemon-reload"]);
            println!("✔ Đã cập nhật CaramOS Server lên {}. Dùng `sudo caramos-server ota rollback` nếu cần hoàn tác.", rel.tag_name);
            ExitCode::SUCCESS
        }
    }
}

#[derive(Debug, Clone, Serialize)]
struct AuditCheck {
    id: &'static str,
    title: String,
    passed: bool,
    weight: u8,
    detail: String,
    remediation: String,
}

#[derive(Debug, Clone, Serialize)]
struct ServerAuditReport {
    score: u8,
    passed_count: usize,
    total_count: usize,
    checks: Vec<AuditCheck>,
}

struct ServerAuditInputs {
    ssh_permit_root_login: String,
    ssh_password_auth: String,
    ufw_active: bool,
    fail2ban_active: bool,
    unattended_active: bool,
    failed_units: Vec<String>,
    root_used_pct: Option<u8>,
    has_swap_or_zram: bool,
    oom_detected: bool,
}

fn evaluate_server_audit(inp: &ServerAuditInputs) -> ServerAuditReport {
    let root_login_ok = matches!(
        inp.ssh_permit_root_login.to_ascii_lowercase().as_str(),
        "no" | "prohibit-password" | "without-password"
    );
    let checks = vec![
        AuditCheck {
            id: "ssh_root",
            title: "Chặn đăng nhập root bằng mật khẩu SSH".into(),
            passed: root_login_ok,
            weight: 15,
            detail: format!("PermitRootLogin={}", inp.ssh_permit_root_login),
            remediation: "Đặt `PermitRootLogin prohibit-password` trong /etc/ssh/sshd_config.d/60-caramos-server.conf".into(),
        },
        AuditCheck {
            id: "ssh_key_only",
            title: "Khuyến nghị chỉ xác thực SSH bằng khóa công khai".into(),
            passed: inp.ssh_password_auth.eq_ignore_ascii_case("no"),
            weight: 10,
            detail: format!("PasswordAuthentication={}", inp.ssh_password_auth),
            remediation: "Sau khi thêm SSH key, đặt `PasswordAuthentication no` rồi reload ssh".into(),
        },
        AuditCheck {
            id: "ufw",
            title: "Tường lửa UFW đang bật".into(),
            passed: inp.ufw_active,
            weight: 20,
            detail: if inp.ufw_active { "active" } else { "inactive" }.into(),
            remediation: "Chạy `sudo caramos-server firewall lockdown`".into(),
        },
        AuditCheck {
            id: "fail2ban",
            title: "Fail2ban bảo vệ chống dò mật khẩu SSH".into(),
            passed: inp.fail2ban_active,
            weight: 15,
            detail: if inp.fail2ban_active { "active" } else { "inactive" }.into(),
            remediation: "Chạy `sudo systemctl enable --now fail2ban.service`".into(),
        },
        AuditCheck {
            id: "unattended",
            title: "Tự động vá bảo mật Debian (unattended-upgrades)".into(),
            passed: inp.unattended_active,
            weight: 10,
            detail: if inp.unattended_active { "active" } else { "inactive" }.into(),
            remediation: "Chạy `sudo systemctl enable --now unattended-upgrades.service`".into(),
        },
        AuditCheck {
            id: "systemd_failed",
            title: "Không có dịch vụ systemd bị lỗi".into(),
            passed: inp.failed_units.is_empty(),
            weight: 10,
            detail: if inp.failed_units.is_empty() {
                "0 unit failed".into()
            } else {
                inp.failed_units.join(", ")
            },
            remediation: "Kiểm tra `systemctl --failed` và `journalctl -xe`".into(),
        },
        AuditCheck {
            id: "disk_usage",
            title: "Dung lượng phân vùng gốc an toàn (< 85%)".into(),
            passed: inp.root_used_pct.map(|p| p < 85).unwrap_or(true),
            weight: 10,
            detail: inp
                .root_used_pct
                .map(|p| format!("Đã dùng {}%", p))
                .unwrap_or_else(|| "Không đo được".into()),
            remediation: "Dọn dẹp log/container bằng `journalctl --vacuum-time=7d` và `podman system prune`".into(),
        },
        AuditCheck {
            id: "swap_zram",
            title: "Có bộ nhớ swap/ZRAM bảo vệ OOM".into(),
            passed: inp.has_swap_or_zram,
            weight: 5,
            detail: if inp.has_swap_or_zram { "Đã bật" } else { "Chưa có" }.into(),
            remediation: "Kiểm tra dịch vụ `systemd-zram-setup@zram0`".into(),
        },
        AuditCheck {
            id: "oom_log",
            title: "Không có sự kiện OOM-killer trong boot hiện tại".into(),
            passed: !inp.oom_detected,
            weight: 5,
            detail: if inp.oom_detected { "Phát hiện OOM" } else { "Sạch" }.into(),
            remediation: "Tăng RAM/swap hoặc giới hạn bộ nhớ container Podman".into(),
        },
    ];
    let score: u8 = checks.iter().filter(|c| c.passed).map(|c| c.weight).sum();
    let passed_count = checks.iter().filter(|c| c.passed).count();
    let total_count = checks.len();
    ServerAuditReport {
        score,
        passed_count,
        total_count,
        checks,
    }
}

fn collect_audit_inputs() -> ServerAuditInputs {
    let mut ssh_permit_root_login = "unknown".to_string();
    let mut ssh_password_auth = "unknown".to_string();
    if let Some(sshd_t) = cmd_stdout("sshd", &["-T"]) {
        for line in sshd_t.lines() {
            if let Some(v) = line.trim().strip_prefix("permitrootlogin ") {
                ssh_permit_root_login = v.trim().to_string();
            } else if let Some(v) = line.trim().strip_prefix("passwordauthentication ") {
                ssh_password_auth = v.trim().to_string();
            }
        }
    }
    let ufw_active = cmd_stdout("ufw", &["status"])
        .is_some_and(|s| s.to_ascii_lowercase().contains("status: active"));
    let fail2ban_active =
        cmd_stdout("systemctl", &["is-active", "fail2ban.service"]).is_some_and(|s| s == "active");
    let unattended_active = cmd_stdout("systemctl", &["is-active", "unattended-upgrades.service"])
        .is_some_and(|s| s == "active");
    let failed_units: Vec<String> = cmd_stdout(
        "systemctl",
        &["--failed", "--no-legend", "--plain", "--no-pager"],
    )
    .unwrap_or_default()
    .lines()
    .filter_map(|l| l.split_whitespace().next().map(ToString::to_string))
    .collect();
    let root_used_pct = cmd_stdout("df", &["--output=pcent", "/"]).and_then(|s| {
        s.lines()
            .nth(1)
            .and_then(|v| v.trim().trim_end_matches('%').parse::<u8>().ok())
    });
    let has_swap_or_zram = fs::read_to_string("/proc/swaps")
        .map(|s| s.lines().count() > 1)
        .unwrap_or(false);
    let oom_detected = cmd_stdout("journalctl", &["-k", "-b", "--no-pager", "-q"])
        .is_some_and(|s| s.contains("Out of memory:") || s.contains("Killed process"));
    ServerAuditInputs {
        ssh_permit_root_login,
        ssh_password_auth,
        ufw_active,
        fail2ban_active,
        unattended_active,
        failed_units,
        root_used_pct,
        has_swap_or_zram,
        oom_detected,
    }
}

fn run_audit(json: bool, fix: bool) -> ExitCode {
    if !is_euid_root() && !json && !fix {
        eprintln!(
            "[caramos-server] Lưu ý: chạy không có quyền root (sudo) nên kiểm tra `sshd -T` và `ufw status` có thể báo thiếu chính xác. Khuyên dùng `sudo caramos-server audit`."
        );
    }
    if fix {
        if !is_euid_root() {
            eprintln!("[caramos-server] Cần quyền root (sudo) để chạy `audit --fix`.");
            return ExitCode::FAILURE;
        }
        let inp = collect_audit_inputs();
        if !inp.ufw_active {
            let _ = run_firewall(FirewallProfile::Lockdown);
        }
        if !inp.fail2ban_active {
            let _ = run_inherit("systemctl", &["enable", "--now", "fail2ban.service"]);
        }
        if !inp.unattended_active {
            let _ = run_inherit(
                "systemctl",
                &["enable", "--now", "unattended-upgrades.service"],
            );
        }
    }
    let rep = evaluate_server_audit(&collect_audit_inputs());
    if json {
        if let Ok(txt) = serde_json::to_string_pretty(&rep) {
            println!("{}", txt);
        }
    } else {
        println!(
            "\n  CaramOS Server Security & Health Audit — Điểm: {}/100 ({}/{} đạt)\n",
            rep.score, rep.passed_count, rep.total_count
        );
        for c in &rep.checks {
            let tag = if c.passed {
                "\x1b[1;32m[ĐẠT]\x1b[0m"
            } else {
                "\x1b[1;31m[CẦN SỬA]\x1b[0m"
            };
            println!("  {} {} ({})", tag, c.title, c.detail);
            if !c.passed {
                println!("         -> Gợi ý: {}", c.remediation);
            }
        }
        println!();
    }
    ExitCode::SUCCESS
}

fn render_server_motd(
    version: &str,
    user: &str,
    ip: Option<&str>,
    is_live: bool,
    mem_used_mib: u64,
    mem_total_mib: u64,
    uptime_secs: u64,
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "\n\x1b[1;33m  CaramOS {} — Server (Debian 13 Trixie · 100% Rust)\x1b[0m\n",
        version
    ));
    if let Some(addr) = ip.filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!(
            "  • Địa chỉ IP:       \x1b[1;32m{}\x1b[0m\n",
            addr
        ));
        out.push_str(&format!("  • SSH:              ssh {}@{}\n", user, addr));
        out.push_str(&format!(
            "  • Cockpit Web UI:   https://{}:9090 (Storage · Network · Podman)\n",
            addr
        ));
    }
    if mem_total_mib > 0 {
        out.push_str(&format!(
            "  • RAM & Hoạt động:  {} / {} MiB · Uptime {}\n",
            mem_used_mib,
            mem_total_mib,
            format_uptime(uptime_secs)
        ));
    }
    if is_live {
        out.push_str("  • Cài lên ổ cứng:   \x1b[1;36msudo caramos-server-install\x1b[0m\n");
    } else {
        out.push_str("  • Quản trị nhanh:   caramos-server status | firewall | storage | backup\n");
        out.push_str("  • Phát cài qua LAN: sudo caramos-netboot serve --iso <file.iso>\n");
        out.push_str("  • Kiểm tra OTA:     caramos-server ota\n");
    }
    out
}

fn run_motd() -> ExitCode {
    let rep = collect_status();
    let user = std::env::var("USER")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "user".to_string());
    let is_live = fs::read_to_string("/proc/cmdline")
        .map(|s| s.split_whitespace().any(|tok| tok == "boot=live"))
        .unwrap_or(false);
    let rendered = render_server_motd(
        &rep.version,
        &user,
        rep.ipv4_addrs.first().map(String::as_str),
        is_live,
        rep.mem_used_mib,
        rep.mem_total_mib,
        rep.uptime_secs,
    );
    println!("{}", rendered);
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Commands::Status { json } => {
            let rep = collect_status();
            if json {
                if let Ok(txt) = serde_json::to_string_pretty(&rep) {
                    println!("{}", txt);
                }
            } else {
                println!(
                    "\n\x1b[1;33m  CaramOS {} ({}) — {}\x1b[0m",
                    rep.version, rep.edition, rep.hostname
                );
                println!("  • Nhân Linux    : {}", rep.kernel);
                println!("  • Thời gian chạy: {}", format_uptime(rep.uptime_secs));
                println!("  • Tải CPU       : {}", rep.load_avg);
                println!(
                    "  • Bộ nhớ RAM    : {} MiB / {} MiB",
                    rep.mem_used_mib, rep.mem_total_mib
                );
                if let Some(ip) = rep.ipv4_addrs.first() {
                    println!("  • Địa chỉ IPv4  : {}", rep.ipv4_addrs.join(", "));
                    println!("  • Cockpit Web   : https://{}:9090", ip);
                }
                println!("  • Dịch vụ lõi   :");
                for svc in &rep.services {
                    let badge = if svc.active {
                        "\x1b[1;32m[HOẠT ĐỘNG]\x1b[0m"
                    } else {
                        "\x1b[1;31m[TẮT]\x1b[0m"
                    };
                    println!("      - {:<28} {}", svc.name, badge);
                }
                println!();
            }
            ExitCode::SUCCESS
        }
        Commands::Firewall { profile } => run_firewall(profile),
        Commands::Storage => run_storage(),
        Commands::Backup {
            action,
            repo,
            paths,
        } => run_backup(action, &repo, &paths),
        Commands::Ota { action } => run_ota(action),
        Commands::Audit { json, fix } => run_audit(json, fix),
        Commands::Motd => run_motd(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn parses_meminfo_uptime_and_firewall_profiles() {
        let mem =
            "MemTotal:       4096000 kB\nMemFree:        1024000 kB\nMemAvailable:   2048000 kB\n";
        assert_eq!(parse_meminfo_mib(mem), (2000, 4000));
        assert_eq!(parse_uptime_secs("90061.42 12345.00\n"), 90061);
        assert_eq!(format_uptime(90061), "1 ngày 1 giờ 1 phút");

        let pxe_cmds = render_ufw_commands_for_profile(FirewallProfile::AllowLanPxe);
        assert!(pxe_cmds.iter().any(|c| c.contains(&"4011/udp")));
        assert!(pxe_cmds.iter().any(|c| c.contains(&"8088/tcp")));

        let lock_cmds = render_ufw_commands_for_profile(FirewallProfile::Lockdown);
        assert!(lock_cmds.iter().any(|c| c.contains(&"22/tcp")));
        assert!(lock_cmds.iter().any(|c| c.contains(&"9090/tcp")));

        assert!(validate_repo_arg("/mnt/backup/caramos"));
        assert!(!validate_repo_arg("--evil"));

        let motd = render_server_motd(
            "0.1.2-testing.3",
            "admin",
            Some("10.0.0.5"),
            false,
            320,
            4096,
            3660,
        );
        assert!(motd.contains("10.0.0.5"));
        assert!(motd.contains("https://10.0.0.5:9090"));
        assert!(motd.contains("caramos-server status"));
        let motd_live = render_server_motd("0.1.2-testing.3", "user", None, true, 250, 4096, 60);
        assert!(motd_live.contains("sudo caramos-server-install"));
    }

    #[test]
    fn evaluates_server_audit_score_and_findings() {
        let hardened = evaluate_server_audit(&ServerAuditInputs {
            ssh_permit_root_login: "prohibit-password".to_string(),
            ssh_password_auth: "no".to_string(),
            ufw_active: true,
            fail2ban_active: true,
            unattended_active: true,
            failed_units: Vec::new(),
            root_used_pct: Some(32),
            has_swap_or_zram: true,
            oom_detected: false,
        });
        assert_eq!(hardened.score, 100);
        assert_eq!(hardened.passed_count, hardened.total_count);

        let weak = evaluate_server_audit(&ServerAuditInputs {
            ssh_permit_root_login: "yes".to_string(),
            ssh_password_auth: "yes".to_string(),
            ufw_active: false,
            fail2ban_active: false,
            unattended_active: false,
            failed_units: vec!["nginx.service".to_string()],
            root_used_pct: Some(92),
            has_swap_or_zram: false,
            oom_detected: true,
        });
        assert_eq!(weak.score, 0);
        assert_eq!(weak.passed_count, 0);
    }
}
