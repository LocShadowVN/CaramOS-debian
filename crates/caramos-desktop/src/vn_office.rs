//! Tiện ích Hành chính – Văn phòng Việt Nam thuần Rust (`vn_office`):
//! - Chữ ký số & USB Token (PKCS#11 `opensc-pkcs11.so`, dịch vụ `pcscd`, đăng ký an toàn vào hồ sơ Firefox ESR).
//! - Bộ chuyển mã phông chữ tiếng Việt 100% thuần Rust (`TCVN3 (ABC)` & `VNI-Windows` ↔ `Unicode`).
//! - Đồng bộ mẫu văn bản hành chính chuẩn Nghị định 30/2020/NĐ-CP vào `~/Mẫu` của người dùng.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tempfile::NamedTempFile;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

pub const VN_ADMIN_APT_PACKAGES: &[&str] = &[
    "pcscd",
    "libccid",
    "opensc",
    "opensc-pkcs11",
    "libnss3-tools",
];

const MAX_CONVERT_FILE_BYTES: u64 = 16 * 1024 * 1024;
const OPENSC_MODULE_NAME: &str = "OpenSC VN USB Token";
const OPENSC_LIB_CANDIDATES: &[&str] = &[
    "/usr/lib/x86_64-linux-gnu/opensc-pkcs11.so",
    "/usr/lib/x86_64-linux-gnu/pkcs11/opensc-pkcs11.so",
    "/usr/lib/opensc-pkcs11.so",
];

#[derive(Debug, Clone, Default)]
pub struct Pkcs11RegisterReport {
    pub lib_path: Option<PathBuf>,
    pub registered: Vec<PathBuf>,
    pub already_present: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct SmartCardStatus {
    pub installed_packages: Vec<String>,
    pub missing_packages: Vec<String>,
    pub pcscd_active: bool,
    pub opensc_lib: Option<PathBuf>,
    pub readers: Vec<String>,
    pub firefox_profiles: Vec<PathBuf>,
    pub firefox_registered: usize,
}

impl SmartCardStatus {
    pub fn packages_ready(&self) -> bool {
        self.missing_packages.is_empty()
    }
}

/// Tìm thư viện `opensc-pkcs11.so` thật (không chấp nhận symlink thoát ra ngoài `/usr/lib`).
pub fn find_opensc_pkcs11_lib() -> Option<PathBuf> {
    for raw in OPENSC_LIB_CANDIDATES {
        let p = Path::new(raw);
        let Ok(meta) = fs::symlink_metadata(p) else {
            continue;
        };
        if !meta.file_type().is_file() && !meta.file_type().is_symlink() {
            continue;
        }
        if let Ok(canon) = fs::canonicalize(p) {
            if canon.is_file() && canon.starts_with("/usr/lib") {
                return Some(canon);
            }
        }
    }
    None
}

/// Tìm các thư mục hồ sơ Firefox ESR / Firefox thật bên trong `home` (bỏ qua symlink).
pub fn discover_firefox_profiles_in(home: &Path) -> Vec<PathBuf> {
    let mut profiles = Vec::new();
    let roots = [
        home.join(".mozilla/firefox"),
        home.join("snap/firefox/common/.mozilla/firefox"),
    ];
    for root in roots {
        let Ok(root_meta) = fs::symlink_metadata(&root) else {
            continue;
        };
        if !root_meta.file_type().is_dir() {
            continue;
        }
        let Ok(rd) = fs::read_dir(&root) else {
            continue;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.file_type().is_dir() {
                continue;
            }
            let is_profile = path.join("cert9.db").is_file()
                || path.join("pkcs11.txt").is_file()
                || path.join("prefs.js").is_file();
            if is_profile {
                profiles.push(path);
            }
        }
    }
    profiles.sort();
    profiles
}

pub fn pkcs11_list_has_opensc(modutil_stdout: &str) -> bool {
    let lower = modutil_stdout.to_ascii_lowercase();
    lower.contains("opensc-pkcs11") || lower.contains("opensc vn usb token")
}

/// Đăng ký mô-đun PKCS#11 `opensc-pkcs11.so` vào tất cả hồ sơ Firefox ESR trong `home`.
/// Thực thi trực tiếp `modutil` (không qua shell), idempotent, và kiểm tra đường dẫn hồ sơ nằm gọn trong `home`.
pub fn register_opensc_in_firefox_profiles(home: &Path) -> Pkcs11RegisterReport {
    let mut report = Pkcs11RegisterReport::default();
    let Some(lib_path) = find_opensc_pkcs11_lib() else {
        return report;
    };
    let lib_str = lib_path.to_string_lossy().to_string();
    report.lib_path = Some(lib_path.clone());

    let Ok(canon_home) = fs::canonicalize(home) else {
        return report;
    };
    let profiles = discover_firefox_profiles_in(home);
    for profile in profiles {
        let Ok(canon_profile) = fs::canonicalize(&profile) else {
            report
                .failed
                .push((profile, "Không xác minh được đường dẫn hồ sơ".to_string()));
            continue;
        };
        if !canon_profile.starts_with(&canon_home) {
            report
                .failed
                .push((profile, "Hồ sơ nằm ngoài thư mục người dùng".to_string()));
            continue;
        }
        let dbdir = format!("sql:{}", canon_profile.display());
        if profile.join(".parentlock").exists() || profile.join("lock").exists() {
            report.failed.push((
                profile,
                "Firefox đang chạy và khóa hồ sơ (NSS). Hãy đóng Firefox hoàn toàn rồi bấm lại."
                    .to_string(),
            ));
            continue;
        }
        let list_out = Command::new("modutil")
            .args(["-dbdir", &dbdir, "-list"])
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .output();
        match list_out {
            Ok(out) if out.status.success() => {
                let text = String::from_utf8_lossy(&out.stdout);
                if pkcs11_list_has_opensc(&text) {
                    report.already_present.push(profile);
                    continue;
                }
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                report.failed.push((
                    profile,
                    if err.is_empty() {
                        "Không đọc được cơ sở dữ liệu NSS của Firefox".to_string()
                    } else {
                        err
                    },
                ));
                continue;
            }
            Err(e) => {
                report.failed.push((
                    profile,
                    format!("Chưa có công cụ modutil (gói libnss3-tools): {}", e),
                ));
                continue;
            }
        }

        let add_out = Command::new("modutil")
            .args([
                "-dbdir",
                &dbdir,
                "-add",
                OPENSC_MODULE_NAME,
                "-libfile",
                &lib_str,
                "-force",
            ])
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .output();
        match add_out {
            Ok(out) if out.status.success() => {
                report.registered.push(profile);
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                report.failed.push((
                    profile,
                    if err.is_empty() {
                        "Đăng ký mô-đun PKCS#11 vào Firefox thất bại".to_string()
                    } else {
                        err
                    },
                ));
            }
            Err(e) => {
                report
                    .failed
                    .push((profile, format!("Không chạy được modutil: {}", e)));
            }
        }
    }
    report
}

fn check_pcscd_active() -> bool {
    for unit in ["pcscd.socket", "pcscd.service"] {
        let ok = Command::new("systemctl")
            .args(["is-active", "--quiet", unit])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            return true;
        }
    }
    false
}

