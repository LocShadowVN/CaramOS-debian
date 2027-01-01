//! Chẩn đoán sức khỏe hệ thống 1 chạm (`caramos-ui doctor`) và sao lưu/khôi phục cấu hình (`caramos-ui snapshot`)
//! dùng chung cho cả 3 phiên bản Desktop (GNOME), Education (XFCE) và Server (Headless).

use crate::CaramUiError;
use clap::Subcommand;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_SNAPSHOTS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoctorCheck {
    pub id: &'static str,
    pub title: String,
    pub status: CheckStatus,
    pub detail: String,
    pub remediation: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoctorReport {
    pub edition: String,
    pub version: String,
    pub is_live: bool,
    pub kernel: String,
    pub passed: usize,
    pub warnings: usize,
    pub failed: usize,
    pub checks: Vec<DoctorCheck>,
}

#[derive(Debug, Clone)]
pub(crate) struct DoctorInputs {
    pub edition: String,
    pub version: String,
    pub is_live: bool,
    pub kernel: String,
    pub has_swap_or_zram: bool,
    pub root_used_pct: Option<u8>,
    pub failed_units: Vec<String>,
    pub nm_active: bool,
    pub gdm_active: bool,
    pub lightdm_active: bool,
    pub fcitx_present: bool,
    pub gtk_im_fcitx: bool,
    pub pipewire_present: bool,
    pub ssh_active: bool,
    pub ufw_service_active: bool,
    pub fail2ban_active: bool,
    pub cockpit_active: bool,
    pub resolved_active: bool,
    pub freeze_tmpfs_homework_conflict: bool,
}

fn cmd_stdout(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn is_unit_active(unit: &str) -> bool {
    cmd_stdout("systemctl", &["is-active", unit]).is_some_and(|s| s == "active")
}

fn is_euid_root() -> bool {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(2))
                .map(|euid| euid == "0")
        })
        .unwrap_or(false)
}

fn collect_doctor_inputs() -> DoctorInputs {
    let edition = fs::read_to_string("/etc/caramos-edition")
        .ok()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "desktop".to_string());
    let version = fs::read_to_string("/etc/caramos-version")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    let is_live = Path::new("/run/live/medium").is_dir()
        || fs::read_to_string("/proc/cmdline")
            .map(|c| c.split_whitespace().any(|t| t == "boot=live"))
            .unwrap_or(false);
    let kernel = cmd_stdout("uname", &["-r"]).unwrap_or_else(|| "unknown".to_string());
    let has_swap_or_zram = fs::read_to_string("/proc/swaps")
        .map(|s| s.lines().count() > 1)
        .unwrap_or(false);
    let root_used_pct = cmd_stdout("df", &["--output=pcent", "/"]).and_then(|s| {
        s.lines()
            .nth(1)
            .and_then(|v| v.trim().trim_end_matches('%').parse::<u8>().ok())
    });
    let failed_units: Vec<String> = cmd_stdout(
        "systemctl",
        &["--failed", "--no-legend", "--plain", "--no-pager"],
    )
    .unwrap_or_default()
    .lines()
    .filter_map(|l| l.split_whitespace().next().map(ToString::to_string))
    .collect();
    let nm_active = is_unit_active("NetworkManager.service");
    let gdm_active = is_unit_active("gdm3.service");
    let lightdm_active = is_unit_active("lightdm.service");
    let fcitx_present = Path::new("/usr/bin/fcitx5").is_file();
    let gtk_im_fcitx = env::var("GTK_IM_MODULE")
        .map(|v| v.eq_ignore_ascii_case("fcitx"))
        .unwrap_or(false)
        || [
            "/etc/environment.d/60-caramos-im.conf",
            "/etc/environment.d/60-fcitx5.conf",
        ]
        .iter()
        .any(|p| {
            fs::read_to_string(p)
                .map(|c| c.lines().any(|l| l.trim() == "GTK_IM_MODULE=fcitx"))
                .unwrap_or(false)
        });
    let pipewire_present = Path::new("/usr/bin/pipewire").is_file();
    let ssh_active = is_unit_active("ssh.service");
    let ufw_service_active = is_unit_active("ufw.service");
    let fail2ban_active = is_unit_active("fail2ban.service");
    let cockpit_active = is_unit_active("cockpit.socket") || is_unit_active("cockpit.service");
    let resolved_active = is_unit_active("systemd-resolved.service");

    let freeze_tmpfs_homework_conflict = fs::read_to_string("/etc/caramos-freeze.conf")
        .map(|raw| {
            let mut mode_frozen = false;
            let mut backend_tmpfs = false;
            let mut persist_hw = false;
            for line in raw.lines() {
                if let Some((k, v)) = line.trim().split_once('=') {
                    match k.trim() {
                        "MODE" => mode_frozen = v.trim() == "frozen",
                        "BACKEND" => backend_tmpfs = v.trim() == "tmpfs",
                        "PERSIST_HOMEWORK" => persist_hw = v.trim() == "1",
                        _ => {}
                    }
                }
            }
            mode_frozen && backend_tmpfs && persist_hw
        })
        .unwrap_or(false);

    DoctorInputs {
        edition,
        version,
        is_live,
        kernel,
        has_swap_or_zram,
        root_used_pct,
        failed_units,
        nm_active,
        gdm_active,
        lightdm_active,
        fcitx_present,
        gtk_im_fcitx,
        pipewire_present,
        ssh_active,
        ufw_service_active,
        fail2ban_active,
        cockpit_active,
        resolved_active,
        freeze_tmpfs_homework_conflict,
    }
}

