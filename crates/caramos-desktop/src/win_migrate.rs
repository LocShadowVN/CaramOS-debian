//! Chuyển dữ liệu từ Windows sang CaramOS (`win_migrate`):
//! - 100% CHỈ-ĐỌC trên phân vùng nguồn Windows (NTFS / `udisksctl mount --options ro`).
//! - Phát hiện phân vùng khóa mã hóa **BitLocker** và hướng dẫn tắt an toàn trên Windows.
//! - Quét/sao chép không theo symlink/NTFS junction, bỏ qua tệp hệ thống rác, không ghi đè đích.
//! - Kiểm tra magic bytes thật cho phông chữ TrueType/OpenType (`Windows/Fonts`).
//! - Xuất dấu trang Chromium (Chrome/Edge/Cốc Cốc/Brave) sang HTML Netscape chuẩn, chặn XSS & `javascript:`.

use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::NamedTempFile;

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

const MAX_SCAN_DEPTH: usize = 32;
const MAX_BOOKMARK_DEPTH: usize = 64;
const MAX_FONT_BYTES: u64 = 32 * 1024 * 1024;
const MAX_BOOKMARK_JSON_BYTES: u64 = 32 * 1024 * 1024;
#[cfg(any(target_arch = "aarch64", target_arch = "arm"))]
const O_NOFOLLOW_FLAG: i32 = 0o100000;
#[cfg(not(any(target_arch = "aarch64", target_arch = "arm")))]
const O_NOFOLLOW_FLAG: i32 = 0o400000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockPartition {
    pub name: String,
    pub path: String,
    pub fstype: String,
    pub label: String,
    pub size_bytes: u64,
    pub mountpoint: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsUserProfile {
    pub username: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowsVolumeStatus {
    Ready {
        device: String,
        label: String,
        size_bytes: u64,
        mount_point: PathBuf,
        users: Vec<WindowsUserProfile>,
    },
    UnmountedNtfs {
        device: String,
        label: String,
        size_bytes: u64,
    },
    BitLockerLocked {
        device: String,
        label: String,
        size_bytes: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MigrateCategory {
    Documents,
    Pictures,
    Desktop,
    Downloads,
    Music,
    Videos,
    ZaloFiles,
    WindowsFonts,
    BrowserBookmarks,
}

impl MigrateCategory {
    pub const ALL: [Self; 9] = [
        Self::Documents,
        Self::Pictures,
        Self::Desktop,
        Self::Downloads,
        Self::Music,
        Self::Videos,
        Self::ZaloFiles,
        Self::WindowsFonts,
        Self::BrowserBookmarks,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Documents => "Tài liệu (Documents)",
            Self::Pictures => "Hình ảnh (Pictures)",
            Self::Desktop => "Màn hình nền (Desktop)",
            Self::Downloads => "Tải xuống (Downloads)",
            Self::Music => "Âm nhạc (Music)",
            Self::Videos => "Video (Videos)",
            Self::ZaloFiles => "Tệp Zalo đã nhận",
            Self::WindowsFonts => "Phông chữ Windows (Fonts)",
            Self::BrowserBookmarks => "Dấu trang Chrome/Edge/Cốc Cốc/Brave",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Documents => "Word, Excel, PowerPoint, PDF trong thư mục Documents",
            Self::Pictures => "Ảnh chụp và hình lưu trong thư mục Pictures",
            Self::Desktop => "Các tệp đặt trên màn hình nền Windows",
            Self::Downloads => "Tệp đã tải về (bỏ qua desktop.ini/Thumbs.db)",
            Self::Music => "Thư viện nhạc cá nhân",
            Self::Videos => "Thư viện video cá nhân",
            Self::ZaloFiles => "Tài liệu & ảnh trong Documents/Zalo Received Files",
            Self::WindowsFonts => {
                "Chép .ttf/.otf/.ttc hợp lệ (Times New Roman, Arial...) và chạy fc-cache"
            }
            Self::BrowserBookmarks => {
                "Xuất an toàn sang tệp Dau-trang-tu-Windows.html trên Desktop"
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct MigrateCategorySummary {
    pub category: MigrateCategory,
    pub file_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct MigrateProgress {
    pub current_label: String,
    pub done_files: usize,
    pub total_files: usize,
    pub copied_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct MigrateResult {
    pub copied_files: usize,
    pub skipped_files: usize,
    pub copied_bytes: u64,
    pub errors: Vec<String>,
    pub cancelled: bool,
    pub bookmarks_output: Option<PathBuf>,
    pub fonts_installed: usize,
}

#[derive(Debug, Deserialize)]
struct LsblkRoot {
    #[serde(default)]
    blockdevices: Vec<LsblkNode>,
}

#[derive(Debug, Deserialize)]
struct LsblkNode {
    #[serde(default)]
    name: String,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    fstype: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    size: Option<serde_json::Value>,
    #[serde(default)]
    mountpoint: Option<String>,
    #[serde(default)]
    children: Vec<LsblkNode>,
}

fn parse_size_value(v: Option<&serde_json::Value>) -> u64 {
    match v {
        Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(serde_json::Value::String(s)) => s.trim().parse::<u64>().unwrap_or(0),
        _ => 0,
    }
}

fn collect_lsblk_nodes(nodes: &[LsblkNode], out: &mut Vec<BlockPartition>) {
    for node in nodes {
        let dev_path = node
            .path
            .clone()
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| format!("/dev/{}", node.name));
        let fstype = node.fstype.clone().unwrap_or_default();
        if !fstype.is_empty() {
            out.push(BlockPartition {
                name: node.name.clone(),
                path: dev_path,
                fstype,
                label: node.label.clone().unwrap_or_default(),
                size_bytes: parse_size_value(node.size.as_ref()),
                mountpoint: node
                    .mountpoint
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from),
            });
        }
        if !node.children.is_empty() {
            collect_lsblk_nodes(&node.children, out);
        }
    }
}

pub fn parse_lsblk_json(raw: &str) -> Vec<BlockPartition> {
    let Ok(parsed) = serde_json::from_str::<LsblkRoot>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    collect_lsblk_nodes(&parsed.blockdevices, &mut out);
    out
}

pub fn is_bitlocker_fstype(fstype: &str) -> bool {
    fstype.trim().eq_ignore_ascii_case("bitlocker")
}

fn find_child_case_insensitive(parent: &Path, target: &str) -> Option<PathBuf> {
    let rd = fs::read_dir(parent).ok()?;
    for entry in rd.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().eq_ignore_ascii_case(target) {
            let p = entry.path();
            if fs::symlink_metadata(&p)
                .map(|m| !m.file_type().is_symlink())
                .unwrap_or(false)
            {
                return Some(p);
            }
        }
    }
    None
}

fn is_ignored_windows_user(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "public"
            | "default"
            | "default user"
            | "all users"
            | "defaultapppool"
            | "wdagutilityaccount"
            | "desktop.ini"
    )
}

/// Tìm các thư mục người dùng Windows thật dưới `<mount_root>/Users` (bỏ qua symlink và tài khoản hệ thống).
pub fn discover_windows_users_in(mount_root: &Path) -> Vec<WindowsUserProfile> {
    let Some(users_dir) = find_child_case_insensitive(mount_root, "Users") else {
        return Vec::new();
    };
    let Ok(meta) = fs::symlink_metadata(&users_dir) else {
        return Vec::new();
    };
    if !meta.file_type().is_dir() {
        return Vec::new();
    }
    let Ok(rd) = fs::read_dir(&users_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(emeta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !emeta.file_type().is_dir() {
            continue;
        }
        let username = entry.file_name().to_string_lossy().to_string();
        if is_ignored_windows_user(&username) {
            continue;
        }
        let has_profile_dir = ["Documents", "Pictures", "Desktop", "Downloads", "AppData"]
            .iter()
            .any(|sub| find_child_case_insensitive(&path, sub).is_some());
        if has_profile_dir {
            out.push(WindowsUserProfile { username, path });
        }
    }
    out.sort_by(|a, b| a.username.cmp(&b.username));
    out
}

pub fn discover_windows_volumes() -> Vec<WindowsVolumeStatus> {
    let mut results = Vec::new();
    let mut seen_mounts: HashSet<PathBuf> = HashSet::new();

    if let Ok(out) = Command::new("lsblk")
        .args(["-J", "-b", "-o", "NAME,PATH,FSTYPE,LABEL,SIZE,MOUNTPOINT"])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
    {
        if out.status.success() {
            let parts = parse_lsblk_json(&String::from_utf8_lossy(&out.stdout));
            for p in parts {
                if is_bitlocker_fstype(&p.fstype) {
                    results.push(WindowsVolumeStatus::BitLockerLocked {
                        device: p.path,
                        label: p.label,
                        size_bytes: p.size_bytes,
                    });
                } else if p.fstype.eq_ignore_ascii_case("ntfs")
                    || p.fstype.eq_ignore_ascii_case("ntfs3")
                {
                    if let Some(mp) = p.mountpoint {
                        let users = discover_windows_users_in(&mp);
                        if !users.is_empty() {
                            seen_mounts.insert(mp.clone());
                            results.push(WindowsVolumeStatus::Ready {
                                device: p.path,
                                label: p.label,
                                size_bytes: p.size_bytes,
                                mount_point: mp,
                                users,
                            });
                        }
                    } else {
                        results.push(WindowsVolumeStatus::UnmountedNtfs {
                            device: p.path,
                            label: p.label,
                            size_bytes: p.size_bytes,
                        });
                    }
                }
            }
        }
    }

    // Bổ sung các thư mục đã gắn sẵn dưới /media, /run/media, /mnt nếu có `Users/`
    for base in [
        Path::new("/media"),
        Path::new("/run/media"),
        Path::new("/mnt"),
    ] {
        let Ok(rd) = fs::read_dir(base) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if seen_mounts.contains(&p) {
                continue;
            }
            let users = discover_windows_users_in(&p);
            if !users.is_empty() {
                seen_mounts.insert(p.clone());
                results.push(WindowsVolumeStatus::Ready {
                    device: p.display().to_string(),
                    label: entry.file_name().to_string_lossy().to_string(),
                    size_bytes: 0,
                    mount_point: p,
                    users,
                });
            } else if let Ok(sub_rd) = fs::read_dir(&p) {
                for sub in sub_rd.flatten() {
                    let sp = sub.path();
                    if seen_mounts.contains(&sp) {
                        continue;
                    }
                    let susers = discover_windows_users_in(&sp);
                    if !susers.is_empty() {
                        seen_mounts.insert(sp.clone());
                        results.push(WindowsVolumeStatus::Ready {
                            device: sp.display().to_string(),
                            label: sub.file_name().to_string_lossy().to_string(),
                            size_bytes: 0,
                            mount_point: sp,
                            users: susers,
                        });
                    }
                }
            }
        }
    }

    results
}

pub fn is_valid_block_device_path(device: &str) -> bool {
    let (name, max_len) = if let Some(mapped) = device.strip_prefix("/dev/mapper/") {
        (mapped, 128)
    } else if let Some(direct) = device.strip_prefix("/dev/") {
        (direct, 32)
    } else {
        return false;
    };
    !name.is_empty()
        && name.len() <= max_len
        && !name.starts_with('-')
        && !name.contains("..")
        && !name.contains('/')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Kiểm tra phân vùng Windows đã gắn có chứa tệp ngủ đông `hiberfil.sys` (Fast Startup / Hibernate).
pub fn has_windows_hibernation_file(mount_root: &Path) -> bool {
    let Ok(rd) = fs::read_dir(mount_root) else {
        return false;
    };
    for entry in rd.flatten() {
        if entry
            .file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case("hiberfil.sys")
        {
            return true;
        }
    }
    false
}

/// Nhận diện thông báo lỗi NTFS do Windows đang bật Fast Startup hoặc còn ngủ đông.
pub fn is_hibernated_ntfs_error(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("hibernated")
        || lower.contains("unsafe state")
        || lower.contains("fast restart")
        || lower.contains("metadata kept in windows cache")
}

/// Gắn phân vùng NTFS ở chế độ **chỉ-đọc (`ro`)** qua `udisksctl` để tuyệt đối không sửa dữ liệu Windows.
pub fn mount_ntfs_readonly(device: &str) -> Result<PathBuf, String> {
    if !is_valid_block_device_path(device) {
        return Err(format!("Đường dẫn phân vùng không hợp lệ: '{}'", device));
    }
    let out = Command::new("udisksctl")
        .args([
            "mount",
            "-b",
            device,
            "--options",
            "ro",
            "--no-user-interaction",
        ])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Không chạy được udisksctl: {}", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if is_hibernated_ntfs_error(&err) {
            "Phân vùng Windows đang ở trạng thái ngủ đông (Fast Startup). Hãy khởi động lại vào Windows, giữ phím Shift khi bấm Shut down (hoặc chạy: powercfg /h off) rồi thử lại.".to_string()
        } else if err.is_empty() {
            "Không thể gắn chỉ-đọc phân vùng NTFS (kiểm tra Fast Startup / Hibernation trên Windows).".to_string()
        } else {
            err
        });
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mounted = stdout
        .split_once(" at ")
        .map(|(_, tail)| tail.trim().trim_end_matches('.'))
        .filter(|s| s.starts_with('/'))
        .ok_or_else(|| {
            format!(
                "Không xác định được điểm gắn từ udisksctl: {}",
                stdout.trim()
            )
        })?;
    Ok(PathBuf::from(mounted))
}

fn is_ignored_windows_file(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(lower.as_str(), "desktop.ini" | "thumbs.db" | "iconcache.db")
        || lower.starts_with("ntuser.")
}

fn is_safe_relative_path(rel: &Path) -> bool {
    rel.components().all(|c| match c {
        std::path::Component::Normal(s) => {
            let txt = s.to_string_lossy();
            !txt.is_empty() && !txt.contains('\0') && !txt.chars().any(char::is_control)
        }
        _ => false,
    })
}

/// Xác thực magic bytes thật của phông chữ TrueType/OpenType/TTC trước khi nhập vào hệ thống Linux.
pub fn is_valid_font_magic(bytes: &[u8]) -> bool {
    let Some(head) = bytes.get(..4) else {
        return false;
    };
    matches!(head, [0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"ttcf")
}

/// Bộ lọc bản quyền phông chữ lõi Microsoft Windows (khớp `MICROSOFT_FONT_FILES` CaramOS gốc).
/// Khi chuyển phông từ ổ Windows sang Linux, bỏ qua phông độc quyền của Microsoft để giữ tuân thủ bản quyền,
/// chỉ mang sang phông chữ người dùng tự cài thêm (như phông thiết kế, phông .Vn/VNI, Google Fonts...).
pub fn is_microsoft_copyrighted_font(file_name: &str) -> bool {
    let lower = file_name.trim().to_ascii_lowercase();
    let stem = lower
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(lower.as_str());
    const MS_CORE_PREFIXES: &[&str] = &[
        "arial",
        "bahnschrift",
        "calibri",
        "cambria",
        "candara",
        "comic",
        "consola",
        "constan",
        "corbel",
        "cour",
        "ebrima",
        "framd",
        "gabriola",
        "gadugi",
        "georgia",
        "himalaya",
        "impact",
        "inkfree",
        "javatext",
        "leela",
        "lucon",
        "l_10646",
        "malgun",
        "marlett",
        "micross",
        "mingliu",
        "mmrtext",
        "monbaiti",
        "msgothic",
        "msjh",
        "msyh",
        "msyi",
        "mvboli",
        "myanmar",
        "nirmala",
        "ntailu",
        "pala",
        "phagspa",
        "segmdl2",
        "segoe",
        "simfang",
        "simhei",
        "simkai",
        "simsun",
        "sitka",
        "sylfaen",
        "symbol",
        "tahoma",
        "taile",
        "times",
        "trebuc",
        "verdana",
        "webdings",
        "wingding",
        "yugoth",
    ];
    MS_CORE_PREFIXES.iter().any(|p| stem.starts_with(p))
}

fn is_font_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| matches!(e.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc"))
        .unwrap_or(false)
}

fn collect_category_files(
    win_root: &Path,
    user_dir: &Path,
    category: MigrateCategory,
) -> Vec<(PathBuf, PathBuf, u64)> {
    let source_root = match category {
        MigrateCategory::Documents => find_child_case_insensitive(user_dir, "Documents"),
        MigrateCategory::Pictures => find_child_case_insensitive(user_dir, "Pictures"),
        MigrateCategory::Desktop => find_child_case_insensitive(user_dir, "Desktop"),
        MigrateCategory::Downloads => find_child_case_insensitive(user_dir, "Downloads"),
        MigrateCategory::Music => find_child_case_insensitive(user_dir, "Music"),
        MigrateCategory::Videos => find_child_case_insensitive(user_dir, "Videos"),
        MigrateCategory::ZaloFiles => find_child_case_insensitive(user_dir, "Documents")
            .and_then(|docs| find_child_case_insensitive(&docs, "Zalo Received Files")),
        MigrateCategory::WindowsFonts => find_child_case_insensitive(win_root, "Windows")
            .and_then(|win| find_child_case_insensitive(&win, "Fonts")),
        MigrateCategory::BrowserBookmarks => return Vec::new(),
    };
    let Some(root) = source_root else {
        return Vec::new();
    };
    let Ok(root_meta) = fs::symlink_metadata(&root) else {
        return Vec::new();
    };
    if !root_meta.file_type().is_dir() {
        return Vec::new();
    }

    let mut files = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.clone(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > MAX_SCAN_DEPTH {
            continue;
        }
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if is_ignored_windows_file(&name) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            // Tuyệt đối bỏ qua symlink / NTFS junction (`My Music`, `My Pictures`...)
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.file_type().is_dir() {
                stack.push((path, depth.saturating_add(1)));
            } else if meta.file_type().is_file() {
                if category == MigrateCategory::WindowsFonts
                    && (!is_font_extension(&path) || meta.len() > MAX_FONT_BYTES)
                {
                    continue;
                }
                let Ok(rel) = path.strip_prefix(&root) else {
                    continue;
                };
                if !is_safe_relative_path(rel) {
                    continue;
                }
                let rel_buf = rel.to_path_buf();
                files.push((path, rel_buf, meta.len()));
            }
        }
    }
    files
}

fn find_chromium_bookmark_files(user_dir: &Path) -> Vec<(&'static str, PathBuf)> {
    let candidates: &[(&str, &[&str])] = &[
        (
            "Google Chrome",
            &[
                "AppData",
                "Local",
                "Google",
                "Chrome",
                "User Data",
                "Default",
                "Bookmarks",
            ],
        ),
        (
            "Microsoft Edge",
            &[
                "AppData",
                "Local",
                "Microsoft",
                "Edge",
                "User Data",
                "Default",
                "Bookmarks",
            ],
        ),
        (
            "Cốc Cốc",
            &[
                "AppData",
                "Local",
                "CocCoc",
                "Browser",
                "User Data",
                "Default",
                "Bookmarks",
            ],
        ),
        (
            "Brave",
            &[
                "AppData",
                "Local",
                "BraveSoftware",
                "Brave-Browser",
                "User Data",
                "Default",
                "Bookmarks",
            ],
        ),
    ];
    let mut found = Vec::new();
    for &(label, parts) in candidates {
        let mut cur = user_dir.to_path_buf();
        let mut ok = true;
        for part in parts {
            match find_child_case_insensitive(&cur, part) {
                Some(next) => cur = next,
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            if let Ok(meta) = fs::symlink_metadata(&cur) {
                if meta.file_type().is_file() && meta.len() <= MAX_BOOKMARK_JSON_BYTES {
                    found.push((label, cur));
                }
            }
        }
    }
    found
}

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            c if c.is_control() => {}
            other => out.push(other),
        }
    }
    out
}

fn is_safe_bookmark_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.chars().any(|c| c.is_control()) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

fn emit_bookmark_node(node: &serde_json::Value, html: &mut String, count: &mut usize) {
    emit_bookmark_node_bounded(node, html, count, 0);
}

fn emit_bookmark_node_bounded(
    node: &serde_json::Value,
    html: &mut String,
    count: &mut usize,
    depth: usize,
) {
    if depth > MAX_BOOKMARK_DEPTH {
        return;
    }
    let kind = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let name = node
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Không tên");
    if kind == "url" {
        if let Some(url) = node.get("url").and_then(|v| v.as_str()) {
            if is_safe_bookmark_url(url) {
                html.push_str(&format!(
                    "        <DT><A HREF=\"{}\">{}</A>\n",
                    escape_html(url.trim()),
                    escape_html(name)
                ));
                *count = count.saturating_add(1);
            }
        }
    } else if kind == "folder" {
        html.push_str(&format!(
            "    <DT><H3>{}</H3>\n    <DL><p>\n",
            escape_html(name)
        ));
        if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
            for child in children {
                emit_bookmark_node_bounded(child, html, count, depth.saturating_add(1));
            }
        }
        html.push_str("    </DL><p>\n");
    }
}

/// Đọc `Bookmarks` JSON của Chrome/Edge/Cốc Cốc/Brave và xuất định dạng Netscape HTML an toàn
/// (chặn tuyệt đối `javascript:` / `data:` / `file:` và escape đủ 5 ký tự HTML).
pub fn extract_chromium_bookmarks_to_netscape_html(
    user_dir: &Path,
) -> Result<(usize, String), String> {
    let files = find_chromium_bookmark_files(user_dir);
    let mut html = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
         <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
         <TITLE>Dấu trang chuyển từ Windows (CaramOS)</TITLE>\n\
         <H1>Dấu trang chuyển từ Windows</H1>\n\
         <DL><p>\n",
    );
    let mut total = 0usize;
    for (browser_name, path) in files {
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let Some(roots) = json.get("roots").and_then(|v| v.as_object()) else {
            continue;
        };
        html.push_str(&format!(
            "  <DT><H3>{}</H3>\n  <DL><p>\n",
            escape_html(browser_name)
        ));
        for root_val in roots.values() {
            if let Some(children) = root_val.get("children").and_then(|v| v.as_array()) {
                for child in children {
                    emit_bookmark_node(child, &mut html, &mut total);
                }
            }
        }
        html.push_str("  </DL><p>\n");
    }
    html.push_str("</DL><p>\n");
    Ok((total, html))
}