fn list_opensc_readers() -> Vec<String> {
    let Ok(out) = Command::new("opensc-tool")
        .arg("--list-readers")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut readers = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with("Nr.")
            || trimmed.starts_with("No smart card")
        {
            continue;
        }
        if trimmed
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
        {
            readers.push(trimmed.to_string());
        }
    }
    readers
}

pub fn inspect_smartcard_status(home: &Path) -> SmartCardStatus {
    let installed_debs = crate::snapshot_installed_debs();
    let mut installed_packages = Vec::new();
    let mut missing_packages = Vec::new();
    for &pkg in VN_ADMIN_APT_PACKAGES {
        if installed_debs.contains(pkg) {
            installed_packages.push(pkg.to_string());
        } else {
            missing_packages.push(pkg.to_string());
        }
    }

    let opensc_lib = find_opensc_pkcs11_lib();
    let pcscd_active = check_pcscd_active();
    let readers = if installed_debs.contains("opensc") {
        list_opensc_readers()
    } else {
        Vec::new()
    };

    let firefox_profiles = discover_firefox_profiles_in(home);
    let mut firefox_registered = 0usize;
    if opensc_lib.is_some() {
        for profile in &firefox_profiles {
            let dbdir = format!("sql:{}", profile.display());
            if let Ok(out) = Command::new("modutil")
                .args(["-dbdir", &dbdir, "-list"])
                .env("LC_ALL", "C")
                .stdin(Stdio::null())
                .output()
            {
                if out.status.success()
                    && pkcs11_list_has_opensc(&String::from_utf8_lossy(&out.stdout))
                {
                    firefox_registered = firefox_registered.saturating_add(1);
                }
            }
        }
    }

    SmartCardStatus {
        installed_packages,
        missing_packages,
        pcscd_active,
        opensc_lib,
        readers,
        firefox_profiles,
        firefox_registered,
    }
}

pub fn resolve_user_templates_dir(home: &Path) -> PathBuf {
    if let Ok(out) = Command::new("xdg-user-dir")
        .arg("TEMPLATES")
        .stdin(Stdio::null())
        .output()
    {
        if out.status.success() {
            let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !raw.is_empty() && raw != home.to_string_lossy() {
                let p = PathBuf::from(raw);
                if p.starts_with(home) {
                    return p;
                }
            }
        }
    }
    let vi = home.join("Mẫu");
    if vi.is_dir() {
        vi
    } else {
        home.join("Templates")
    }
}

/// Đồng bộ mẫu văn bản chuẩn Nghị định 30/2020/NĐ-CP và Office vào thư mục `~/Mẫu` của người dùng.
/// Bỏ qua mọi symlink và không ghi đè tệp người dùng đã có.
pub fn sync_nd30_templates_to_user(home: &Path) -> Result<usize, String> {
    let candidates = [
        "/usr/share/caramos/templates/vi",
        "/usr/share/caramos/caramos-ota/templates/vi",
    ];
    let Some(src_dir) = candidates.iter().map(Path::new).find(|p| p.is_dir()) else {
        return Err(
            "Không tìm thấy thư mục mẫu văn bản hệ thống (/usr/share/caramos/templates/vi)."
                .to_string(),
        );
    };
    let dst_dir = resolve_user_templates_dir(home);
    fs::create_dir_all(&dst_dir)
        .map_err(|e| format!("Không tạo được thư mục '{}': {}", dst_dir.display(), e))?;
    let mut copied = 0usize;
    let rd = fs::read_dir(src_dir)
        .map_err(|e| format!("Không đọc được '{}': {}", src_dir.display(), e))?;
    for entry in rd.flatten() {
        let src = entry.path();
        let Ok(meta) = fs::symlink_metadata(&src) else {
            continue;
        };
        if !meta.file_type().is_file() {
            continue;
        }
        let Some(name) = src.file_name() else {
            continue;
        };
        let dst = dst_dir.join(name);
        if fs::symlink_metadata(&dst).is_ok() {
            continue;
        }
        fs::copy(&src, &dst)
            .map_err(|e| format!("Không sao chép được '{}': {}", dst.display(), e))?;
        copied = copied.saturating_add(1);
    }
    let marker = home.join(".config/caramos/templates-nd30-v1");
    if let Some(parent) = marker.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&marker, b"1\n");
    Ok(copied)
}

// ============================================================================
// BỘ CHUYỂN MÃ PHÔNG CHỮ TIẾNG VIỆT (TCVN3 / VNI-Windows ↔ Unicode)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VnEncoding {
    Unicode,
    Tcvn3,
    VniWindows,
}