pub(crate) fn evaluate_doctor_report(inp: &DoctorInputs) -> DoctorReport {
    let mut checks = Vec::new();

    checks.push(DoctorCheck {
        id: "zram_swap",
        title: "Bộ nhớ ảo ZRAM / Swap".to_string(),
        status: if inp.has_swap_or_zram {
            CheckStatus::Pass
        } else {
            CheckStatus::Warn
        },
        detail: if inp.has_swap_or_zram {
            "Đang hoạt động".to_string()
        } else {
            "Chưa có ZRAM hoặc phân vùng Swap".to_string()
        },
        remediation:
            "Kiểm tra `systemd-zram-setup@zram0.service` và `/etc/systemd/zram-generator.conf`."
                .to_string(),
    });

    let (disk_status, disk_detail) = match inp.root_used_pct {
        Some(p) if p >= 95 => (CheckStatus::Fail, format!("Phân vùng / đầy {}%", p)),
        Some(p) if p >= 85 => (CheckStatus::Warn, format!("Phân vùng / đã dùng {}%", p)),
        Some(p) => (CheckStatus::Pass, format!("Phân vùng / đã dùng {}%", p)),
        None => (CheckStatus::Warn, "Không đọc được dung lượng /".to_string()),
    };
    checks.push(DoctorCheck {
        id: "root_disk",
        title: "Dung lượng phân vùng gốc (/)".to_string(),
        status: disk_status,
        detail: disk_detail,
        remediation: "Dọn tệp tạm/cache APT bằng `sudo apt-get clean` hoặc mục Ổ đĩa trong `caramos-settings`."
            .to_string(),
    });

    checks.push(DoctorCheck {
        id: "systemd_failed",
        title: "Dịch vụ nền systemd".to_string(),
        status: if inp.failed_units.is_empty() {
            CheckStatus::Pass
        } else {
            CheckStatus::Fail
        },
        detail: if inp.failed_units.is_empty() {
            "0 dịch vụ lỗi".to_string()
        } else {
            format!("Lỗi: {}", inp.failed_units.join(", "))
        },
        remediation: "Chạy `systemctl --failed` và `journalctl -p err -b` để xem chi tiết lỗi."
            .to_string(),
    });

    checks.push(DoctorCheck {
        id: "network_manager",
        title: "Quản lý mạng (NetworkManager)".to_string(),
        status: if inp.nm_active {
            CheckStatus::Pass
        } else {
            CheckStatus::Fail
        },
        detail: if inp.nm_active {
            "active".to_string()
        } else {
            "inactive".to_string()
        },
        remediation: "Chạy `sudo systemctl enable --now NetworkManager.service`.".to_string(),
    });

    match inp.edition.as_str() {
        "server" => {
            checks.push(DoctorCheck {
                id: "server_ssh",
                title: "OpenSSH Server (ssh.service)".to_string(),
                status: if inp.ssh_active {
                    CheckStatus::Pass
                } else {
                    CheckStatus::Fail
                },
                detail: if inp.ssh_active { "active" } else { "inactive" }.to_string(),
                remediation:
                    "Chạy `sudo ssh-keygen -A && sudo systemctl enable --now ssh.service`."
                        .to_string(),
            });
            checks.push(DoctorCheck {
                id: "server_fail2ban",
                title: "Chống dò mật khẩu Fail2ban".to_string(),
                status: if inp.fail2ban_active {
                    CheckStatus::Pass
                } else if inp.is_live {
                    CheckStatus::Warn
                } else {
                    CheckStatus::Fail
                },
                detail: if inp.fail2ban_active {
                    "active"
                } else {
                    "inactive"
                }
                .to_string(),
                remediation: "Đảm bảo gói `python3-systemd` đã cài và bật `sudo systemctl enable --now fail2ban.service`."
                    .to_string(),
            });
            checks.push(DoctorCheck {
                id: "server_ufw",
                title: "Tường lửa UFW".to_string(),
                status: if inp.ufw_service_active {
                    CheckStatus::Pass
                } else if inp.is_live {
                    CheckStatus::Warn
                } else {
                    CheckStatus::Fail
                },
                detail: if inp.ufw_service_active {
                    "active"
                } else {
                    "inactive"
                }
                .to_string(),
                remediation: "Chạy `sudo caramos-server firewall lockdown`.".to_string(),
            });
            checks.push(DoctorCheck {
                id: "server_cockpit",
                title: "Giao diện quản trị Web Cockpit (:9090)".to_string(),
                status: if inp.cockpit_active {
                    CheckStatus::Pass
                } else {
                    CheckStatus::Warn
                },
                detail: if inp.cockpit_active {
                    "active"
                } else {
                    "inactive"
                }
                .to_string(),
                remediation: "Chạy `sudo systemctl enable --now cockpit.socket`.".to_string(),
            });
            checks.push(DoctorCheck {
                id: "server_resolved",
                title: "Phân giải DNS (systemd-resolved)".to_string(),
                status: if inp.resolved_active {
                    CheckStatus::Pass
                } else {
                    CheckStatus::Warn
                },
                detail: if inp.resolved_active {
                    "active"
                } else {
                    "inactive"
                }
                .to_string(),
                remediation: "Chạy `sudo systemctl enable --now systemd-resolved.service`."
                    .to_string(),
            });
        }
        "education" => {
            checks.push(DoctorCheck {
                id: "edu_lightdm",
                title: "Trình đăng nhập LightDM (XFCE)".to_string(),
                status: if inp.lightdm_active {
                    CheckStatus::Pass
                } else {
                    CheckStatus::Fail
                },
                detail: if inp.lightdm_active {
                    "active"
                } else {
                    "inactive"
                }
                .to_string(),
                remediation: "Chạy `sudo systemctl enable --now lightdm.service`.".to_string(),
            });
            checks.push(DoctorCheck {
                id: "vn_input_method",
                title: "Bộ gõ Tiếng Việt (Fcitx5 + GTK_IM_MODULE)".to_string(),
                status: if inp.fcitx_present && inp.gtk_im_fcitx {
                    CheckStatus::Pass
                } else {
                    CheckStatus::Fail
                },
                detail: format!(
                    "fcitx5={}, GTK_IM_MODULE=fcitx: {}",
                    inp.fcitx_present, inp.gtk_im_fcitx
                ),
                remediation:
                    "Kiểm tra `/etc/environment.d/60-fcitx5.conf` có dòng `GTK_IM_MODULE=fcitx`."
                        .to_string(),
            });
            checks.push(DoctorCheck {
                id: "edu_freeze_hw",
                title: "Cấu hình Đóng băng & Kho Bài tập (~/Bai-tap)".to_string(),
                status: if inp.freeze_tmpfs_homework_conflict {
                    CheckStatus::Fail
                } else {
                    CheckStatus::Pass
                },
                detail: if inp.freeze_tmpfs_homework_conflict {
                    "Xung đột: BACKEND=tmpfs không thể giữ ~/Bai-tap".to_string()
                } else {
                    "Hợp lệ".to_string()
                },
                remediation: "Mở `caramos-freeze` và chuyển vùng đệm sang Ổ cứng (disk) khi bật giữ ~/Bai-tap."
                    .to_string(),
            });
        }
        _ => {
            checks.push(DoctorCheck {
                id: "desktop_gdm",
                title: "Trình đăng nhập GDM3 (GNOME Wayland)".to_string(),
                status: if inp.gdm_active {
                    CheckStatus::Pass
                } else {
                    CheckStatus::Fail
                },
                detail: if inp.gdm_active { "active" } else { "inactive" }.to_string(),
                remediation: "Chạy `sudo systemctl enable --now gdm3.service`.".to_string(),
            });
            checks.push(DoctorCheck {
                id: "vn_input_method",
                title: "Bộ gõ Tiếng Việt (Fcitx5 + GTK_IM_MODULE)".to_string(),
                status: if inp.fcitx_present && inp.gtk_im_fcitx {
                    CheckStatus::Pass
                } else {
                    CheckStatus::Fail
                },
                detail: format!(
                    "fcitx5={}, GTK_IM_MODULE=fcitx: {}",
                    inp.fcitx_present, inp.gtk_im_fcitx
                ),
                remediation: "Kiểm tra `/etc/environment.d/60-caramos-im.conf` và `60-fcitx5.conf` có `GTK_IM_MODULE=fcitx`."
                    .to_string(),
            });
            checks.push(DoctorCheck {
                id: "desktop_audio",
                title: "Hệ thống âm thanh PipeWire".to_string(),
                status: if inp.pipewire_present {
                    CheckStatus::Pass
                } else {
                    CheckStatus::Warn
                },
                detail: if inp.pipewire_present {
                    "Đã cài sẵn".to_string()
                } else {
                    "Thiếu /usr/bin/pipewire".to_string()
                },
                remediation: "Cài gói `pipewire pipewire-pulse wireplumber`.".to_string(),
            });
        }
    }

    let passed = checks
        .iter()
        .filter(|c| c.status == CheckStatus::Pass)
        .count();
    let warnings = checks
        .iter()
        .filter(|c| c.status == CheckStatus::Warn)
        .count();
    let failed = checks
        .iter()
        .filter(|c| c.status == CheckStatus::Fail)
        .count();

    DoctorReport {
        edition: inp.edition.clone(),
        version: inp.version.clone(),
        is_live: inp.is_live,
        kernel: inp.kernel.clone(),
        passed,
        warnings,
        failed,
        checks,
    }
}

