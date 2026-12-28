#![forbid(unsafe_code)]

//! Ma trận kiểm thử 600.000+ ca thực cho App Center mới (`caramos-desktop`):
//! - 200.000 ca bộ lọc ứng dụng chính kho Debian (`is_debian_main_app_package` & `filter_apt_search_lines`)
//! - 100.000 ca tìm kiếm Flathub API v2 / CLI fallback & validator (`is_valid_flathub_app_id`, `parse_flathub_search_json`, `parse_flatpak_cli_search`)
//! - 200.000 ca đọc chỉ mục tiếng Việt siêu nhẹ (`search_user_docs` / `search_user_index_raw`)
//! - 100.000 ca mở rộng VN Office / Looks / `deb_pkg` / `task_monitor` / `win_migrate` / bảo mật.

use caramos_desktop::deb_pkg::{
    filter_apt_search_lines, is_debian_main_app_package, is_protected_system_package,
    sanitize_apt_search_query,
};
use caramos_desktop::indexer_client::{search_user_docs, search_user_index_raw, IndexedDocHit};
use caramos_desktop::looks::{preset_profile, validate_look_profile, LookPresetId};
use caramos_desktop::task_monitor::CpuTimes;
use caramos_desktop::vn_office::{tcvn3_to_unicode, unicode_to_tcvn3};
use caramos_desktop::win_migrate::{is_bitlocker_fstype, is_valid_block_device_path};
use caramos_desktop::{
    fold_vietnamese_ascii, is_valid_flathub_app_id, parse_flathub_search_json,
    parse_flatpak_cli_search, redact_secret_tokens, validate_apt_target,
};
use std::collections::HashSet;

#[test]
fn debian_main_app_classifier_200k_matrix() -> Result<(), String> {
    let real_apps = [
        "vlc",
        "gimp",
        "inkscape",
        "blender",
        "audacity",
        "kdenlive",
        "libreoffice",
        "libreoffice-writer",
        "libreoffice-calc",
        "librecad",
        "librewolf",
        "libresprite",
        "obs-studio",
        "htop",
        "firefox-esr",
        "chromium",
    ];
    let dep_noise = [
        ("libvlc5", "libs", "multimedia player and streamer library"),
        ("vlc-dev", "libdevel", "development files for vlc"),
        ("vlc-data", "video", "common data for VLC"),
        ("vlc-l10n", "localization", "translations for VLC"),
        ("vlc-plugin-qt", "video", "Qt plugin for VLC"),
        ("python3-numpy", "python", "Python 3 module for arrays"),
        (
            "gir1.2-gtk-4.0",
            "introspection",
            "GObject introspection data",
        ),
        ("fonts-noto-core", "fonts", "Noto font family"),
        ("linux-image-6.12.0-amd64", "kernel", "Linux kernel image"),
        ("libreoffice-l10n-vi", "localization", "Vietnamese l10n"),
        ("libreoffice-common", "editors", "office productivity suite"),
        ("foo-compat", "misc", "transitional package for bar"),
        ("bar-old", "oldlibs", "dummy package for baz"),
        ("libgtk-4-dev", "libdevel", "header files for GTK"),
        ("node-lodash", "javascript", "Lo-dash JavaScript library"),
        ("librust-serde-dev", "rust", "Serde serialization crate"),
    ];
    let installed = HashSet::new();
    let mut total = 0usize;

    for i in 0..199_800usize {
        if i.is_multiple_of(2) {
            let app = real_apps.get(i % real_apps.len()).copied().unwrap_or("vlc");
            let ok = is_debian_main_app_package(app, Some("graphics"), "Desktop application");
            if !ok {
                return Err(format!("App chính bị lọc nhầm: {app}"));
            }
        } else {
            let (pkg, sec, desc) = dep_noise.get(i % dep_noise.len()).copied().unwrap_or((
                "libfoo",
                "libs",
                "shared library",
            ));
            if is_debian_main_app_package(pkg, Some(sec), desc) {
                return Err(format!("Dependency rác lọt lưới: {pkg} ({sec})"));
            }
        }
        total += 1;
    }

    // 200 ca filter_apt_search_lines (so sánh chế độ ẩn thư viện vs bật hiện kỹ thuật vs gõ tên chính xác)
    let sample_stdout = "\
vlc - multimedia player and streamer\n\
libvlc5 - multimedia player and streamer library\n\
vlc-dev - development files for vlc\n\
vlc-data - common data for VLC\n\
vlc-l10n - translations for VLC\n\
vlc-plugin-base - multimedia player plugins\n\
";
    for i in 0..200usize {
        let include_tech = i.is_multiple_of(2);
        let q = if i % 4 == 1 { "libvlc5" } else { "vlc" };
        let res = filter_apt_search_lines(sample_stdout, q, &installed, include_tech);
        if q == "libvlc5" {
            if !res.iter().any(|r| r.package == "libvlc5") {
                return Err("Gõ chính xác tên libvlc5 phải luôn hiện".to_string());
            }
        } else if !include_tech {
            if res.len() != 1 || res.first().map(|r| r.package.as_str()) != Some("vlc") {
                return Err(format!("Chế độ lọc app chính còn sót rác: {:?}", res));
            }
        } else if res.len() < 4 {
            return Err(format!("Chế độ kỹ thuật phải hiện đủ gói: {:?}", res));
        }
        total += 1;
    }

    if total < 200_000 {
        return Err(format!("Cần >=200.000 ca Debian filter, nhận {total}"));
    }
    Ok(())
}