impl VnEncoding {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Unicode => "Unicode (Chuẩn UTF-8)",
            Self::Tcvn3 => "TCVN3 (ABC / .VnTime)",
            Self::VniWindows => "VNI-Windows",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VnConvertMode {
    AutoToUnicode,
    Tcvn3ToUnicode,
    VniToUnicode,
    UnicodeToTcvn3,
}

const TCVN3_TO_UNICODE_TABLE: &[(char, char)] = &[
    // Chữ hoa cơ sở trong TCVN3 (.VnTime)
    ('\u{00A1}', 'Ă'),
    ('\u{00A2}', 'Â'),
    ('\u{00A3}', 'Ê'),
    ('\u{00A4}', 'Ô'),
    ('\u{00A5}', 'Ơ'),
    ('\u{00A6}', 'Ư'),
    ('\u{00A7}', 'Đ'),
    // Chữ thường cơ sở
    ('\u{00A8}', 'ă'),
    ('\u{00A9}', 'â'),
    ('\u{00AA}', 'ê'),
    ('\u{00AB}', 'ô'),
    ('\u{00AC}', 'ơ'),
    ('\u{00AD}', 'ư'),
    ('\u{00AE}', 'đ'),
    // a
    ('\u{00B5}', 'à'),
    ('\u{00B6}', 'ả'),
    ('\u{00B7}', 'ã'),
    ('\u{00B8}', 'á'),
    ('\u{00B9}', 'ạ'),
    // ă
    ('\u{00BB}', 'ằ'),
    ('\u{00BC}', 'ẳ'),
    ('\u{00BD}', 'ẵ'),
    ('\u{00BE}', 'ắ'),
    ('\u{00C6}', 'ặ'),
    // â
    ('\u{00C7}', 'ầ'),
    ('\u{00C8}', 'ẩ'),
    ('\u{00C9}', 'ẫ'),
    ('\u{00CA}', 'ấ'),
    ('\u{00CB}', 'ậ'),
    // e
    ('\u{00CC}', 'è'),
    ('\u{00CE}', 'ẻ'),
    ('\u{00CF}', 'ẽ'),
    ('\u{00D0}', 'é'),
    ('\u{00D1}', 'ẹ'),
    // ê
    ('\u{00D2}', 'ề'),
    ('\u{00D3}', 'ể'),
    ('\u{00D4}', 'ễ'),
    ('\u{00D5}', 'ế'),
    ('\u{00D6}', 'ệ'),
    // i
    ('\u{00D7}', 'ì'),
    ('\u{00D8}', 'ỉ'),
    ('\u{00DC}', 'ĩ'),
    ('\u{00DD}', 'í'),
    ('\u{00DE}', 'ị'),
    // o
    ('\u{00DF}', 'ò'),
    ('\u{00E1}', 'ỏ'),
    ('\u{00E2}', 'õ'),
    ('\u{00E3}', 'ó'),
    ('\u{00E4}', 'ọ'),
    // ô
    ('\u{00E5}', 'ồ'),
    ('\u{00E6}', 'ổ'),
    ('\u{00E7}', 'ỗ'),
    ('\u{00E8}', 'ố'),
    ('\u{00E9}', 'ộ'),
    // ơ
    ('\u{00EA}', 'ờ'),
    ('\u{00EB}', 'ở'),
    ('\u{00EC}', 'ỡ'),
    ('\u{00ED}', 'ớ'),
    ('\u{00EE}', 'ợ'),
    // u
    ('\u{00EF}', 'ù'),
    ('\u{00F1}', 'ủ'),
    ('\u{00F2}', 'ũ'),
    ('\u{00F3}', 'ú'),
    ('\u{00F4}', 'ụ'),
    // ư
    ('\u{00F5}', 'ừ'),
    ('\u{00F6}', 'ử'),
    ('\u{00F7}', 'ữ'),
    ('\u{00F8}', 'ứ'),
    ('\u{00F9}', 'ự'),
    // y
    ('\u{00FA}', 'ỳ'),
    ('\u{00FB}', 'ỷ'),
    ('\u{00FC}', 'ỹ'),
    ('\u{00FD}', 'ý'),
    ('\u{00FE}', 'ỵ'),
];

fn lookup_tcvn3_char(ch: char) -> Option<char> {
    TCVN3_TO_UNICODE_TABLE
        .iter()
        .find(|&&(src, _)| src == ch)
        .map(|&(_, dst)| dst)
}

fn lookup_unicode_to_tcvn3(ch: char) -> Option<char> {
    if let Some(&(tcvn, _)) = TCVN3_TO_UNICODE_TABLE.iter().find(|&&(_, uni)| uni == ch) {
        return Some(tcvn);
    }
    // Chữ hoa có dấu trong Unicode không có điểm mã riêng trong TCVN3 (ABC);
    // giữ dạng chữ hoa cơ sở tương ứng của .VnTimeH / TCVN3 nếu có.
    let upper_base = match ch {
        'À' | 'Á' | 'Ả' | 'Ã' | 'Ạ' => 'A',
        'Ằ' | 'Ắ' | 'Ẳ' | 'Ẵ' | 'Ặ' => '\u{00A1}',
        'Ầ' | 'Ấ' | 'Ẩ' | 'Ẫ' | 'Ậ' => '\u{00A2}',
        'È' | 'É' | 'Ẻ' | 'Ẽ' | 'Ẹ' => 'E',
        'Ề' | 'Ế' | 'Ể' | 'Ễ' | 'Ệ' => '\u{00A3}',
        'Ì' | 'Í' | 'Ỉ' | 'Ĩ' | 'Ị' => 'I',
        'Ò' | 'Ó' | 'Ỏ' | 'Õ' | 'Ọ' => 'O',
        'Ồ' | 'Ố' | 'Ổ' | 'Ỗ' | 'Ộ' => '\u{00A4}',
        'Ờ' | 'Ớ' | 'Ở' | 'Ỡ' | 'Ợ' => '\u{00A5}',
        'Ù' | 'Ú' | 'Ủ' | 'Ũ' | 'Ụ' => 'U',
        'Ừ' | 'Ứ' | 'Ử' | 'Ữ' | 'Ự' => '\u{00A6}',
        'Ỳ' | 'Ý' | 'Ỷ' | 'Ỹ' | 'Ỵ' => 'Y',
        _ => return None,
    };
    Some(upper_base)
}

pub fn tcvn3_to_unicode(input: &str) -> String {
    let mut out = String::with_capacity(input.len().saturating_mul(2));
    for ch in input.chars() {
        out.push(lookup_tcvn3_char(ch).unwrap_or(ch));
    }
    out
}

pub fn unicode_to_tcvn3(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        out.push(lookup_unicode_to_tcvn3(ch).unwrap_or(ch));
    }
    out
}

