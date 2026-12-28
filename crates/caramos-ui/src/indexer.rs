#![forbid(unsafe_code)]

//! Bộ lập chỉ mục nền siêu nhẹ bằng Rust cho CaramOS (`caramos-ui indexd` / `index-search`).
//! - Quét tăng dần (incremental theo `(path, mtime_secs, size_bytes)`) các thư mục tài liệu cá nhân
//!   (`Documents`, `Tài liệu`, `Desktop`, `Màn hình nền`, `Downloads`, `Tải xuống`).
//! - Bỏ qua symlink, thư mục ẩn và thư mục phát triển (`node_modules`, `.git`, `target`, ...).
//! - Trích xuất văn bản thuần & Office OOXML/ODF (`.docx`, `.xlsx`, `.pptx`, `.odt`, `.ods`, `.odp`)
//!   giới hạn chặt `<= 4 MiB` / tệp và tối đa `16 KiB` ký tự trích xuất.
//! - Kèm bộ nhớ đệm danh sách ứng dụng Debian chính (lọc bỏ thư viện/dependency) cho App Center.
//! - Trên Live ISO tự thoát sớm để không tốn RAM `tmpfs` (chỉ chạy nền trên máy đã cài đặt).

use crate::{atomic_write_bytes, theme_apply, CaramUiError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

pub const INDEX_SCHEMA_VERSION: u32 = 1;
pub const MAX_INDEXED_FILES: usize = 5_000;
pub const MAX_CONTENT_FILE_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_EXTRACTED_CHARS: usize = 16_384;
pub const SNIPPET_CHARS: usize = 220;
const APT_CACHE_TTL_SECS: u64 = 6 * 3600;
const MAX_APT_APPS: usize = 4_000;

const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    ".cache",
    "build",
    "dist",
    "__pycache__",
    ".venv",
    "venv",
    ".cargo",
    ".rustup",
    ".local",
    ".mozilla",
    ".config",
];