pub fn run_doctor_command(json: bool) -> Result<(), CaramUiError> {
    let rep = evaluate_doctor_report(&collect_doctor_inputs());
    if json {
        let txt = serde_json::to_string_pretty(&rep).map_err(|e| {
            CaramUiError::SystemCommand(format!("Không xuất được JSON chẩn đoán: {e}"))
        })?;
        println!("{txt}");
        return Ok(());
    }
    let mode_label = if rep.is_live {
        "Live USB"
    } else {
        "Đã cài đặt"
    };
    println!(
        "\nCaramOS Doctor — {} ({}) · {} · Kernel {}\nTổng kết: {} đạt · {} cảnh báo · {} lỗi\n",
        rep.edition, rep.version, mode_label, rep.kernel, rep.passed, rep.warnings, rep.failed
    );
    for c in &rep.checks {
        let badge = match c.status {
            CheckStatus::Pass => "[ĐẠT]",
            CheckStatus::Warn => "[CẢNH BÁO]",
            CheckStatus::Fail => "[LỖI]",
        };
        println!("  {} {} — {}", badge, c.title, c.detail);
        if c.status != CheckStatus::Pass {
            println!("         -> Gợi ý: {}", c.remediation);
        }
    }
    println!();
    Ok(())
}

#[derive(Debug, Subcommand)]
pub enum SnapshotAction {
    /// Tạo bản sao lưu cấu hình CaramOS trước khi cập nhật OTA hoặc tùy biến sâu
    Create {
        #[arg(long, default_value = "manual")]
        label: String,
        #[arg(long)]
        root_dir: Option<PathBuf>,
    },
    /// Liệt kê các điểm khôi phục hiện có
    List {
        #[arg(long)]
        root_dir: Option<PathBuf>,
    },
    /// Khôi phục cấu hình từ một điểm khôi phục theo ID (hoặc `latest`)
    Restore {
        id: String,
        #[arg(long)]
        root_dir: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotManifest {
    pub id: String,
    pub label: String,
    pub created_unix: u64,
    pub scope: String,
    pub files_count: usize,
}

fn sanitize_snapshot_label(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(32)
        .collect();
    let trimmed = clean.trim_matches('-');
    if trimmed.is_empty() {
        "manual".to_string()
    } else {
        trimmed.to_string()
    }
}

fn snapshot_base_dir(root_override: Option<&Path>, is_root: bool) -> Result<PathBuf, CaramUiError> {
    if let Some(root) = root_override {
        return Ok(root.join("var/lib/caramos/snapshots"));
    }
    if is_root {
        Ok(PathBuf::from("/var/lib/caramos/snapshots"))
    } else {
        let home = env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| {
                CaramUiError::InvalidArgs("Không xác định được biến môi trường HOME".to_string())
            })?;
        Ok(home.join(".local/state/caramos/snapshots"))
    }
}

fn copy_path_symlink_safe(src: &Path, dst: &Path, copied: &mut usize) -> Result<(), CaramUiError> {
    let Ok(meta) = fs::symlink_metadata(src) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if meta.is_file() {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| CaramUiError::Io {
                context: format!("Tạo thư mục '{}'", parent.display()),
                source: e,
            })?;
        }
        fs::copy(src, dst).map_err(|e| CaramUiError::Io {
            context: format!("Sao chép '{}'", src.display()),
            source: e,
        })?;
        *copied = copied.saturating_add(1);
    } else if meta.is_dir() {
        fs::create_dir_all(dst).map_err(|e| CaramUiError::Io {
            context: format!("Tạo thư mục '{}'", dst.display()),
            source: e,
        })?;
        let rd = fs::read_dir(src).map_err(|e| CaramUiError::Io {
            context: format!("Đọc thư mục '{}'", src.display()),
            source: e,
        })?;
        for entry in rd.flatten() {
            copy_path_symlink_safe(&entry.path(), &dst.join(entry.file_name()), copied)?;
        }
    }
    Ok(())
}