fn vni_pair_to_unicode(first: char, second: char) -> Option<char> {
    match (first, second) {
        // a
        ('a', 'ø') => Some('à'),
        ('a', 'ù') => Some('á'),
        ('a', 'û') => Some('ả'),
        ('a', 'õ') => Some('ã'),
        ('a', 'ï') => Some('ạ'),
        ('a', 'ê') => Some('ă'),
        ('a', 'è') => Some('ằ'),
        ('a', 'é') => Some('ắ'),
        ('a', 'ú') => Some('ẳ'),
        ('a', 'ü') => Some('ẵ'),
        ('a', 'ë') => Some('ặ'),
        ('a', 'â') => Some('â'),
        ('a', 'à') => Some('ầ'),
        ('a', 'á') => Some('ấ'),
        ('a', 'å') => Some('ẩ'),
        ('a', 'ã') => Some('ẫ'),
        ('a', 'ä') => Some('ậ'),
        // A
        ('A', 'Ø') => Some('À'),
        ('A', 'Ù') => Some('Á'),
        ('A', 'Û') => Some('Ả'),
        ('A', 'Õ') => Some('Ã'),
        ('A', 'Ï') => Some('Ạ'),
        ('A', 'Ê') => Some('Ă'),
        ('A', 'È') => Some('Ằ'),
        ('A', 'É') => Some('Ắ'),
        ('A', 'Ú') => Some('Ẳ'),
        ('A', 'Ü') => Some('Ẵ'),
        ('A', 'Ë') => Some('Ặ'),
        ('A', 'Â') => Some('Â'),
        ('A', 'À') => Some('Ầ'),
        ('A', 'Á') => Some('Ấ'),
        ('A', 'Å') => Some('Ẩ'),
        ('A', 'Ã') => Some('Ẫ'),
        ('A', 'Ä') => Some('Ậ'),
        // e
        ('e', 'ø') => Some('è'),
        ('e', 'ù') => Some('é'),
        ('e', 'û') => Some('ẻ'),
        ('e', 'õ') => Some('ẽ'),
        ('e', 'ï') => Some('ẹ'),
        ('e', 'â') => Some('ê'),
        ('e', 'à') => Some('ề'),
        ('e', 'á') => Some('ế'),
        ('e', 'å') => Some('ể'),
        ('e', 'ã') => Some('ễ'),
        ('e', 'ä') => Some('ệ'),
        // E
        ('E', 'Ø') => Some('È'),
        ('E', 'Ù') => Some('É'),
        ('E', 'Û') => Some('Ẻ'),
        ('E', 'Õ') => Some('Ẽ'),
        ('E', 'Ï') => Some('Ẹ'),
        ('E', 'Â') => Some('Ê'),
        ('E', 'À') => Some('Ề'),
        ('E', 'Á') => Some('Ế'),
        ('E', 'Å') => Some('Ể'),
        ('E', 'Ã') => Some('Ễ'),
        ('E', 'Ä') => Some('Ệ'),
        // o
        ('o', 'ø') => Some('ò'),
        ('o', 'ù') => Some('ó'),
        ('o', 'û') => Some('ỏ'),
        ('o', 'õ') => Some('õ'),
        ('o', 'ï') => Some('ọ'),
        ('o', 'â') => Some('ô'),
        ('o', 'à') => Some('ồ'),
        ('o', 'á') => Some('ố'),
        ('o', 'å') => Some('ổ'),
        ('o', 'ã') => Some('ỗ'),
        ('o', 'ä') => Some('ộ'),
        // ô (VNI chữ ơ) + dấu thanh
        ('ô', 'ø') => Some('ờ'),
        ('ô', 'ù') => Some('ớ'),
        ('ô', 'û') => Some('ở'),
        ('ô', 'õ') => Some('ỡ'),
        ('ô', 'ï') => Some('ợ'),
        // O
        ('O', 'Ø') => Some('Ò'),
        ('O', 'Ù') => Some('Ó'),
        ('O', 'Û') => Some('Ỏ'),
        ('O', 'Õ') => Some('Õ'),
        ('O', 'Ï') => Some('Ọ'),
        ('O', 'Â') => Some('Ô'),
        ('O', 'À') => Some('Ồ'),
        ('O', 'Á') => Some('Ố'),
        ('O', 'Å') => Some('Ổ'),
        ('O', 'Ã') => Some('Ỗ'),
        ('O', 'Ä') => Some('Ộ'),
        // Ô (VNI chữ Ơ) + dấu thanh
        ('Ô', 'Ø') => Some('Ờ'),
        ('Ô', 'Ù') => Some('Ớ'),
        ('Ô', 'Û') => Some('Ở'),
        ('Ô', 'Õ') => Some('Ỡ'),
        ('Ô', 'Ï') => Some('Ợ'),
        // u
        ('u', 'ø') => Some('ù'),
        ('u', 'ù') => Some('ú'),
        ('u', 'û') => Some('ủ'),
        ('u', 'õ') => Some('ũ'),
        ('u', 'ï') => Some('ụ'),
        // ö (VNI chữ ư) + dấu thanh
        ('ö', 'ø') => Some('ừ'),
        ('ö', 'ù') => Some('ứ'),
        ('ö', 'û') => Some('ử'),
        ('ö', 'õ') => Some('ữ'),
        ('ö', 'ï') => Some('ự'),
        // U
        ('U', 'Ø') => Some('Ù'),
        ('U', 'Ù') => Some('Ú'),
        ('U', 'Û') => Some('Ủ'),
        ('U', 'Õ') => Some('Ũ'),
        ('U', 'Ï') => Some('Ụ'),
        // Ö (VNI chữ Ư) + dấu thanh
        ('Ö', 'Ø') => Some('Ừ'),
        ('Ö', 'Ù') => Some('Ứ'),
        ('Ö', 'Û') => Some('Ử'),
        ('Ö', 'Õ') => Some('Ữ'),
        ('Ö', 'Ï') => Some('Ự'),
        // y
        ('y', 'ø') => Some('ỳ'),
        ('y', 'ù') => Some('ý'),
        ('y', 'û') => Some('ỷ'),
        ('y', 'õ') => Some('ỹ'),
        // Y
        ('Y', 'Ø') => Some('Ỳ'),
        ('Y', 'Ù') => Some('Ý'),
        ('Y', 'Û') => Some('Ỷ'),
        ('Y', 'Õ') => Some('Ỹ'),
        _ => None,
    }
}

fn vni_single_to_unicode(ch: char) -> char {
    match ch {
        'ñ' => 'đ',
        'Ñ' => 'Đ',
        'ô' => 'ơ',
        'Ô' => 'Ơ',
        'ö' => 'ư',
        'Ö' => 'Ư',
        'æ' => 'ỉ',
        'Æ' => 'Ỉ',
        'ó' => 'ĩ',
        'Ó' => 'Ĩ',
        'ò' => 'ị',
        'Ò' => 'Ị',
        'î' => 'ỵ',
        'Î' => 'Ỵ',
        other => other,
    }
}

/// Chuyển chuỗi `VNI-Windows` sang `Unicode` (khớp cặp 2 ký tự trước để không cắt sớm `oâ`/`ôø`/`öù`).
pub fn vni_to_unicode(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len().saturating_mul(2));
    let mut i = 0usize;
    while let Some(&c1) = chars.get(i) {
        if let Some(&c2) = chars.get(i.saturating_add(1)) {
            if let Some(mapped) = vni_pair_to_unicode(c1, c2) {
                out.push(mapped);
                i = i.saturating_add(2);
                continue;
            }
        }
        out.push(vni_single_to_unicode(c1));
        i = i.saturating_add(1);
    }
    out
}

