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

//! CaramOS LAN PXE/iPXE Netboot Server (`caramos-netboot`) — 100% Rust Headless Backend.
//!
//! Dùng chung cho cả **CaramOS Education** (phòng máy trường học) và **CaramOS Server**:
//! - Chạy `dnsmasq` ở chế độ **Proxy-DHCP** (`--port=0 --dhcp-range=<ip>,proxy`) -> không xung đột
//!   với Router/DHCP có sẵn của nhà trường hoặc doanh nghiệp.
//! - Hỗ trợ đồng thời máy tính cũ **Legacy BIOS (undionly.kpxe)** và máy mới **UEFI x64 (ipxe.efi)**.
//! - Tích hợp máy chủ HTTP 1.1 đa luồng viết thuần bằng Rust (hỗ trợ `GET`, `HEAD`, `Range`) để
//!   phát trực tiếp `vmlinuz`, `initrd.img`, `filesystem.squashfs`, `boot.ipxe` và `lab-config.json`
//!   qua mạng LAN Gigabit mà không cần cắm USB từng máy.

use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use thiserror::Error;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

const SYS_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";
const LIVE_MEDIUM_DIR: &str = "/run/live/medium/live";
const MAX_HTTP_WORKERS: usize = 64;

#[derive(Debug, Error)]
enum NetbootError {
    #[error("Lỗi I/O ({context}): {source}")]
    Io {
        context: String,
        #[source]
        source: io::Error,
    },
    #[error("Tham số không hợp lệ: {0}")]
    InvalidInput(String),
    #[error("Thiếu thành phần hệ thống: {0}")]
    MissingDependency(String),
    #[error("Lệnh '{cmd}' thất bại: {detail}")]
    CommandFailed { cmd: String, detail: String },
}

