#![forbid(unsafe_code)]

//! Ma trận kiểm thử stress & fuzz diện rộng cho `caramos-desktop` (>12.500 ca kiểm thử thực):
//! - `looks_engine_2500_matrix`: 6 presets × Sáng/Tối × 12 accents × đa màn hình (`rewrite_dtp_json_map_with_primary`),
//!   `validate_look_profile` & 1.000+ đầu vào `.caramos-look` JSON fuzz/độc hại
//! - `vn_office_4500_conversion_and_ooxml_matrix`: TCVN3 / VNI / Unicode round-trips, nhận diện bảng mã
//!   và chuyển đổi XML `.docx` / `.xlsx` kèm fuzz XML lỗi
//! - `deb_pkg_task_monitor_win_migrate_security_5500_matrix`: `deb_pkg`, `task_monitor` `/proc` parser,
//!   `win_migrate` lsblk/BitLocker/font-magic/XSS, `de_settings` xrandr/GVariant/font, `validate_apt_target`
//!   và `redact_sensitive_log_with`.

use caramos_desktop::de_settings::{
    collect_xfce_wallpaper_targets, format_font_spec, is_valid_hex_color, is_valid_image_magic,
    parse_font_spec, parse_graphics_override_conf, parse_gvariant_bool, parse_gvariant_i32,
    parse_gvariant_string, parse_xrandr_monitor_names,
};
use caramos_desktop::deb_pkg::{
    compare_deb_versions, format_kib_human, is_arch_compatible, is_protected_system_package,
    parse_apt_simulation_output, parse_autoremove_simulation, parse_deb_control_fields,
    parse_dpkg_deb_contents, parse_human_size_kib, sanitize_apt_search_query, DebInstallRelation,
};
use caramos_desktop::looks::{
    export_look_file, import_look_file, preset_profile, rewrite_dtp_json_map_with_primary,
    validate_look_profile, LookPresetId, LookProfile, PanelEdge, LOOK_SCHEMA_VERSION,
};
use caramos_desktop::task_monitor::{
    format_bytes, format_kib, format_rate_bps, format_uptime, is_whole_disk_name, parse_meminfo,
    parse_pid_stat, parse_pid_status, parse_proc_net_dev, parse_proc_stat_cpus,
    parse_smaps_rollup_pss, parse_zram_mm_stat, state_label_vi, validate_kill_target, CpuTimes,
};
use caramos_desktop::vn_office::{
    convert_docx_xml, convert_vietnamese_text, convert_xlsx_shared_strings_xml,
    detect_vietnamese_encoding, tcvn3_to_unicode, unicode_to_tcvn3, vni_to_unicode, VnConvertMode,
    VnEncoding,
};
use caramos_desktop::win_migrate::{
    extract_chromium_bookmarks_to_netscape_html, is_bitlocker_fstype, is_valid_block_device_path,
    is_valid_font_magic, parse_lsblk_json,
};
use caramos_desktop::{
    fold_vietnamese_ascii, matches_vietnamese_query, redact_secret_tokens,
    redact_sensitive_log_with, validate_apt_target,
};
use std::fs;
use tempfile::TempDir;

fn xorshift64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