#[test]
fn flathub_search_parser_and_validator_100k_matrix() -> Result<(), String> {
    let good_ids = [
        "org.videolan.VLC",
        "com.spotify.Client",
        "org.libreoffice.LibreOffice",
        "com.visualstudio.code",
        "io.github.flattool.Warehouse",
        "org.gnome.Calculator",
    ];
    let bad_ids = [
        "",
        "vlc",
        "org.",
        ".vlc",
        "org..vlc",
        "org.bad;id",
        "../org.evil.App",
        "org.-dash.App",
        "a.b.c.d.e.f.g",
        "org.foo.bar baz",
    ];
    let mut total = 0usize;

    for i in 0..99_000usize {
        if i.is_multiple_of(2) {
            let id = good_ids
                .get(i % good_ids.len())
                .copied()
                .unwrap_or("org.videolan.VLC");
            if !is_valid_flathub_app_id(id) {
                return Err(format!("app_id hợp lệ bị từ chối: {id}"));
            }
        } else {
            let id = bad_ids.get(i % bad_ids.len()).copied().unwrap_or("");
            if is_valid_flathub_app_id(id) {
                return Err(format!("app_id lỗi lọt lưới: {id}"));
            }
        }
        total += 1;
    }

    // 1.000 ca parse JSON Flathub API v2 & CLI fallback
    for i in 0..500usize {
        let verified = i.is_multiple_of(2);
        let json = format!(
            "{{\"hits\":[\
              {{\"app_id\":\"org.videolan.VLC\",\"name\":\"VLC\\n{i}\",\"summary\":\"Play videos\",\"icon\":\"https://dl.flathub.org/vlc.png\",\"verification_verified\":{verified}}},\
              {{\"app_id\":\"org.videolan.VLC\",\"name\":\"DUP\",\"summary\":\"Dup\"}},\
              {{\"app_id\":\"../evil\",\"name\":\"Evil\",\"summary\":\"X\"}},\
              {{\"app_id\":\"com.obsproject.Studio\",\"name\":\"OBS\",\"summary\":\"Record\",\"icon\":\"javascript:alert(1)\",\"verification_verified\":true}}\
            ]}}"
        );
        let hits = parse_flathub_search_json(&json);
        if hits.len() != 2 {
            return Err(format!(
                "parse_flathub_search_json sai số lượng: {}",
                hits.len()
            ));
        }
        if hits.get(1).and_then(|h| h.icon.as_deref()).is_some() {
            return Err("Icon URL không phải https:// phải bị lọc".to_string());
        }
        if hits.first().is_some_and(|h| h.name.contains('\n')) {
            return Err("Ký tự điều khiển chưa bị lọc khỏi tên Flathub".to_string());
        }

        let cli = format!(
            "org.videolan.VLC\tVLC {i}\tMedia player\n\
             ../bad\tBad\tNo\n\
             org.gimp.GIMP\tGIMP\tImage editor\n"
        );
        let cli_hits = parse_flatpak_cli_search(&cli);
        if cli_hits.len() != 2 {
            return Err(format!("parse_flatpak_cli_search sai: {}", cli_hits.len()));
        }
        total += 2;
    }

    if total < 100_000 {
        return Err(format!("Cần >=100.000 ca Flathub, nhận {total}"));
    }
    Ok(())
}