const PLAIN_TEXT_EXTS: &[&str] = &[
    "txt", "md", "csv", "json", "toml", "yaml", "yml", "ini", "conf", "log", "html", "htm", "xml",
    "sh", "rs", "py", "js", "ts", "c", "h", "cpp", "java", "go", "sql", "tex", "rtf",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedDoc {
    pub path: String,
    pub name: String,
    pub ext: String,
    pub size_bytes: u64,
    pub mtime_secs: u64,
    pub folded_name: String,
    pub folded_snippet: String,
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedAptApp {
    pub package: String,
    pub summary: String,
    pub section: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserIndexDb {
    pub schema_version: u32,
    pub updated_unix: u64,
    pub docs: Vec<IndexedDoc>,
    #[serde(default)]
    pub apt_apps: Vec<IndexedAptApp>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchResponse {
    pub query: String,
    pub docs: Vec<IndexedDoc>,
    pub apt_apps: Vec<IndexedAptApp>,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn default_home() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn default_index_path() -> PathBuf {
    let base = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| default_home().join(".cache"));
    base.join("caramos/index-v1.json")
}

fn default_scan_roots(home: &Path) -> Vec<PathBuf> {
    let mut seen = BTreeSet::new();
    let mut roots = Vec::new();
    for rel in [
        "Documents",
        "Tài liệu",
        "Desktop",
        "Màn hình nền",
        "Downloads",
        "Tải xuống",
    ] {
        let candidate = home.join(rel);
        if !candidate.is_dir() {
            continue;
        }
        let key = fs::canonicalize(&candidate).unwrap_or_else(|_| candidate.clone());
        if seen.insert(key) {
            roots.push(candidate);
        }
    }
    roots
}

pub fn fold_vi_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch {
            'à' | 'á' | 'ạ' | 'ả' | 'ã' | 'â' | 'ầ' | 'ấ' | 'ậ' | 'ẩ' | 'ẫ' | 'ă' | 'ằ' | 'ắ'
            | 'ặ' | 'ẳ' | 'ẵ' | 'À' | 'Á' | 'Ạ' | 'Ả' | 'Ã' | 'Â' | 'Ầ' | 'Ấ' | 'Ậ' | 'Ẩ' | 'Ẫ'
            | 'Ă' | 'Ằ' | 'Ắ' | 'Ặ' | 'Ẳ' | 'Ẵ' => 'a',
            'è' | 'é' | 'ẹ' | 'ẻ' | 'ẽ' | 'ê' | 'ề' | 'ế' | 'ệ' | 'ể' | 'ễ' | 'È' | 'É' | 'Ẹ'
            | 'Ẻ' | 'Ẽ' | 'Ê' | 'Ề' | 'Ế' | 'Ệ' | 'Ể' | 'Ễ' => 'e',
            'ì' | 'í' | 'ị' | 'ỉ' | 'ĩ' | 'Ì' | 'Í' | 'Ị' | 'Ỉ' | 'Ĩ' => 'i',
            'ò' | 'ó' | 'ọ' | 'ỏ' | 'õ' | 'ô' | 'ồ' | 'ố' | 'ộ' | 'ổ' | 'ỗ' | 'ơ' | 'ờ' | 'ớ'
            | 'ợ' | 'ở' | 'ỡ' | 'Ò' | 'Ó' | 'Ọ' | 'Ỏ' | 'Õ' | 'Ô' | 'Ồ' | 'Ố' | 'Ộ' | 'Ổ' | 'Ỗ'
            | 'Ơ' | 'Ờ' | 'Ớ' | 'Ợ' | 'Ở' | 'Ỡ' => 'o',
            'ù' | 'ú' | 'ụ' | 'ủ' | 'ũ' | 'ư' | 'ừ' | 'ứ' | 'ự' | 'ử' | 'ữ' | 'Ù' | 'Ú' | 'Ụ'
            | 'Ủ' | 'Ũ' | 'Ư' | 'Ừ' | 'Ứ' | 'Ự' | 'Ử' | 'Ữ' => 'u',
            'ỳ' | 'ý' | 'ỵ' | 'ỷ' | 'ỹ' | 'Ỳ' | 'Ý' | 'Ỵ' | 'Ỷ' | 'Ỹ' => 'y',
            'đ' | 'Đ' => 'd',
            other => {
                for low in other.to_lowercase() {
                    out.push(low);
                }
                continue;
            }
        };
        out.push(mapped);
    }
    out
}

pub fn strip_xml_tags_and_entities(raw: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max_chars));
    let mut in_tag = false;
    let mut last_space = true;
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if out.chars().count() >= max_chars {
            break;
        }
        match ch {
            '<' => {
                in_tag = true;
                if !last_space {
                    out.push(' ');
                    last_space = true;
                }
            }
            '>' => {
                in_tag = false;
            }
            '&' if !in_tag => {
                let mut ent = String::new();
                for nxt in chars.by_ref() {
                    if nxt == ';' || ent.len() >= 10 {
                        break;
                    }
                    ent.push(nxt);
                }
                let decoded = match ent.as_str() {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    "nbsp" => ' ',
                    _ => ' ',
                };
                if decoded.is_whitespace() {
                    if !last_space {
                        out.push(' ');
                        last_space = true;
                    }
                } else {
                    out.push(decoded);
                    last_space = false;
                }
            }
            c if !in_tag => {
                if c.is_whitespace() || c.is_control() {
                    if !last_space {
                        out.push(' ');
                        last_space = true;
                    }
                } else {
                    out.push(c);
                    last_space = false;
                }
            }
            _ => {}
        }
    }
    out.trim().to_string()
}