#[derive(Debug, Parser)]
#[command(
    name = "caramos-netboot",
    version,
    about = "Máy chủ cài đặt CaramOS đồng loạt qua mạng LAN (PXE/iPXE Proxy-DHCP + HTTP thuần Rust)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Liệt kê các card mạng LAN IPv4 đang hoạt động (hỗ trợ `--json`)
    DetectInterfaces {
        #[arg(long)]
        json: bool,
    },
    /// Kiểm tra các tệp PXE/iPXE (`dnsmasq`, `ipxe.efi`, `undionly.kpxe`)
    CheckDeps,
    /// Chạy máy chủ Proxy-DHCP + TFTP + HTTP phát ảnh CaramOS qua mạng LAN
    Serve {
        /// Tên card mạng LAN (ví dụ `enp3s0`; bỏ trống để tự chọn card Ethernet đầu tiên)
        #[arg(long)]
        iface: Option<String>,
        /// Đường dẫn tệp ISO CaramOS cần phát cài qua LAN
        #[arg(long)]
        iso: Option<PathBuf>,
        /// Dùng trực tiếp ảnh Live đang khởi động tại `/run/live/medium/live`
        #[arg(long)]
        from_live: bool,
        /// Cổng HTTP truyền tải squashfs/kernel (mặc định 8088)
        #[arg(long, default_value_t = 8088)]
        port: u16,
        /// Tiền tố tên máy học sinh (ví dụ `phongmay-`)
        #[arg(long, default_value = "phongmay-")]
        lab_prefix: String,
        /// Gợi ý bật tự động Đóng băng ổ đĩa sau khi cài đặt phòng máy
        #[arg(long)]
        auto_freeze: bool,
        /// Chế độ kiểm thử: sinh cấu hình iPXE/dnsmasq nhưng không mở cổng thật
        #[arg(long)]
        dry_run: bool,
        /// Tự động tắt máy chủ sạch sẽ (dừng dnsmasq & dọn tệp tạm) khi stdin đóng (dùng cho GUI)
        #[arg(long)]
        stop_on_stdin_eof: bool,
        /// Chỉ chạy máy chủ HTTP LAN (bỏ qua dnsmasq/TFTP/root — dùng cho kiểm thử loopback & chuyển tiếp)
        #[arg(long)]
        http_only: bool,
        /// Địa chỉ lắng nghe HTTP (mặc định `0.0.0.0`; truyền `127.0.0.1` khi test loopback)
        #[arg(long, default_value = "0.0.0.0")]
        bind_addr: String,
        /// Thư mục `live` có sẵn (`vmlinuz`, `initrd.img`, `filesystem.squashfs`) không cần gắn ISO
        #[arg(long)]
        live_dir: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LanInterface {
    pub name: String,
    pub ipv4: String,
    pub prefix_len: u8,
    pub is_wireless: bool,
}

#[derive(Debug, Deserialize)]
struct IpAddrEntry {
    ifname: String,
    #[serde(default)]
    operstate: String,
    #[serde(default)]
    addr_info: Vec<IpAddrInfo>,
}

#[derive(Debug, Deserialize)]
struct IpAddrInfo {
    family: String,
    local: String,
    prefixlen: u8,
}

fn parse_ip_json_interfaces(raw: &str) -> Vec<LanInterface> {
    let Ok(entries) = serde_json::from_str::<Vec<IpAddrEntry>>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in entries {
        if e.ifname == "lo"
            || e.ifname.starts_with("docker")
            || e.ifname.starts_with("podman")
            || e.ifname.starts_with("virbr")
            || e.ifname.starts_with("veth")
            || e.ifname.starts_with("br-")
        {
            continue;
        }
        if !matches!(e.operstate.as_str(), "UP" | "UNKNOWN") {
            continue;
        }
        for info in e.addr_info {
            if info.family == "inet" && info.local.parse::<Ipv4Addr>().is_ok() {
                let is_wireless = e.ifname.starts_with("wl");
                out.push(LanInterface {
                    name: e.ifname.clone(),
                    ipv4: info.local,
                    prefix_len: info.prefixlen,
                    is_wireless,
                });
                break;
            }
        }
    }
    // Ưu tiên card mạng dây (Ethernet) lên trước Wi-Fi
    out.sort_by_key(|i| (i.is_wireless, i.name.clone()));
    out
}

fn detect_lan_interfaces() -> Vec<LanInterface> {
    let Ok(out) = Command::new("ip")
        .env("PATH", SYS_PATH)
        .args(["-j", "addr", "show"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_ip_json_interfaces(&String::from_utf8_lossy(&out.stdout))
}

fn validate_lab_prefix(raw: &str) -> Result<String, NetbootError> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty()
        || trimmed.len() > 32
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(NetbootError::InvalidInput(format!(
            "Tiền tố tên máy '{}' không hợp lệ (chỉ dùng chữ thường a-z, số 0-9 và '-')",
            raw
        )));
    }
    Ok(trimmed)
}

fn render_boot_ipxe(
    server_ip: &str,
    http_port: u16,
    lab_prefix: &str,
    auto_freeze: bool,
) -> String {
    let base = format!("http://{}:{}", server_ip, http_port);
    let freeze_arg = if auto_freeze {
        " caramos.lab.autofreeze=1"
    } else {
        ""
    };
    format!(
        "#!ipxe\n\
         echo ========================================================\n\
         echo   CaramOS LAN PXE/iPXE Installer — {base}\n\
         echo ========================================================\n\
         set base {base}\n\
         kernel ${{base}}/live/vmlinuz boot=live components fetch=${{base}}/live/filesystem.squashfs username=user hostname={prefix}${{mac:hexraw}} locales=vi_VN.UTF-8 timezone=Asia/Ho_Chi_Minh keyboard-layouts=us caramos.lab.config=${{base}}/lab-config.json{freeze} quiet splash initrd=initrd.img\n\
         initrd ${{base}}/live/initrd.img\n\
         boot\n",
        base = base,
        prefix = lab_prefix,
        freeze = freeze_arg,
    )
}

fn render_dnsmasq_proxy_conf(
    iface: &str,
    server_ip: &str,
    http_port: u16,
    tftp_root: &Path,
) -> String {
    format!(
        "# CaramOS LAN Proxy-DHCP + TFTP (không xung đột router/DHCP trường học)\n\
         port=0\n\
         interface={iface}\n\
         bind-interfaces\n\
         log-dhcp\n\
         dhcp-range={ip},proxy\n\
         enable-tftp\n\
         tftp-root={tftp}\n\
         # Nhận diện kiến trúc & client đã chạy iPXE (tránh xung đột pxe-service / dhcp-boot)\n\
         dhcp-match=set:efi-x86_64,option:client-arch,7\n\
         dhcp-match=set:efi-bc,option:client-arch,9\n\
         dhcp-match=set:bios,option:client-arch,0\n\
         dhcp-userclass=set:ipxe,iPXE\n\
         dhcp-boot=tag:ipxe,http://{ip}:{port}/boot.ipxe\n\
         dhcp-boot=tag:!ipxe,tag:bios,undionly.kpxe\n\
         dhcp-boot=tag:!ipxe,tag:efi-x86_64,ipxe.efi\n\
         dhcp-boot=tag:!ipxe,tag:efi-bc,ipxe.efi\n\
         pxe-prompt=\"CaramOS LAN Install\",0\n\
         pxe-service=tag:!ipxe,x86PC,\"CaramOS LAN Install (BIOS)\",undionly.kpxe\n\
         pxe-service=tag:!ipxe,X86-64_EFI,\"CaramOS LAN Install (UEFI)\",ipxe.efi\n\
         pxe-service=tag:!ipxe,BC_EFI,\"CaramOS LAN Install (UEFI)\",ipxe.efi\n",
        iface = iface,
        ip = server_ip,
        port = http_port,
        tftp = tftp_root.display(),
    )
}

fn find_ipxe_binary(candidates: &[&str]) -> Option<PathBuf> {
    candidates.iter().map(PathBuf::from).find(|p| p.is_file())
}

struct BootloaderDeps {
    dnsmasq_bin: PathBuf,
    bios_kpxe: PathBuf,
    uefi_efi: PathBuf,
}

fn locate_pxe_deps() -> Result<BootloaderDeps, NetbootError> {
    let dnsmasq_bin =
        find_ipxe_binary(&["/usr/sbin/dnsmasq", "/usr/bin/dnsmasq"]).ok_or_else(|| {
            NetbootError::MissingDependency(
                "Chưa cài `dnsmasq-base` (chạy `sudo apt install dnsmasq-base ipxe`).".to_string(),
            )
        })?;
    let bios_kpxe = find_ipxe_binary(&[
        "/usr/lib/ipxe/undionly.kpxe",
        "/boot/undionly.kpxe",
        "/usr/share/ipxe/undionly.kpxe",
    ])
    .ok_or_else(|| {
        NetbootError::MissingDependency(
            "Thiếu tệp BIOS PXE `/usr/lib/ipxe/undionly.kpxe` (gói `ipxe`).".to_string(),
        )
    })?;
    let uefi_efi = find_ipxe_binary(&[
        "/usr/lib/ipxe/ipxe.efi",
        "/usr/lib/ipxe/snponly.efi",
        "/usr/share/ipxe/ipxe.efi",
    ])
    .ok_or_else(|| {
        NetbootError::MissingDependency(
            "Thiếu tệp UEFI PXE `/usr/lib/ipxe/ipxe.efi` (gói `ipxe`).".to_string(),
        )
    })?;
    Ok(BootloaderDeps {
        dnsmasq_bin,
        bios_kpxe,
        uefi_efi,
    })
}

struct IsoMountGuard(Option<PathBuf>);

impl Drop for IsoMountGuard {
    fn drop(&mut self) {
        if let Some(mnt) = self.0.take() {
            let mnt_s = mnt.to_string_lossy().to_string();
            let umount_ok = Command::new("umount")
                .env("PATH", SYS_PATH)
                .args(["--", &mnt_s])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !umount_ok {
                let _ = Command::new("umount")
                    .env("PATH", SYS_PATH)
                    .args(["-l", "--", &mnt_s])
                    .status();
            }
            let _ = fs::remove_dir(&mnt);
        }
    }
}

fn try_mount_iso_readonly(iso_path: &Path, mnt_dir: &Path) -> Option<IsoMountGuard> {
    if !iso_path.is_file() {
        return None;
    }
    fs::create_dir_all(mnt_dir).ok()?;
    let ok = Command::new("mount")
        .env("PATH", SYS_PATH)
        .args([
            "-o",
            "loop,ro",
            "--",
            &iso_path.to_string_lossy(),
            &mnt_dir.to_string_lossy(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if ok && mnt_dir.join("live/filesystem.squashfs").is_file() {
        Some(IsoMountGuard(Some(mnt_dir.to_path_buf())))
    } else {
        if ok {
            let _ = Command::new("umount")
                .env("PATH", SYS_PATH)
                .args(["--", &mnt_dir.to_string_lossy()])
                .status();
        }
        None
    }
}

fn extract_live_from_iso(iso_path: &Path, dst_live_dir: &Path) -> Result<(), NetbootError> {
    if !iso_path.is_file() {
        return Err(NetbootError::InvalidInput(format!(
            "Không tìm thấy tệp ISO '{}'",
            iso_path.display()
        )));
    }
    fs::create_dir_all(dst_live_dir).map_err(|e| NetbootError::Io {
        context: format!("Tạo thư mục '{}'", dst_live_dir.display()),
        source: e,
    })?;

    // Dự phòng `bsdtar` (thêm `--` chặn option injection nếu đường dẫn bắt đầu bằng `-`)
    if Path::new("/usr/bin/bsdtar").is_file() {
        let iso_s = iso_path.to_string_lossy().to_string();
        let parent = dst_live_dir.parent().unwrap_or(dst_live_dir);
        let parent_s = parent.to_string_lossy().to_string();
        let out = Command::new("/usr/bin/bsdtar")
            .env("PATH", SYS_PATH)
            .args([
                "-C",
                &parent_s,
                "-xf",
                &iso_s,
                "--",
                "live/vmlinuz",
                "live/initrd.img",
                "live/filesystem.squashfs",
            ])
            .output()
            .map_err(|e| NetbootError::Io {
                context: "Chạy bsdtar giải nén tệp live từ ISO".to_string(),
                source: e,
            })?;
        if out.status.success()
            && dst_live_dir.join("vmlinuz").is_file()
            && dst_live_dir.join("initrd.img").is_file()
            && dst_live_dir.join("filesystem.squashfs").is_file()
        {
            return Ok(());
        }
    }

    let mnt = tempfile::tempdir().map_err(|e| NetbootError::Io {
        context: "Tạo điểm gắn ISO tạm".to_string(),
        source: e,
    })?;
    let iso_s = iso_path.to_string_lossy().to_string();
    let mnt_s = mnt.path().to_string_lossy().to_string();
    let mount_out = Command::new("mount")
        .env("PATH", SYS_PATH)
        .args(["-o", "loop,ro", "--", &iso_s, &mnt_s])
        .output()
        .map_err(|e| NetbootError::Io {
            context: "Gắn ISO bằng mount -o loop,ro".to_string(),
            source: e,
        })?;
    if !mount_out.status.success() {
        return Err(NetbootError::CommandFailed {
            cmd: "mount -o loop,ro".to_string(),
            detail: String::from_utf8_lossy(&mount_out.stderr)
                .trim()
                .to_string(),
        });
    }

    let copy_res = (|| -> Result<(), NetbootError> {
        for fname in ["vmlinuz", "initrd.img", "filesystem.squashfs"] {
            let src = mnt.path().join("live").join(fname);
            if !src.is_file() {
                return Err(NetbootError::InvalidInput(format!(
                    "ISO không chứa 'live/{}' chuẩn CaramOS Debian",
                    fname
                )));
            }
            fs::copy(&src, dst_live_dir.join(fname)).map_err(|e| NetbootError::Io {
                context: format!("Sao chép '{}'", src.display()),
                source: e,
            })?;
        }
        Ok(())
    })();

    let _ = Command::new("umount")
        .env("PATH", SYS_PATH)
        .arg(&mnt_s)
        .status();
    copy_res
}

fn parse_http_range(header_val: &str, file_len: u64) -> Option<(u64, u64)> {
    let trimmed = header_val.trim();
    let (unit, spec_raw) = trimmed.split_once('=')?;
    if !unit.trim().eq_ignore_ascii_case("bytes") {
        return None;
    }
    let spec = spec_raw.trim();
    if spec.contains(',') || file_len == 0 {
        return None;
    }
    let (start_s, end_s) = spec.split_once('-')?;
    let start_t = start_s.trim();
    let end_t = end_s.trim();
    if start_t.is_empty() {
        let suffix = end_t.parse::<u64>().ok()?;
        if suffix == 0 {
            return None;
        }
        return Some((file_len.saturating_sub(suffix), file_len - 1));
    }
    let start = start_t.parse::<u64>().ok()?;
    let end = if end_t.is_empty() {
        file_len.saturating_sub(1)
    } else {
        end_t.parse::<u64>().ok()?.min(file_len.saturating_sub(1))
    };
    if start <= end && start < file_len {
        Some((start, end))
    } else {
        None
    }
}

struct HttpContext {
    live_dir: PathBuf,
    boot_ipxe: String,
    lab_config_json: String,
    requests_served: AtomicU64,
    squashfs_downloads: AtomicU64,
}

fn write_text_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    head_only: bool,
) {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {ct}\r\n\
         Content-Length: {len}\r\n\
         Connection: close\r\n\r\n",
        status = status,
        ct = content_type,
        len = body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    if !head_only {
        let _ = stream.write_all(body);
    }
}

fn stream_file_response(
    stream: &mut TcpStream,
    path: &Path,
    range_hdr: Option<&str>,
    head_only: bool,
) {
    let Ok(mut file) = File::open(path) else {
        write_text_response(
            stream,
            "404 Not Found",
            "text/plain",
            b"Not Found\n",
            head_only,
        );
        return;
    };
    let Ok(meta) = file.metadata() else {
        write_text_response(
            stream,
            "500 Internal Server Error",
            "text/plain",
            b"Metadata error\n",
            head_only,
        );
        return;
    };
    let total_len = meta.len();

    let (status_line, start, end) = if let Some(rh) = range_hdr {
        match parse_http_range(rh, total_len) {
            Some((s, e)) => ("206 Partial Content", s, e),
            None => {
                let hdr = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\n\
                     Content-Range: bytes */{total_len}\r\n\
                     Content-Length: 0\r\n\
                     Connection: close\r\n\r\n"
                );
                let _ = stream.write_all(hdr.as_bytes());
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Write);
                return;
            }
        }
    } else {
        ("200 OK", 0, total_len.saturating_sub(1))
    };
    let send_len = if total_len == 0 {
        0
    } else {
        end.saturating_sub(start).saturating_add(1)
    };

    let mut hdr = format!(
        "HTTP/1.1 {status_line}\r\n\
         Content-Type: application/octet-stream\r\n\
         Accept-Ranges: bytes\r\n\
         Content-Length: {send_len}\r\n",
    );
    if status_line.starts_with("206") {
        hdr.push_str(&format!(
            "Content-Range: bytes {}-{}/{}\r\n",
            start, end, total_len
        ));
    }
    hdr.push_str("Connection: close\r\n\r\n");

    if stream.write_all(hdr.as_bytes()).is_err() || head_only || send_len == 0 {
        return;
    }
    if file.seek(SeekFrom::Start(start)).is_err() {
        return;
    }

    let mut remaining = send_len;
    let mut buf = [0u8; 65_536];
    while remaining > 0 {
        let to_read = usize::try_from(remaining)
            .unwrap_or(buf.len())
            .min(buf.len());
        let Some(slice) = buf.get_mut(..to_read) else {
            break;
        };
        match file.read(slice) {
            Ok(0) => break,
            Ok(n) => {
                if let Some(chunk) = slice.get(..n) {
                    if stream.write_all(chunk).is_err() {
                        break;
                    }
                }
                remaining = remaining.saturating_sub(n as u64);
            }
            Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

const MAX_HTTP_HEADER_BYTES: usize = 8192;
const MAX_HTTP_HEADER_LINES: usize = 32;

fn read_bounded_http_request<R: Read>(
    reader: &mut BufReader<R>,
) -> Result<Option<(String, Option<String>)>, ()> {
    let mut total_bytes = 0usize;
    let mut req_line = String::new();
    match reader.read_line(&mut req_line) {
        Ok(0) => return Ok(None),
        Ok(n) => {
            total_bytes = total_bytes.saturating_add(n);
            if total_bytes > MAX_HTTP_HEADER_BYTES {
                return Err(());
            }
        }
        Err(_) => return Ok(None),
    }

    let mut range_hdr: Option<String> = None;
    let mut header_count = 0usize;
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(n) => {
                total_bytes = total_bytes.saturating_add(n);
                if total_bytes > MAX_HTTP_HEADER_BYTES {
                    return Err(());
                }
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    break;
                }
                header_count = header_count.saturating_add(1);
                if header_count > MAX_HTTP_HEADER_LINES {
                    return Err(());
                }
                if let Some((k, v)) = trimmed.split_once(':') {
                    if k.trim().eq_ignore_ascii_case("range") {
                        range_hdr = Some(v.trim().to_string());
                    }
                }
            }
            Err(_) => return Ok(None),
        }
    }
    Ok(Some((req_line, range_hdr)))
}

fn handle_http_client(mut stream: TcpStream, ctx: Arc<HttpContext>) {
    let peer = stream
        .peer_addr()
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "unknown".to_string());
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let limited = match stream.try_clone() {
        Ok(s) => s.take((MAX_HTTP_HEADER_BYTES + 1) as u64),
        Err(_) => return,
    };
    let mut reader = BufReader::new(limited);
    let (req_line, range_hdr) = match read_bounded_http_request(&mut reader) {
        Ok(Some(parsed)) => parsed,
        Ok(None) => return,
        Err(()) => {
            write_text_response(
                &mut stream,
                "431 Request Header Fields Too Large",
                "text/plain",
                b"Request Header Fields Too Large\n",
                false,
            );
            let _ = stream.flush();
            let _ = stream.shutdown(std::net::Shutdown::Write);
            return;
        }
    };
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        write_text_response(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain",
            b"Method Not Allowed\n",
            false,
        );
        return;
    }
    let head_only = method == "HEAD";

    ctx.requests_served.fetch_add(1, Ordering::Relaxed);
    let clean_path = path.split('?').next().unwrap_or(path);
    match clean_path {
        "/boot.ipxe" => {
            println!(
                "[LAN PXE] Máy khách {} tải kịch bản khởi động /boot.ipxe",
                peer
            );
            write_text_response(
                &mut stream,
                "200 OK",
                "text/plain; charset=utf-8",
                ctx.boot_ipxe.as_bytes(),
                head_only,
            );
        }
        "/lab-config.json" => {
            write_text_response(
                &mut stream,
                "200 OK",
                "application/json; charset=utf-8",
                ctx.lab_config_json.as_bytes(),
                head_only,
            );
        }
        "/api/status" => {
            let body = format!(
                "{{\"ok\":true,\"requests_served\":{},\"squashfs_downloads\":{}}}\n",
                ctx.requests_served.load(Ordering::Relaxed),
                ctx.squashfs_downloads.load(Ordering::Relaxed)
            );
            write_text_response(
                &mut stream,
                "200 OK",
                "application/json; charset=utf-8",
                body.as_bytes(),
                head_only,
            );
        }
        "/live/vmlinuz" => {
            println!("[LAN PXE] Máy khách {} tải nhân Linux /live/vmlinuz", peer);
            stream_file_response(
                &mut stream,
                &ctx.live_dir.join("vmlinuz"),
                range_hdr.as_deref(),
                head_only,
            );
        }
        "/live/initrd.img" => {
            println!("[LAN PXE] Máy khách {} tải initrd /live/initrd.img", peer);
            stream_file_response(
                &mut stream,
                &ctx.live_dir.join("initrd.img"),
                range_hdr.as_deref(),
                head_only,
            );
        }
        "/live/filesystem.squashfs" => {
            if !head_only {
                ctx.squashfs_downloads.fetch_add(1, Ordering::Relaxed);
                println!(
                    "[LAN PXE] Máy khách {} đang tải ảnh hệ thống /live/filesystem.squashfs...",
                    peer
                );
            }
            stream_file_response(
                &mut stream,
                &ctx.live_dir.join("filesystem.squashfs"),
                range_hdr.as_deref(),
                head_only,
            );
        }
        _ => write_text_response(
            &mut stream,
            "404 Not Found",
            "text/plain",
            b"Not Found\n",
            head_only,
        ),
    }
}