fn snapshot_targets(root_override: Option<&Path>, is_root: bool) -> (PathBuf, Vec<&'static str>) {
    if let Some(root) = root_override {
        return (
            root.to_path_buf(),
            vec![
                "etc/caramos-version",
                "etc/caramos-edition",
                "etc/caramos-channel",
                "etc/caramos-freeze.conf",
                "etc/environment.d",
                "etc/default/grub.d",
                "usr/share/caramos/ota-sys",
            ],
        );
    }
    if is_root {
        (
            PathBuf::from("/"),
            vec![
                "etc/caramos-version",
                "etc/caramos-edition",
                "etc/caramos-channel",
                "etc/caramos-freeze.conf",
                "etc/environment.d",
                "etc/default/grub.d",
                "usr/share/caramos/ota-sys",
            ],
        )
    } else {
        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        (
            home,
            vec![
                ".config/caramos",
                ".config/fcitx5",
                ".config/gtk-3.0/settings.ini",
                ".config/gtk-4.0/settings.ini",
            ],
        )
    }
}

pub(crate) fn create_snapshot_in(
    label: &str,
    root_override: Option<&Path>,
    is_root: bool,
) -> Result<SnapshotManifest, CaramUiError> {
    let base_dir = snapshot_base_dir(root_override, is_root)?;
    fs::create_dir_all(&base_dir).map_err(|e| CaramUiError::Io {
        context: format!("Tạo thư mục snapshot '{}'", base_dir.display()),
        source: e,
    })?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let safe_label = sanitize_snapshot_label(label);
    let mut id = format!("{}-{}", now, safe_label);
    let mut suffix = 1u32;
    while base_dir.join(&id).exists() {
        id = format!("{}-{}-{}", now, safe_label, suffix);
        suffix = suffix.saturating_add(1);
    }
    let snap_dir = base_dir.join(&id);
    let payload_dir = snap_dir.join("files");
    fs::create_dir_all(&payload_dir).map_err(|e| CaramUiError::Io {
        context: format!("Tạo '{}'", payload_dir.display()),
        source: e,
    })?;

    let (src_root, rels) = snapshot_targets(root_override, is_root);
    let mut files_count = 0usize;
    for rel in rels {
        copy_path_symlink_safe(
            &src_root.join(rel),
            &payload_dir.join(rel),
            &mut files_count,
        )?;
    }

    let manifest = SnapshotManifest {
        id: id.clone(),
        label: safe_label,
        created_unix: now,
        scope: if is_root || root_override.is_some() {
            "system".to_string()
        } else {
            "user".to_string()
        },
        files_count,
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|e| {
        CaramUiError::SystemCommand(format!("Không ghi được manifest snapshot: {e}"))
    })?;
    fs::write(snap_dir.join("manifest.json"), manifest_bytes).map_err(|e| CaramUiError::Io {
        context: "Ghi manifest.json".to_string(),
        source: e,
    })?;

    prune_old_snapshots(&base_dir, MAX_SNAPSHOTS);
    Ok(manifest)
}

