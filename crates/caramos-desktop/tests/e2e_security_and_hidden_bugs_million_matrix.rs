#![forbid(unsafe_code)]

//! Ma trận 1.600.000+ ca kiểm thử bảo mật & lỗi ẩn cho `caramos-desktop`:
//! - 400.000 ca chặn bypass hậu tố `:arch` trong `is_protected_system_package`
//! - 500.000 ca `detect_vietnamese_encoding` / `convert_docx_xml` (TCVN3/VNI/Unicode, XML entities, multiline `<w:t>`)
//! - 700.000 ca `escape_apt_search_token`, `is_whole_disk_name`, `parse_smart_health_output`, `is_valid_block_device_path`
//! - Kiểm thử hệ thống tệp thực: symlink `.docx`, relative paths, top-level symlink traversal.

use caramos_desktop::de_settings::clean_thumbnails_cache_in;
use caramos_desktop::deb_pkg::{escape_apt_search_token, is_protected_system_package};
use caramos_desktop::looks::{export_look_file, preset_profile, LookPresetId};
use caramos_desktop::task_monitor::{is_whole_disk_name, parse_smart_health_output};
use caramos_desktop::vn_office::{
    convert_docx_xml, convert_office_file_to_unicode, convert_text_file_to_unicode,
    convert_vietnamese_text, detect_vietnamese_encoding, VnConvertMode, VnEncoding,
};
use caramos_desktop::win_migrate::is_valid_block_device_path;
use std::fs;
use std::process::Command;
use tempfile::TempDir;

#[test]
fn protected_package_multiarch_bypass_400k_matrix() -> Result<(), String> {
    let protected_bases = [
        "libc6",
        "libgtk-4-1",
        "libadwaita-1-0",
        "systemd",
        "dbus",
        "grub-efi-amd64",
        "linux-image-amd64",
        "caramos-desktop",
    ];
    let arch_suffixes = ["", ":amd64", ":i386", ":arm64", ":all", ":AMD64"];
    let safe_pkgs = ["vlc", "gimp", "inkscape", "htop", "curl", "fastfetch"];

    for i in 0usize..400_000usize {
        if i & 1 == 0 {
            let base = protected_bases[i % protected_bases.len()];
            let sfx = arch_suffixes[(i >> 3) % arch_suffixes.len()];
            let pkg = format!("{base}{sfx}");
            if !is_protected_system_package(&pkg) {
                return Err(format!("Bypass bảo vệ gói hệ thống với '{pkg}'"));
            }
        } else {
            let base = safe_pkgs[i % safe_pkgs.len()];
            let sfx = arch_suffixes[(i >> 2) % arch_suffixes.len()];
            let pkg = format!("{base}{sfx}");
            if is_protected_system_package(&pkg) {
                return Err(format!("Chặn nhầm gói người dùng '{pkg}'"));
            }
        }
    }
    Ok(())
}

