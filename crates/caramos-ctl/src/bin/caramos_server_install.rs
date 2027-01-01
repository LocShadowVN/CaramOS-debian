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

use clap::{Parser, ValueEnum};
use serde::Deserialize;
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;
use thiserror::Error;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

const SYS_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";
const SQUASHFS_LIVE_PATH: &str = "/run/live/medium/live/filesystem.squashfs";

#[derive(Debug, Error)]
enum InstallError {
    #[error("Lỗi I/O ({context}): {source}")]
    Io {
        context: String,
        #[source]
        source: io::Error,
    },
    #[error("Dữ liệu nhập không hợp lệ: {0}")]
    InvalidInput(String),
    #[error("Lệnh hệ thống '{cmd}' thất bại (mã {code:?}): {detail}")]
    CommandFailed {
        cmd: String,
        code: Option<i32>,
        detail: String,
    },
    #[error("Đã hủy cài đặt theo yêu cầu người dùng.")]
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum RootFsKind {
    Ext4,
    Btrfs,
}

impl RootFsKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Ext4 => "ext4",
            Self::Btrfs => "btrfs",
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "caramos-server-install",
    version,
    about = "Trình cài đặt TUI thuần Rust cho CaramOS Server (Headless Debian 13)"
)]
struct Cli {
    /// Mô phỏng toàn bộ quy trình cài đặt mà không chạm vào phân vùng đĩa
    #[arg(long)]
    dry_run: bool,
    /// Đĩa đích (ví dụ /dev/vda hoặc /dev/nvme0n1)
    #[arg(long)]
    disk: Option<String>,
    /// Hệ thống tệp gốc (ext4 hoặc btrfs)
    #[arg(long, value_enum, default_value_t = RootFsKind::Ext4)]
    fs: RootFsKind,
    /// Tên máy chủ (hostname)
    #[arg(long)]
    hostname: Option<String>,
    /// Tên tài khoản quản trị (thuộc nhóm sudo)
    #[arg(long)]
    username: Option<String>,
    /// Khóa công khai SSH (ssh-ed25519 ... hoặc github:<user>)
    #[arg(long)]
    ssh_key: Option<String>,
    /// IPv4 tĩnh dạng CIDR (ví dụ 192.168.1.50/24); bỏ trống để dùng DHCP
    #[arg(long)]
    static_ip: Option<String>,
    /// Cổng mặc định khi dùng IPv4 tĩnh (ví dụ 192.168.1.1)
    #[arg(long)]
    gateway: Option<String>,
    /// Máy chủ DNS khi dùng IPv4 tĩnh (mặc định 1.1.1.1,8.8.8.8)
    #[arg(long)]
    dns: Option<String>,
    /// Xác nhận tự động (dùng cho cài đặt không tương tác / --dry-run)
    #[arg(long)]
    yes: bool,
    /// Đọc mật khẩu quản trị từ stdin (không echo) phục vụ cài đặt tự động --yes
    #[arg(long)]
    password_stdin: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct LsblkOutput {
    blockdevices: Vec<LsblkDevice>,
}

#[derive(Debug, Clone, Deserialize)]
struct LsblkDevice {
    name: String,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    tran: Option<String>,
    #[serde(rename = "type", default)]
    dev_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DiskCandidate {
    path: String,
    size_bytes: u64,
    model: String,
    transport: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StaticNetConfig {
    cidr: String,
    gateway: String,
    dns: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InstallPlan {
    disk: String,
    uefi: bool,
    boot_part: String,
    root_part: String,
    rootfs: RootFsKind,
    hostname: String,
    username: String,
    password: String,
    ssh_public_key: Option<String>,
    static_net: Option<StaticNetConfig>,
}

struct SttyEchoGuard {
    active: bool,
}

impl SttyEchoGuard {
    fn disable_echo() -> Self {
        let ok = Command::new("stty")
            .arg("-echo")
            .stdin(Stdio::inherit())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        Self { active: ok }
    }
}

impl Drop for SttyEchoGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = Command::new("stty")
                .arg("echo")
                .stdin(Stdio::inherit())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

struct TargetMountGuard {
    mounts: Vec<PathBuf>,
}

impl TargetMountGuard {
    fn new() -> Self {
        Self { mounts: Vec::new() }
    }

    fn mount_and_track(&mut self, args: &[&str], target: PathBuf) -> Result<(), InstallError> {
        run_checked("mount", args)?;
        self.mounts.push(target);
        Ok(())
    }

    fn unmount_all(&mut self) {
        let _ = Command::new("sync")
            .env("PATH", SYS_PATH)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        while let Some(mp) = self.mounts.pop() {
            let s = mp.to_string_lossy().to_string();
            let clean_ok = Command::new("umount")
                .args(["-R", &s])
                .env("PATH", SYS_PATH)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|st| st.success())
                .unwrap_or(false);
            if !clean_ok {
                let _ = Command::new("umount")
                    .args(["-lR", &s])
                    .env("PATH", SYS_PATH)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
        let _ = Command::new("sync")
            .env("PATH", SYS_PATH)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

impl Drop for TargetMountGuard {
    fn drop(&mut self) {
        self.unmount_all();
    }
}

fn run_checked(cmd: &str, args: &[&str]) -> Result<String, InstallError> {
    let out = Command::new(cmd)
        .args(args)
        .env("PATH", SYS_PATH)
        .output()
        .map_err(|e| InstallError::Io {
            context: format!("Chạy '{}'", cmd),
            source: e,
        })?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(InstallError::CommandFailed {
            cmd: format!("{} {}", cmd, args.join(" ")),
            code: out.status.code(),
            detail: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        })
    }
}

fn parse_lsblk_disks(
    json_raw: &str,
    exclude_disk: Option<&str>,
) -> Result<Vec<DiskCandidate>, InstallError> {
    let parsed: LsblkOutput = serde_json::from_str(json_raw).map_err(|e| {
        InstallError::InvalidInput(format!("Không phân tích được JSON lsblk: {}", e))
    })?;
    let mut disks = Vec::new();
    for dev in parsed.blockdevices {
        if dev.dev_type.as_deref() != Some("disk") {
            continue;
        }
        if dev.name.starts_with("loop")
            || dev.name.starts_with("zram")
            || dev.name.starts_with("sr")
        {
            continue;
        }
        let path = format!("/dev/{}", dev.name);
        if exclude_disk == Some(path.as_str()) {
            continue;
        }
        let size = dev.size.unwrap_or(0);
        if size < 4 * 1024 * 1024 * 1024 {
            continue;
        }
        disks.push(DiskCandidate {
            path,
            size_bytes: size,
            model: dev
                .model
                .unwrap_or_else(|| "Ổ đĩa".to_string())
                .trim()
                .to_string(),
            transport: dev
                .tran
                .unwrap_or_else(|| "disk".to_string())
                .trim()
                .to_string(),
        });
    }
    Ok(disks)
}

fn partition_path(disk: &str, part_num: u8) -> String {
    let needs_p = disk
        .chars()
        .last()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false);
    if needs_p {
        format!("{}p{}", disk, part_num)
    } else {
        format!("{}{}", disk, part_num)
    }
}

fn validate_hostname(raw: &str) -> Result<String, InstallError> {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() || s.len() > 63 || s.starts_with('-') || s.ends_with('-') {
        return Err(InstallError::InvalidInput(format!(
            "Hostname không hợp lệ: '{}'",
            raw
        )));
    }
    if !s
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(InstallError::InvalidInput(format!(
            "Hostname chỉ được chứa chữ thường, số và dấu '-': '{}'",
            raw
        )));
    }
    Ok(s)
}

fn validate_username(raw: &str) -> Result<String, InstallError> {
    let s = raw.trim().to_ascii_lowercase();
    let Some(first) = s.chars().next() else {
        return Err(InstallError::InvalidInput(
            "Tên người dùng không được trống".to_string(),
        ));
    };
    if !first.is_ascii_lowercase()
        || s.len() > 32
        || matches!(s.as_str(), "root" | "user" | "nobody" | "daemon")
        || !s
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'))
    {
        return Err(InstallError::InvalidInput(format!(
            "Tên tài khoản quản trị không hợp lệ: '{}'",
            raw
        )));
    }
    Ok(s)
}

fn validate_ipv4_addr(raw: &str) -> bool {
    let parts: Vec<&str> = raw.trim().split('.').collect();
    if parts.len() != 4 {
        return false;
    }
    parts.iter().all(|p| p.parse::<u8>().is_ok())
}

fn validate_ipv4_cidr(raw: &str) -> Result<String, InstallError> {
    let trimmed = raw.trim();
    let Some((ip, prefix_s)) = trimmed.split_once('/') else {
        return Err(InstallError::InvalidInput(format!(
            "CIDR phải có dạng IP/prefix (ví dụ 192.168.1.50/24), nhận: '{}'",
            raw
        )));
    };
    let prefix = prefix_s.parse::<u8>().unwrap_or(99);
    if !validate_ipv4_addr(ip) || prefix == 0 || prefix > 32 {
        return Err(InstallError::InvalidInput(format!(
            "Địa chỉ IPv4 CIDR không hợp lệ: '{}'",
            raw
        )));
    }
    Ok(trimmed.to_string())
}

fn validate_ssh_public_key(raw: &str) -> Result<String, InstallError> {
    let trimmed = raw.trim();
    let valid_prefix = [
        "ssh-ed25519 ",
        "ssh-rsa ",
        "ecdsa-sha2-nistp256 ",
        "sk-ssh-ed25519@openssh.com ",
    ]
    .iter()
    .any(|p| trimmed.starts_with(p));
    if !valid_prefix || trimmed.contains('\n') || trimmed.len() < 32 {
        return Err(InstallError::InvalidInput(
            "Khóa SSH công khai không hợp lệ (hỗ trợ ssh-ed25519, ssh-rsa, ecdsa-sha2-nistp256)"
                .to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

fn resolve_ssh_key_input(raw: &str) -> Result<Option<String>, InstallError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if let Some(gh_user) = trimmed.strip_prefix("github:") {
        let user = gh_user.trim();
        if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(InstallError::InvalidInput(format!(
                "Tên tài khoản GitHub không hợp lệ: '{}'",
                user
            )));
        }
        let url = format!("https://github.com/{}.keys", user);
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(15))
            .build();
        let resp = agent
            .get(&url)
            .set("User-Agent", "CaramOS-Server-Install/0.1")
            .call()
            .map_err(|e| InstallError::InvalidInput(format!("Không tải được {}: {}", url, e)))?;
        let mut body = Vec::new();
        resp.into_reader()
            .take(65_537)
            .read_to_end(&mut body)
            .map_err(|e| InstallError::Io {
                context: format!("Đọc phản hồi {}", url),
                source: e,
            })?;
        if body.len() > 65_536 {
            return Err(InstallError::InvalidInput(format!(
                "Phản hồi khóa SSH từ GitHub vượt giới hạn 64 KiB: '{}'",
                user
            )));
        }
        let text = String::from_utf8_lossy(&body);
        let mut valid_keys: Vec<String> = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Ok(k) = validate_ssh_public_key(line) {
                valid_keys.push(k);
            }
        }
        if valid_keys.is_empty() {
            return Err(InstallError::InvalidInput(format!(
                "Tài khoản GitHub '{}' chưa có khóa SSH công khai hợp lệ",
                user
            )));
        }
        return Ok(Some(valid_keys.join("\n")));
    }
    validate_ssh_public_key(trimmed).map(Some)
}

fn render_fstab(root_uuid: &str, efi_uuid: Option<&str>, rootfs: RootFsKind) -> String {
    let root_opts = match rootfs {
        RootFsKind::Ext4 => "errors=remount-ro",
        RootFsKind::Btrfs => "defaults,noatime,compress=zstd:1",
    };
    let mut out = format!(
        "# /etc/fstab — Tự tạo bởi CaramOS Server Installer\n\
         UUID={root}  /  {fs}  {opts}  0  1\n",
        root = root_uuid,
        fs = rootfs.as_str(),
        opts = root_opts,
    );
    if let Some(efi) = efi_uuid {
        out.push_str(&format!(
            "UUID={}  /boot/efi  vfat  umask=0077  0  1\n",
            efi
        ));
    }
    out
}

fn is_running_as_root() -> bool {
    if let Ok(raw) = fs::read_to_string("/proc/self/status") {
        for line in raw.lines() {
            if let Some(rest) = line.strip_prefix("Uid:") {
                if let Some(euid) = rest.split_whitespace().nth(1) {
                    return euid == "0";
                }
            }
        }
    }
    Command::new("id")
        .arg("-u")
        .env("PATH", SYS_PATH)
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim() == "0")
        .unwrap_or(false)
}

fn generate_nm_uuid(seed: &str) -> String {
    if let Ok(raw) = fs::read_to_string("/proc/sys/kernel/random/uuid") {
        let trimmed = raw.trim();
        if trimmed.len() == 36 {
            return trimmed.to_string();
        }
    }
    // Dự phòng tất định chuẩn UUID v4 cho môi trường kiểm thử / không có procfs
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(seed.as_bytes());
    let mut b = [0u8; 16];
    for (slot, byte) in b.iter_mut().zip(digest.iter().copied()) {
        *slot = byte;
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

fn render_nm_static_profile(net: &StaticNetConfig) -> String {
    let valid_dns: Vec<&str> = net
        .dns
        .split([',', ';', ' '])
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.parse::<Ipv4Addr>().is_ok())
        .collect();
    let uuid = generate_nm_uuid(&format!("{}:{}", net.cidr, net.gateway));
    let mut ipv4_block = format!(
        "[ipv4]\n\
         method=manual\n\
         address1={cidr},{gw}\n",
        cidr = net.cidr,
        gw = net.gateway,
    );
    if !valid_dns.is_empty() {
        ipv4_block.push_str(&format!(
            "dns={};\nignore-auto-dns=true\n",
            valid_dns.join(";")
        ));
    }
    format!(
        "[connection]\n\
         id=caramos-static\n\
         uuid={uuid}\n\
         type=ethernet\n\
         autoconnect=true\n\
         autoconnect-priority=100\n\n\
         {ipv4}\n\
         [ipv6]\n\
         method=auto\n",
        uuid = uuid,
        ipv4 = ipv4_block,
    )
}

fn format_gib(bytes: u64) -> String {
    let gib = (bytes as f64) / (1024.0 * 1024.0 * 1024.0);
    format!("{:.1} GiB", gib)
}

fn validate_dns_list(raw: &str) -> Result<String, InstallError> {
    let tokens: Vec<&str> = raw
        .split([',', ';', ' '])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if tokens.is_empty() {
        return Err(InstallError::InvalidInput(
            "Cần ít nhất một địa chỉ DNS IPv4 hợp lệ".to_string(),
        ));
    }
    for tok in &tokens {
        if !validate_ipv4_addr(tok) {
            return Err(InstallError::InvalidInput(format!(
                "Địa chỉ DNS IPv4 không hợp lệ: '{}'",
                tok
            )));
        }
    }
    Ok(tokens.join(","))
}

fn ensure_disk_not_mounted(disk: &str) -> Result<(), InstallError> {
    let out = match run_checked("lsblk", &["-ln", "-o", "MOUNTPOINTS", disk]) {
        Ok(s) => s,
        Err(_) => run_checked("lsblk", &["-ln", "-o", "MOUNTPOINT", disk])?,
    };
    let busy = out.lines().map(str::trim).any(|m| !m.is_empty());
    if busy {
        return Err(InstallError::InvalidInput(format!(
            "Ổ đĩa '{}' có phân vùng đang gắn (hoặc swap đang hoạt động). Hãy ngắt kết nối trước khi cài.",
            disk
        )));
    }
    Ok(())
}

fn prompt_raw_line(label: &str, trim_whitespace: bool) -> Result<String, InstallError> {
    let mut stdout = io::stdout();
    write!(stdout, "{}: ", label).map_err(|e| InstallError::Io {
        context: "In lời nhắc".to_string(),
        source: e,
    })?;
    stdout.flush().map_err(|e| InstallError::Io {
        context: "Flush stdout".to_string(),
        source: e,
    })?;
    let mut line = String::new();
    let n = io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| InstallError::Io {
            context: "Đọc bàn phím".to_string(),
            source: e,
        })?;
    if n == 0 {
        return Err(InstallError::Cancelled);
    }
    let clean = line.trim_end_matches(['\r', '\n']);
    if trim_whitespace {
        Ok(clean.trim().to_string())
    } else {
        Ok(clean.to_string())
    }
}

fn prompt_line(label: &str, default: Option<&str>) -> Result<String, InstallError> {
    let prompt_label = match default {
        Some(def) => format!("{} [{}]", label, def),
        None => label.to_string(),
    };
    let val = prompt_raw_line(&prompt_label, true)?;
    if val.is_empty() {
        Ok(default.unwrap_or("").to_string())
    } else {
        Ok(val)
    }
}

fn read_password_from_stdin() -> Result<String, InstallError> {
    let mut line = String::new();
    let n = io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| InstallError::Io {
            context: "Đọc mật khẩu từ stdin".to_string(),
            source: e,
        })?;
    if n == 0 {
        return Err(InstallError::InvalidInput(
            "Không nhận được mật khẩu qua stdin".to_string(),
        ));
    }
    let pass = line.trim_end_matches(['\r', '\n']).to_string();
    if pass.len() < 4 {
        return Err(InstallError::InvalidInput(
            "Mật khẩu tối thiểu 4 ký tự".to_string(),
        ));
    }
    Ok(pass)
}

fn prompt_password() -> Result<String, InstallError> {
    let _guard = SttyEchoGuard::disable_echo();
    let p1 = prompt_raw_line("Mật khẩu quản trị", false)?;
    println!();
    if p1.len() < 4 {
        return Err(InstallError::InvalidInput(
            "Mật khẩu tối thiểu 4 ký tự".to_string(),
        ));
    }
    let p2 = prompt_raw_line("Nhập lại mật khẩu", false)?;
    println!();
    if p1 != p2 {
        return Err(InstallError::InvalidInput(
            "Hai lần nhập mật khẩu không khớp".to_string(),
        ));
    }
    Ok(p1)
}

fn derive_disk_from_partition(src: &str) -> Option<String> {
    let trimmed = src
        .trim()
        .split_once('[')
        .map(|(head, _)| head)
        .unwrap_or_else(|| src.trim())
        .trim();
    let dev = trimmed.strip_prefix("/dev/")?;
    if dev.is_empty() || dev.contains('/') {
        return None;
    }
    if dev.starts_with("nvme")
        || dev.starts_with("mmcblk")
        || dev.starts_with("loop")
        || dev.starts_with("nbd")
        || dev.starts_with("md")
    {
        if let Some((base, part)) = dev.rsplit_once('p') {
            if !base.is_empty() && !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()) {
                return Some(format!("/dev/{}", base));
            }
        }
        return Some(format!("/dev/{}", dev));
    }
    Some(format!(
        "/dev/{}",
        dev.trim_end_matches(|c: char| c.is_ascii_digit())
    ))
}

fn detect_live_medium_disk() -> Option<String> {
    let src = run_checked("findmnt", &["-no", "SOURCE", "/run/live/medium"]).ok()?;
    let clean = src
        .trim()
        .split_once('[')
        .map(|(head, _)| head)
        .unwrap_or_else(|| src.trim())
        .trim();
    if !clean.starts_with("/dev/") {
        return None;
    }
    if let Ok(pk) = run_checked("lsblk", &["-ndo", "PKNAME", clean]) {
        if let Some(first) = pk.lines().next().map(str::trim).filter(|s| !s.is_empty()) {
            return Some(format!("/dev/{}", first));
        }
    }
    derive_disk_from_partition(clean)
}

fn build_install_plan(cli: &Cli) -> Result<InstallPlan, InstallError> {
    let uefi = Path::new("/sys/firmware/efi").is_dir();

    let disk = if let Some(ref d) = cli.disk {
        let trimmed = d.trim();
        if !trimmed.starts_with("/dev/") {
            return Err(InstallError::InvalidInput(format!(
                "Đường dẫn đĩa phải bắt đầu bằng /dev/: '{}'",
                trimmed
            )));
        }
        let canonical = fs::canonicalize(trimmed)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| trimmed.to_string());
        canonical
    } else {
        let live_disk = detect_live_medium_disk();
        let lsblk_json = run_checked(
            "lsblk",
            &["-J", "-b", "-d", "-o", "NAME,SIZE,MODEL,TRAN,TYPE"],
        )?;
        let disks = parse_lsblk_disks(&lsblk_json, live_disk.as_deref())?;
        if disks.is_empty() {
            return Err(InstallError::InvalidInput(
                "Không tìm thấy ổ đĩa đích phù hợp (>= 4 GiB)".to_string(),
            ));
        }
        println!("\n=== [1/4] Chọn ổ đĩa đích ===");
        for (i, d) in disks.iter().enumerate() {
            println!(
                "  [{}] {} — {} ({}, {})",
                i + 1,
                d.path,
                format_gib(d.size_bytes),
                d.model,
                d.transport
            );
        }
        let ans = prompt_line("Nhập số thứ tự ổ đĩa", Some("1"))?;
        let idx = ans
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
            .ok_or_else(|| {
                InstallError::InvalidInput(format!("Lựa chọn đĩa không hợp lệ: {}", ans))
            })?;
        disks
            .get(idx)
            .map(|d| d.path.clone())
            .ok_or_else(|| InstallError::InvalidInput("Số thứ tự ổ đĩa vượt phạm vi".to_string()))?
    };

