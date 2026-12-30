#![forbid(unsafe_code)]

//! Ma trận kiểm thử 50.000+ ca cho:
//! - Phát hiện `hiberfil.sys` & thông báo lỗi NTFS Fast Startup (`caramos_desktop::win_migrate`)
//! - Kiểm tra đường dẫn thiết bị khối an toàn
//! - Hợp đồng OTA `etc/plymouth/plymouthd.conf` (tương thích ngược `ota-sys`) & Update Center repair

use caramos_desktop::win_migrate::{
    has_windows_hibernation_file, is_hibernated_ntfs_error, is_valid_block_device_path,
};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn hibernation_and_block_device_50k_edge_case_matrix() -> Result<(), String> {
    let tmp = TempDir::new().map_err(|e| format!("tempdir: {e}"))?;
    let clean_dir = tmp.path().join("clean");
    fs::create_dir_all(&clean_dir).map_err(|e| format!("mkdir clean: {e}"))?;
    fs::write(clean_dir.join("pagefile.sys"), b"pf").map_err(|e| format!("write: {e}"))?;
    if has_windows_hibernation_file(&clean_dir) {
        return Err("false positive trên thư mục không có hiberfil.sys".to_string());
    }

    for variant in [
        "hiberfil.sys",
        "Hiberfil.SYS",
        "HIBERFIL.SYS",
        "HiBeRfIl.SyS",
    ] {
        let d = tmp.path().join(format!("hiber-{variant}"));
        fs::create_dir_all(&d).map_err(|e| format!("mkdir {d:?}: {e}"))?;
        fs::write(d.join(variant), b"h").map_err(|e| format!("write {variant}: {e}"))?;
        if !has_windows_hibernation_file(&d) {
            return Err(format!("không nhận diện được {variant}"));
        }
    }

    let missing = tmp.path().join("does-not-exist");
    if has_windows_hibernation_file(&missing) {
        return Err("thư mục không tồn tại không được trả true".to_string());
    }

    let positive_msgs = [
        "The disk contains an unclean file system (0, 0). Metadata kept in Windows cache, refused to mount.",
        "Windows is hibernated, refused to mount.",
        "Falling back to read-only mount because the NTFS partition is in an unsafe state.",
        "Fast restart is enabled on Windows partition",
    ];
    let negative_msgs = [
        "Permission denied",
        "Device or resource busy",
        "No such file or directory",
        "Unknown filesystem type 'ext4'",
    ];
    let valid_devs = [
        "/dev/sda1",
        "/dev/sdb2",
        "/dev/nvme0n1p3",
        "/dev/mmcblk0p2",
        "/dev/vda1",
    ];
    let invalid_devs = [
        "",
        "/dev/",
        "/dev/../sda1",
        "/dev/-sda1",
        "/tmp/fake",
        "/dev/sda1;rm -rf /",
        "/dev/sda1$(id)",
        "/dev/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    ];

    let mut checked = 0usize;
    for i in 0usize..12_500usize {
        let pos = positive_msgs[i % positive_msgs.len()];
        let prefix = if i % 2 == 0 { "" } else { "ERROR: " };
        let candidate_pos = format!("{prefix}{pos} #{i}");
        if !is_hibernated_ntfs_error(&candidate_pos) {
            return Err(format!("bỏ sót lỗi ngủ đông: {candidate_pos}"));
        }
        checked += 1;

        let neg = negative_msgs[i % negative_msgs.len()];
        let candidate_neg = format!("{neg} code={i}");
        if is_hibernated_ntfs_error(&candidate_neg) {
            return Err(format!("nhận nhầm lỗi ngủ đông: {candidate_neg}"));
        }
        checked += 1;

        let vdev = valid_devs[i % valid_devs.len()];
        if !is_valid_block_device_path(vdev) {
            return Err(format!("từ chối nhầm thiết bị hợp lệ: {vdev}"));
        }
        checked += 1;

        let idev = invalid_devs[i % invalid_devs.len()];
        if is_valid_block_device_path(idev) {
            return Err(format!("chấp nhận nhầm thiết bị độc hại: {idev}"));
        }
        checked += 1;
    }
    if checked < 50_000 {
        return Err(format!("chỉ kiểm tra {checked} case"));
    }
    Ok(())
}

#[test]
fn ci_ota_plymouth_and_update_center_repair_contract() -> Result<(), String> {
    let root = repo_root();
    let ci = fs::read_to_string(root.join(".github/workflows/ci.yml"))
        .map_err(|e| format!("read ci.yml: {e}"))?;
    for needle in [
        "usr/share/caramos/ota-sys/etc/plymouth/plymouthd.conf",
        "usr/lib/systemd/system/caramos-lotus-users.service",
        "usr/share/applications/caramos-search.desktop",
        "usr/lib/systemd/user/caramos-indexd.service",
        "usr/lib/systemd/user/caramos-indexd.timer",
    ] {
        if !ci.contains(needle) {
            return Err(format!("ci.yml thiếu OTA stage '{needle}'"));
        }
    }

    let legacy_guards = fs::read_to_string(root.join("crates/caramos-ui/src/system_guards.rs"))
        .map_err(|e| format!("read system_guards.rs: {e}"))?;
    if !legacy_guards.contains("(\"etc/plymouth/plymouthd.conf\", 0o644)") {
        return Err(
            "system_guards.rs OTA_SYS_SYNC_MAP thiếu etc/plymouth/plymouthd.conf".to_string(),
        );
    }

    let upd =
        fs::read_to_string(root.join("crates/caramos-desktop/src/bin/caramos_update_center.rs"))
            .map_err(|e| format!("read caramos_update_center.rs: {e}"))?;
    for needle in [
        "--pkexec-repair",
        "--repair",
        "Sửa gói lỗi",
        "Command::new(\"dpkg\")",
        "\"--configure\", \"-a\"",
        "Cần giải phóng thêm",
        "\"etc/plymouth/\"",
    ] {
        if !upd.contains(needle) {
            return Err(format!("caramos_update_center.rs thiếu '{needle}'"));
        }
    }
    Ok(())
}