struct ChildGuard(Option<Child>);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

struct ServeOptions {
    iface_arg: Option<String>,
    iso_arg: Option<PathBuf>,
    from_live: bool,
    port: u16,
    lab_prefix: String,
    auto_freeze: bool,
    dry_run: bool,
    stop_on_stdin_eof: bool,
    http_only: bool,
    bind_addr: String,
    live_dir: Option<PathBuf>,
}

fn run_serve(opts: ServeOptions) -> Result<(), NetbootError> {
    let ServeOptions {
        iface_arg,
        iso_arg,
        from_live,
        port,
        lab_prefix,
        auto_freeze,
        dry_run,
        stop_on_stdin_eof,
        http_only,
        bind_addr,
        live_dir: live_dir_arg,
    } = opts;
    let prefix = validate_lab_prefix(&lab_prefix)?;
    let interfaces = if http_only {
        Vec::new()
    } else {
        detect_lan_interfaces()
    };
    let chosen_iface = if let Some(ref wanted) = iface_arg {
        interfaces
            .iter()
            .find(|i| i.name == *wanted)
            .cloned()
            .or_else(|| {
                if dry_run || http_only {
                    Some(LanInterface {
                        name: wanted.clone(),
                        ipv4: if http_only {
                            bind_addr.clone()
                        } else {
                            "192.168.1.10".to_string()
                        },
                        prefix_len: 24,
                        is_wireless: false,
                    })
                } else {
                    None
                }
            })
            .ok_or_else(|| {
                NetbootError::InvalidInput(format!(
                    "Không tìm thấy card mạng '{}' đang có IPv4",
                    wanted
                ))
            })?
    } else if http_only {
        let advertised_ip = if bind_addr == "0.0.0.0" {
            detect_lan_interfaces()
                .into_iter()
                .next()
                .map(|i| i.ipv4)
                .unwrap_or_else(|| "127.0.0.1".to_string())
        } else {
            bind_addr.clone()
        };
        LanInterface {
            name: "lo".to_string(),
            ipv4: advertised_ip,
            prefix_len: 8,
            is_wireless: false,
        }
    } else if let Some(first) = interfaces.first() {
        first.clone()
    } else if dry_run {
        LanInterface {
            name: "eth0".to_string(),
            ipv4: "192.168.1.10".to_string(),
            prefix_len: 24,
            is_wireless: false,
        }
    } else {
        return Err(NetbootError::InvalidInput(
            "Không tìm thấy card mạng LAN nào đang kết nối IPv4. Hãy cắm dây mạng LAN trước."
                .to_string(),
        ));
    };

    let work = tempfile::tempdir().map_err(|e| NetbootError::Io {
        context: "Tạo thư mục làm việc PXE tạm".to_string(),
        source: e,
    })?;
    let tftp_root = work.path().join("tftp");
    fs::create_dir_all(&tftp_root).map_err(|e| NetbootError::Io {
        context: "Tạo thư mục TFTP".to_string(),
        source: e,
    })?;
    #[cfg(unix)]
    {
        // dnsmasq hạ quyền xuống user `nobody` nên work/tftp bắt buộc mode 0755 (tránh Permission denied)
        let _ = fs::set_permissions(work.path(), fs::Permissions::from_mode(0o755));
        let _ = fs::set_permissions(&tftp_root, fs::Permissions::from_mode(0o755));
    }

    if dry_run {
        let boot_ipxe = render_boot_ipxe(&chosen_iface.ipv4, port, &prefix, auto_freeze);
        let dnsmasq_conf =
            render_dnsmasq_proxy_conf(&chosen_iface.name, &chosen_iface.ipv4, port, &tftp_root);
        println!("=== [DRY-RUN] Cấu hình Proxy-DHCP dnsmasq ===");
        println!("{}", dnsmasq_conf);
        println!("=== [DRY-RUN] Kịch bản iPXE (/boot.ipxe) ===");
        println!("{}", boot_ipxe);
        println!("✔ [DRY-RUN] Kiểm tra CaramOS LAN Netboot hợp lệ.");
        return Ok(());
    }

    let mut _iso_guard: Option<IsoMountGuard> = None;
    let live_dir = if let Some(ref explicit_live) = live_dir_arg {
        if !explicit_live.join("filesystem.squashfs").is_file() {
            return Err(NetbootError::InvalidInput(format!(
                "Không tìm thấy filesystem.squashfs trong '{}'.",
                explicit_live.display()
            )));
        }
        explicit_live.clone()
    } else if from_live {
        let p = PathBuf::from(LIVE_MEDIUM_DIR);
        if !p.join("filesystem.squashfs").is_file() {
            return Err(NetbootError::InvalidInput(format!(
                "Không tìm thấy ảnh Live tại '{}'. Hãy chọn tệp ISO bằng `--iso <file.iso>`.",
                LIVE_MEDIUM_DIR
            )));
        }
        p
    } else if let Some(ref iso) = iso_arg {
        // Ưu tiên gắn trực tiếp ISO chỉ-đọc (0 byte chép vào /tmp tmpfs trên máy 2-4 GB RAM)
        let mnt_dir = work.path().join("iso-mnt");
        if let Some(guard) = try_mount_iso_readonly(iso, &mnt_dir) {
            println!(
                "▶ Đã gắn trực tiếp ISO chỉ-đọc '{}' (không tốn RAM /tmp).",
                iso.display()
            );
            _iso_guard = Some(guard);
            mnt_dir.join("live")
        } else {
            let extracted_live = work.path().join("live");
            println!(
                "▶ Đang chuẩn bị tệp khởi động từ ISO '{}'...",
                iso.display()
            );
            extract_live_from_iso(iso, &extracted_live)?;
            extracted_live
        }
    } else {
        return Err(NetbootError::InvalidInput(
            "Hãy truyền `--iso <đường-dẫn.iso>`, `--from-live`, hoặc `--live-dir <thư-mục>`."
                .to_string(),
        ));
    };

    let socket_addr: SocketAddr = format!("{}:{}", bind_addr, port).parse().map_err(|e| {
        NetbootError::InvalidInput(format!("Địa chỉ/cổng HTTP không hợp lệ: {}", e))
    })?;
    let listener = TcpListener::bind(socket_addr).map_err(|e| NetbootError::Io {
        context: format!("Mở cổng HTTP LAN {}", socket_addr),
        source: e,
    })?;
    let bound_port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
    let _ = listener.set_nonblocking(true);

    let boot_ipxe = render_boot_ipxe(&chosen_iface.ipv4, bound_port, &prefix, auto_freeze);
    let lab_config_json = serde_json::json!({
        "lab_prefix": prefix,
        "auto_freeze": auto_freeze,
        "server_ip": chosen_iface.ipv4,
        "http_port": bound_port,
    })
    .to_string();

    let mut child_guard = ChildGuard(None);
    if http_only {
        println!("READY_HTTP=http://{}:{}", chosen_iface.ipv4, bound_port);
        let _ = io::stdout().flush();
    } else {
        let deps = locate_pxe_deps()?;
        let bios_dst = tftp_root.join("undionly.kpxe");
        let uefi_dst = tftp_root.join("ipxe.efi");
        fs::copy(&deps.bios_kpxe, &bios_dst).map_err(|e| NetbootError::Io {
            context: "Chép undionly.kpxe vào TFTP".to_string(),
            source: e,
        })?;
        fs::copy(&deps.uefi_efi, &uefi_dst).map_err(|e| NetbootError::Io {
            context: "Chép ipxe.efi vào TFTP".to_string(),
            source: e,
        })?;

        let dnsmasq_live = render_dnsmasq_proxy_conf(
            &chosen_iface.name,
            &chosen_iface.ipv4,
            bound_port,
            &tftp_root,
        );
        let conf_path = work.path().join("dnsmasq-proxy.conf");
        fs::write(&conf_path, dnsmasq_live.as_bytes()).map_err(|e| NetbootError::Io {
            context: "Ghi cấu hình dnsmasq".to_string(),
            source: e,
        })?;
        #[cfg(unix)]
        {
            let _ = fs::set_permissions(&bios_dst, fs::Permissions::from_mode(0o644));
            let _ = fs::set_permissions(&uefi_dst, fs::Permissions::from_mode(0o644));
            let _ = fs::set_permissions(&conf_path, fs::Permissions::from_mode(0o644));
        }
        let conf_s = conf_path.to_string_lossy().to_string();
        let child = Command::new(&deps.dnsmasq_bin)
            .env("PATH", SYS_PATH)
            .args([
                "--no-daemon",
                "--keep-in-foreground",
                "--conf-file",
                &conf_s,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| NetbootError::Io {
                context: "Khởi chạy dnsmasq Proxy-DHCP + TFTP".to_string(),
                source: e,
            })?;
        child_guard = ChildGuard(Some(child));

        println!("\n========================================================");
        println!("  ✔ Máy chủ Cài đặt qua LAN (CaramOS PXE/iPXE) ĐANG CHẠY");
        println!(
            "  • Card mạng LAN : {} ({})",
            chosen_iface.name, chosen_iface.ipv4
        );
        println!("  • Chế độ DHCP   : Proxy-DHCP (không xung đột router trường)");
        println!(
            "  • Địa chỉ HTTP  : http://{}:{}/boot.ipxe",
            chosen_iface.ipv4, bound_port
        );
        println!("  • Hỗ trợ máy    : Cả Legacy BIOS & UEFI x86_64");
        println!("  • Hướng dẫn     : Trên máy học sinh, cắm dây LAN -> Bật nguồn bấm F12/F8/Esc -> Network Boot (PXE)");
        println!("========================================================\n");
    }

    let running = Arc::new(AtomicBool::new(true));
    if stop_on_stdin_eof {
        let running_eof = Arc::clone(&running);
        thread::spawn(move || {
            let mut stdin = io::stdin();
            let mut buf = [0u8; 64];
            loop {
                match stdin.read(&mut buf) {
                    Ok(0) | Err(_) => {
                        running_eof.store(false, Ordering::Relaxed);
                        break;
                    }
                    Ok(_) => {}
                }
            }
        });
    }
    let ctx = Arc::new(HttpContext {
        live_dir,
        boot_ipxe,
        lab_config_json,
        requests_served: AtomicU64::new(0),
        squashfs_downloads: AtomicU64::new(0),
    });

    let active_workers = Arc::new(AtomicUsize::new(0));
    while running.load(Ordering::Relaxed) {
        if let Some(ref mut proc_child) = child_guard.0 {
            if let Ok(Some(exit)) = proc_child.try_wait() {
                return Err(NetbootError::CommandFailed {
                    cmd: "dnsmasq".to_string(),
                    detail: format!("dnsmasq dừng đột ngột (mã {:?})", exit.code()),
                });
            }
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if active_workers.fetch_add(1, Ordering::Relaxed) >= MAX_HTTP_WORKERS {
                    active_workers.fetch_sub(1, Ordering::Relaxed);
                    let _ = stream.shutdown(std::net::Shutdown::Both);
                    continue;
                }
                let c = Arc::clone(&ctx);
                let workers = Arc::clone(&active_workers);
                thread::spawn(move || {
                    struct WorkerSlot(Arc<AtomicUsize>);
                    impl Drop for WorkerSlot {
                        fn drop(&mut self) {
                            self.0.fetch_sub(1, Ordering::Relaxed);
                        }
                    }
                    let _slot = WorkerSlot(workers);
                    handle_http_client(stream, c);
                });
            }
            Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
    for _ in 0..20 {
        if active_workers.load(Ordering::Relaxed) == 0 {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let res = match cli.command {
        Commands::DetectInterfaces { json } => {
            let list = detect_lan_interfaces();
            if json {
                if let Ok(s) = serde_json::to_string_pretty(&list) {
                    println!("{}", s);
                }
            } else if list.is_empty() {
                println!("Không tìm thấy card mạng IPv4 nào đang hoạt động.");
            } else {
                for iface in &list {
                    println!(
                        "{} — {}/{} ({})",
                        iface.name,
                        iface.ipv4,
                        iface.prefix_len,
                        if iface.is_wireless {
                            "Wi-Fi"
                        } else {
                            "LAN dây"
                        }
                    );
                }
            }
            Ok(())
        }
        Commands::CheckDeps => match locate_pxe_deps() {
            Ok(deps) => {
                println!("✔ dnsmasq: {}", deps.dnsmasq_bin.display());
                println!("✔ BIOS PXE: {}", deps.bios_kpxe.display());
                println!("✔ UEFI PXE: {}", deps.uefi_efi.display());
                Ok(())
            }
            Err(e) => Err(e),
        },
        Commands::Serve {
            iface,
            iso,
            from_live,
            port,
            lab_prefix,
            auto_freeze,
            dry_run,
            stop_on_stdin_eof,
            http_only,
            bind_addr,
            live_dir,
        } => run_serve(ServeOptions {
            iface_arg: iface,
            iso_arg: iso,
            from_live,
            port,
            lab_prefix,
            auto_freeze,
            dry_run,
            stop_on_stdin_eof,
            http_only,
            bind_addr,
            live_dir,
        }),
    };

    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("[caramos-netboot] Lỗi: {}", e);
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn parses_ip_json_and_prefers_ethernet_over_wifi() {
        let raw = r#"[
          {"ifname":"lo","operstate":"UNKNOWN","addr_info":[{"family":"inet","local":"127.0.0.1","prefixlen":8}]},
          {"ifname":"wlan0","operstate":"UP","addr_info":[{"family":"inet","local":"192.168.1.50","prefixlen":24}]},
          {"ifname":"enp3s0","operstate":"UP","addr_info":[{"family":"inet","local":"192.168.1.10","prefixlen":24}]},
          {"ifname":"docker0","operstate":"UP","addr_info":[{"family":"inet","local":"172.17.0.1","prefixlen":16}]}
        ]"#;
        let list = parse_ip_json_interfaces(raw);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "enp3s0");
        assert!(!list[0].is_wireless);
        assert_eq!(list[1].name, "wlan0");
        assert!(list[1].is_wireless);
    }

    #[test]
    fn renders_ipxe_dnsmasq_and_parses_http_range() {
        let ipxe = render_boot_ipxe("192.168.1.10", 8088, "lab-", true);
        assert!(ipxe.starts_with("#!ipxe\n"));
        assert!(ipxe.contains("fetch=${base}/live/filesystem.squashfs"));
        assert!(ipxe.contains("hostname=lab-${mac:hexraw}"));
        assert!(ipxe.contains("caramos.lab.autofreeze=1"));

        let dns = render_dnsmasq_proxy_conf("enp3s0", "192.168.1.10", 8088, Path::new("/tmp/tftp"));
        assert!(dns.contains("port=0"));
        assert!(dns.contains("dhcp-range=192.168.1.10,proxy"));
        assert!(dns.contains("undionly.kpxe"));
        assert!(dns.contains("ipxe.efi"));
        assert!(dns.contains("http://192.168.1.10:8088/boot.ipxe"));

        assert_eq!(parse_http_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_http_range("bytes=500-", 1000), Some((500, 999)));
        assert_eq!(parse_http_range("bytes=1500-2000", 1000), None);
        assert!(validate_lab_prefix("phongmay-").is_ok());
        assert!(validate_lab_prefix("bad;cmd").is_err());
    }

    #[test]
    fn http_header_parser_enforces_size_and_line_limits() {
        let ok_req = b"GET /boot.ipxe HTTP/1.1\r\nHost: 192.168.1.10\r\nRange: bytes=0-9\r\n\r\n";
        let mut r = BufReader::new(&ok_req[..]);
        let (line, range) = read_bounded_http_request(&mut r).unwrap().unwrap();
        assert!(line.starts_with("GET /boot.ipxe"));
        assert_eq!(range.as_deref(), Some("bytes=0-9"));

        let mut too_many = String::from("GET /api/status HTTP/1.1\r\n");
        for i in 0..40 {
            too_many.push_str(&format!("X-H-{}: v\r\n", i));
        }
        too_many.push_str("\r\n");
        let mut r2 = BufReader::new(too_many.as_bytes());
        assert!(read_bounded_http_request(&mut r2).is_err());

        let too_big = format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(9000));
        let mut r3 = BufReader::new(too_big.as_bytes());
        assert!(read_bounded_http_request(&mut r3).is_err());
    }

    #[test]
    fn http_range_rfc9110_500k_fuzz_matrix() {
        assert_eq!(parse_http_range("BYTES=0-9", 100), Some((0, 9)));
        assert_eq!(parse_http_range("bytes=-16", 100), Some((84, 99)));
        assert_eq!(parse_http_range("bytes=-500", 100), Some((0, 99)));
        assert_eq!(parse_http_range("bytes=-0", 100), None);
        assert_eq!(parse_http_range("bytes=0-1,2-3", 100), None);
        assert_eq!(parse_http_range("items=0-5", 100), None);
        assert_eq!(parse_http_range("bytes=0-10", 0), None);

        let mut rng: u64 = 0x5EED_CAFE_1234_5678;
        let mut buf = String::with_capacity(64);
        for i in 0usize..500_000usize {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let file_len = (rng % 4096).saturating_add(1);
            buf.clear();
            match i & 7 {
                0 => {
                    let s = rng % (file_len + 100);
                    let e = s + (rng % 64);
                    use std::fmt::Write;
                    let _ = write!(&mut buf, "bytes={s}-{e}");
                    let res = parse_http_range(&buf, file_len);
                    if s < file_len {
                        assert_eq!(res, Some((s, e.min(file_len - 1))));
                    } else {
                        assert_eq!(res, None);
                    }
                }
                1 => {
                    let suf = (rng % (file_len + 50)).saturating_add(1);
                    use std::fmt::Write;
                    let _ = write!(&mut buf, "BYTES=-{suf}");
                    assert_eq!(
                        parse_http_range(&buf, file_len),
                        Some((file_len.saturating_sub(suf), file_len - 1))
                    );
                }
                2 => {
                    let s = rng % file_len;
                    use std::fmt::Write;
                    let _ = write!(&mut buf, "Bytes={s}-");
                    assert_eq!(parse_http_range(&buf, file_len), Some((s, file_len - 1)));
                }
                3 => {
                    assert_eq!(parse_http_range("bytes=0-1, 2-3", file_len), None);
                }
                4 => {
                    assert_eq!(parse_http_range("bytes=-0", file_len), None);
                }
                5 => {
                    assert_eq!(parse_http_range("bytes=50-10", file_len), None);
                }
                6 => {
                    assert_eq!(
                        parse_http_range("bytes=18446744073709551615-", file_len),
                        None
                    );
                }
                _ => {
                    assert_eq!(parse_http_range("bytes=0-0", 0), None);
                }
            }
        }
    }
}