fn compact_snippet(raw: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut last_space = true;
    for ch in raw.chars() {
        if out.chars().count() >= max_chars {
            break;
        }
        if ch.is_whitespace() || ch.is_control() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    out.trim().to_string()
}

fn extract_zip_xml(path: &Path, inner_paths: &[&str]) -> String {
    let path_s = path.to_string_lossy().to_string();
    let mut buf = String::new();
    for inner in inner_paths {
        if buf.chars().count() >= MAX_EXTRACTED_CHARS {
            break;
        }
        let Ok(out) = Command::new("unzip")
            .args(["-p", "--", &path_s, inner])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        else {
            break;
        };
        if !out.status.success() || out.stdout.is_empty() {
            continue;
        }
        let slice_len = out.stdout.len().min(MAX_EXTRACTED_CHARS.saturating_mul(8));
        let xml = String::from_utf8_lossy(out.stdout.get(..slice_len).unwrap_or(&out.stdout));
        let clean = strip_xml_tags_and_entities(&xml, MAX_EXTRACTED_CHARS);
        if !clean.is_empty() {
            if !buf.is_empty() {
                buf.push(' ');
            }
            buf.push_str(&clean);
        }
    }
    compact_snippet(&buf, MAX_EXTRACTED_CHARS)
}

fn extract_document_snippet(path: &Path, ext: &str, size_bytes: u64) -> String {
    if size_bytes == 0 || size_bytes > MAX_CONTENT_FILE_BYTES {
        return String::new();
    }
    if PLAIN_TEXT_EXTS.contains(&ext) {
        let Ok(bytes) = fs::read(path) else {
            return String::new();
        };
        let cap = bytes.len().min(MAX_EXTRACTED_CHARS.saturating_mul(4));
        let raw = String::from_utf8_lossy(bytes.get(..cap).unwrap_or(&bytes));
        return compact_snippet(&raw, SNIPPET_CHARS);
    }
    match ext {
        "docx" => {
            let full = extract_zip_xml(path, &["word/document.xml"]);
            compact_snippet(&full, SNIPPET_CHARS)
        }
        "xlsx" => {
            let full = extract_zip_xml(path, &["xl/sharedStrings.xml"]);
            compact_snippet(&full, SNIPPET_CHARS)
        }
        "pptx" => {
            let slides = [
                "ppt/slides/slide1.xml",
                "ppt/slides/slide2.xml",
                "ppt/slides/slide3.xml",
                "ppt/slides/slide4.xml",
                "ppt/slides/slide5.xml",
                "ppt/slides/slide6.xml",
                "ppt/slides/slide7.xml",
                "ppt/slides/slide8.xml",
                "ppt/slides/slide9.xml",
                "ppt/slides/slide10.xml",
            ];
            let full = extract_zip_xml(path, &slides);
            compact_snippet(&full, SNIPPET_CHARS)
        }
        "odt" | "ods" | "odp" => {
            let full = extract_zip_xml(path, &["content.xml"]);
            compact_snippet(&full, SNIPPET_CHARS)
        }
        _ => String::new(),
    }
}

fn should_skip_entry(entry: &walkdir::DirEntry) -> bool {
    if entry.depth() == 0 {
        return false;
    }
    let name = entry.file_name().to_string_lossy();
    if name.starts_with('.') {
        return true;
    }
    if entry.file_type().is_dir() && SKIP_DIRS.contains(&name.as_ref()) {
        return true;
    }
    false
}

/// Bộ phân loại ứng dụng chính Debian dùng chung cho bộ lập chỉ mục App Center.
pub fn is_debian_main_app_package(pkg: &str, summary: &str) -> bool {
    let low = pkg.trim().to_ascii_lowercase();
    if low.is_empty() {
        return false;
    }
    let desc = summary.to_ascii_lowercase();
    if let Some(rest) = low.strip_prefix("libreoffice") {
        if rest.is_empty()
            || matches!(
                rest,
                "-writer" | "-calc" | "-impress" | "-draw" | "-math" | "-base"
            )
        {
            return true;
        }
        if rest.contains("-l10n-")
            || rest.contains("-help-")
            || rest.ends_with("-common")
            || rest.ends_with("-core")
            || rest.ends_with("-dev")
            || rest.contains("-style-")
            || rest.ends_with("-base-core")
        {
            return false;
        }
    }
    let lib_whitelist = matches!(
        low.as_str(),
        "librecad" | "librewolf" | "libresprite" | "libation"
    );
    if !lib_whitelist {
        for pfx in [
            "lib",
            "gir1.2-",
            "python3-",
            "python-",
            "node-",
            "perl-",
            "ruby-",
            "golang-",
            "librust-",
            "php-",
            "php8.",
            "r-cran-",
            "r-bioc-",
            "lua-",
            "ocaml-",
            "haskell-",
            "ghc-",
            "fonts-",
            "xfonts-",
            "texlive-",
            "linux-image-",
            "linux-headers-",
            "linux-kbuild-",
            "linux-modules-",
            "firmware-",
            "gstreamer1.0-",
            "qml-module-",
            "qml6-module-",
            "qt5-",
            "qt6-",
            "myspell-",
            "hunspell-",
            "hyphen-",
            "aspell-",
            "mythes-",
            "task-",
            "xserver-xorg-",
            "cuda-",
            "nvidia-driver-libs",
            "mesa-",
        ] {
            if low.starts_with(pfx) {
                return false;
            }
        }
    }
    for sfx in [
        "-dev",
        "-dbg",
        "-dbgsym",
        "-doc",
        "-docs",
        "-data",
        "-common",
        "-l10n",
        "-i18n",
        "-headers",
        "-source",
        "-src",
        "-examples",
        "-tests",
        "-testsuite",
        "-symbols",
        "-typelib",
        "-udeb",
        "-bin",
        "-runtime",
        "-core",
        "-libs",
        "-plugins",
        "-plugin",
        "-modules",
        "-module",
        "-base",
        "-utils-common",
        "-locales",
        "-translations",
        "-help",
    ] {
        if low.ends_with(sfx) {
            return false;
        }
    }
    if low.contains("-l10n-") || low.contains("-help-") {
        return false;
    }
    for noise in [
        "transitional package",
        "dummy package",
        "shared library",
        "development files",
        "header files",
        "debugging symbols",
        "python 3 bindings",
        "python 3 module",
        "perl module",
        "gobject introspection",
        "documentation for ",
        "common files for ",
        "data files for ",
    ] {
        if desc.contains(noise) {
            return false;
        }
    }
    true
}

fn collect_apt_main_apps() -> Vec<IndexedAptApp> {
    let Ok(out) = Command::new("apt-cache")
        .env("LC_ALL", "C")
        .args(["search", "."])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let mut apps = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Some((pkg_raw, desc_raw)) = line.split_once(" - ") else {
            continue;
        };
        let pkg = pkg_raw.trim();
        let desc = desc_raw.trim();
        if !is_debian_main_app_package(pkg, desc) {
            continue;
        }
        apps.push(IndexedAptApp {
            package: pkg.to_string(),
            summary: compact_snippet(desc, 140),
            section: "debian".to_string(),
        });
        if apps.len() >= MAX_APT_APPS {
            break;
        }
    }
    apps
}