fn list_snapshots_in(
    root_override: Option<&Path>,
    is_root: bool,
) -> Result<Vec<SnapshotManifest>, CaramUiError> {
    let base_dir = snapshot_base_dir(root_override, is_root)?;
    if !base_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(&base_dir) {
        for entry in rd.flatten() {
            let mpath = entry.path().join("manifest.json");
            if let Ok(raw) = fs::read_to_string(&mpath) {
                if let Ok(m) = serde_json::from_str::<SnapshotManifest>(&raw) {
                    out.push(m);
                }
            }
        }
    }
    out.sort_by(|a, b| {
        b.created_unix
            .cmp(&a.created_unix)
            .then_with(|| b.id.cmp(&a.id))
    });
    Ok(out)
}

fn prune_old_snapshots(base_dir: &Path, keep: usize) {
    let mut dirs: Vec<(u64, String, PathBuf)> = Vec::new();
    if let Ok(rd) = fs::read_dir(base_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            let mpath = p.join("manifest.json");
            if let Ok(raw) = fs::read_to_string(&mpath) {
                if let Ok(m) = serde_json::from_str::<SnapshotManifest>(&raw) {
                    dirs.push((m.created_unix, m.id, p));
                }
            }
        }
    }
    dirs.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, _, old_path) in dirs.into_iter().skip(keep) {
        let _ = fs::remove_dir_all(old_path);
    }
}

