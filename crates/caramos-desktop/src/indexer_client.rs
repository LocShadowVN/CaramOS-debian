#![forbid(unsafe_code)]

//! Trình đọc siêu nhẹ cho chỉ mục `~/.cache/caramos/index-v1.json` do `caramos-ui indexd` sinh ra.
//! Phục vụ hộp thoại Tìm nhanh (`--quick-search` / `Alt+Space`) và App Center mà không cần daemon nặng.

use crate::fold_vietnamese_ascii;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub const INDEX_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedDocHit {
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
pub struct IndexedAptAppHit {
    pub package: String,
    pub summary: String,
    #[serde(default)]
    pub section: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserIndexSnapshot {
    pub schema_version: u32,
    pub updated_unix: u64,
    #[serde(default)]
    pub docs: Vec<IndexedDocHit>,
    #[serde(default)]
    pub apt_apps: Vec<IndexedAptAppHit>,
}

pub fn default_user_index_path() -> PathBuf {
    let base = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp"))
                .join(".cache")
        });
    base.join("caramos/index-v1.json")
}

pub fn search_user_index_raw(raw_json: &str, query: &str, limit: usize) -> Vec<IndexedDocHit> {
    let Ok(db) = serde_json::from_str::<UserIndexSnapshot>(raw_json) else {
        return Vec::new();
    };
    if db.schema_version != INDEX_SCHEMA_VERSION {
        return Vec::new();
    }
    search_user_docs(&db.docs, query, limit)
}

pub fn search_user_docs(docs: &[IndexedDocHit], query: &str, limit: usize) -> Vec<IndexedDocHit> {
    let folded_q = fold_vietnamese_ascii(query.trim());
    let cap = limit.max(1);
    if folded_q.is_empty() {
        return Vec::new();
    }
    let tokens: Vec<&str> = folded_q.split_whitespace().collect();
    let mut ranked: Vec<(u8, &IndexedDocHit)> = Vec::new();
    for doc in docs {
        let name_match_target = if doc.folded_name.is_empty() {
            fold_vietnamese_ascii(&doc.name)
        } else {
            doc.folded_name.clone()
        };
        let path_low = doc.path.to_ascii_lowercase();
        let all_match = tokens.iter().all(|tok| {
            name_match_target.contains(tok)
                || doc.folded_snippet.contains(tok)
                || path_low.contains(tok)
        });
        if !all_match {
            continue;
        }
        let rank = if name_match_target == folded_q {
            0
        } else if name_match_target.starts_with(&folded_q) {
            1
        } else if name_match_target.contains(&folded_q) {
            2
        } else if path_low.contains(&folded_q) {
            3
        } else {
            4
        };
        ranked.push((rank, doc));
    }
    ranked.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.mtime_secs.cmp(&a.1.mtime_secs))
    });
    ranked
        .into_iter()
        .take(cap)
        .map(|(_, d)| d.clone())
        .collect()
}

pub fn search_user_index_in(index_path: &Path, query: &str, limit: usize) -> Vec<IndexedDocHit> {
    let Ok(raw) = fs::read_to_string(index_path) else {
        return Vec::new();
    };
    search_user_index_raw(&raw, query, limit)
}

pub fn index_is_stale(index_path: &Path, max_age_secs: u64) -> bool {
    let Ok(meta) = fs::metadata(index_path) else {
        return true;
    };
    let Ok(modified) = meta.modified() else {
        return true;
    };
    let age = SystemTime::now()
        .duration_since(modified)
        .map(|d| d.as_secs())
        .unwrap_or(max_age_secs);
    let _ = UNIX_EPOCH;
    age >= max_age_secs
}

pub fn spawn_background_index_refresh() {
    if crate::is_live_environment() {
        return;
    }
    let idx = default_user_index_path();
    if !index_is_stale(&idx, 300) {
        return;
    }
    let ui_bin = Path::new("/usr/local/bin/caramos-ui");
    if !ui_bin.is_file() {
        return;
    }
    let _ = Command::new(ui_bin)
        .args(["indexd", "--once"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