fn load_existing_db(path: &Path) -> Option<UserIndexDb> {
    let raw = fs::read_to_string(path).ok()?;
    let db: UserIndexDb = serde_json::from_str(&raw).ok()?;
    (db.schema_version == INDEX_SCHEMA_VERSION).then_some(db)
}

fn save_db_private(path: &Path, db: &UserIndexDb) -> Result<(), CaramUiError> {
    let json = serde_json::to_vec(db)
        .map_err(|e| CaramUiError::SystemCommand(format!("Mã hóa chỉ mục lỗi: {}", e)))?;
    atomic_write_bytes(path, &json)?;
    #[cfg(unix)]
    {
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn scan_once(
    roots: &[PathBuf],
    index_path: &Path,
    skip_apt: bool,
) -> Result<UserIndexDb, CaramUiError> {
    let now = now_unix_secs();
    let prev = load_existing_db(index_path);
    let mut cached_by_path: BTreeMap<String, IndexedDoc> = BTreeMap::new();
    let (prev_apt, prev_updated) = if let Some(old) = prev {
        for doc in old.docs {
            cached_by_path.insert(doc.path.clone(), doc);
        }
        (old.apt_apps, old.updated_unix)
    } else {
        (Vec::new(), 0)
    };

    let mut docs = Vec::new();
    'outer: for root in roots {
        if !root.is_dir() {
            continue;
        }
        for entry in WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| !should_skip_entry(e))
            .filter_map(Result::ok)
        {
            if docs.len() >= MAX_INDEXED_FILES {
                break 'outer;
            }
            let p = entry.path();
            let Ok(meta) = fs::symlink_metadata(p) else {
                continue;
            };
            if !meta.file_type().is_file() {
                continue;
            }
            let path_str = p.to_string_lossy().to_string();
            let size_bytes = meta.len();
            let mtime_secs = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if let Some(existing) = cached_by_path.get(&path_str) {
                if existing.size_bytes == size_bytes && existing.mtime_secs == mtime_secs {
                    docs.push(existing.clone());
                    continue;
                }
            }
            let name = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let ext = p
                .extension()
                .map(|s| s.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let snippet = extract_document_snippet(p, &ext, size_bytes);
            docs.push(IndexedDoc {
                path: path_str,
                folded_name: fold_vi_ascii(&name),
                folded_snippet: fold_vi_ascii(&snippet),
                name,
                ext,
                size_bytes,
                mtime_secs,
                snippet,
            });
        }
    }

    let apt_apps = if skip_apt {
        prev_apt
    } else if prev_apt.is_empty() || now.saturating_sub(prev_updated) >= APT_CACHE_TTL_SECS {
        let fresh = collect_apt_main_apps();
        if fresh.is_empty() {
            prev_apt
        } else {
            fresh
        }
    } else {
        prev_apt
    };

    let db = UserIndexDb {
        schema_version: INDEX_SCHEMA_VERSION,
        updated_unix: now,
        docs,
        apt_apps,
    };
    save_db_private(index_path, &db)?;
    Ok(db)
}

pub fn run_indexd(
    once: bool,
    watch: bool,
    interval_secs: u64,
    root: Option<&Path>,
    index_path: Option<&Path>,
    skip_apt: bool,
) -> Result<(), CaramUiError> {
    if root.is_none() && theme_apply::is_live_session() {
        return Ok(());
    }
    let idx_path = index_path
        .map(Path::to_path_buf)
        .unwrap_or_else(default_index_path);
    let roots = match root {
        Some(r) => vec![r.to_path_buf()],
        None => default_scan_roots(&default_home()),
    };
    let run_once_only = once || !watch;
    if run_once_only {
        let _ = scan_once(&roots, &idx_path, skip_apt)?;
        return Ok(());
    }
    let sleep_dur = Duration::from_secs(interval_secs.max(30));
    loop {
        let _ = scan_once(&roots, &idx_path, skip_apt);
        thread::sleep(sleep_dur);
    }
}

pub fn search_db(db: &UserIndexDb, query: &str, limit: usize) -> SearchResponse {
    let folded_q = fold_vi_ascii(query.trim());
    let cap = limit.max(1);
    if folded_q.is_empty() {
        return SearchResponse {
            query: query.trim().to_string(),
            docs: Vec::new(),
            apt_apps: Vec::new(),
        };
    }
    let tokens: Vec<&str> = folded_q.split_whitespace().collect();
    let mut doc_hits: Vec<(u8, &IndexedDoc)> = Vec::new();
    for doc in &db.docs {
        let all_match = tokens.iter().all(|tok| {
            doc.folded_name.contains(tok)
                || doc.folded_snippet.contains(tok)
                || doc.path.to_ascii_lowercase().contains(tok)
        });
        if !all_match {
            continue;
        }
        let rank = if doc.folded_name == folded_q {
            0
        } else if doc.folded_name.starts_with(&folded_q) {
            1
        } else if doc.folded_name.contains(&folded_q) {
            2
        } else if doc.path.to_ascii_lowercase().contains(&folded_q) {
            3
        } else {
            4
        };
        doc_hits.push((rank, doc));
    }
    doc_hits.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.mtime_secs.cmp(&a.1.mtime_secs))
    });
    let docs: Vec<IndexedDoc> = doc_hits
        .into_iter()
        .take(cap)
        .map(|(_, d)| d.clone())
        .collect();

    let mut apt_hits: Vec<(u8, &IndexedAptApp)> = Vec::new();
    for app in &db.apt_apps {
        let pkg_low = app.package.to_ascii_lowercase();
        let sum_fold = fold_vi_ascii(&app.summary);
        if !tokens
            .iter()
            .all(|tok| pkg_low.contains(tok) || sum_fold.contains(tok))
        {
            continue;
        }
        let rank = if pkg_low == folded_q {
            0
        } else if pkg_low.starts_with(&folded_q) {
            1
        } else if pkg_low.contains(&folded_q) {
            2
        } else {
            3
        };
        apt_hits.push((rank, app));
    }
    apt_hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.package.cmp(&b.1.package)));
    let apt_apps: Vec<IndexedAptApp> = apt_hits
        .into_iter()
        .take(cap)
        .map(|(_, a)| a.clone())
        .collect();

    SearchResponse {
        query: query.trim().to_string(),
        docs,
        apt_apps,
    }
}