pub fn scan_windows_profile_categories(
    win_root: &Path,
    user_dir: &Path,
) -> Vec<MigrateCategorySummary> {
    let mut summaries = Vec::new();
    for cat in MigrateCategory::ALL {
        if cat == MigrateCategory::BrowserBookmarks {
            let (bm_count, _) =
                extract_chromium_bookmarks_to_netscape_html(user_dir).unwrap_or((0, String::new()));
            summaries.push(MigrateCategorySummary {
                category: cat,
                file_count: bm_count,
                total_bytes: if bm_count > 0 { 1 } else { 0 },
            });
        } else {
            let items = collect_category_files(win_root, user_dir, cat);
            let total_bytes = items
                .iter()
                .fold(0u64, |acc, (_, _, sz)| acc.saturating_add(*sz));
            summaries.push(MigrateCategorySummary {
                category: cat,
                file_count: items.len(),
                total_bytes,
            });
        }
    }
    summaries
}

fn non_clobber_dest_path(dst: &Path) -> io::Result<PathBuf> {
    if fs::symlink_metadata(dst).is_err() {
        return Ok(dst.to_path_buf());
    }
    let parent = dst.parent().unwrap_or_else(|| Path::new("."));
    let stem = dst.file_stem().and_then(|s| s.to_str()).unwrap_or("tep");
    let ext = dst.extension().and_then(|e| e.to_str());
    for n in 1..=999u32 {
        let name = match ext {
            Some(e) if !e.is_empty() => format!("{} (Windows {}).{}", stem, n, e),
            _ => format!("{} (Windows {})", stem, n),
        };
        let candidate = parent.join(name);
        if fs::symlink_metadata(&candidate).is_err() {
            return Ok(candidate);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Quá 999 tệp trùng tên trong thư mục đích",
    ))
}

