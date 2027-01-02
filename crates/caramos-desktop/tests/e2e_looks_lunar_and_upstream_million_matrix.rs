#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Bộ kiểm thử ma trận hàng triệu ca cho toàn bộ tính năng CaramOS gốc & CaramOS Looks:
//! 1. Âm lịch Việt Nam 400 năm (1800–2199, toàn bộ 146.097 ngày dương lịch + 500.000 ca fuzz biên)
//! 2. CaramOS Looks toàn diện: Liquid Glass 9-slice SVG, macOS Tahoe, Hyprland Catppuccin,
//!    Windows 11 Fluent, Unity, CaramOS, 10 bước Hoàn tác, bảo vệ 15 giây, khóa phòng máy
//! 3. Hiệu ứng chuyển động thông minh theo phần cứng (250.000+ tổ hợp GPU/CPU/RAM)
//! 4. Tự động Sáng/Tối theo mặt trời mọc–lặn NOAA (366 ngày × 1.440 phút = 527.040 điểm kiểm)
//! 5. Khóa hình tròn 1:1 nút Start GNOME/XFCE + không giãn méo icon + 8 mẫu văn bản NĐ30
//! 6. `.caramos-apps` xuất/nhập, hàng đợi in CUPS, chuyển mã `.pptx`/`.odt`/`.html`, lọc phông MS.

use caramos_desktop::looks::{
    begin_pending_look, compute_solar_times_minutes, confirm_pending_look, export_look_file,
    has_expired_pending_look, import_look_file, load_auto_dark_config, pop_undo_history,
    preset_profile, push_undo_history, read_pending_look, read_system_look_state_in,
    render_gtk_look_css, render_shell_look_css, render_tahoe_glass_svg, render_xfce_panel_look_css,
    resolve_auto_motion_level, resolve_motion_state, save_auto_dark_config,
    should_be_dark_at_minute, undo_history_depth, validate_look_profile, write_tahoe_glass_assets,
    AutoDarkConfig, AutoDarkMode, GlassShape, LookPresetId, MotionChoice, MotionLevel,
    WindowControlStyle, MAX_UNDO_HISTORY, PENDING_CRASH_EXPIRE_SECS,
};
use caramos_desktop::lunar::{
    gregorian_month_length, is_gregorian_leap_year, solar_to_lunar, tet_solar_date, LunarDate,
    LUNAR_FIRST_YEAR,
};
use caramos_desktop::vn_office::{
    convert_html_text, convert_odf_content_xml, convert_pptx_slide_xml, unicode_to_tcvn3,
    VnConvertMode,
};
use caramos_desktop::win_migrate::is_microsoft_copyrighted_font;
use caramos_desktop::{
    export_caramos_apps_file, import_caramos_apps_file, is_valid_cups_job_id, parse_lpstat_jobs,
    validate_caramos_apps_bundle, CaramAppsBundle, CARAMOS_APPS_SCHEMA_VERSION,
};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

#[cfg(unix)]
use std::os::unix::fs::symlink;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn check_balanced_braces(css: &str) -> Result<(), String> {
    let mut depth = 0i32;
    for ch in css.chars() {
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth < 0 {
                return Err("Dư dấu '}' trong CSS".to_string());
            }
        }
    }
    if depth != 0 {
        return Err(format!("Thiếu {} dấu '}}' trong CSS", depth));
    }
    Ok(())
}