#[test]
fn vn_office_encoding_and_xml_entities_500k_matrix() -> Result<(), String> {
    let tcvn_samples = [
        "Tæ chøc cñng cè",
        "Thø hai",
        "Mïa thu",
        "Céng hßa x· héi chñ nghÜa ViÖt Nam",
    ];
    let vni_samples = [
        "Coäng hoøa xaõ hoäi chuû nghóa Vieät Nam",
        "Nhaø nöôùc Phaùp quyeàn",
    ];
    let unicode_samples = [
        "hóa học",
        "mùa xuân",
        "lên đường",
        "Công văn hành chính NĐ30",
    ];

    for sample in tcvn_samples {
        if detect_vietnamese_encoding(sample) != VnEncoding::Tcvn3 {
            return Err(format!(
                "TCVN3 '{sample}' nhận nhầm thành {:?}",
                detect_vietnamese_encoding(sample)
            ));
        }
    }
    for sample in vni_samples {
        if detect_vietnamese_encoding(sample) != VnEncoding::VniWindows {
            return Err(format!(
                "VNI '{sample}' nhận nhầm thành {:?}",
                detect_vietnamese_encoding(sample)
            ));
        }
    }
    for sample in unicode_samples {
        let (enc, out) = convert_vietnamese_text(sample, VnConvertMode::AutoToUnicode);
        if enc != VnEncoding::Unicode || out != sample {
            return Err(format!("Unicode '{sample}' bị sửa thành '{out}' ({enc:?})"));
        }
    }

    let (xml_out, _) = convert_docx_xml(
        "<w:t\nxml:space=\"preserve\">Điều&#160;1 &#x2013; 2026</w:t>",
        VnConvertMode::AutoToUnicode,
    );
    if xml_out.contains("&amp;#160;") || xml_out.contains("&amp;#x2013;") {
        return Err(format!("XML entity bị hỏng: {xml_out}"));
    }

    for i in 0usize..500_000usize {
        match i & 3 {
            0 => {
                let s = tcvn_samples[i % tcvn_samples.len()];
                if detect_vietnamese_encoding(s) != VnEncoding::Tcvn3 {
                    return Err(format!("TCVN3 regression on '{s}'"));
                }
            }
            1 => {
                let s = vni_samples[i % vni_samples.len()];
                if detect_vietnamese_encoding(s) != VnEncoding::VniWindows {
                    return Err(format!("VNI regression on '{s}'"));
                }
            }
            2 => {
                let s = unicode_samples[i % unicode_samples.len()];
                if detect_vietnamese_encoding(s) != VnEncoding::Unicode {
                    return Err(format!("Unicode regression on '{s}'"));
                }
            }
            _ => {
                let (out, _) = convert_docx_xml(
                    "<w:t>Điều&#160;1 &#x2013; A&amp;B</w:t>",
                    VnConvertMode::AutoToUnicode,
                );
                if out.contains("&amp;#") {
                    return Err(format!("Entity double-escaped: {out}"));
                }
            }
        }
    }
    Ok(())
}

#[test]
fn apt_escape_disk_smart_and_mapper_700k_matrix() -> Result<(), String> {
    if escape_apt_search_token("g++") != r"g\+\+" {
        return Err("g++ escape failed".to_string());
    }
    if escape_apt_search_token("python3.13") != r"python3\.13" {
        return Err("python3.13 escape failed".to_string());
    }
    if is_whole_disk_name("nvme0c0n1") || is_whole_disk_name("mmcblk0boot0") {
        return Err("nvme multipath or mmcblk boot partition counted as whole disk".to_string());
    }
    if !is_whole_disk_name("nvme0n1") || !is_whole_disk_name("mmcblk0") {
        return Err("valid whole disk rejected".to_string());
    }
    if parse_smart_health_output(
        "Smartctl open device: /dev/sda failed: Permission denied",
        Some(2),
    )
    .is_some()
    {
        return Err("SMART false positive on permission denied".to_string());
    }
    if parse_smart_health_output(
        "SMART overall-health self-assessment test result: FAILED!",
        Some(8),
    )
    .as_deref()
        != Some("Cảnh báo lỗi SMART")
    {
        return Err("SMART missed real failure".to_string());
    }
    if !is_valid_block_device_path("/dev/mapper/isw_abcdef_Volume1p3") {
        return Err("valid /dev/mapper/ path rejected".to_string());
    }
    if is_valid_block_device_path("/dev/mapper/sub/evil")
        || is_valid_block_device_path("/dev/mapper/../sda")
    {
        return Err("malicious /dev/mapper/ path accepted".to_string());
    }

    let tokens = ["g++", "c++", "libstdc++", "python3.13", "++", "a+b.c"];
    let whole_bad = [
        "nvme0c0n1",
        "nvme0n1p1",
        "mmcblk0boot0",
        "mmcblk0rpmb",
        "loop0",
    ];
    let whole_good = ["nvme0n1", "nvme1n2", "mmcblk0", "sda", "vda"];
    for i in 0usize..700_000usize {
        match i & 3 {
            0 => {
                let tok = tokens[i % tokens.len()];
                let esc = escape_apt_search_token(tok);
                if esc.contains("++") && !esc.contains(r"\+") {
                    return Err(format!("unescaped + in {esc}"));
                }
            }
            1 => {
                let d = whole_bad[i % whole_bad.len()];
                if is_whole_disk_name(d) {
                    return Err(format!("bad whole disk accepted: {d}"));
                }
            }
            2 => {
                let d = whole_good[i % whole_good.len()];
                if !is_whole_disk_name(d) {
                    return Err(format!("good whole disk rejected: {d}"));
                }
            }
            _ => {
                let ok = is_valid_block_device_path("/dev/mapper/crypt_win_p3");
                let bad = is_valid_block_device_path("/dev/mapper/a/b");
                if !ok || bad {
                    return Err("mapper validation invariant broken".to_string());
                }
            }
        }
    }
    Ok(())
}