    let hostname_raw = match cli.hostname {
        Some(ref h) => h.clone(),
        None if cli.yes => "caramos-server".to_string(),
        None => {
            println!("\n=== [2/4] Định danh & Tài khoản quản trị ===");
            prompt_line("Hostname máy chủ", Some("caramos-server"))?
        }
    };
    let hostname = validate_hostname(&hostname_raw)?;

    let username_raw = match cli.username {
        Some(ref u) => u.clone(),
        None if cli.yes => "admin".to_string(),
        None => prompt_line("Tên tài khoản sudo", Some("admin"))?,
    };
    let username = validate_username(&username_raw)?;

    let password = if cli.password_stdin {
        read_password_from_stdin()?
    } else if cli.dry_run && cli.yes {
        "dry-run-placeholder".to_string()
    } else {
        prompt_password()?
    };

    let ssh_raw = match cli.ssh_key {
        Some(ref k) => k.clone(),
        None if cli.yes => String::new(),
        None => {
            println!("\n=== [3/4] Khóa SSH & Mạng ===");
            prompt_line(
                "Khóa SSH công khai hoặc github:<user> (Enter để bỏ qua)",
                Some(""),
            )?
        }
    };
    let ssh_public_key = if cli.dry_run && ssh_raw.starts_with("github:") {
        Some(format!("(sẽ tải từ {})", ssh_raw))
    } else {
        resolve_ssh_key_input(&ssh_raw)?
    };