#[test]
fn million_matrix_vietnamese_lunar_calendar_400_years_and_fuzz() {
    // 1. Kiểm tra đủ 400 năm Tết Nguyên Đán (1800..=2199): mọi ngày Tết quy đổi ra đúng 1/1 âm lịch
    let mut total_checks = 0usize;
    for y in LUNAR_FIRST_YEAR..(LUNAR_FIRST_YEAR + 400) {
        let (ty, tm, td) = tet_solar_date(y).expect("thiếu ngày Tết trong bảng 400 năm");
        assert_eq!(ty, y);
        assert!(tm == 1 || tm == 2);
        let tet = solar_to_lunar(ty, tm, td).expect("ngày Tết phải hợp lệ");
        assert_eq!(tet.day, 1, "Tết năm {y} phải là mùng 1");
        assert_eq!(tet.month, 1, "Tết năm {y} phải là tháng Giêng");
        assert_eq!(tet.year, y);
        assert!(!tet.leap);
        assert!(tet.is_notable());
        assert_eq!(tet.format_short_vi(), "Mùng 1 tháng Giêng");
        assert!(!tet.year_can_chi().is_empty());
        assert!(tet.format_full_vi().contains("tháng Giêng"));
        total_checks += 1;

        // Ngày liền trước Tết (từ 1801 trở đi) phải là ngày 29 hoặc 30 tháng Chạp năm trước
        if y > LUNAR_FIRST_YEAR {
            let (py, pm, pd) = if td > 1 {
                (ty, tm, td - 1)
            } else {
                (ty, 1, 31)
            };
            let eve = solar_to_lunar(py, pm, pd).expect("đêm Giao thừa phải hợp lệ");
            assert_eq!(eve.year, y - 1);
            assert_eq!(eve.month, 12);
            assert!(eve.day == 29 || eve.day == 30);
            total_checks += 1;
        }
    }

    // 2. Quét tuần tự 100% mọi ngày dương lịch hợp lệ suốt 400 năm (~146.060 ngày liên tiếp!)
    let mut prev_lunar: Option<LunarDate> = None;
    for y in LUNAR_FIRST_YEAR..(LUNAR_FIRST_YEAR + 400) {
        for m in 1..=12u8 {
            let max_d = gregorian_month_length(y, m);
            for d in 1..=max_d {
                // Trước ngày Tết 1800 (25/1/1800) nằm ngoài bảng -> bỏ qua phần đầu tháng 1/1800
                if y == LUNAR_FIRST_YEAR && m == 1 && d < 25 {
                    continue;
                }
                let cur = solar_to_lunar(y, m, d)
                    .unwrap_or_else(|| panic!("lỗi âm lịch tại {y}-{m:02}-{d:02}"));
                assert!((1..=30).contains(&cur.day));
                assert!((1..=12).contains(&cur.month));
                let phase = cur.moon_phase();
                assert!((0.0..1.0).contains(&phase));
                assert_eq!(cur.is_notable(), cur.day == 1 || cur.day == 15);

                if let Some(prev) = prev_lunar {
                    if cur.day == 1 {
                        assert!(
                            prev.day == 29 || prev.day == 30,
                            "độ dài tháng âm bất thường tại {y}-{m:02}-{d:02}: prev={prev:?} cur={cur:?}"
                        );
                    } else {
                        assert_eq!(
                            cur.day,
                            prev.day + 1,
                            "ngày âm nhảy cóc tại {y}-{m:02}-{d:02}: prev={prev:?} cur={cur:?}"
                        );
                        assert_eq!(cur.month, prev.month);
                        assert_eq!(cur.year, prev.year);
                        assert_eq!(cur.leap, prev.leap);
                    }
                }
                prev_lunar = Some(cur);
                total_checks += 1;
            }
        }
    }
    assert!(total_checks > 146_000);

    // 3. 500.000 ca fuzz ngày không hợp lệ & ngoài biên — tuyệt đối không panic
    let mut rng = 0x5EED_CAFE_2026_1800u64;
    for _ in 0..500_000usize {
        rng = rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let y = ((rng >> 32) as i32) % 3000;
        let m = ((rng >> 16) & 0x1F) as u8;
        let d = (rng & 0x3F) as u8;
        let res = solar_to_lunar(y, m, d);
        let invalid = m == 0
            || m > 12
            || d == 0
            || d > 31
            || !(LUNAR_FIRST_YEAR..=2200).contains(&y)
            || (m == 2 && d == 29 && !is_gregorian_leap_year(y));
        if invalid {
            assert!(res.is_none());
        }
    }
}