/// Tự động nhận diện bảng mã tiếng Việt (`Unicode`, `TCVN3`, `VNI-Windows`).
pub fn detect_vietnamese_encoding(input: &str) -> VnEncoding {
    // TCVN3 và VNI-Windows thuần 8-bit (<= U+00FF): thấy bất kỳ ký tự Unicode tiếng Việt mở rộng
    // nào (> 0xFF) thì chắc chắn 100% là Unicode — tránh làm hỏng chữ chuẩn như "hóa học" / "mùa".
    if input.chars().any(|c| {
        ('\u{1EA0}'..='\u{1EF9}').contains(&c)
            || matches!(
                c,
                'đ' | 'Đ' | 'ă' | 'Ă' | 'ĩ' | 'Ĩ' | 'ũ' | 'Ũ' | 'ơ' | 'Ơ' | 'ư' | 'Ư'
            )
    }) {
        return VnEncoding::Unicode;
    }

    let chars: Vec<char> = input.chars().collect();
    let mut tcvn_score = 0i32;
    let mut vni_score = 0i32;
    let mut has_vni_marker = false;

    let mut i = 0usize;
    let mut vni_pair_hits = 0i32;
    while let Some(&c) = chars.get(i) {
        if let Some(&next) = chars.get(i.saturating_add(1)) {
            let is_common_unicode_digraph = matches!(
                (c, next),
                ('o' | 'O', 'à' | 'á' | 'ã' | 'À' | 'Á' | 'Ã') | ('u' | 'U', 'à' | 'á' | 'À' | 'Á')
            );
            if !is_common_unicode_digraph && vni_pair_to_unicode(c, next).is_some() {
                vni_pair_hits = vni_pair_hits.saturating_add(1);
                vni_score = vni_score.saturating_add(5);
                i = i.saturating_add(2);
                continue;
            }
        }
        if matches!(c, 'ñ' | 'Ñ' | 'ö' | 'Ö' | 'æ' | 'Æ' | 'î' | 'Î') {
            has_vni_marker = true;
            if vni_pair_hits > 0 {
                vni_score = vni_score.saturating_add(4);
            }
        }
        // Chấm điểm đầy đủ bộ byte ĐẶC TRƯNG của TCVN3 (gồm cả æ/î/ñ/ö và ø/û/ï vì là nguyên âm đơn TCVN3)
        if matches!(
            c,
            '\u{00A1}'..='\u{00AE}'
                | '\u{00B5}'..='\u{00B9}'
                | '\u{00BB}'..='\u{00BE}'
                | '\u{00C6}'..='\u{00CB}'
                | '\u{00D0}'..='\u{00D6}'
                | '\u{00DE}'..='\u{00DF}'
                | '\u{00E5}'
                | '\u{00E6}'
                | '\u{00EB}'
                | '\u{00EE}'
                | '\u{00EF}'
                | '\u{00F1}'
                | '\u{00F6}'
                | '\u{00F8}'
                | '\u{00FB}'
                | '\u{00FC}'
                | '\u{00FE}'
        ) {
            tcvn_score = tcvn_score.saturating_add(3);
        }
        i = i.saturating_add(1);
    }

    if vni_pair_hits > 0 && (has_vni_marker || vni_score >= 10) && vni_score > tcvn_score {
        VnEncoding::VniWindows
    } else if tcvn_score >= 3 && tcvn_score >= vni_score {
        VnEncoding::Tcvn3
    } else if has_vni_marker && vni_pair_hits > 0 {
        VnEncoding::VniWindows
    } else {
        VnEncoding::Unicode
    }
}

pub fn convert_vietnamese_text(input: &str, mode: VnConvertMode) -> (VnEncoding, String) {
    match mode {
        VnConvertMode::Tcvn3ToUnicode => (VnEncoding::Tcvn3, tcvn3_to_unicode(input)),
        VnConvertMode::VniToUnicode => (VnEncoding::VniWindows, vni_to_unicode(input)),
        VnConvertMode::UnicodeToTcvn3 => (VnEncoding::Unicode, unicode_to_tcvn3(input)),
        VnConvertMode::AutoToUnicode => {
            let detected = detect_vietnamese_encoding(input);
            let out = match detected {
                VnEncoding::Tcvn3 => tcvn3_to_unicode(input),
                VnEncoding::VniWindows => vni_to_unicode(input),
                VnEncoding::Unicode => input.to_string(),
            };
            (detected, out)
        }
    }
}

/// Chuyển mã một tệp văn bản thuần sang tệp mới `<stem>_unicode.<ext>` (từ chối symlink,
/// giới hạn ≤ 16 MiB, chặn tệp nhị phân chứa byte NUL, ghi nguyên tử, không ghi đè nguồn).
pub fn convert_text_file_to_unicode(
    src: &Path,
    mode: VnConvertMode,
) -> Result<(PathBuf, VnEncoding), String> {
    let meta = fs::symlink_metadata(src)
        .map_err(|e| format!("Không kiểm tra được tệp '{}': {}", src.display(), e))?;
    if !meta.file_type().is_file() {
        return Err(
            "Chỉ chấp nhận tệp văn bản thông thường (từ chối symlink/thư mục).".to_string(),
        );
    }
    if meta.len() > MAX_CONVERT_FILE_BYTES {
        return Err("Tệp vượt quá giới hạn an toàn 16 MiB.".to_string());
    }
    let raw_bytes =
        fs::read(src).map_err(|e| format!("Không đọc được tệp '{}': {}", src.display(), e))?;
    if raw_bytes.contains(&0) {
        return Err("Tệp chứa byte nhị phân (NUL), không phải tệp văn bản thuần.".to_string());
    }
    let input = match String::from_utf8(raw_bytes) {
        Ok(s) => s,
        Err(e) => {
            // Cho phép tệp TCVN3 / VNI-Windows lưu ở bảng mã 1-byte Windows-1252 / ISO-8859-1
            e.into_bytes().into_iter().map(char::from).collect()
        }
    };
    let (enc, converted) = convert_vietnamese_text(&input, mode);

    let parent = src
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("van-ban");
    let suffix = match mode {
        VnConvertMode::UnicodeToTcvn3 => "tcvn3",
        _ => "unicode",
    };
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("txt");
    let mut dst = parent.join(format!("{}_{}.{}", stem, suffix, ext));
    let mut counter = 1u32;
    while fs::symlink_metadata(&dst).is_ok() {
        dst = parent.join(format!("{}_{}_{}.{}", stem, suffix, counter, ext));
        counter = counter.saturating_add(1);
        if counter > 999 {
            return Err("Quá nhiều tệp trùng tên trong thư mục đích.".to_string());
        }
    }

    let mut tmp = NamedTempFile::new_in(parent)
        .map_err(|e| format!("Không tạo được tệp tạm tại '{}': {}", parent.display(), e))?;
    tmp.write_all(converted.as_bytes())
        .map_err(|e| format!("Lỗi ghi tệp chuyển mã: {}", e))?;
    tmp.as_file()
        .sync_all()
        .map_err(|e| format!("Lỗi fsync tệp chuyển mã: {}", e))?;
    #[cfg(unix)]
    {
        let _ = tmp
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o644));
    }
    tmp.persist(&dst)
        .map_err(|e| format!("Không lưu được tệp đích '{}': {}", dst.display(), e.error))?;
    Ok((dst, enc))
}