fn resolve_xdg_user_dir(
    target_home: &Path,
    xdg_key: &str,
    vi_name: &str,
    en_name: &str,
) -> PathBuf {
    if let Ok(out) = Command::new("xdg-user-dir")
        .arg(xdg_key)
        .env("HOME", target_home)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
            if p != target_home && p.is_absolute() && p.starts_with(target_home) {
                return p;
            }
        }
    }
    let vi = target_home.join(vi_name);
    if vi.is_dir() {
        vi
    } else {
        target_home.join(en_name)
    }
}

fn free_bytes_for_dir(dir: &Path) -> Option<u64> {
    let probe = if dir.exists() {
        dir
    } else {
        dir.parent().unwrap_or_else(|| Path::new("/"))
    };
    let out = Command::new("df")
        .args(["-B1", "--output=avail", &probe.to_string_lossy()])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .nth(1)
        .and_then(|s| s.trim().parse::<u64>().ok())
}

fn category_destination_dir(target_home: &Path, cat: MigrateCategory) -> PathBuf {
    match cat {
        MigrateCategory::Documents => {
            resolve_xdg_user_dir(target_home, "DOCUMENTS", "Tài liệu", "Documents")
        }
        MigrateCategory::Pictures => {
            resolve_xdg_user_dir(target_home, "PICTURES", "Hình ảnh", "Pictures")
        }
        MigrateCategory::Desktop => {
            resolve_xdg_user_dir(target_home, "DESKTOP", "Màn hình nền", "Desktop")
        }
        MigrateCategory::Downloads => {
            resolve_xdg_user_dir(target_home, "DOWNLOAD", "Tải về", "Downloads")
        }
        MigrateCategory::Music => resolve_xdg_user_dir(target_home, "MUSIC", "Nhạc", "Music"),
        MigrateCategory::Videos => resolve_xdg_user_dir(target_home, "VIDEOS", "Video", "Videos"),
        MigrateCategory::ZaloFiles => {
            category_destination_dir(target_home, MigrateCategory::Documents)
                .join("Zalo Received Files")
        }
        MigrateCategory::WindowsFonts => target_home.join(".local/share/fonts/windows-imported"),
        MigrateCategory::BrowserBookmarks => {
            category_destination_dir(target_home, MigrateCategory::Desktop)
        }
    }
}