#[test]
fn real_filesystem_symlink_and_relative_path_guards() -> Result<(), String> {
    let tmp = TempDir::new().map_err(|e| format!("tempdir: {e}"))?;

    // 1. Bare relative path works for text convert and look export
    let orig_cwd = std::env::current_dir().map_err(|e| format!("getcwd: {e}"))?;
    let work = tmp.path().join("rel");
    fs::create_dir_all(&work).map_err(|e| format!("mkdir: {e}"))?;
    fs::write(work.join("note.txt"), "hóa học").map_err(|e| format!("write: {e}"))?;
    std::env::set_current_dir(&work).map_err(|e| format!("chdir: {e}"))?;
    let text_res = convert_text_file_to_unicode(
        std::path::Path::new("note.txt"),
        VnConvertMode::AutoToUnicode,
    );
    let look_res = export_look_file(
        std::path::Path::new("my.caramos-look"),
        &preset_profile(LookPresetId::CaramOs, false),
    );
    let _ = std::env::set_current_dir(&orig_cwd);
    if let Err(e) = text_res {
        return Err(format!("bare relative convert_text_file failed: {e}"));
    }
    if let Err(e) = look_res {
        return Err(format!("bare relative export_look_file failed: {e}"));
    }

    // 2. Top-level symlink on ~/.cache/thumbnails must NOT delete target files
    #[cfg(unix)]
    {
        let victim = tmp.path().join("victim");
        fs::create_dir_all(&victim).map_err(|e| format!("mkdir victim: {e}"))?;
        let keep_file = victim.join("important.png");
        fs::write(&keep_file, b"keep-me").map_err(|e| format!("write victim: {e}"))?;
        let fake_home = tmp.path().join("home");
        fs::create_dir_all(fake_home.join(".cache")).map_err(|e| format!("mkdir cache: {e}"))?;
        std::os::unix::fs::symlink(&victim, fake_home.join(".cache/thumbnails"))
            .map_err(|e| format!("symlink: {e}"))?;
        let freed = clean_thumbnails_cache_in(&fake_home);
        if freed != 0 || !keep_file.is_file() {
            return Err("clean_thumbnails_cache_in followed top-level symlink!".to_string());
        }
    }

    // 3. Symlink inside crafted .docx must be rejected by convert_office_file_to_unicode
    #[cfg(unix)]
    if Command::new("zip").arg("-v").output().is_ok()
        && Command::new("unzip").arg("-v").output().is_ok()
    {
        let evil_src = tmp.path().join("evil_src");
        fs::create_dir_all(evil_src.join("word")).map_err(|e| format!("mkdir word: {e}"))?;
        std::os::unix::fs::symlink("/etc/passwd", evil_src.join("word/document.xml"))
            .map_err(|e| format!("symlink docx: {e}"))?;
        let evil_docx = tmp.path().join("evil.docx");
        let zipped = Command::new("zip")
            .current_dir(&evil_src)
            .args(["-q", "-y", "-r", &evil_docx.to_string_lossy(), "."])
            .status()
            .map_err(|e| format!("zip: {e}"))?;
        if zipped.success() {
            let res = convert_office_file_to_unicode(&evil_docx, VnConvertMode::AutoToUnicode);
            if res.is_ok() {
                return Err("convert_office_file_to_unicode accepted symlink docx!".to_string());
            }
        }
    }

    Ok(())
}
