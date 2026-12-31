#![forbid(unsafe_code)]

//! Kiểm thử E2E sửa lỗi Calamares 3.3 `bootloader/main.py` (Legacy BIOS `UnboundLocalError` &
//! UEFI bỏ qua `grub-install`), hợp đồng GRUB/Limine, và hợp đồng bảo mật `caramos-server` /
//! `caramos-server-install`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn calamares_bootloader_python_harness_bios_and_uefi() -> Result<(), String> {
    let py = r##"
import sys

def parse_simple_yaml(text):
    cfg = {}
    for line in text.splitlines():
        line = line.split("#", 1)[0].strip()
        if not line or line == "---":
            continue
        if ":" in line:
            k, v = line.split(":", 1)
            v = v.strip().strip('"').strip("'")
            if v.lower() == "true":
                cfg[k.strip()] = True
            elif v.lower() == "false":
                cfg[k.strip()] = False
            else:
                cfg[k.strip()] = v
    return cfg

# Mirrors upstream Calamares 3.3 src/modules/bootloader/main.py prepare_bootloader()
def prepare_bootloader(cfg, fw_type):
    install_hybrid = cfg.get("installHybridGRUB", False)
    try:
        gs_name = cfg["efiBootLoaderVar"]
        return ("var", gs_name)
    except KeyError:
        try:
            efi_boot_loader = cfg["efiBootLoader"]
        except KeyError:
            if fw_type == "efi" or install_hybrid:
                return ("skipped_missing_key", None)
            else:
                pass
    # Raises UnboundLocalError when efiBootLoader is missing on BIOS!
    if efi_boot_loader.casefold() == "none":
        return ("none", None)
    if efi_boot_loader == "grub" or fw_type != "efi":
        return ("grub", fw_type)
    return ("unsupported", efi_boot_loader)

grub_conf = """---
efiBootLoader: "grub"
efiBootloaderId: "debian"
kernelSearchPath: "/usr/lib/modules"
kernelPattern: "^vmlinuz.*"
grubInstall: "grub-install"
grubMkconfig: "grub-mkconfig"
grubCfg: "/boot/grub/grub.cfg"
grubProbe: "grub-probe"
efiBootMgr: "efibootmgr"
installEFIFallback: true
installHybridGRUB: false
"""
limine_conf = """---
efiBootLoader: "none"
kernelSearchPath: "/usr/lib/modules"
kernelPattern: "^vmlinuz.*"
grubInstall: "grub-install"
grubMkconfig: "grub-mkconfig"
grubCfg: "/boot/grub/grub.cfg"
grubProbe: "grub-probe"
efiBootMgr: "efibootmgr"
installEFIFallback: false
installHybridGRUB: false
"""
broken_conf = """---
efiBootloaderId: "debian"
grubInstall: "grub-install"
"""

# Verify old config crashes on BIOS with UnboundLocalError
crashed = False
try:
    prepare_bootloader(parse_simple_yaml(broken_conf), "bios")
except UnboundLocalError:
    crashed = True
assert crashed, "Old config must reproduce UnboundLocalError on BIOS"
assert prepare_bootloader(parse_simple_yaml(broken_conf), "efi") == ("skipped_missing_key", None)

# Verify fixed configs pass on both BIOS and UEFI
assert prepare_bootloader(parse_simple_yaml(grub_conf), "bios") == ("grub", "bios")
assert prepare_bootloader(parse_simple_yaml(grub_conf), "efi") == ("grub", "efi")
assert prepare_bootloader(parse_simple_yaml(limine_conf), "bios") == ("none", None)
assert prepare_bootloader(parse_simple_yaml(limine_conf), "efi") == ("none", None)
print("OK")
"##;

    let out = Command::new("python3")
        .args(["-c", py])
        .output()
        .map_err(|e| format!("spawn python3: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "python3 harness failed: {}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

#[test]
fn ctl_dry_run_and_server_security_contracts() -> Result<(), String> {
    let root = repo_root();
    let ctl = env!("CARGO_BIN_EXE_caramos-ctl");
    let tmp = TempDir::new().map_err(|e| format!("tempdir: {e}"))?;

    for (edition, bootloader) in [
        ("desktop", "grub"),
        ("desktop", "limine"),
        ("education", "grub"),
        ("education", "limine"),
    ] {
        let work = tmp.path().join(format!("w-{edition}-{bootloader}"));
        let iso = work.join(format!("test-{edition}-{bootloader}.iso"));
        let out = Command::new(ctl)
            .current_dir(&root)
            .args([
                "build",
                "--dry-run",
                "--edition",
                edition,
                "--bootloader",
                bootloader,
                "--work-dir",
                &work.to_string_lossy(),
                "--includes-dir",
                "config/includes.chroot",
                "--output-iso",
                &iso.to_string_lossy(),
            ])
            .output()
            .map_err(|e| format!("spawn caramos-ctl: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "dry-run failed ({edition}/{bootloader}): {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
    }

    let assets = fs::read_to_string(root.join("crates/caramos-ctl/src/caramos_assets.rs"))
        .map_err(|e| format!("read caramos_assets.rs: {e}"))?;
    for needle in [
        "efiBootLoader: \"grub\"",
        "efiBootLoader: \"none\"",
        "restartNowMode: user-checked",
    ] {
        if !assets.contains(needle) {
            return Err(format!("caramos_assets.rs missing '{needle}'"));
        }
    }

    let server = fs::read_to_string(root.join("crates/caramos-ctl/src/bin/caramos_server.rs"))
        .map_err(|e| format!("read caramos_server.rs: {e}"))?;
    for needle in [
        ".env(\"LC_ALL\", \"C\")",
        "atomic_copy_executable",
        "\"--unlink-first\"",
    ] {
        if !server.contains(needle) {
            return Err(format!("caramos_server.rs missing '{needle}'"));
        }
    }

    let srv_inst =
        fs::read_to_string(root.join("crates/caramos-ctl/src/bin/caramos_server_install.rs"))
            .map_err(|e| format!("read caramos_server_install.rs: {e}"))?;
    for needle in [
        "(\"/dev\", \"dev\", false, true)",
        "(\"/sys\", \"sys\", true, true)",
        "DEBIAN_FRONTEND",
        "policy-rc.d",
        "MOUNTPOINTS",
    ] {
        if !srv_inst.contains(needle) {
            return Err(format!("caramos_server_install.rs missing '{needle}'"));
        }
    }

    Ok(())
}