fn open_readonly_nofollow(path: &Path) -> io::Result<File> {
    let mut opts = fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    opts.custom_flags(O_NOFOLLOW_FLAG);
    opts.open(path)
}

pub fn copy_selected_categories<F>(
    win_root: &Path,
    user_dir: &Path,
    target_home: &Path,
    categories: &[MigrateCategory],
    cancel: &AtomicBool,
    mut on_progress: F,
) -> MigrateResult
where
    F: FnMut(MigrateProgress),
{
    let mut result = MigrateResult::default();
    let has_zalo = categories.contains(&MigrateCategory::ZaloFiles);
    let mut seen_srcs: HashSet<PathBuf> = HashSet::new();
    let mut work: Vec<(MigrateCategory, PathBuf, PathBuf, u64)> = Vec::new();
    let mut total_planned_bytes = 0u64;
    let mut want_bookmarks = false;
    for &cat in categories {
        if cat == MigrateCategory::BrowserBookmarks {
            want_bookmarks = true;
            continue;
        }
        for (src, rel, sz) in collect_category_files(win_root, user_dir, cat) {
            // Tránh chép trùng `Documents/Zalo Received Files` khi người dùng chọn cả Documents & ZaloFiles
            if has_zalo
                && cat == MigrateCategory::Documents
                && rel.starts_with("Zalo Received Files")
            {
                continue;
            }
            if !seen_srcs.insert(src.clone()) {
                continue;
            }
            total_planned_bytes = total_planned_bytes.saturating_add(sz);
            work.push((cat, src, rel, sz));
        }
    }

    if let Some(avail) = free_bytes_for_dir(target_home) {
        let reserve = 128 * 1024 * 1024u64;
        if total_planned_bytes > 0 && avail < total_planned_bytes.saturating_add(reserve) {
            result.errors.push(format!(
                "Không đủ dung lượng đĩa trống (cần ~{} MiB + dự phòng 128 MiB, hiện còn {} MiB).",
                total_planned_bytes / (1024 * 1024),
                avail / (1024 * 1024)
            ));
            return result;
        }
    }

    let total_files = work.len() + usize::from(want_bookmarks);
    let mut done_files = 0usize;
    let mut dest_roots: HashMap<MigrateCategory, PathBuf> = HashMap::new();
    for &cat in categories {
        dest_roots.insert(cat, category_destination_dir(target_home, cat));
    }

    for (cat, src, rel, sz) in work {
        if cancel.load(Ordering::Relaxed) {
            result.cancelled = true;
            break;
        }
        let dest_root = dest_roots
            .entry(cat)
            .or_insert_with(|| category_destination_dir(target_home, cat));
        let raw_dst = dest_root.join(&rel);
        if let Some(parent) = raw_dst.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                result
                    .errors
                    .push(format!("Không tạo được '{}': {}", parent.display(), e));
                done_files = done_files.saturating_add(1);
                continue;
            }
        }

        // Bỏ qua an toàn nếu tệp đích đã tồn tại và có cùng kích thước
        if let Ok(dst_meta) = fs::symlink_metadata(&raw_dst) {
            if dst_meta.file_type().is_file() && dst_meta.len() == sz {
                result.skipped_files = result.skipped_files.saturating_add(1);
                done_files = done_files.saturating_add(1);
                on_progress(MigrateProgress {
                    current_label: format!("Bỏ qua (đã có): {}", rel.display()),
                    done_files,
                    total_files,
                    copied_bytes: result.copied_bytes,
                });
                continue;
            }
        }

        if cat == MigrateCategory::WindowsFonts {
            let mut magic = [0u8; 4];
            let valid_font = open_readonly_nofollow(&src)
                .and_then(|mut f| f.read_exact(&mut magic))
                .map(|()| is_valid_font_magic(&magic))
                .unwrap_or(false);
            if !valid_font {
                result.skipped_files = result.skipped_files.saturating_add(1);
                done_files = done_files.saturating_add(1);
                continue;
            }
        }

        let final_dst = match non_clobber_dest_path(&raw_dst) {
            Ok(p) => p,
            Err(e) => {
                result
                    .errors
                    .push(format!("Lỗi đặt tên đích '{}': {}", raw_dst.display(), e));
                done_files = done_files.saturating_add(1);
                continue;
            }
        };
        let copy_res = (|| -> io::Result<u64> {
            let mut reader = open_readonly_nofollow(&src)?;
            let parent = final_dst.parent().unwrap_or_else(|| Path::new("."));
            let mut tmp = NamedTempFile::new_in(parent)?;
            let mut buf = [0u8; 64 * 1024];
            let mut copied = 0u64;
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(io::Error::new(
                        io::ErrorKind::Interrupted,
                        "Đã hủy sao chép",
                    ));
                }
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                if let Some(chunk) = buf.get(..n) {
                    tmp.as_file_mut().write_all(chunk)?;
                    copied = copied.saturating_add(n as u64);
                }
            }
            #[cfg(unix)]
            {
                let _ = tmp
                    .as_file()
                    .set_permissions(fs::Permissions::from_mode(0o644));
            }
            tmp.persist_noclobber(&final_dst).map_err(|e| e.error)?;
            Ok(copied)
        })();

        match copy_res {
            Ok(bytes) => {
                result.copied_files = result.copied_files.saturating_add(1);
                result.copied_bytes = result.copied_bytes.saturating_add(bytes);
                if cat == MigrateCategory::WindowsFonts {
                    result.fonts_installed = result.fonts_installed.saturating_add(1);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {
                result.cancelled = true;
                break;
            }
            Err(e) => {
                result
                    .errors
                    .push(format!("Lỗi chép '{}': {}", src.display(), e));
            }
        }

        done_files = done_files.saturating_add(1);
        on_progress(MigrateProgress {
            current_label: format!("{}: {}", cat.title(), rel.display()),
            done_files,
            total_files,
            copied_bytes: result.copied_bytes,
        });
    }

    if result.fonts_installed > 0 {
        let _ = Command::new("fc-cache")
            .args([
                "-f",
                &category_destination_dir(target_home, MigrateCategory::WindowsFonts)
                    .to_string_lossy(),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    if want_bookmarks && !cancel.load(Ordering::Relaxed) {
        if let Ok((count, html)) = extract_chromium_bookmarks_to_netscape_html(user_dir) {
            if count > 0 {
                let desktop = category_destination_dir(target_home, MigrateCategory::Desktop);
                let out_dir = if desktop.is_dir() || fs::create_dir_all(&desktop).is_ok() {
                    desktop
                } else {
                    target_home.to_path_buf()
                };
                let write_res = (|| -> io::Result<PathBuf> {
                    let dst = non_clobber_dest_path(&out_dir.join("Dau-trang-tu-Windows.html"))?;
                    let mut tmp = NamedTempFile::new_in(&out_dir)?;
                    tmp.write_all(html.as_bytes())?;
                    #[cfg(unix)]
                    {
                        let _ = tmp
                            .as_file()
                            .set_permissions(fs::Permissions::from_mode(0o644));
                    }
                    tmp.persist_noclobber(&dst).map_err(|e| e.error)?;
                    Ok(dst)
                })();
                match write_res {
                    Ok(dst) => {
                        result.copied_files = result.copied_files.saturating_add(1);
                        result.copied_bytes = result.copied_bytes.saturating_add(html.len() as u64);
                        result.bookmarks_output = Some(dst);
                    }
                    Err(e) => {
                        result
                            .errors
                            .push(format!("Không ghi được tệp dấu trang: {}", e));
                    }
                }
            }
        }
        done_files = done_files.saturating_add(1);
        on_progress(MigrateProgress {
            current_label: "Hoàn tất chuyển dấu trang trình duyệt".to_string(),
            done_files,
            total_files,
            copied_bytes: result.copied_bytes,
        });
    }

    result
}