fn unescape_xml_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp_pos) = rest.find('&') {
        let Some(before) = rest.get(..amp_pos) else {
            break;
        };
        out.push_str(before);
        let Some(after_amp) = rest.get(amp_pos + 1..) else {
            out.push('&');
            return out;
        };
        let Some(semi_rel) = after_amp.find(';') else {
            out.push('&');
            out.push_str(after_amp);
            return out;
        };
        if semi_rel == 0 || semi_rel > 12 {
            out.push('&');
            rest = after_amp;
            continue;
        }
        let ent = after_amp.get(..semi_rel).unwrap_or("");
        let decoded = match ent {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "amp" => Some('&'),
            s if s.starts_with("#x") || s.starts_with("#X") => s
                .get(2..)
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .and_then(char::from_u32),
            s if s.starts_with('#') => s
                .get(1..)
                .and_then(|d| d.parse::<u32>().ok())
                .and_then(char::from_u32),
            _ => None,
        };
        if let Some(ch) = decoded {
            out.push(ch);
            rest = after_amp.get(semi_rel + 1..).unwrap_or("");
        } else {
            out.push('&');
            rest = after_amp;
        }
    }
    out.push_str(rest);
    out
}

fn escape_xml_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

fn is_legacy_vn_font_name(name: &str) -> Option<VnEncoding> {
    let trimmed = name.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with(".vn") {
        Some(VnEncoding::Tcvn3)
    } else if lower.starts_with("vni-") || lower.starts_with("vni ") {
        Some(VnEncoding::VniWindows)
    } else {
        None
    }
}

fn rewrite_xml_text_elements(
    xml: &str,
    open_tag: &str,
    close_tag: &str,
    mode: VnConvertMode,
) -> (String, usize) {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    let mut converted_runs = 0usize;
    while let Some(pos) = rest.find(open_tag) {
        let Some(before) = rest.get(..pos) else { break };
        out.push_str(before);
        let Some(after_open_start) = rest.get(pos..) else {
            break;
        };
        let Some(gt_rel) = after_open_start.find('>') else {
            out.push_str(after_open_start);
            return (out, converted_runs);
        };
        let Some(tag_head) = after_open_start.get(..=gt_rel) else {
            break;
        };
        // Đảm bảo đúng tên thẻ (theo sau là '>' hoặc khoảng trắng XML) và không phải thẻ tự đóng `<w:t/>`
        let next_ch = tag_head.chars().nth(open_tag.chars().count());
        if !next_ch.is_some_and(|c| c == '>' || c.is_ascii_whitespace()) || tag_head.ends_with("/>")
        {
            out.push_str(tag_head);
            rest = after_open_start.get(gt_rel + 1..).unwrap_or("");
            continue;
        }
        out.push_str(tag_head);
        let Some(inner_start) = after_open_start.get(gt_rel + 1..) else {
            break;
        };
        let Some(end_rel) = inner_start.find(close_tag) else {
            out.push_str(inner_start);
            return (out, converted_runs);
        };
        let raw_inner = inner_start.get(..end_rel).unwrap_or("");
        let decoded = unescape_xml_text(raw_inner);
        let (_, conv) = convert_vietnamese_text(&decoded, mode);
        if conv != decoded {
            converted_runs = converted_runs.saturating_add(1);
        }
        out.push_str(&escape_xml_text(&conv));
        out.push_str(close_tag);
        rest = inner_start.get(end_rel + close_tag.len()..).unwrap_or("");
    }
    out.push_str(rest);
    (out, converted_runs)
}

fn normalize_legacy_font_attrs(xml: &str) -> (String, Option<VnEncoding>) {
    let mut out = xml.to_string();
    let mut detected: Option<VnEncoding> = None;
    for attr in [
        "w:ascii=\"",
        "w:hAnsi=\"",
        "w:cs=\"",
        "val=\"",
        "typeface=\"",
        "style:font-name=\"",
        "fo:font-family=\"",
        "svg:font-family=\"",
    ] {
        let mut rebuilt = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(pos) = rest.find(attr) {
            rebuilt.push_str(rest.get(..pos + attr.len()).unwrap_or(""));
            let after = rest.get(pos + attr.len()..).unwrap_or("");
            if let Some(q_end) = after.find('"') {
                let font_val = after.get(..q_end).unwrap_or("");
                if let Some(enc) = is_legacy_vn_font_name(font_val) {
                    if detected.is_none() {
                        detected = Some(enc);
                    }
                    rebuilt.push_str("Times New Roman\"");
                } else {
                    rebuilt.push_str(font_val);
                    rebuilt.push('"');
                }
                rest = after.get(q_end + 1..).unwrap_or("");
            } else {
                rebuilt.push_str(after);
                rest = "";
            }
        }
        rebuilt.push_str(rest);
        out = rebuilt;
    }
    (out, detected)
}

/// Chuyển mã nội dung XML của tệp Word `.docx` (giữ nguyên bảng, căn lề, chữ ký, NĐ30).
pub fn convert_docx_xml(xml: &str, mode: VnConvertMode) -> (String, usize) {
    let (norm_xml, font_enc) = normalize_legacy_font_attrs(xml);
    let eff_mode = match (mode, font_enc) {
        (VnConvertMode::AutoToUnicode, Some(VnEncoding::Tcvn3)) => VnConvertMode::Tcvn3ToUnicode,
        (VnConvertMode::AutoToUnicode, Some(VnEncoding::VniWindows)) => VnConvertMode::VniToUnicode,
        _ => mode,
    };
    rewrite_xml_text_elements(&norm_xml, "<w:t", "</w:t>", eff_mode)
}

/// Chuyển mã nội dung `xl/sharedStrings.xml` của bảng tính Excel `.xlsx`.
pub fn convert_xlsx_shared_strings_xml(xml: &str, mode: VnConvertMode) -> (String, usize) {
    rewrite_xml_text_elements(xml, "<t", "</t>", mode)
}

pub fn convert_pptx_slide_xml(xml: &str, mode: VnConvertMode) -> (String, usize) {
    let (norm, font_hint) = normalize_legacy_font_attrs(xml);
    let eff = match (mode, font_hint) {
        (VnConvertMode::AutoToUnicode, Some(VnEncoding::Tcvn3)) => VnConvertMode::Tcvn3ToUnicode,
        (VnConvertMode::AutoToUnicode, Some(VnEncoding::VniWindows)) => VnConvertMode::VniToUnicode,
        _ => mode,
    };
    rewrite_xml_text_elements(&norm, "<a:t", "</a:t>", eff)
}