pub fn run_index_search(
    query: &str,
    json: bool,
    limit: usize,
    index_path: Option<&Path>,
) -> Result<(), CaramUiError> {
    let idx_path = index_path
        .map(Path::to_path_buf)
        .unwrap_or_else(default_index_path);
    let db = load_existing_db(&idx_path).unwrap_or(UserIndexDb {
        schema_version: INDEX_SCHEMA_VERSION,
        updated_unix: 0,
        docs: Vec::new(),
        apt_apps: Vec::new(),
    });
    let res = search_db(&db, query, limit);
    if json {
        let text = serde_json::to_string_pretty(&res)
            .map_err(|e| CaramUiError::SystemCommand(format!("Xuất JSON lỗi: {}", e)))?;
        println!("{}", text);
    } else {
        for d in &res.docs {
            println!("[DOC] {} — {}", d.name, d.path);
            if !d.snippet.is_empty() {
                println!("      {}", d.snippet);
            }
        }
        for a in &res.apt_apps {
            println!("[APT] {} — {}", a.package, a.summary);
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn folds_vietnamese_and_strips_xml() {
        assert_eq!(
            fold_vi_ascii("Công văn hành chính NĐ30"),
            "cong van hanh chinh nd30"
        );
        assert_eq!(
            strip_xml_tags_and_entities("<w:p><w:r><w:t>Xin &amp; chào</w:t></w:r></w:p>", 200),
            "Xin & chào"
        );
    }

    #[test]
    fn debian_classifier_keeps_main_apps_and_filters_deps() {
        assert!(is_debian_main_app_package("vlc", "multimedia player"));
        assert!(is_debian_main_app_package("libreoffice", "office suite"));
        assert!(is_debian_main_app_package("librecad", "CAD system"));
        assert!(!is_debian_main_app_package("libvlc5", "multimedia library"));
        assert!(!is_debian_main_app_package("vlc-dev", "development files"));
        assert!(!is_debian_main_app_package(
            "python3-numpy",
            "Python 3 module"
        ));
        assert!(!is_debian_main_app_package(
            "foo-bar",
            "transitional package for bar"
        ));
    }
}