    let static_ip_raw = match cli.static_ip {
        Some(ref ip) => ip.clone(),
        None if cli.yes => String::new(),
        None => prompt_line(
            "IPv4 tĩnh CIDR (ví dụ 192.168.1.50/24; Enter = DHCP)",
            Some(""),
        )?,
    };
    let static_net = if static_ip_raw.trim().is_empty() {
        None
    } else {
        let cidr = validate_ipv4_cidr(&static_ip_raw)?;
        let gw = match cli.gateway {
            Some(ref g) => g.clone(),
            None if cli.yes => {
                return Err(InstallError::InvalidInput(
                    "Cần truyền --gateway khi dùng --static-ip với --yes".to_string(),
                ));
            }
            None => prompt_line("Gateway IPv4", Some("192.168.1.1"))?,
        };
        if !validate_ipv4_addr(&gw) {
            return Err(InstallError::InvalidInput(format!(
                "Gateway IPv4 không hợp lệ: '{}'",
                gw
            )));
        }
        let dns_raw = match cli.dns {
            Some(ref d) => d.clone(),
            None if cli.yes => "1.1.1.1,8.8.8.8".to_string(),
            None => prompt_line("DNS IPv4", Some("1.1.1.1,8.8.8.8"))?,
        };
        let dns = validate_dns_list(&dns_raw)?;
        Some(StaticNetConfig {
            cidr,
            gateway: gw.trim().to_string(),
            dns,
        })
    };