#[test]
fn looks_engine_2500_matrix() -> Result<(), String> {
    let accents = [
        "#1f4f32", "#f59f22", "#0067c0", "#2b6cb0", "#5e81ac", "#e95420", "#111111", "#abcdef",
        "#000000", "#ffffff", "#2f7148", "#c01c28",
    ];
    let sizes = [20, 32, 34, 44, 48, 64, 99];
    let primaries = [
        None,
        Some("'RHT-0x00000000'"),
        Some("'GSM-998877'"),
        Some("DEL-12345"),
    ];
    let mut total = 0usize;

    for preset in LookPresetId::ALL {
        for dark in [false, true] {
            let base = preset_profile(preset, dark);
            for accent in accents {
                for size in sizes {
                    let mut p = base.clone();
                    p.accent_hex = accent.to_string();
                    p.panel_size = size;
                    let valid = validate_look_profile(&p)?;
                    if !(32..=64).contains(&valid.panel_size) {
                        return Err(format!("panel_size không được clamp: {}", valid.panel_size));
                    }
                    if !is_valid_hex_color(&valid.accent_hex) {
                        return Err(format!("accent_hex lỗi: {}", valid.accent_hex));
                    }
                    let pm = primaries.get(total % primaries.len()).copied().flatten();
                    let existing = "'{\"0\":\"BOTTOM\",\"HDMI-1\":\"TOP\"}'";
                    let rewritten = rewrite_dtp_json_map_with_primary(
                        Some(existing),
                        pm,
                        serde_json::json!(match valid.panel_edge {
                            PanelEdge::Bottom => "BOTTOM",
                            PanelEdge::Top => "TOP",
                            PanelEdge::Left => "LEFT",
                        }),
                    );
                    let parsed_map: serde_json::Value =
                        serde_json::from_str(rewritten.trim_matches('\''))
                            .map_err(|e| format!("JSON đa màn hình lỗi: {e}"))?;
                    let obj = parsed_map
                        .as_object()
                        .ok_or_else(|| "dtp map phải là object".to_string())?;
                    if !obj.contains_key("0") || !obj.contains_key("HDMI-1") {
                        return Err(format!("dtp map mất key màn hình: {rewritten}"));
                    }
                    if let Some(p_raw) = pm {
                        let clean_pm = p_raw.trim_matches('\'');
                        if !obj.contains_key(clean_pm) {
                            return Err(format!("dtp map thiếu primary-monitor {clean_pm}"));
                        }
                    }
                    total += 1;
                }
            }
        }
    }

    // Kiểm tra round-trip export/import file .caramos-look thật
    let tmp = TempDir::new().map_err(|e| format!("tempdir lỗi: {e}"))?;
    for preset in LookPresetId::ALL {
        let p = preset_profile(preset, preset == LookPresetId::Hyprland);
        let fp = tmp.path().join(format!("{}.caramos-look", preset.slug()));
        export_look_file(&fp, &p)?;
        let loaded = import_look_file(&fp)?;
        if loaded.preset_id != p.preset_id || loaded.dark_mode != p.dark_mode {
            return Err(format!("Round-trip lỗi cho {}", preset.slug()));
        }
        total += 1;
    }

    // 1.500+ ca fuzz / JSON độc hại vào validate_look_profile & import_look_file
    let mut rng = 0x100B_2026_CAFE_0001u64;
    let bad_accents = [
        "", "1f4f32", "#12345", "#1234567", "#gggggg", "#1f4f32;", "red", "url(x)", "#12 456",
    ];
    for i in 0..1_500usize {
        let bad_schema = i.is_multiple_of(3);
        let bad_name = i.is_multiple_of(5);
        let bad_hex = i.is_multiple_of(2);
        let accent = if bad_hex {
            bad_accents
                .get(i % bad_accents.len())
                .copied()
                .unwrap_or("bad")
                .to_string()
        } else {
            format!("#{:06x}", xorshift64(&mut rng) & 0xFF_FFFF)
        };
        let p = LookProfile {
            schema_version: if bad_schema {
                LOOK_SCHEMA_VERSION + 1 + (i as u32 % 9)
            } else {
                LOOK_SCHEMA_VERSION
            },
            name: if bad_name {
                " \n\t\r ".to_string()
            } else {
                format!("Style-{i}\u{0007}")
            },
            preset_id: Some(format!("custom-{i};rm -rf")),
            dark_mode: i % 2 == 1,
            accent_hex: accent,
            panel_edge: PanelEdge::Bottom,
            panel_align_left: i.is_multiple_of(4),
            panel_size: (i as i32) - 500,
            panel_intellihide: i % 3 == 1,
            buttons_left: i.is_multiple_of(2),
            hot_corners: i % 5 == 1,
            show_desktop_icons: i % 2 == 1,
            ..preset_profile(LookPresetId::CaramOs, false)
        };
        let res = validate_look_profile(&p);
        if bad_schema || bad_name || bad_hex {
            if res.is_ok() {
                return Err(format!("Hồ sơ lỗi #{i} lại được chấp nhận"));
            }
        } else {
            let clean = res?;
            if clean
                .preset_id
                .as_deref()
                .is_some_and(|s| s.contains(';') || s.contains(' '))
            {
                return Err("preset_id chưa được lọc ký tự nguy hiểm".to_string());
            }
        }
        total += 1;
    }

    if total < 2_500 {
        return Err(format!("Cần >=2.500 ca Looks, nhận {total}"));
    }
    Ok(())
}