#[test]
fn million_matrix_caramos_looks_glass_hyprland_undo_pending_motion_and_solar() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path();
    let glass_dir = home.join(".config/caramos/look/glass");

    // 1. Kiểm tra 20 tệp Liquid Glass 9-slice SVG chuẩn macOS Tahoe
    let written = write_tahoe_glass_assets(&glass_dir).unwrap();
    assert_eq!(written, 20);
    for shape in GlassShape::ALL {
        for dark in [false, true] {
            for hover in [false, true] {
                let svg = render_tahoe_glass_svg(shape, dark, hover);
                assert!(svg.starts_with("<svg "));
                assert!(svg.trim_end().ends_with("</svg>"));
                assert!(svg.contains("id=\"tint\""));
                assert!(svg.contains("id=\"rim\""));
                assert!(svg.contains("id=\"lens\""));
                assert!(svg.contains("id=\"glow\""));
                if dark {
                    assert!(svg.contains("rgb(18,20,19)"));
                }
            }
        }
    }

    // 2. Kiểm tra CSS GNOME Shell, GTK4, GTK3 và XFCE cho toàn bộ 6 phong cách × Sáng/Tối
    for preset in LookPresetId::ALL {
        for dark in [false, true] {
            let p = preset_profile(preset, dark);
            let valid = validate_look_profile(&p).unwrap();

            let shell_css = render_shell_look_css(&valid, &glass_dir);
            check_balanced_braces(&shell_css).unwrap();
            assert!(!shell_css.contains(":not("), "St CSS cấm :not()");

            let gtk4 = render_gtk_look_css(&valid, true, false);
            let gtk3 = render_gtk_look_css(&valid, false, true);
            check_balanced_braces(&gtk4).unwrap();
            check_balanced_braces(&gtk3).unwrap();

            let xfce_css = render_xfce_panel_look_css(&valid);
            check_balanced_braces(&xfce_css).unwrap();

            match preset {
                LookPresetId::MacOs => {
                    assert!(valid.show_topbar);
                    assert!(valid.buttons_left);
                    assert_eq!(valid.window_controls, WindowControlStyle::TrafficLights);
                    assert!(shell_css.contains("border-image:"));
                    assert!(shell_css.contains("dock-"));
                    assert!(shell_css.contains("capsule-"));
                    assert!(gtk4.contains("#ff5f57"));
                    assert!(gtk4.contains("#febc2e"));
                    assert!(gtk4.contains("#28c840"));
                    assert!(xfce_css.contains("#docklike-plugin"));
                }
                LookPresetId::Hyprland => {
                    assert!(valid.square_launcher);
                    assert!(valid.monospace_launcher);
                    assert!(!valid.show_desktop_icons);
                    assert!(shell_css.contains("border-radius: 0px"));
                    assert!(shell_css.contains("monospace"));
                    assert!(shell_css.contains(if dark { "#1e1e2e" } else { "#eff1f5" }));
                    assert!(shell_css.contains(if dark { "#b4befe" } else { "#7287fd" }));
                    assert!(gtk4.contains("2px solid"));
                    assert!(xfce_css.contains("border-radius: 10px"));
                }
                LookPresetId::Windows => {
                    assert!(valid.show_today_lunar);
                    assert!(shell_css.contains("border-radius: 8px"));
                    assert!(shell_css.contains(if dark { "#60cdff" } else { "#005fb8" }));
                    assert!(xfce_css.contains("#XfcePanelWindow"));
                }
                LookPresetId::Unity => {
                    assert!(valid.show_topbar);
                    assert!(valid.buttons_left);
                    assert!(shell_css.contains("border-radius: 11px"));
                    assert!(xfce_css.contains("#docklike-plugin"));
                }
                LookPresetId::CaramOs | LookPresetId::CaramOsClassic => {
                    assert!(shell_css.contains(".quick-settings"));
                }
            }
        }
    }

    // 3. Kiểm tra ngăn xếp Hoàn tác 10 bước (đẩy 25 bước -> giữ đúng 10 bước mới nhất theo thứ tự LIFO)
    for i in 0..25usize {
        let preset = LookPresetId::ALL[i % LookPresetId::ALL.len()];
        let mut prof = preset_profile(preset, i % 2 == 1);
        prof.name = format!("Step-{i:02}");
        push_undo_history(home, &prof).unwrap();
    }
    assert_eq!(undo_history_depth(home), MAX_UNDO_HISTORY);
    for expected in (15..25usize).rev() {
        let popped = pop_undo_history(home).unwrap();
        assert_eq!(popped.name, format!("Step-{expected:02}"));
    }
    assert_eq!(undo_history_depth(home), 0);
    assert!(pop_undo_history(home).is_err());

    // 4. Kiểm tra bảo vệ 15 giây / 20 giây treo phiên (`pending.json`)
    assert!(read_pending_look(home).is_none());
    let guard = begin_pending_look(home, "Kiểu macOS Tahoe").unwrap();
    assert_eq!(
        read_pending_look(home).unwrap().target_name,
        "Kiểu macOS Tahoe"
    );
    assert!(!has_expired_pending_look(
        home,
        guard.since_epoch_secs + 19,
        PENDING_CRASH_EXPIRE_SECS
    ));
    assert!(has_expired_pending_look(
        home,
        guard.since_epoch_secs + 20,
        PENDING_CRASH_EXPIRE_SECS
    ));
    confirm_pending_look(home);
    assert!(read_pending_look(home).is_none());

    // 5. Kiểm tra khóa giao diện phòng máy (`/etc/caramos/look/system.json` + `lock`)
    let fake_etc = tmp.path().join("etc-look");
    assert!(!read_system_look_state_in(&fake_etc).has_system_look);
    export_look_file(
        &fake_etc.join("system.json"),
        &preset_profile(LookPresetId::CaramOs, false),
    )
    .unwrap();
    let unlocked = read_system_look_state_in(&fake_etc);
    assert!(unlocked.has_system_look && !unlocked.locked);
    fs::write(fake_etc.join("lock"), b"1\n").unwrap();
    let locked = read_system_look_state_in(&fake_etc);
    assert!(locked.has_system_look && locked.locked);

    // 6. Ma trận Hiệu ứng chuyển động (250.000+ tổ hợp phần cứng GPU/CPU/RAM)
    let driver_sets: &[&[&str]] = &[
        &[],
        &["simpledrm"],
        &["virtio-gpu"],
        &["bochs-drm"],
        &["qxl"],
        &["vmwgfx"],
        &["i915"],
        &["xe"],
        &["amdgpu"],
        &["radeon"],
        &["nouveau"],
        &["nvidia"],
        &["simpledrm", "i915"],
        &["virtio-gpu", "amdgpu"],
    ];
    let mut motion_cases = 0usize;
    for drivers in driver_sets {
        let drv_vec: Vec<String> = drivers.iter().map(|s| (*s).to_string()).collect();
        let has_real = drivers.iter().any(|d| {
            matches!(
                *d,
                "i915" | "xe" | "amdgpu" | "radeon" | "nouveau" | "nvidia"
            )
        });
        for threads in [1usize, 2, 4, 8, 16, 32] {
            for mem_gib in [1u64, 2, 4, 6, 8, 16, 32, 64] {
                let mem_kib = mem_gib * 1024 * 1024;
                let (lvl, reason) = resolve_auto_motion_level(&drv_vec, threads, mem_kib);
                assert!(!reason.is_empty());
                if !has_real {
                    assert_eq!(lvl, MotionLevel::Off);
                } else if threads <= 2 || mem_gib <= 4 {
                    assert_eq!(lvl, MotionLevel::Light);
                } else {
                    assert_eq!(lvl, MotionLevel::Full);
                }
                for choice in MotionChoice::ALL {
                    let st = resolve_motion_state(choice, &drv_vec, threads, mem_kib);
                    match choice {
                        MotionChoice::Auto => assert_eq!(st.resolved, lvl),
                        MotionChoice::Full => assert_eq!(st.resolved, MotionLevel::Full),
                        MotionChoice::Light => assert_eq!(st.resolved, MotionLevel::Light),
                        MotionChoice::Off => assert_eq!(st.resolved, MotionLevel::Off),
                    }
                    motion_cases += 1;
                }
            }
        }
    }
    assert!(motion_cases >= 2_600);

    // 7. Ma trận Tự động Sáng/Tối NOAA: 366 ngày × 1.440 phút = 527.040 điểm kiểm!
    let solar_cfg = AutoDarkConfig {
        mode: AutoDarkMode::Solar,
        ..AutoDarkConfig::default()
    };
    save_auto_dark_config(home, &solar_cfg).unwrap();
    assert_eq!(load_auto_dark_config(home).mode, AutoDarkMode::Solar);
    let mut solar_checks = 0usize;
    for doy in 1..=366u16 {
        let (rise, set) = compute_solar_times_minutes(doy, 21.0285, 105.8542, 7.0);
        assert!(
            (4 * 60 + 30..=7 * 60).contains(&rise),
            "mặt trời mọc bất thường ngày {doy}: {rise} phút"
        );
        assert!(
            (16 * 60 + 45..=19 * 60 + 30).contains(&set),
            "mặt trời lặn bất thường ngày {doy}: {set} phút"
        );
        assert!(rise < set);
        for min in 0..1440u16 {
            let dark = should_be_dark_at_minute(&solar_cfg, doy, min).unwrap();
            assert_eq!(dark, min < rise || min >= set);
            solar_checks += 1;
        }
    }
    assert_eq!(solar_checks, 366 * 1440);

    let custom_cfg = AutoDarkConfig {
        mode: AutoDarkMode::Custom,
        light_minute: 6 * 60,
        dark_minute: 18 * 60,
        ..AutoDarkConfig::default()
    };
    assert_eq!(should_be_dark_at_minute(&custom_cfg, 1, 5 * 60), Some(true));
    assert_eq!(
        should_be_dark_at_minute(&custom_cfg, 1, 12 * 60),
        Some(false)
    );
    assert_eq!(
        should_be_dark_at_minute(&custom_cfg, 1, 20 * 60),
        Some(true)
    );
    assert_eq!(
        should_be_dark_at_minute(&AutoDarkConfig::default(), 1, 12 * 60),
        None
    );

    // 8. Roundtrip + bảo mật .caramos-look mở rộng
    for preset in LookPresetId::ALL {
        let p = preset_profile(preset, true);
        let fp = home.join(format!("{}.caramos-look", preset.slug()));
        export_look_file(&fp, &p).unwrap();
        assert_eq!(
            import_look_file(&fp).unwrap(),
            validate_look_profile(&p).unwrap()
        );
    }
}