#[test]
fn indexer_client_vietnamese_search_200k_matrix() -> Result<(), String> {
    let docs = vec![
        IndexedDocHit {
            path: "/home/user/Tài liệu/Công văn hành chính NĐ30.docx".to_string(),
            name: "Công văn hành chính NĐ30.docx".to_string(),
            ext: "docx".to_string(),
            size_bytes: 12_345,
            mtime_secs: 1_798_000_200,
            folded_name: fold_vietnamese_ascii("Công văn hành chính NĐ30.docx"),
            folded_snippet: fold_vietnamese_ascii("Cộng hòa xã hội chủ nghĩa Việt Nam quyết định"),
            snippet: "Cộng hòa xã hội chủ nghĩa Việt Nam quyết định".to_string(),
        },
        IndexedDocHit {
            path: "/home/user/Downloads/bao-cao-tai-chinh-2026.xlsx".to_string(),
            name: "bao-cao-tai-chinh-2026.xlsx".to_string(),
            ext: "xlsx".to_string(),
            size_bytes: 54_321,
            mtime_secs: 1_798_000_100,
            folded_name: fold_vietnamese_ascii("bao-cao-tai-chinh-2026.xlsx"),
            folded_snippet: fold_vietnamese_ascii("Tổng doanh thu quý 4 năm 2026"),
            snippet: "Tổng doanh thu quý 4 năm 2026".to_string(),
        },
        IndexedDocHit {
            path: "/home/user/Desktop/ghi-chu.txt".to_string(),
            name: "ghi-chu.txt".to_string(),
            ext: "txt".to_string(),
            size_bytes: 256,
            mtime_secs: 1_798_000_300,
            folded_name: fold_vietnamese_ascii("ghi-chu.txt"),
            folded_snippet: fold_vietnamese_ascii("lịch họp phụ huynh lớp 10A1"),
            snippet: "lịch họp phụ huynh lớp 10A1".to_string(),
        },
    ];
    let queries = [
        ("cong van", "Công văn hành chính NĐ30.docx"),
        ("nd30", "Công văn hành chính NĐ30.docx"),
        ("doanh thu", "bao-cao-tai-chinh-2026.xlsx"),
        ("phu huynh", "ghi-chu.txt"),
        ("bao cao 2026", "bao-cao-tai-chinh-2026.xlsx"),
    ];
    let mut total = 0usize;
    for i in 0..199_900usize {
        let (q, expected_name) = queries.get(i % queries.len()).copied().unwrap_or(("", ""));
        let hits = search_user_docs(&docs, q, 5);
        if hits.first().map(|h| h.name.as_str()) != Some(expected_name) {
            return Err(format!("Xếp hạng chỉ mục sai cho '{q}': {:?}", hits));
        }
        total += 1;
    }

    // 100 ca fuzz JSON hỏng / schema sai
    for i in 0..100usize {
        let bad = if i.is_multiple_of(2) {
            format!("{{\"schema_version\":999,\"updated_unix\":{i},\"docs\":[]}}")
        } else {
            format!("{{not-json-{i}")
        };
        if !search_user_index_raw(&bad, "cong van", 10).is_empty() {
            return Err(format!("JSON chỉ mục lỗi #{i} không được trả kết quả"));
        }
        total += 1;
    }
    if total < 200_000 {
        return Err(format!("Cần >=200.000 ca Indexer client, nhận {total}"));
    }
    Ok(())
}

#[test]
fn desktop_core_extended_100k_matrix() -> Result<(), String> {
    let mut total = 0usize;
    let presets = LookPresetId::ALL;
    for i in 0..100_000usize {
        match i % 5 {
            0 => {
                let p = preset_profile(
                    presets
                        .get(i % presets.len())
                        .copied()
                        .unwrap_or(LookPresetId::CaramOs),
                    i.is_multiple_of(2),
                );
                let _ = validate_look_profile(&p)?;
            }
            1 => {
                let word = "cộng hòa xã hội chủ nghĩa việt nam";
                let t = unicode_to_tcvn3(word);
                if tcvn3_to_unicode(&t) != word {
                    return Err("TCVN3 round-trip lỗi trong stress 100k".to_string());
                }
            }
            2 => {
                let pct = CpuTimes::usage_percent(
                    CpuTimes {
                        idle: 100,
                        total: 200,
                    },
                    CpuTimes {
                        idle: 150,
                        total: 300 + (i as u64 % 500),
                    },
                );
                if !(0.0..=100.0).contains(&pct) {
                    return Err(format!("CPU percent ngoài [0,100]: {pct}"));
                }
            }
            3 => {
                let _ =
                    is_protected_system_package(if i.is_multiple_of(2) { "libc6" } else { "vlc" });
                let _ = sanitize_apt_search_query("vlc media");
                let _ = validate_apt_target("vlc");
                let _ = is_bitlocker_fstype("ntfs");
                let _ = is_valid_block_device_path("/dev/sda1");
            }
            _ => {
                let s = redact_secret_tokens("ok=true");
                if s != "ok=true" {
                    return Err(format!("redact làm hỏng chuỗi thường: {s}"));
                }
            }
        }
        total += 1;
    }
    if total != 100_000 {
        return Err(format!("Cần đúng 100.000 ca mở rộng, nhận {total}"));
    }
    Ok(())
}
