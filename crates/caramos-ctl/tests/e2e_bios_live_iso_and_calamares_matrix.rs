#![forbid(unsafe_code)]

//! Kiểm thử E2E ISO `caramos-ctl build --dry-run` cho máy BIOS cũ 4 GB RAM,
//! GRUB2/Limine tỉ lệ chuẩn, loại bỏ deadlock `plymouth-quit.service`, Xorg fallback và Calamares 3.3.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn bios_live_iso_grub_limine_plymouth_and_xorg_contract() -> Result<(), String> {
    let root = repo_root();
    let ctl = env!("CARGO_BIN_EXE_caramos-ctl");
    let tmp = TempDir::new().map_err(|e| format!("tempdir: {e}"))?;
    let ver = "0.1.2-rc.2";

    for (edition, bootloader) in [
        ("desktop", "grub"),
        ("desktop", "limine"),
        ("education", "grub"),
        ("server", "grub"),
    ] {
        let work = tmp.path().join(format!("work-{edition}-{bootloader}"));
        let iso = work.join(format!("CaramOS-{ver}-{edition}.iso"));
        let out = Command::new(ctl)
            .current_dir(&root)
            .args([
                "build",
                "--dry-run",
                "--edition",
                edition,
                "--bootloader",
                bootloader,
                "--version-str",
                ver,
                "--work-dir",
                &work.to_string_lossy(),
                "--includes-dir",
                "config/includes.chroot",
                "--output-iso",
                &iso.to_string_lossy(),
            ])
            .output()
            .map_err(|e| format!("spawn caramos-ctl ({edition}/{bootloader}): {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "dry-run thất bại ({edition}/{bootloader}): {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }

        let rootfs = work.join("rootfs");
        let iso_stage = work.join("iso");

        if bootloader == "grub" {
            let grub_cfg = fs::read_to_string(iso_stage.join("boot/grub/grub.cfg"))
                .map_err(|e| format!("read grub.cfg ({edition}): {e}"))?;
            for needle in [
                "if [ \"${grub_platform}\" = \"pc\" ]; then",
                "1920x1080x32,1920x1080,1600x900x32,1366x768x32",
                "set gfxpayload=keep",
            ] {
                if !grub_cfg.contains(needle) {
                    return Err(format!("grub.cfg ({edition}) thiếu '{needle}'"));
                }
            }
            if edition == "server" {
                if grub_cfg.contains("caramos.safemode=1") {
                    return Err("server grub.cfg không nên có Safe Mode đồ họa".to_string());
                }
            } else if !grub_cfg.contains("caramos.safemode=1") {
                return Err(format!("grub.cfg ({edition}) thiếu caramos.safemode=1"));
            }
        } else {
            let limine_cfg = fs::read_to_string(iso_stage.join("boot/limine/limine.conf"))
                .map_err(|e| format!("read limine.conf: {e}"))?;
            if !limine_cfg.contains("wallpaper_style: centered")
                || limine_cfg.contains("wallpaper_style: stretched")
            {
                return Err("limine.conf chưa chuyển sang wallpaper_style: centered".to_string());
            }
            if !limine_cfg.contains("backdrop: 0b0d12") {
                return Err("limine.conf thiếu backdrop: 0b0d12".to_string());
            }
            if !limine_cfg.contains("caramos.safemode=1") {
                return Err("limine.conf thiếu mục Safe Mode caramos.safemode=1".to_string());
            }
        }

        if edition == "desktop" {
            let dropin = fs::read_to_string(
                rootfs.join("etc/systemd/system/gdm3.service.d/10-caramos-live-order.conf"),
            )
            .map_err(|e| format!("read gdm3 dropin: {e}"))?;
            if dropin.contains("plymouth-quit.service") {
                return Err("gdm3 dropin vẫn còn plymouth-quit.service".to_string());
            }
        } else if edition == "education" {
            let dropin = fs::read_to_string(
                rootfs.join("etc/systemd/system/lightdm.service.d/10-caramos-live-order.conf"),
            )
            .map_err(|e| format!("read lightdm dropin: {e}"))?;
            if dropin.contains("plymouth-quit.service") {
                return Err("lightdm dropin vẫn còn plymouth-quit.service".to_string());
            }
        } else {
            if rootfs.join("etc/plymouth").exists() {
                return Err("server rootfs không dọn sạch etc/plymouth".to_string());
            }
        }
    }

    let lotus_unit = fs::read_to_string(
        root.join("config/includes.chroot/usr/lib/systemd/system/caramos-lotus-users.service"),
    )
    .map_err(|e| format!("read caramos-lotus-users.service: {e}"))?;
    if !lotus_unit.contains("ConditionKernelCommandLine=!boot=live") {
        return Err(
            "caramos-lotus-users.service thiếu ConditionKernelCommandLine=!boot=live".to_string(),
        );
    }

    let desktop_pkgs = fs::read_to_string(root.join("config/packages/desktop.txt"))
        .map_err(|e| format!("read desktop.txt: {e}"))?;
    for pkg in [
        "gnome-session-xsession",
        "xserver-xorg-core",
        "xserver-xorg-input-libinput",
        "xserver-xorg-video-fbdev",
        "xserver-xorg-video-vesa",
    ] {
        if !desktop_pkgs.lines().any(|l| l.trim() == pkg) {
            return Err(format!("desktop.txt thiếu gói Xorg fallback '{pkg}'"));
        }
    }

    let ctl_main = fs::read_to_string(root.join("crates/caramos-ctl/src/main.rs"))
        .map_err(|e| format!("read caramos-ctl main.rs: {e}"))?;
    for needle in [
        "\"-Xcompression-level\",\n                    \"15\"",
        "\"256K\"",
        "\"etc/calamares/branding/caramos/stylesheet.qss\"",
        "\"etc/calamares/modules/welcome.conf\"",
        "\"etc/calamares/modules/locale.conf\"",
        "\"etc/calamares/modules/partition.conf\"",
        "\"etc/calamares/modules/finished.conf\"",
    ] {
        if !ctl_main.contains(needle) {
            return Err(format!("caramos-ctl main.rs thiếu '{needle}'"));
        }
    }

    let assets_rs = fs::read_to_string(root.join("crates/caramos-ctl/src/caramos_assets.rs"))
        .map_err(|e| format!("read caramos_assets.rs: {e}"))?;
    for needle in [
        "welcome.conf",
        "locale.conf",
        "partition.conf",
        "finished.conf",
        "style: none",
        "zone: \"Ho_Chi_Minh\"",
        "initialPartitioningChoice: none",
        "initialSwapChoice: none",
    ] {
        if !assets_rs.contains(needle) {
            return Err(format!("caramos_assets.rs thiếu '{needle}'"));
        }
    }

    Ok(())
}