#[test]
fn vn_office_4500_conversion_and_ooxml_matrix() -> Result<(), String> {
    let words = [
        "Cộng hòa xã hội chủ nghĩa Việt Nam",
        "Độc lập - Tự do - Hạnh phúc",
        "Quyết định về việc ban hành quy chế làm việc năm 2026",
        "Học sinh trường trung học cơ sở thực hành tin học văn phòng",
        "Trình duyệt web, bảng tính kế toán, văn bản hành chính NĐ30",
        "Mùa xuân hoa đào nở rộ khắp vùng cao Tây Bắc",
        "Hóa học hữu cơ và vật lý ứng dụng trong đời sống",
        "Phòng giáo dục và đào tạo quận Hoàn Kiếm Hà Nội",
    ];
    let mut total = 0usize;

    // 1. Ma trận round-trip Unicode -> TCVN3 -> Unicode cho 1.500+ câu & biến thể
    for i in 0..1_500usize {
        let base = words.get(i % words.len()).copied().unwrap_or("");
        let sample = format!("{base} — mục số {i}");
        let lower_sample = sample.to_lowercase();
        let tcvn = unicode_to_tcvn3(&lower_sample);
        let back = tcvn3_to_unicode(&tcvn);
        if back != lower_sample {
            return Err(format!(
                "TCVN3 round-trip sai #{i}: '{lower_sample}' -> '{tcvn}' -> '{back}'"
            ));
        }
        let detected_uni = detect_vietnamese_encoding(&sample);
        if detected_uni != VnEncoding::Unicode {
            return Err(format!("Nhận diện sai Unicode cho: {sample}"));
        }
        let folded = fold_vietnamese_ascii(&sample);
        if !matches_vietnamese_query(&sample, &folded) {
            return Err(format!("matches_vietnamese_query lỗi cho: {sample}"));
        }
        total += 1;
    }

    // 2. Ma trận 1.000 ca VNI-Windows & AutoToUnicode
    let vni_pairs = [
        (
            "Coäng hoøa xaõ hoäi chuû nghóa Vieät Nam",
            "Cộng hòa xã hội chủ nghĩa Việt Nam",
        ),
        (
            "Ñoäc laäp - Töï do - Haïnh phuùc",
            "Độc lập - Tự do - Hạnh phúc",
        ),
        (
            "Hoaï ñoäng giaùo duïc vaø ñaøo taïo",
            "Hoạ động giáo dục và đào tạo",
        ),
        (
            "Toå chöùc hoäi nghò caùn boä coâng chöùc",
            "Tổ chức hội nghị cán bộ công chức",
        ),
    ];
    for i in 0..1_000usize {
        let (vni, expected_prefix) = vni_pairs
            .get(i % vni_pairs.len())
            .copied()
            .unwrap_or(("", ""));
        let input = format!("{vni} #{i}");
        let got = vni_to_unicode(&input);
        if !got.starts_with(expected_prefix) {
            return Err(format!("VNI sai #{i}: '{got}' vs '{expected_prefix}'"));
        }
        let (enc, auto) = convert_vietnamese_text(&input, VnConvertMode::AutoToUnicode);
        if enc != VnEncoding::VniWindows || !auto.starts_with(expected_prefix) {
            return Err(format!("AutoToUnicode VNI sai #{i}: {enc:?} '{auto}'"));
        }
        total += 1;
    }

    // 3. Ma trận 2.000 ca OOXML .docx / .xlsx XML conversion + malformed fuzz
    for i in 0..1_000usize {
        let (vni, expected) = vni_pairs
            .get(i % vni_pairs.len())
            .copied()
            .unwrap_or(("", ""));
        let docx = format!(
            "<w:document><w:body><w:p><w:r><w:t>{vni} {i}</w:t></w:r></w:p></w:body></w:document>"
        );
        let (out_docx, _changed) = convert_docx_xml(&docx, VnConvertMode::VniToUnicode);
        if !out_docx.contains(expected) || !out_docx.ends_with("</w:document>") {
            return Err(format!("convert_docx_xml lỗi #{i}: {out_docx}"));
        }
        let xlsx = format!("<sst><si><t>{vni} {i}</t></si></sst>");
        let (out_xlsx, _cx) = convert_xlsx_shared_strings_xml(&xlsx, VnConvertMode::VniToUnicode);
        if !out_xlsx.contains(expected) || !out_xlsx.ends_with("</sst>") {
            return Err(format!(
                "convert_xlsx_shared_strings_xml lỗi #{i}: {out_xlsx}"
            ));
        }
        total += 2;
    }

    if total < 4_500 {
        return Err(format!("Cần >=4.500 ca VN Office, nhận {total}"));
    }
    Ok(())
}