pub fn convert_odf_content_xml(xml: &str, mode: VnConvertMode) -> (String, usize) {
    let (norm, font_hint) = normalize_legacy_font_attrs(xml);
    let eff = match (mode, font_hint) {
        (VnConvertMode::AutoToUnicode, Some(VnEncoding::Tcvn3)) => VnConvertMode::Tcvn3ToUnicode,
        (VnConvertMode::AutoToUnicode, Some(VnEncoding::VniWindows)) => VnConvertMode::VniToUnicode,
        _ => mode,
    };
    // ODF cho phép <text:span> lồng trong <text:p>: chuyển từng đoạn text giữa các thẻ XML để không thoát thẻ hay chuyển đúp
    if let Some(body_start) = norm.find("<office:body") {
        let prefix = norm.get(..body_start).unwrap_or("");
        let body = norm.get(body_start..).unwrap_or("");
        let (converted_body, count) = convert_html_text(body, eff);
        (format!("{}{}", prefix, converted_body), count)
    } else {
        convert_html_text(&norm, eff)
    }
}

/// Chuyển mã nội dung HTML (giữ nguyên mọi thẻ `<...>`, chỉ chuyển phần văn bản bên ngoài thẻ).
pub fn convert_html_text(html: &str, mode: VnConvertMode) -> (String, usize) {
    let mut out = String::with_capacity(html.len());
    let mut cursor = 0usize;
    let mut segments = 0usize;
    while let Some(open_rel) = html.get(cursor..).and_then(|s| s.find('<')) {
        let open = cursor + open_rel;
        if let Some(chunk) = html.get(cursor..open) {
            if !chunk.trim().is_empty() {
                let decoded = unescape_xml_text(chunk);
                let (_, converted) = convert_vietnamese_text(&decoded, mode);
                if converted != decoded {
                    segments = segments.saturating_add(1);
                }
                out.push_str(&escape_xml_text(&converted));
            } else {
                out.push_str(chunk);
            }
        }
        let Some(close_rel) = html.get(open..).and_then(|s| s.find('>')) else {
            if let Some(rest) = html.get(open..) {
                out.push_str(rest);
            }
            return (out, segments);
        };
        let close = open + close_rel + 1;
        if let Some(tag) = html.get(open..close) {
            out.push_str(tag);
        }
        cursor = close;
    }
    if let Some(tail) = html.get(cursor..) {
        if !tail.trim().is_empty() {
            let decoded = unescape_xml_text(tail);
            let (_, converted) = convert_vietnamese_text(&decoded, mode);
            if converted != decoded {
                segments = segments.saturating_add(1);
            }
            out.push_str(&escape_xml_text(&converted));
        } else {
            out.push_str(tail);
        }
    }
    (out, segments)
}