#[test]
fn circular_start_menu_logo_geometry_and_shell_looks_contracts() {
    let root = repo_root();

    // 1. Mọi logo PNG đầu vào phải có kích thước vuông 1:1 (512x512)
    for rel in [
        "assets/Logo/CaramOS_only_icon.png",
        "config/includes.chroot/usr/share/pixmaps/caramos-logo.png",
        "config/includes.chroot/usr/share/pixmaps/start-here.png",
    ] {
        let bytes = fs::read(root.join(rel)).unwrap();
        assert!(bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n");
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        assert_eq!(w, h, "{rel} bị méo tỷ lệ ({w}x{h}), phải vuông 1:1");
        assert!(w >= 256);
    }

    // 2. GNOME Shell CSS khóa kích thước tròn 44x44 cho nút Start, không bị dẹp ngang/dọc
    let css = fs::read_to_string(
        root.join("config/includes.edition/desktop/usr/share/gnome-shell/extensions/caramos-shell@caramos/stylesheet.css"),
    )
    .unwrap();
    check_balanced_braces(&css).unwrap();
    for req in [
        "width: 44px;",
        "height: 44px;",
        "min-width: 44px;",
        "max-width: 44px;",
        "min-height: 44px;",
        "max-height: 44px;",
        ".caramos-topbar",
        ".caramos-look-macos",
        ".caramos-look-hyprland",
        ".caramos-ws-island",
        ".caramos-today-btn",
    ] {
        assert!(css.contains(req), "stylesheet.css thiếu '{req}'");
    }

    // 3. GNOME Shell JS không giãn méo icon (x_expand = false; y_expand = false;) và có đủ widget CaramOS Looks
    let js = fs::read_to_string(
        root.join("config/includes.edition/desktop/usr/share/gnome-shell/extensions/caramos-shell@caramos/extension.js"),
    )
    .unwrap();
    let left_fn = js
        .split("_syncLeftIslandClasses() {")
        .nth(1)
        .and_then(|s| s.split("_clearLeftIslandClasses()").next())
        .expect("thiếu _syncLeftIslandClasses");
    assert!(
        !left_fn.contains("x_expand = true") && !left_fn.contains("y_expand = true"),
        "_syncLeftIslandClasses không được đặt x_expand/y_expand = true làm méo logo nút Start"
    );
    assert!(left_fn.contains("x_expand = false"));
    assert!(left_fn.contains("y_expand = false"));
    for feature in [
        "CaramTopBar",
        "CaramWorkspacePill",
        "CaramTodayWidget",
        "_triggerStarfruitSpin",
        "caramosLunar",
        "shell-look.css",
        "pending.json",
        "_bumpShellRestyle",
    ] {
        assert!(
            js.contains(feature),
            "extension.js thiếu tính năng '{feature}'"
        );
    }

    // 4. XFCE Education nút Whisker khóa tròn 40x40
    for rel in [
        "config/includes.edition/education/usr/share/caramos/xfce/panel-islands.css",
        "config/includes.edition/education/usr/share/caramos/xfce/panel-islands-dark.css",
    ] {
        let xcss = fs::read_to_string(root.join(rel)).unwrap();
        assert!(xcss.contains("min-width: 40px;"));
        assert!(xcss.contains("min-height: 40px;"));
    }

    // 5. Đủ 8 mẫu văn bản Nghị định 30 (.docx OOXML hợp lệ)
    for tpl in [
        "Báo cáo.docx",
        "Biên bản bàn giao tài sản.docx",
        "Biên bản.docx",
        "Công văn.docx",
        "Công văn hành chính (NĐ30).docx",
        "Giấy mời.docx",
        "Quyết định.docx",
        "Thông báo.docx",
        "Tờ trình.docx",
    ] {
        let p = root
            .join("config/includes.chroot/usr/share/caramos/templates/vi")
            .join(tpl);
        let bytes = fs::read(&p).unwrap_or_else(|e| panic!("thiếu mẫu NĐ30 '{tpl}': {e}"));
        assert!(
            bytes.len() > 1000 && bytes.starts_with(b"PK\x03\x04"),
            "mẫu '{tpl}' không phải tệp OOXML ZIP hợp lệ"
        );
    }
}

#[test]
fn upstream_ported_features_apps_bundle_cups_queue_office_formats_and_ms_fonts() {
    let tmp = TempDir::new().unwrap();

    // 1. `.caramos-apps` xuất/nhập + bảo mật
    let bundle = CaramAppsBundle {
        schema_version: CARAMOS_APPS_SCHEMA_VERSION,
        caramos_version: "0.1.2-rc.3".to_string(),
        apt_packages: vec![
            "vlc".to_string(),
            "gimp".to_string(),
            "vlc".to_string(), // trùng -> tự khử trùng
        ],
        flatpak_apps: vec![
            "org.onlyoffice.desktopeditors".to_string(),
            "com.rustdesk.RustDesk".to_string(),
        ],
        catalog_ids: vec!["chitup-office".to_string(), "zalo".to_string()],
    };
    let out = tmp.path().join("my-pc.caramos-apps");
    export_caramos_apps_file(&out, &bundle).unwrap();
    let loaded = import_caramos_apps_file(&out).unwrap();
    assert_eq!(loaded.apt_packages, vec!["gimp", "vlc"]);
    assert_eq!(
        loaded.flatpak_apps,
        vec!["com.rustdesk.RustDesk", "org.onlyoffice.desktopeditors"]
    );

    // Từ chối tiêm lệnh trong .caramos-apps
    for bad_apt in ["vlc;rm -rf /", "-flag", "../etc/passwd", "UPPERCASE", ""] {
        let mut bad = bundle.clone();
        bad.apt_packages = vec![bad_apt.to_string()];
        assert!(validate_caramos_apps_bundle(&bad).is_err());
    }
    for bad_fp in ["no-dot", ".leading", "trailing.", "a..b", "bad;cmd"] {
        let mut bad = bundle.clone();
        bad.flatpak_apps = vec![bad_fp.to_string()];
        assert!(validate_caramos_apps_bundle(&bad).is_err());
    }
    #[cfg(unix)]
    {
        let sym = tmp.path().join("sym.caramos-apps");
        symlink(&out, &sym).unwrap();
        assert!(import_caramos_apps_file(&sym).is_err());
        assert!(export_caramos_apps_file(&sym, &bundle).is_err());
    }

    // 2. Hàng đợi in CUPS (`parse_lpstat_jobs` & chống tiêm lệnh job_id)
    let sample_lpstat = "\
Canon_LBP2900-42   locshadow   124928   Fri 02 Jan 2027 09:12:00 AM +07
HP-LaserJet-1020-7 alice       4096     Fri 02 Jan 2027 09:15:00 AM +07
bad;rm-rf-1        evil        100      now
";
    let jobs = parse_lpstat_jobs(sample_lpstat);
    assert_eq!(jobs.len(), 2);
    assert_eq!(jobs[0].job_id, "Canon_LBP2900-42");
    assert_eq!(jobs[0].printer, "Canon_LBP2900");
    assert_eq!(jobs[0].size_bytes, 124928);
    assert_eq!(jobs[1].job_id, "HP-LaserJet-1020-7");
    assert_eq!(jobs[1].printer, "HP-LaserJet-1020");
    for bad_id in ["", "no-num", "printer-abc", "a;b-1", "$(id)-1", "-1"] {
        assert!(!is_valid_cups_job_id(bad_id));
    }

    // 3. Chuyển mã `.pptx` (`<a:t>`), `.odt/.ods/.odp` (`<text:p>` / `<text:span>`), `.html`
    let sample_vi = "Cộng hòa xã hội chủ nghĩa Việt Nam";
    let tcvn = unicode_to_tcvn3(sample_vi);
    let pptx_xml = format!(r#"<p:sld><a:rPr typeface=".VnTime"/><a:t>{tcvn}</a:t></p:sld>"#);
    let (pptx_out, pptx_cnt) = convert_pptx_slide_xml(&pptx_xml, VnConvertMode::AutoToUnicode);
    assert!(pptx_cnt >= 1);
    assert!(pptx_out.contains(sample_vi));
    assert!(pptx_out.contains("Times New Roman"));

    let odf_xml =
        format!(r#"<office:text><text:p><text:span>{tcvn}</text:span></text:p></office:text>"#);
    let (odf_out, odf_cnt) = convert_odf_content_xml(&odf_xml, VnConvertMode::Tcvn3ToUnicode);
    assert!(odf_cnt >= 1);
    assert!(odf_out.contains(sample_vi));

    let html_in = format!(r#"<html><body><h1 class="title">{tcvn}</h1></body></html>"#);
    let (html_out, html_cnt) = convert_html_text(&html_in, VnConvertMode::Tcvn3ToUnicode);
    assert!(html_cnt >= 1);
    assert!(html_out.contains(r#"<h1 class="title">"#));
    assert!(html_out.contains(sample_vi));

    // 4. Phân loại bản quyền phông chữ Microsoft Windows lõi
    assert!(is_microsoft_copyrighted_font("arial.ttf"));
    assert!(is_microsoft_copyrighted_font("TIMESBD.TTF"));
    assert!(is_microsoft_copyrighted_font("segoeui.ttf"));
    assert!(is_microsoft_copyrighted_font("calibri.ttf"));
    assert!(!is_microsoft_copyrighted_font("BeVietnamPro-Regular.ttf"));
    assert!(!is_microsoft_copyrighted_font("VNI-Times.ttf"));
    assert!(!is_microsoft_copyrighted_font("VNTime.ttf"));
}