    let boot_part = partition_path(&disk, 1);
    let root_part = partition_path(&disk, 2);
    Ok(InstallPlan {
        disk,
        uefi,
        boot_part,
        root_part,
        rootfs: cli.fs,
        hostname,
        username,
        password,
        ssh_public_key,
        static_net,
    })
}

fn execute_install(plan: &InstallPlan, dry_run: bool, auto_yes: bool) -> Result<(), InstallError> {
    println!("\n========================================================");
    println!("  TÓM TẮT CÀI ĐẶT CARAMOS SERVER (DEBIAN 13 TRIXIE)");
    println!("========================================================");
    println!(
        "  • Chế độ firmware : {}",
        if plan.uefi {
            "UEFI (GPT + 512 MiB ESP)"
        } else {
            "Legacy BIOS (GPT + bios_grub)"
        }
    );
    println!(
        "  • Ổ đĩa đích      : {} (XÓA SẠCH TOÀN BỘ DỮ LIỆU)",
        plan.disk
    );
    println!("  • Phân vùng boot  : {}", plan.boot_part);
    println!(
        "  • Phân vùng gốc   : {} ({})",
        plan.root_part,
        plan.rootfs.as_str()
    );
    println!("  • Hostname        : {}", plan.hostname);
    println!("  • Tài khoản sudo  : {}", plan.username);
    println!(
        "  • Khóa SSH        : {}",
        if plan.ssh_public_key.is_some() {
            "Đã cấu hình"
        } else {
            "Đăng nhập mật khẩu SSH"
        }
    );
    println!(
        "  • Mạng            : {}",
        match plan.static_net {
            Some(ref n) => format!("Tĩnh {} (GW {}, DNS {})", n.cidr, n.gateway, n.dns),
            None => "DHCP tự động".to_string(),
        }
    );
    println!("  • Dịch vụ bật sẵn : OpenSSH (:22), Cockpit Web UI (:9090), UFW, fail2ban");
    println!("========================================================\n");

    if dry_run {
        println!("✔ [DRY-RUN] Kế hoạch cài đặt hợp lệ — không ghi lên đĩa.");
        return Ok(());
    }

    if !auto_yes {
        let confirm = prompt_line("Gõ chính xác YES để xóa ổ đĩa và cài đặt", Some("NO"))?;
        if confirm != "YES" {
            return Err(InstallError::Cancelled);
        }
    }

    if !Path::new(SQUASHFS_LIVE_PATH).is_file() {
        return Err(InstallError::InvalidInput(format!(
            "Không tìm thấy ảnh hệ thống Live '{}'. Hãy chạy từ USB/ISO Live.",
            SQUASHFS_LIVE_PATH
        )));
    }

    ensure_disk_not_mounted(&plan.disk)?;
    println!("▶ [1/5] Phân vùng GPT trên {}...", plan.disk);
    let _ = run_checked("wipefs", &["-af", &plan.disk]);
    run_checked("parted", &["-s", &plan.disk, "mklabel", "gpt"])?;
    if plan.uefi {
        run_checked(
            "parted",
            &["-s", &plan.disk, "mkpart", "ESP", "fat32", "1MiB", "513MiB"],
        )?;
        run_checked("parted", &["-s", &plan.disk, "set", "1", "esp", "on"])?;
        run_checked(
            "parted",
            &[
                "-s",
                &plan.disk,
                "mkpart",
                "CARAMOS_ROOT",
                plan.rootfs.as_str(),
                "513MiB",
                "100%",
            ],
        )?;
    } else {
        run_checked(
            "parted",
            &["-s", &plan.disk, "mkpart", "BIOSBOOT", "1MiB", "3MiB"],
        )?;
        run_checked("parted", &["-s", &plan.disk, "set", "1", "bios_grub", "on"])?;
        run_checked(
            "parted",
            &[
                "-s",
                &plan.disk,
                "mkpart",
                "CARAMOS_ROOT",
                plan.rootfs.as_str(),
                "3MiB",
                "100%",
            ],
        )?;
    }
    let _ = run_checked("partprobe", &[&plan.disk]);
    let _ = run_checked("udevadm", &["settle"]);

    println!("▶ [2/5] Định dạng phân vùng...");
    if plan.uefi {
        run_checked("mkfs.vfat", &["-F", "32", "-n", "EFI", &plan.boot_part])?;
    }
    match plan.rootfs {
        RootFsKind::Ext4 => {
            run_checked("mkfs.ext4", &["-F", "-L", "caramos", &plan.root_part])?;
        }
        RootFsKind::Btrfs => {
            run_checked("mkfs.btrfs", &["-f", "-L", "caramos", &plan.root_part])?;
        }
    }

    let target = PathBuf::from("/target");
    fs::create_dir_all(&target).map_err(|e| InstallError::Io {
        context: "Tạo /target".to_string(),
        source: e,
    })?;
    let mut guard = TargetMountGuard::new();
    guard.mount_and_track(&[&plan.root_part, "/target"], target.clone())?;

    println!("▶ [3/5] Giải nén hệ thống CaramOS Server vào /target...");
    run_checked("unsquashfs", &["-f", "-d", "/target", SQUASHFS_LIVE_PATH])?;

    if plan.uefi {
        let efi_mp = target.join("boot/efi");
        fs::create_dir_all(&efi_mp).map_err(|e| InstallError::Io {
            context: "Tạo /target/boot/efi".to_string(),
            source: e,
        })?;
        guard.mount_and_track(&[&plan.boot_part, "/target/boot/efi"], efi_mp)?;
    }

    println!("▶ [4/5] Cấu hình fstab, mạng, tài khoản & SSH...");
    let root_uuid = run_checked(
        "blkid",
        &["-p", "-s", "UUID", "-o", "value", &plan.root_part],
    )?;
    if root_uuid.trim().is_empty() {
        return Err(InstallError::InvalidInput(format!(
            "Không đọc được UUID phân vùng gốc '{}'",
            plan.root_part
        )));
    }
    let efi_uuid = if plan.uefi {
        let u = run_checked(
            "blkid",
            &["-p", "-s", "UUID", "-o", "value", &plan.boot_part],
        )?;
        if u.trim().is_empty() {
            return Err(InstallError::InvalidInput(format!(
                "Không đọc được UUID phân vùng EFI '{}'",
                plan.boot_part
            )));
        }
        Some(u)
    } else {
        None
    };
    let fstab = render_fstab(&root_uuid, efi_uuid.as_deref(), plan.rootfs);
    fs::write(target.join("etc/fstab"), fstab.as_bytes()).map_err(|e| InstallError::Io {
        context: "Ghi /target/etc/fstab".to_string(),
        source: e,
    })?;
    fs::write(
        target.join("etc/hostname"),
        format!("{}\n", plan.hostname).as_bytes(),
    )
    .map_err(|e| InstallError::Io {
        context: "Ghi /target/etc/hostname".to_string(),
        source: e,
    })?;
    let hosts = format!(
        "127.0.0.1 localhost\n127.0.1.1 {}\n::1 localhost ip6-localhost ip6-loopback\n",
        plan.hostname
    );
    fs::write(target.join("etc/hosts"), hosts.as_bytes()).map_err(|e| InstallError::Io {
        context: "Ghi /target/etc/hosts".to_string(),
        source: e,
    })?;

    if let Some(ref net) = plan.static_net {
        let nm_dir = target.join("etc/NetworkManager/system-connections");
        fs::create_dir_all(&nm_dir).map_err(|e| InstallError::Io {
            context: "Tạo thư mục NetworkManager".to_string(),
            source: e,
        })?;
        let nm_file = nm_dir.join("caramos-static.nmconnection");
        fs::write(&nm_file, render_nm_static_profile(net).as_bytes()).map_err(|e| {
            InstallError::Io {
                context: "Ghi cấu hình mạng tĩnh".to_string(),
                source: e,
            }
        })?;
        #[cfg(unix)]
        {
            let _ = fs::set_permissions(&nm_file, fs::Permissions::from_mode(0o600));
        }
    }

    for (src, rel, rbind, make_rslave) in [
        ("/dev", "dev", false, true),
        ("/dev/pts", "dev/pts", false, false),
        ("/proc", "proc", false, false),
        ("/sys", "sys", true, true),
    ] {
        let mp = target.join(rel);
        let _ = fs::create_dir_all(&mp);
        let mp_s = mp.to_string_lossy().to_string();
        if rbind {
            guard.mount_and_track(&["--rbind", src, &mp_s], mp)?;
        } else {
            guard.mount_and_track(&["--bind", src, &mp_s], mp)?;
        }
        if make_rslave {
            run_checked("mount", &["--make-rslave", &mp_s])?;
        }
    }
    // Gắn tmpfs sạch cho /target/run (KHÔNG bind /run của máy Live để tránh chroot gọi systemctl lên host!)
    let target_run = target.join("run");
    let _ = fs::create_dir_all(&target_run);
    let target_run_s = target_run.to_string_lossy().to_string();
    guard.mount_and_track(
        &[
            "-t",
            "tmpfs",
            "-o",
            "mode=0755,nosuid,nodev",
            "tmpfs",
            &target_run_s,
        ],
        target_run.clone(),
    )?;
    if Path::new("/run/udev").is_dir() {
        let target_udev = target_run.join("udev");
        let _ = fs::create_dir_all(&target_udev);
        let target_udev_s = target_udev.to_string_lossy().to_string();
        let _ = guard.mount_and_track(&["--bind", "/run/udev", &target_udev_s], target_udev);
    }

    run_checked(
        "chroot",
        &[
            "/target",
            "/usr/sbin/useradd",
            "-m",
            "-s",
            "/bin/bash",
            "-G",
            "sudo,adm,netdev",
            &plan.username,
        ],
    )?;
    let mut chpasswd_child = Command::new("chroot")
        .args(["/target", "/usr/sbin/chpasswd"])
        .env("PATH", SYS_PATH)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| InstallError::Io {
            context: "Khởi chạy chpasswd trong chroot".to_string(),
            source: e,
        })?;
    if let Some(mut stdin) = chpasswd_child.stdin.take() {
        writeln!(stdin, "{}:{}", plan.username, plan.password).map_err(|e| InstallError::Io {
            context: "Ghi mật khẩu tới chpasswd".to_string(),
            source: e,
        })?;
        drop(stdin);
    }
    let chpasswd_out = chpasswd_child
        .wait_with_output()
        .map_err(|e| InstallError::Io {
            context: "Chờ chpasswd hoàn tất".to_string(),
            source: e,
        })?;
    if !chpasswd_out.status.success() {
        return Err(InstallError::CommandFailed {
            cmd: "chroot /target /usr/sbin/chpasswd".to_string(),
            code: chpasswd_out.status.code(),
            detail: String::from_utf8_lossy(&chpasswd_out.stderr)
                .trim()
                .to_string(),
        });
    }

    // Tạo lại machine-id và bộ khóa SSH host key độc nhất cho máy chủ mới
    let _ = fs::write(target.join("etc/machine-id"), b"");
    let _ = fs::remove_file(target.join("var/lib/dbus/machine-id"));
    let _ = run_checked("chroot", &["/target", "/usr/bin/systemd-machine-id-setup"]);
    let target_ssh_dir = target.join("etc/ssh");
    if let Ok(rd) = fs::read_dir(&target_ssh_dir) {
        for entry in rd.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            if fname.starts_with("ssh_host_") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    run_checked("chroot", &["/target", "/usr/bin/ssh-keygen", "-A"])?;

    if let Some(ref key) = plan.ssh_public_key {
        let ssh_dir = target.join("home").join(&plan.username).join(".ssh");
        fs::create_dir_all(&ssh_dir).map_err(|e| InstallError::Io {
            context: "Tạo thư mục .ssh".to_string(),
            source: e,
        })?;
        let auth_keys = ssh_dir.join("authorized_keys");
        fs::write(&auth_keys, format!("{}\n", key).as_bytes()).map_err(|e| InstallError::Io {
            context: "Ghi authorized_keys".to_string(),
            source: e,
        })?;
        #[cfg(unix)]
        {
            fs::set_permissions(&ssh_dir, fs::Permissions::from_mode(0o700)).map_err(|e| {
                InstallError::Io {
                    context: "Đặt quyền 0700 cho .ssh".to_string(),
                    source: e,
                }
            })?;
            fs::set_permissions(&auth_keys, fs::Permissions::from_mode(0o600)).map_err(|e| {
                InstallError::Io {
                    context: "Đặt quyền 0600 cho authorized_keys".to_string(),
                    source: e,
                }
            })?;
        }
        let owner = format!("{u}:{u}", u = plan.username);
        let home_in_chroot = format!("/home/{}/.ssh", plan.username);
        run_checked(
            "chroot",
            &["/target", "/bin/chown", "-R", &owner, &home_in_chroot],
        )?;
    }

    println!("▶ [5/5] Gỡ gói Live, cài Bootloader & hoàn tất hệ thống...");
    let policy_rc = target.join("usr/sbin/policy-rc.d");
    let prev_policy_rc = fs::read(&policy_rc).ok();
    let _ = fs::write(&policy_rc, b"#!/bin/sh\nexit 101\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&policy_rc, fs::Permissions::from_mode(0o755));
    }
    match Command::new("chroot")
        .env("PATH", SYS_PATH)
        .env("DEBIAN_FRONTEND", "noninteractive")
        .env("LC_ALL", "C")
        .args([
            "/target",
            "/usr/bin/apt-get",
            "purge",
            "-y",
            "live-boot",
            "live-boot-initramfs-tools",
            "live-config",
            "live-config-systemd",
        ])
        .stdin(Stdio::null())
        .output()
    {
        Ok(out) if !out.status.success() => {
            eprintln!(
                "[caramos-server-install] Cảnh báo: apt-get purge gói live thoát mã {:?}: {}",
                out.status.code(),
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Err(e) => {
            eprintln!(
                "[caramos-server-install] Cảnh báo: không chạy được apt-get purge gói live: {e}"
            );
        }
        _ => {}
    }
    if target.join("usr/sbin/update-initramfs").is_file() {
        if let Ok(initrd_out) = Command::new("chroot")
            .env("PATH", SYS_PATH)
            .args(["/target", "/usr/sbin/update-initramfs", "-u"])
            .stdin(Stdio::null())
            .output()
        {
            if !initrd_out.status.success() {
                eprintln!(
                    "[caramos-server-install] Cảnh báo: update-initramfs -u thoát mã {:?}: {}",
                    initrd_out.status.code(),
                    String::from_utf8_lossy(&initrd_out.stderr).trim()
                );
            }
        }
    }
    if let Some(prev) = prev_policy_rc {
        let _ = fs::write(&policy_rc, prev);
    } else {
        let _ = fs::remove_file(&policy_rc);
    }
    let _ = run_checked("chroot", &["/target", "/usr/sbin/userdel", "-r", "user"]);
    let post_install_out = Command::new("chroot")
        .env("PATH", SYS_PATH)
        .env("CARAMOS_TARGET_DISK", &plan.disk)
        .args(["/target", "/usr/local/bin/caramos-ui", "post-install"])
        .output()
        .map_err(|e| InstallError::Io {
            context: "Chạy post-install trong chroot".to_string(),
            source: e,
        })?;
    if !post_install_out.status.success() {
        return Err(InstallError::CommandFailed {
            cmd: "chroot /target /usr/local/bin/caramos-ui post-install".to_string(),
            code: post_install_out.status.code(),
            detail: String::from_utf8_lossy(&post_install_out.stderr)
                .trim()
                .to_string(),
        });
    }

    guard.unmount_all();
    println!("\n✔ Đã cài đặt CaramOS Server hoàn tất! Hãy tháo USB cài đặt và chạy `sudo reboot`.");
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    println!("\n========================================================");
    println!("  CaramOS Server — Trình cài đặt Debian 13 (100% Rust)");
    println!("========================================================");

    if !cli.dry_run && !is_running_as_root() {
        eprintln!(
            "[caramos-server-install] Lỗi: Cần quyền quản trị (chạy `sudo caramos-server-install` hoặc truyền `--dry-run`)."
        );
        return ExitCode::FAILURE;
    }

    match build_install_plan(&cli).and_then(|plan| execute_install(&plan, cli.dry_run, cli.yes)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(InstallError::Cancelled) => {
            println!("Đã hủy cài đặt.");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("[caramos-server-install] Lỗi: {}", e);
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn lsblk_parser_filters_loop_small_and_live_disks() {
        let raw = r##"{
          "blockdevices": [
            {"name": "loop0", "size": 20000000000, "model": null, "tran": null, "type": "loop"},
            {"name": "sda", "size": 8000000000, "model": "USB Live", "tran": "usb", "type": "disk"},
            {"name": "vda", "size": 26843545600, "model": "VirtIO Disk", "tran": "virtio", "type": "disk"},
            {"name": "nvme0n1", "size": 512000000000, "model": "Samsung SSD", "tran": "nvme", "type": "disk"}
          ]
        }"##;
        let disks = parse_lsblk_disks(raw, Some("/dev/sda")).unwrap();
        assert_eq!(disks.len(), 2);
        assert_eq!(disks[0].path, "/dev/vda");
        assert_eq!(disks[1].path, "/dev/nvme0n1");
    }

    #[test]
    fn partition_naming_and_validators_work() {
        assert_eq!(partition_path("/dev/vda", 1), "/dev/vda1");
        assert_eq!(partition_path("/dev/vda", 2), "/dev/vda2");
        assert_eq!(partition_path("/dev/nvme0n1", 1), "/dev/nvme0n1p1");
        assert_eq!(partition_path("/dev/nvme0n1", 2), "/dev/nvme0n1p2");

        assert_eq!(validate_hostname("CaramOS-Srv01").unwrap(), "caramos-srv01");
        assert!(validate_hostname("-bad").is_err());
        assert_eq!(validate_username("Admin_1").unwrap(), "admin_1");
        assert!(validate_username("root").is_err());
        assert!(validate_username("user").is_err());
        assert!(validate_ipv4_cidr("192.168.1.50/24").is_ok());
        assert!(validate_ipv4_cidr("999.1.1.1/24").is_err());
        assert!(validate_ssh_public_key(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAITestKeyExample user@host"
        )
        .is_ok());
        assert!(validate_ssh_public_key("bad-key").is_err());
    }

    #[test]
    fn fstab_and_static_network_renderers_work() {
        let fstab = render_fstab("1111-2222", Some("ABCD-EF01"), RootFsKind::Btrfs);
        assert!(fstab.contains("UUID=1111-2222  /  btrfs  defaults,noatime,compress=zstd:1"));
        assert!(fstab.contains("UUID=ABCD-EF01  /boot/efi  vfat"));

        let nm = render_nm_static_profile(&StaticNetConfig {
            cidr: "10.0.0.10/24".to_string(),
            gateway: "10.0.0.1".to_string(),
            dns: "1.1.1.1,8.8.8.8".to_string(),
        });
        assert!(nm.contains("uuid="));
        assert!(nm.contains("method=manual"));
        assert!(nm.contains("address1=10.0.0.10/24,10.0.0.1"));
        assert!(nm.contains("dns=1.1.1.1;8.8.8.8;"));

        let nm_no_dns = render_nm_static_profile(&StaticNetConfig {
            cidr: "10.0.0.11/24".to_string(),
            gateway: "10.0.0.1".to_string(),
            dns: "  ".to_string(),
        });
        assert!(nm_no_dns.contains("uuid="));
        assert!(!nm_no_dns.contains("dns="));
    }

    #[test]
    fn dry_run_install_plan_succeeds_without_touching_disk() {
        let cli = Cli {
            dry_run: true,
            disk: Some("/dev/vda".to_string()),
            fs: RootFsKind::Ext4,
            hostname: Some("caramos-prod".to_string()),
            username: Some("sysadmin".to_string()),
            ssh_key: Some(
                "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAITestKeyExample admin@caramos".to_string(),
            ),
            static_ip: Some("192.168.10.20/24".to_string()),
            gateway: Some("192.168.10.1".to_string()),
            dns: Some("1.1.1.1".to_string()),
            yes: true,
            password_stdin: false,
        };
        let plan = build_install_plan(&cli).unwrap();
        assert_eq!(plan.root_part, "/dev/vda2");
        assert!(execute_install(&plan, true, true).is_ok());

        assert!(validate_dns_list("1.1.1.1,8.8.8.8").is_ok());
        assert!(validate_dns_list("1.1.1.256").is_err());
        assert!(validate_dns_list("").is_err());
    }

    #[test]
    fn yes_static_ip_requires_gateway_and_250k_validators_matrix() {
        let missing_gw = Cli {
            dry_run: true,
            disk: Some("/dev/vda".to_string()),
            fs: RootFsKind::Ext4,
            hostname: Some("srv-no-gw".to_string()),
            username: Some("admin".to_string()),
            ssh_key: None,
            static_ip: Some("10.0.0.5/24".to_string()),
            gateway: None,
            dns: None,
            yes: true,
            password_stdin: false,
        };
        assert!(build_install_plan(&missing_gw).is_err());

        assert_eq!(
            derive_disk_from_partition("/dev/nbd0p1"),
            Some("/dev/nbd0".to_string())
        );
        assert_eq!(
            derive_disk_from_partition("/dev/md0p2"),
            Some("/dev/md0".to_string())
        );
        assert_eq!(
            derive_disk_from_partition("/dev/sda1[/iso]"),
            Some("/dev/sda".to_string())
        );
        assert_eq!(derive_disk_from_partition("/dev/mapper/cryptroot"), None);

        let disks = ["/dev/sda", "/dev/vda", "/dev/nvme0n1", "/dev/mmcblk0"];
        let mut host = String::with_capacity(32);
        let mut cidr = String::with_capacity(32);
        for i in 0usize..250_000usize {
            let d = disks[i % disks.len()];
            let p = partition_path(d, ((i % 9) + 1) as u8);
            assert!(p.starts_with(d));
            use std::fmt::Write;
            if i & 3 == 0 {
                host.clear();
                let _ = write!(&mut host, "node-{}", i % 999);
                assert!(validate_hostname(&host).is_ok());
            } else if i & 3 == 1 {
                cidr.clear();
                let _ = write!(&mut cidr, "10.0.{}.{}/24", (i >> 8) & 255, (i % 253) + 1);
                assert!(validate_ipv4_cidr(&cidr).is_ok());
            }
        }
    }
}