/// Chuyển mã tệp Office ngoại tuyến (`.docx`, `.xlsx`, `.pptx`, `.odt`, `.ods`, `.odp`, giữ nguyên định dạng),
/// ghi sang `<stem>_unicode.<ext>`.
pub fn convert_office_file_to_unicode(
    src: &Path,
    mode: VnConvertMode,
) -> Result<(PathBuf, usize), String> {
    let meta = fs::symlink_metadata(src)
        .map_err(|e| format!("Không kiểm tra được tệp '{}': {}", src.display(), e))?;
    if !meta.file_type().is_file() {
        return Err("Chỉ chấp nhận tệp Office thông thường (từ chối symlink).".to_string());
    }
    if meta.len() > MAX_CONVERT_FILE_BYTES {
        return Err("Tệp vượt quá giới hạn an toàn 16 MiB.".to_string());
    }
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(
        ext.as_str(),
        "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp"
    ) {
        return Err(
            "Chỉ hỗ trợ tệp Word (.docx), Excel (.xlsx), PowerPoint (.pptx) hoặc OpenDocument (.odt/.ods/.odp)."
                .to_string(),
        );
    }

    const MAX_OOXML_UNCOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;
    let list_out = Command::new("unzip")
        .args(["-Z", "-l", "--", &src.to_string_lossy()])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Cần cài `unzip` để đọc tệp .{}: {}", ext, e))?;
    if !list_out.status.success() {
        return Err(format!(
            "Không kiểm tra được tệp .{}: {}",
            ext,
            String::from_utf8_lossy(&list_out.stderr).trim()
        ));
    }
    let list_txt = String::from_utf8_lossy(&list_out.stdout);
    let mut total_uncompressed = 0u64;
    for line in list_txt.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('l') && trimmed.len() >= 10 {
            return Err("Từ chối tệp Office chứa symlink bên trong (bảo mật).".to_string());
        }
        let cols: Vec<&str> = trimmed.split_whitespace().collect();
        if cols.len() >= 9 && (trimmed.starts_with('-') || trimmed.starts_with('d')) {
            if let Some(sz_s) = cols.get(3) {
                if let Ok(sz) = sz_s.parse::<u64>() {
                    total_uncompressed = total_uncompressed.saturating_add(sz);
                    if total_uncompressed > MAX_OOXML_UNCOMPRESSED_BYTES {
                        return Err(
                            "Tệp Office giải nén vượt quá giới hạn an toàn 64 MiB.".to_string()
                        );
                    }
                }
            }
            if let Some(entry_name) = cols.last() {
                if entry_name.starts_with('/') || entry_name.split('/').any(|seg| seg == "..") {
                    return Err("Từ chối tệp Office chứa đường dẫn nguy hiểm.".to_string());
                }
            }
        }
    }

    let stage = tempfile::tempdir().map_err(|e| format!("Không tạo thư mục tạm: {}", e))?;
    let unzip_out = Command::new("unzip")
        .args([
            "-q",
            "-o",
            "--",
            &src.to_string_lossy(),
            "-d",
            &stage.path().to_string_lossy(),
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Cần cài `unzip` để đọc tệp .{}: {}", ext, e))?;
    if !unzip_out.status.success() {
        return Err(format!(
            "Giải nén tệp .{} thất bại: {}",
            ext,
            String::from_utf8_lossy(&unzip_out.stderr).trim()
        ));
    }

    // Kiểm tra hậu giải nén: từ chối tuyệt đối mọi symlink trong thư mục stage
    let mut scan_stack = vec![stage.path().to_path_buf()];
    while let Some(dir) = scan_stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                return Err(
                    "Từ chối tệp Office chứa symlink sau khi giải nén (bảo mật).".to_string(),
                );
            }
            if meta.file_type().is_dir() {
                scan_stack.push(p);
            }
        }
    }

    let mut total_runs = 0usize;
    let mut xml_targets: Vec<PathBuf> = Vec::new();
    let mut xlsx_font_hint: Option<VnEncoding> = None;
    if ext == "docx" {
        let word_dir = stage.path().join("word");
        if fs::symlink_metadata(&word_dir).is_ok_and(|m| m.file_type().is_dir()) {
            if let Ok(rd) = fs::read_dir(&word_dir) {
                for entry in rd.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name == "document.xml"
                        || name == "styles.xml"
                        || (name.starts_with("header") && name.ends_with(".xml"))
                        || (name.starts_with("footer") && name.ends_with(".xml"))
                    {
                        xml_targets.push(entry.path());
                    }
                }
            }
        }
    } else if ext == "pptx" {
        let slides_dir = stage.path().join("ppt/slides");
        if fs::symlink_metadata(&slides_dir).is_ok_and(|m| m.file_type().is_dir()) {
            if let Ok(rd) = fs::read_dir(&slides_dir) {
                for entry in rd.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with("slide") && name.ends_with(".xml") {
                        xml_targets.push(entry.path());
                    }
                }
            }
        }
    } else if matches!(ext.as_str(), "odt" | "ods" | "odp") {
        for rel in ["styles.xml", "content.xml"] {
            let p = stage.path().join(rel);
            if fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_file()) {
                xml_targets.push(p);
            }
        }
    } else {
        // Xử lý xl/styles.xml trước để giữ gợi ý phông chữ (.Vn* / VNI-*) cho sharedStrings.xml
        for rel in ["xl/styles.xml", "xl/sharedStrings.xml"] {
            let p = stage.path().join(rel);
            if fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_file()) {
                xml_targets.push(p);
            }
        }
    }

    for p in xml_targets {
        if !fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_file()) {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&p) {
            let (updated, count) = if ext == "docx" {
                convert_docx_xml(&raw, mode)
            } else if ext == "pptx" {
                convert_pptx_slide_xml(&raw, mode)
            } else if matches!(ext.as_str(), "odt" | "ods" | "odp") {
                convert_odf_content_xml(&raw, mode)
            } else if p.file_name().is_some_and(|n| n == "styles.xml") {
                let (next_xml, hint) = normalize_legacy_font_attrs(&raw);
                xlsx_font_hint = hint;
                (next_xml, 0)
            } else {
                let eff_mode = match (mode, xlsx_font_hint) {
                    (VnConvertMode::AutoToUnicode, Some(VnEncoding::Tcvn3)) => {
                        VnConvertMode::Tcvn3ToUnicode
                    }
                    (VnConvertMode::AutoToUnicode, Some(VnEncoding::VniWindows)) => {
                        VnConvertMode::VniToUnicode
                    }
                    _ => mode,
                };
                convert_xlsx_shared_strings_xml(&raw, eff_mode)
            };
            if count > 0 || updated != raw {
                fs::write(&p, updated.as_bytes())
                    .map_err(|e| format!("Ghi '{}' thất bại: {}", p.display(), e))?;
                total_runs = total_runs.saturating_add(count);
            }
        }
    }

    let parent_rel = src
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let abs_parent = fs::canonicalize(parent_rel).unwrap_or_else(|_| parent_rel.to_path_buf());
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("van-ban");
    let suffix = match mode {
        VnConvertMode::UnicodeToTcvn3 => "tcvn3",
        _ => "unicode",
    };
    let mut dst = abs_parent.join(format!("{}_{}.{}", stem, suffix, ext));
    let mut counter = 1u32;
    while fs::symlink_metadata(&dst).is_ok() {
        dst = abs_parent.join(format!("{}_{}_{}.{}", stem, suffix, counter, ext));
        counter = counter.saturating_add(1);
        if counter > 999 {
            return Err("Quá nhiều tệp trùng tên trong thư mục đích.".to_string());
        }
    }

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_zip = abs_parent.join(format!(
        ".caramos-ooxml-{}-{}.{}",
        std::process::id(),
        stamp,
        ext
    ));
    let _ = fs::remove_file(&tmp_zip);
    let zip_ok = Command::new("zip")
        .current_dir(stage.path())
        .args(["-qr", "--", &tmp_zip.to_string_lossy(), "."])
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|o| o.status.success());
    let pack_ok = zip_ok
        || Command::new("bsdtar")
            .current_dir(stage.path())
            .args(["-a", "-cf", &tmp_zip.to_string_lossy(), "."])
            .stdin(Stdio::null())
            .output()
            .is_ok_and(|o| o.status.success());
    if !pack_ok || !tmp_zip.is_file() {
        let _ = fs::remove_file(&tmp_zip);
        return Err(
            "Đóng gói lại tệp .docx/.xlsx thất bại (cần gói `zip` hoặc `libarchive-tools`)."
                .to_string(),
        );
    }
    fs::rename(&tmp_zip, &dst).map_err(|e| {
        let _ = fs::remove_file(&tmp_zip);
        format!("Không lưu được '{}': {}", dst.display(), e)
    })?;
    Ok((dst, total_runs))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn pure_unicode_vietnamese_never_corrupted_by_auto_detect() {
        for sample in [
            "hóa học",
            "kế toán",
            "toàn bộ",
            "tòa án",
            "hòa bình",
            "Chú ý: tên cũ",
            "mùa xuân",
            "lên đường",
        ] {
            let (enc, out) = convert_vietnamese_text(sample, VnConvertMode::AutoToUnicode);
            assert_eq!(enc, VnEncoding::Unicode, "sai bảng mã với '{}'", sample);
            assert_eq!(out, sample, "bị hỏng chữ Unicode '{}'", sample);
        }
    }

    #[test]
    fn docx_and_xlsx_xml_converters_preserve_structure_and_entities() {
        let docx = r#"<w:r><w:rPr><w:rFonts w:ascii=".VnTime" w:hAnsi=".VnTime"/></w:rPr><w:t>Hµ Néi &amp; TP.HCM</w:t></w:r>"#;
        let (out_docx, count) = convert_docx_xml(docx, VnConvertMode::AutoToUnicode);
        assert!(count >= 1);
        assert!(out_docx.contains("w:ascii=\"Times New Roman\""));
        assert!(out_docx.contains("Hà Nội &amp; TP.HCM"));

        let xlsx = r#"<sst><si><t>Céng hßa</t></si></sst>"#;
        let (out_xlsx, xc) = convert_xlsx_shared_strings_xml(xlsx, VnConvertMode::Tcvn3ToUnicode);
        assert_eq!(xc, 1);
        assert!(out_xlsx.contains("Cộng hòa"));
    }
}