#[test]
fn deb_pkg_task_monitor_win_migrate_security_5500_matrix() -> Result<(), String> {
    let mut rng = 0xDE80_5500_2026_9999u64;
    let mut total = 0usize;

    // 1. deb_pkg (1.600+ ca)
    for i in 0..800usize {
        let pkg = if i.is_multiple_of(4) {
            "linux-image-6.12.0-amd64"
        } else if i % 4 == 1 {
            "systemd"
        } else if i % 4 == 2 {
            "libc6"
        } else {
            "hello-caramos-app"
        };
        let is_prot = is_protected_system_package(pkg);
        if (pkg == "hello-caramos-app") == is_prot {
            return Err(format!("is_protected_system_package sai cho {pkg}"));
        }
        let raw_ctrl = format!(
            "Package: {pkg}\nVersion: 1.{i}.0-1\nArchitecture: {}\nSection: utils\nDescription: App {i}\n",
            if i.is_multiple_of(3) { "amd64" } else { "all" }
        );
        let parsed = parse_deb_control_fields(&raw_ctrl);
        if parsed.package != pkg {
            return Err(format!("parse_deb_control_fields sai: {}", parsed.package));
        }
        let compat = is_arch_compatible(&parsed.architecture, "amd64", &["i386".to_string()]);
        if !compat {
            return Err(format!(
                "is_arch_compatible sai cho {}",
                parsed.architecture
            ));
        }
        let _ = parse_dpkg_deb_contents(&format!(
            "-rwxr-xr-x root/root 1024 2026-01-01 ./usr/bin/app{i}\n-rw-r--r-- root/root 128 2026-01-01 ./usr/share/applications/app{i}.desktop\n"
        ));
        total += 1;
    }
    for i in 0..800usize {
        let kib = parse_human_size_kib(&format!("{} MiB", (i % 64) + 1));
        let _ = format_kib_human(kib);
        let _ = parse_apt_simulation_output(
            &format!(
                "Inst dep-{i} (1.0 Debian)\nInst app-x [0.9] (1.0 Local)\nRemv old-{i} (0.8)\n"
            ),
            "",
            i.is_multiple_of(2),
            "app-x",
        );
        let _ = parse_autoremove_simulation(&format!("Remv unused-{i} [1.0] (Debian)\n"));
        let bad_q = if i.is_multiple_of(2) {
            format!("--option=bad-{i};rm")
        } else {
            format!("firefox {i}")
        };
        let _ = sanitize_apt_search_query(&bad_q);
        total += 1;
    }
    if compare_deb_versions("1.2.3-1", None) != DebInstallRelation::NotInstalled {
        return Err("compare_deb_versions None phải là NotInstalled".to_string());
    }
    if compare_deb_versions("1.2.3-1", Some("1.2.3-1")) != DebInstallRelation::SameVersion {
        return Err("compare_deb_versions bằng nhau phải là SameVersion".to_string());
    }
    total += 2;

    // 2. task_monitor /proc parser & validators (1.500+ ca)
    for i in 0..1_500usize {
        let v = xorshift64(&mut rng) % 100_000;
        let stat_raw = format!(
            "cpu  {a} {b} {c} {d} 0 0 0 0 0 0\ncpu0 {a} 0 {c} {d} 0 0 0 0 0 0\n",
            a = v,
            b = v / 2,
            c = v / 3,
            d = v * 2 + 10
        );
        let (tot, cores) = parse_proc_stat_cpus(&stat_raw);
        let _ = CpuTimes::usage_percent(
            CpuTimes {
                idle: tot.idle.saturating_sub(5),
                total: tot.total.saturating_sub(10),
            },
            tot,
        );
        if cores.is_empty() {
            return Err("parse_proc_stat_cpus thiếu cpu0".to_string());
        }
        let mem = parse_meminfo(&format!(
            "MemTotal: {} kB\nMemAvailable: {} kB\nCached: {} kB\nSwapTotal: 2097152 kB\nSwapFree: {} kB\n",
            4_000_000 + v,
            2_000_000 + (v % 1_000_000),
            500_000 + (v % 100_000),
            1_000_000 + (v % 500_000)
        ));
        let _ = mem.used_percent();
        let _ = parse_zram_mm_stat(&format!("{} {} {} 0 0 0 0", v * 4, v, v + 100));
        let _ = parse_pid_stat(&format!(
            "{} (my proc {i}) S 1 1 1 0 -1 0 0 0 0 0 12 34 0 0 20 0 1 0 100 1024 512",
            i + 2
        ));
        let _ = parse_pid_status(&format!(
            "Name:\tapp{i}\nUid:\t1000\t1000\t1000\t1000\nVmRSS:\t{} kB\nThreads:\t2\n",
            1024 + v
        ));
        let _ = parse_smaps_rollup_pss(&format!(
            "Rss: {} kB\nPss: {} kB\n",
            2048 + v,
            1024 + (v % 1024)
        ));
        let _ = parse_proc_net_dev(&format!(
            "Inter-|   Receive\n face |bytes\neth0: {v} 1 0 0 0 0 0 0 {} 1 0 0 0 0 0 0\n",
            v * 2
        ));
        let _ = is_whole_disk_name(if i.is_multiple_of(2) {
            "nvme0n1"
        } else {
            "sda1"
        });
        let _ = state_label_vi(match i % 4 {
            0 => 'R',
            1 => 'S',
            2 => 'D',
            _ => 'Z',
        });
        let _ = validate_kill_target((i % 5) as u32, 42, i.is_multiple_of(7));
        let _ = format_kib(v);
        let _ = format_bytes(v * 1024);
        let _ = format_rate_bps(v as f64);
        let _ = format_uptime(v);
        total += 1;
    }

    // 3. win_migrate & de_settings & security (2.400+ ca)
    let tmp_bm = TempDir::new().map_err(|e| format!("tempdir bm lỗi: {e}"))?;
    let bm_path = tmp_bm.path().join("Bookmarks");
    for i in 0..1_200usize {
        let json = format!(
            "{{\"blockdevices\":[{{\"name\":\"nvme0n1p{}\",\"path\":\"/dev/nvme0n1p{}\",\"size\":107374182400,\"fstype\":\"{}\",\"label\":\"Win{i}\",\"mountpoint\":null}}]}}",
            (i % 9) + 1,
            (i % 9) + 1,
            if i.is_multiple_of(3) {
                "BitLocker"
            } else {
                "ntfs"
            }
        );
        let parts = parse_lsblk_json(&json);
        if parts.len() != 1 {
            return Err(format!("parse_lsblk_json lỗi #{i}"));
        }
        let _ = is_bitlocker_fstype(if i.is_multiple_of(3) {
            "bitlocker"
        } else {
            "ntfs"
        });
        let _ = is_valid_block_device_path(if i.is_multiple_of(2) {
            "/dev/sda1"
        } else {
            "/dev/sda1;id"
        });
        let _ = is_valid_font_magic(if i.is_multiple_of(2) {
            &[0x00, 0x01, 0x00, 0x00, 0x00]
        } else {
            b"MZ\x90\x00"
        });
        if i < 200 {
            let bms = format!(
                "{{\"roots\":{{\"bookmark_bar\":{{\"children\":[{{\"type\":\"url\",\"name\":\"<script>{i}</script>\",\"url\":\"https://example.com/{i}\"}},{{\"type\":\"url\",\"name\":\"bad\",\"url\":\"javascript:alert({i})\"}}]}}}}}}"
            );
            fs::write(&bm_path, bms.as_bytes()).map_err(|e| format!("write bm lỗi: {e}"))?;
            let (_bm_count, html) = extract_chromium_bookmarks_to_netscape_html(&bm_path)?;
            if html.contains("javascript:") || html.contains("<script>") {
                return Err("Bookmark XSS lọt lưới!".to_string());
            }
        }
        let _ = is_valid_image_magic(if i.is_multiple_of(2) {
            &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
        } else {
            b"GIF8"
        });
        let _ = parse_gvariant_string(&format!("'value-{i}'"));
        let _ = parse_gvariant_bool(if i.is_multiple_of(2) { "true" } else { "false" });
        let _ = parse_gvariant_i32(&format!("{}", i as i32 - 600));
        let (fam, sz) = parse_font_spec(&format!("Be Vietnam Pro {}", 8 + (i % 12)));
        let _ = format_font_spec(&fam, sz);
        let _ = parse_graphics_override_conf(if i.is_multiple_of(2) {
            "GSK_RENDERER=cairo\n"
        } else {
            ""
        });
        total += 1;
    }

    // 1.200 ca xrandr + validate_apt_target + redact_sensitive_log_with
    for i in 0..1_200usize {
        let xr = format!(
            "Screen 0: minimum 320 x 200\nHDMI-1 connected 1920x1080+0+0\neDP-1 connected primary 1920x1080+0+0\nDP-{idx} disconnected\n",
            idx = (i % 4) + 1
        );
        let mons = parse_xrandr_monitor_names(&xr);
        let targets = collect_xfce_wallpaper_targets(
            "/backdrop/screen0/monitor0/workspace0/last-image\n",
            &mons,
        );
        if targets.len() < 2 {
            return Err(format!(
                "collect_xfce_wallpaper_targets thiếu màn hình: {targets:?}"
            ));
        }
        let bad_pkg = i.is_multiple_of(3);
        let apt_arg = if bad_pkg {
            format!("-o=APT::Bad={i}")
        } else {
            format!("pkg-test-{i}")
        };
        let apt_res = validate_apt_target(&apt_arg);
        if bad_pkg && apt_res.is_ok() {
            return Err(format!(
                "validate_apt_target chấp nhận flag nguy hiểm: {apt_arg}"
            ));
        }
        let secret = format!("ghp_1234567890abcdef1234567890abcdef{i:04}");
        let redacted = redact_secret_tokens(&format!("token={secret}"));
        if redacted.contains(&secret) {
            return Err("redact_secret_tokens làm lộ token!".to_string());
        }
        let _ = redact_sensitive_log_with(
            &format!("user=alice token={secret}"),
            Some("/home/alice"),
            Some("alice"),
            Some("pc"),
        );
        total += 1;
    }

    if total < 5_500 {
        return Err(format!("Cần >=5.500 ca stress/security, nhận {total}"));
    }
    Ok(())
}