pub(crate) fn restore_snapshot_in(
    id: &str,
    root_override: Option<&Path>,
    is_root: bool,
) -> Result<usize, CaramUiError> {
    let target_id = if id == "latest" {
        let list = list_snapshots_in(root_override, is_root)?;
        list.first()
            .map(|m| m.id.clone())
            .ok_or_else(|| CaramUiError::InvalidArgs("Chưa có điểm khôi phục nào.".to_string()))?
    } else {
        if id.contains('/') || id.contains('\\') || id.contains("..") || id.is_empty() {
            return Err(CaramUiError::InvalidArgs(format!(
                "Mã điểm khôi phục không hợp lệ: {}",
                id
            )));
        }
        id.to_string()
    };

    let base_dir = snapshot_base_dir(root_override, is_root)?;
    let payload_dir = base_dir.join(&target_id).join("files");
    if !payload_dir.is_dir() {
        return Err(CaramUiError::InvalidArgs(format!(
            "Không tìm thấy điểm khôi phục '{}'",
            target_id
        )));
    }
    let (dst_root, _) = snapshot_targets(root_override, is_root);
    let mut restored = 0usize;
    copy_path_symlink_safe(&payload_dir, &dst_root, &mut restored)?;
    Ok(restored)
}

pub fn run_snapshot_command(action: SnapshotAction) -> Result<(), CaramUiError> {
    let is_root = is_euid_root();
    match action {
        SnapshotAction::Create { label, root_dir } => {
            let m = create_snapshot_in(&label, root_dir.as_deref(), is_root)?;
            println!(
                "✔ Đã tạo điểm khôi phục '{}' ({} tệp, phạm vi: {}).",
                m.id, m.files_count, m.scope
            );
            Ok(())
        }
        SnapshotAction::List { root_dir } => {
            let items = list_snapshots_in(root_dir.as_deref(), is_root)?;
            if items.is_empty() {
                println!("Chưa có điểm khôi phục cấu hình nào.");
                return Ok(());
            }
            for m in items {
                println!(
                    "  • {}  [{}]  {} tệp  (unix={})",
                    m.id, m.scope, m.files_count, m.created_unix
                );
            }
            Ok(())
        }
        SnapshotAction::Restore { id, root_dir } => {
            let count = restore_snapshot_in(&id, root_dir.as_deref(), is_root)?;
            println!("✔ Đã khôi phục {} tệp cấu hình từ điểm '{}'.", count, id);
            Ok(())
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn doctor_evaluates_all_three_editions_accurately() {
        let base = DoctorInputs {
            edition: "desktop".to_string(),
            version: "0.1.2-rc.3".to_string(),
            is_live: false,
            kernel: "6.12.0-amd64".to_string(),
            has_swap_or_zram: true,
            root_used_pct: Some(32),
            failed_units: Vec::new(),
            nm_active: true,
            gdm_active: true,
            lightdm_active: true,
            fcitx_present: true,
            gtk_im_fcitx: true,
            pipewire_present: true,
            ssh_active: true,
            ufw_service_active: true,
            fail2ban_active: true,
            cockpit_active: true,
            resolved_active: true,
            freeze_tmpfs_homework_conflict: false,
        };
        let d_ok = evaluate_doctor_report(&base);
        assert_eq!(d_ok.failed, 0);
        assert_eq!(d_ok.warnings, 0);

        let mut d_bad = base.clone();
        d_bad.gtk_im_fcitx = false;
        d_bad.failed_units = vec!["foo.service".to_string()];
        let rep_bad = evaluate_doctor_report(&d_bad);
        assert_eq!(rep_bad.failed, 2);

        let mut edu_bad = base.clone();
        edu_bad.edition = "education".to_string();
        edu_bad.freeze_tmpfs_homework_conflict = true;
        let rep_edu = evaluate_doctor_report(&edu_bad);
        assert_eq!(rep_edu.failed, 1);

        let mut srv_bad = base;
        srv_bad.edition = "server".to_string();
        srv_bad.fail2ban_active = false;
        srv_bad.ufw_service_active = false;
        let rep_srv = evaluate_doctor_report(&srv_bad);
        assert_eq!(rep_srv.failed, 2);
    }

    #[test]
    fn snapshot_create_list_restore_and_prune_keep_latest_five() {
        let dir = tempdir().unwrap();
        let etc_dir = dir.path().join("etc");
        fs::create_dir_all(&etc_dir).unwrap();
        fs::write(etc_dir.join("caramos-version"), "0.1.2-rc.3\n").unwrap();

        let first = create_snapshot_in("pre-ota", Some(dir.path()), true).unwrap();
        assert_eq!(first.files_count, 1);

        // Sửa tệp rồi khôi phục lại từ snapshot
        fs::write(etc_dir.join("caramos-version"), "0.9.9-broken\n").unwrap();
        let restored = restore_snapshot_in("latest", Some(dir.path()), true).unwrap();
        assert_eq!(restored, 1);
        assert_eq!(
            fs::read_to_string(etc_dir.join("caramos-version")).unwrap(),
            "0.1.2-rc.3\n"
        );

        // Tạo thêm 6 snapshot nữa -> chỉ giữ tối đa MAX_SNAPSHOTS (5)
        for idx in 0..6 {
            let _ = create_snapshot_in(&format!("iter-{}", idx), Some(dir.path()), true).unwrap();
        }
        let listed = list_snapshots_in(Some(dir.path()), true).unwrap();
        assert_eq!(listed.len(), MAX_SNAPSHOTS);
    }
}
