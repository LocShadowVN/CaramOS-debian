#![forbid(unsafe_code)]

//! CaramOS Looks — bộ máy chuyển đổi 6 phong cách giao diện toàn hệ thống chuẩn CaramOS gốc:
//! - macOS Tahoe (Liquid Glass 9-slice SVG, thanh menu trên cùng 26px, Dock kính nổi, nút đèn giao thông trái)
//! - Hyprland Catppuccin (3 đảo Waybar bo 10px, chấm không gian làm việc tương tác, menu vuông monospace kiểu Rofi/Wofi)
//! - Windows 11 Fluent 2 (thanh đáy liền 48px, Start ở giữa, ô Hôm nay + Âm lịch + pha mặt trăng)
//! - CaramOS mới (3 đảo nổi, nút khế tròn 1:1 xoay 72°, xanh rừng & vàng khế)
//! - CaramOS cổ điển (thanh căn trái truyền thống)
//! - Unity cổ điển (thanh dọc trái 56px tối + thanh trên cùng 26px tối, cam Ubuntu)
//!
//! Tích hợp đầy đủ tính năng từ `VN-Linux-Family/caramos-looks`:
//! - Ngăn xếp Hoàn tác 10 bước (`~/.config/caramos/look/history/`)
//! - Bảo vệ 15 giây "Giữ giao diện này?" (`pending.json`) tự quay lui nếu không xác nhận hoặc treo phiên
//! - Hiệu ứng chuyển động thông minh theo phần cứng (`MotionChoice`: Tự động / Đầy đủ / Nhẹ / Tắt)
//! - Tự động đổi Sáng/Tối theo mặt trời mọc/lặn (phương trình NOAA cho Việt Nam UTC+7) hoặc giờ tùy chỉnh
//! - Chế độ khóa giao diện phòng máy (`/etc/caramos/look/system.json` + `lock`)
//! - Xuất / nhập tệp `.caramos-look` an toàn (kiểm tra symlink, giới hạn kích thước, xác thực màu & schema)

use crate::de_settings::{
    apply_accent_color, apply_dark_mode, is_valid_hex_color, read_appearance_state,
    read_panel_and_window_state_for, set_ding_options, set_panel_size, set_window_behavior,
    user_home, DesktopKind,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};
use tempfile::NamedTempFile;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

pub const LOOK_SCHEMA_VERSION: u32 = 1;
pub const MAX_LOOK_FILE_BYTES: u64 = 64 * 1024;
pub const MAX_UNDO_HISTORY: usize = 10;
pub const PENDING_CONFIRM_SECS: u64 = 15;
pub const PENDING_CRASH_EXPIRE_SECS: u64 = 20;

/// Các trình điều khiển GPU phần cứng thật (khớp chuẩn `motion.py` & `gtk_renderer.py` của CaramOS gốc).
pub const REAL_GPU_DRIVERS: &[&str] = &["i915", "xe", "amdgpu", "radeon", "nouveau", "nvidia"];
pub const LOW_MEMORY_KIB: u64 = 4 * 1024 * 1024;
pub const FEW_CPU_THREADS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookPresetId {
    CaramOs,
    CaramOsClassic,
    Windows,
    MacOs,
    Hyprland,
    Unity,
}

impl LookPresetId {
    pub const ALL: [Self; 6] = [
        Self::CaramOs,
        Self::CaramOsClassic,
        Self::Windows,
        Self::MacOs,
        Self::Hyprland,
        Self::Unity,
    ];

    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug.trim().to_ascii_lowercase().as_str() {
            "caramos" => Some(Self::CaramOs),
            "caramos-classic" => Some(Self::CaramOsClassic),
            "windows" | "win" => Some(Self::Windows),
            "macos" | "mac" => Some(Self::MacOs),
            "hyprland" | "hypr" => Some(Self::Hyprland),
            "unity" => Some(Self::Unity),
            _ => None,
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::CaramOs => "caramos",
            Self::CaramOsClassic => "caramos-classic",
            Self::Windows => "windows",
            Self::MacOs => "macos",
            Self::Hyprland => "hyprland",
            Self::Unity => "unity",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::CaramOs => "CaramOS mới",
            Self::CaramOsClassic => "CaramOS cổ điển",
            Self::Windows => "Kiểu Windows 11",
            Self::MacOs => "Kiểu macOS Tahoe",
            Self::Hyprland => "Kiểu Hyprland",
            Self::Unity => "Kiểu Unity xưa",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::CaramOs => "Thanh 3 đảo nổi ở đáy, nút khế tròn xoay 72°, xanh rừng & vàng khế.",
            Self::CaramOsClassic => "Thanh tác vụ căn trái truyền thống, thao tác quen thuộc.",
            Self::Windows => {
                "Thanh liền 48px, Start căn giữa, ô Hôm nay (âm lịch + pha trăng), Fluent 2."
            }
            Self::MacOs => {
                "Thanh trên 26px, Dock Liquid Glass nổi tự ẩn, nút đèn giao thông trái, Launchpad."
            }
            Self::Hyprland => {
                "3 đảo Catppuccin bo 10px, thanh workspace tương tác, menu vuông monospace."
            }
            Self::Unity => {
                "Thanh dọc tối 56px bên trái, thanh trên tối 26px, nút cửa sổ trái, cam Ubuntu."
            }
        }
    }

    pub fn preview_accent(self) -> &'static str {
        match self {
            Self::CaramOs | Self::CaramOsClassic => "#1f4f32",
            Self::Windows => "#005fb8",
            Self::MacOs => "#0088ff",
            Self::Hyprland => "#7287fd",
            Self::Unity => "#e95420",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelEdge {
    Bottom,
    Top,
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum GlassStyle {
    #[default]
    None,
    Soft,
    Strong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StartLogoStyle {
    #[default]
    Spin,
    Color,
    Mono,
    Outline,
    Hidden,
}

impl StartLogoStyle {
    pub const ALL: [Self; 5] = [
        Self::Spin,
        Self::Color,
        Self::Mono,
        Self::Outline,
        Self::Hidden,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Spin => "Khế động (xoay 72° khi rê chuột)",
            Self::Color => "Khế màu CaramOS (tĩnh)",
            Self::Mono => "Khế đơn sắc (theo màu thanh)",
            Self::Outline => "Khế nét viền tối giản",
            Self::Hidden => "Ẩn nút Start (bấm Super để mở)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum WindowControlStyle {
    #[default]
    Standard,
    TrafficLights,
}

fn default_panel_radius() -> u8 {
    24
}

fn default_panel_opacity_pct() -> u8 {
    92
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookProfile {
    pub schema_version: u32,
    pub name: String,
    pub preset_id: Option<String>,
    pub dark_mode: bool,
    pub accent_hex: String,
    pub panel_edge: PanelEdge,
    pub panel_align_left: bool,
    pub panel_size: i32,
    pub panel_intellihide: bool,
    pub buttons_left: bool,
    pub hot_corners: bool,
    pub show_desktop_icons: bool,
    #[serde(default)]
    pub glass_style: GlassStyle,
    #[serde(default)]
    pub show_topbar: bool,
    #[serde(default)]
    pub show_today_lunar: bool,
    #[serde(default)]
    pub start_logo_style: StartLogoStyle,
    #[serde(default)]
    pub window_controls: WindowControlStyle,
    #[serde(default = "default_panel_radius")]
    pub panel_radius: u8,
    #[serde(default = "default_panel_opacity_pct")]
    pub panel_opacity_pct: u8,
    #[serde(default)]
    pub square_launcher: bool,
    #[serde(default)]
    pub monospace_launcher: bool,
}

pub fn preset_profile(id: LookPresetId, dark_mode: bool) -> LookProfile {
    match id {
        LookPresetId::CaramOs => LookProfile {
            schema_version: LOOK_SCHEMA_VERSION,
            name: id.title().to_string(),
            preset_id: Some(id.slug().to_string()),
            dark_mode,
            accent_hex: if dark_mode { "#327a50" } else { "#2b6a44" }.to_string(),
            panel_edge: PanelEdge::Bottom,
            panel_align_left: false,
            panel_size: 44,
            panel_intellihide: false,
            buttons_left: false,
            hot_corners: false,
            show_desktop_icons: true,
            glass_style: GlassStyle::Soft,
            show_topbar: false,
            show_today_lunar: false,
            start_logo_style: StartLogoStyle::Spin,
            window_controls: WindowControlStyle::Standard,
            panel_radius: 24,
            panel_opacity_pct: 92,
            square_launcher: false,
            monospace_launcher: false,
        },
        LookPresetId::CaramOsClassic => LookProfile {
            schema_version: LOOK_SCHEMA_VERSION,
            name: id.title().to_string(),
            preset_id: Some(id.slug().to_string()),
            dark_mode,
            accent_hex: "#1f4f32".to_string(),
            panel_edge: PanelEdge::Bottom,
            panel_align_left: true,
            panel_size: 42,
            panel_intellihide: false,
            buttons_left: false,
            hot_corners: false,
            show_desktop_icons: true,
            glass_style: GlassStyle::None,
            show_topbar: false,
            show_today_lunar: false,
            start_logo_style: StartLogoStyle::Spin,
            window_controls: WindowControlStyle::Standard,
            panel_radius: 24,
            panel_opacity_pct: 94,
            square_launcher: false,
            monospace_launcher: false,
        },
        LookPresetId::Windows => LookProfile {
            schema_version: LOOK_SCHEMA_VERSION,
            name: id.title().to_string(),
            preset_id: Some(id.slug().to_string()),
            dark_mode,
            accent_hex: if dark_mode { "#60cdff" } else { "#005fb8" }.to_string(),
            panel_edge: PanelEdge::Bottom,
            panel_align_left: false,
            panel_size: 48,
            panel_intellihide: false,
            buttons_left: false,
            hot_corners: false,
            show_desktop_icons: true,
            glass_style: GlassStyle::None,
            show_topbar: false,
            show_today_lunar: true,
            start_logo_style: StartLogoStyle::Color,
            window_controls: WindowControlStyle::Standard,
            panel_radius: 0,
            panel_opacity_pct: 94,
            square_launcher: false,
            monospace_launcher: false,
        },
        LookPresetId::MacOs => LookProfile {
            schema_version: LOOK_SCHEMA_VERSION,
            name: id.title().to_string(),
            preset_id: Some(id.slug().to_string()),
            dark_mode,
            accent_hex: if dark_mode { "#0a84ff" } else { "#0088ff" }.to_string(),
            panel_edge: PanelEdge::Bottom,
            panel_align_left: false,
            panel_size: 52,
            panel_intellihide: true,
            buttons_left: true,
            hot_corners: true,
            show_desktop_icons: true,
            glass_style: GlassStyle::Strong,
            show_topbar: true,
            show_today_lunar: false,
            start_logo_style: StartLogoStyle::Mono,
            window_controls: WindowControlStyle::TrafficLights,
            panel_radius: 24,
            panel_opacity_pct: if dark_mode { 16 } else { 30 },
            square_launcher: false,
            monospace_launcher: false,
        },
        LookPresetId::Hyprland => LookProfile {
            schema_version: LOOK_SCHEMA_VERSION,
            name: id.title().to_string(),
            preset_id: Some(id.slug().to_string()),
            dark_mode,
            accent_hex: if dark_mode { "#b4befe" } else { "#7287fd" }.to_string(),
            panel_edge: PanelEdge::Top,
            panel_align_left: false,
            panel_size: 36,
            panel_intellihide: false,
            buttons_left: false,
            hot_corners: true,
            show_desktop_icons: false,
            glass_style: GlassStyle::None,
            show_topbar: false,
            show_today_lunar: false,
            start_logo_style: StartLogoStyle::Hidden,
            window_controls: WindowControlStyle::Standard,
            panel_radius: 10,
            panel_opacity_pct: 100,
            square_launcher: true,
            monospace_launcher: true,
        },
        LookPresetId::Unity => LookProfile {
            schema_version: LOOK_SCHEMA_VERSION,
            name: id.title().to_string(),
            preset_id: Some(id.slug().to_string()),
            dark_mode,
            accent_hex: if dark_mode { "#f08a3c" } else { "#e95420" }.to_string(),
            panel_edge: PanelEdge::Left,
            panel_align_left: true,
            panel_size: 56,
            panel_intellihide: false,
            buttons_left: true,
            hot_corners: true,
            show_desktop_icons: true,
            glass_style: GlassStyle::Soft,
            show_topbar: true,
            show_today_lunar: false,
            start_logo_style: StartLogoStyle::Mono,
            window_controls: WindowControlStyle::Standard,
            panel_radius: 11,
            panel_opacity_pct: 82,
            square_launcher: false,
            monospace_launcher: false,
        },
    }
}

pub fn validate_look_profile(profile: &LookProfile) -> Result<LookProfile, String> {
    if profile.schema_version != LOOK_SCHEMA_VERSION {
        return Err(format!(
            "Phiên bản định dạng .caramos-look không được hỗ trợ (nhận {}, cần {}).",
            profile.schema_version, LOOK_SCHEMA_VERSION
        ));
    }
    if !is_valid_hex_color(&profile.accent_hex) {
        return Err(format!(
            "Mã màu nhấn không hợp lệ trong .caramos-look: '{}'",
            profile.accent_hex
        ));
    }
    let clean_name: String = profile
        .name
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    let trimmed_name = clean_name.trim().to_string();
    if trimmed_name.is_empty() {
        return Err("Tên phong cách trong .caramos-look không được để trống.".to_string());
    }
    let clean_preset = profile.preset_id.as_deref().and_then(|s| {
        let filtered: String = s
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(40)
            .collect();
        (!filtered.is_empty()).then_some(filtered)
    });
    Ok(LookProfile {
        schema_version: LOOK_SCHEMA_VERSION,
        name: trimmed_name,
        preset_id: clean_preset,
        dark_mode: profile.dark_mode,
        accent_hex: profile.accent_hex.to_ascii_lowercase(),
        panel_edge: profile.panel_edge,
        panel_align_left: profile.panel_align_left,
        panel_size: profile.panel_size.clamp(32, 64),
        panel_intellihide: profile.panel_intellihide,
        buttons_left: profile.buttons_left,
        hot_corners: profile.hot_corners,
        show_desktop_icons: profile.show_desktop_icons,
        glass_style: profile.glass_style,
        show_topbar: profile.show_topbar,
        show_today_lunar: profile.show_today_lunar,
        start_logo_style: profile.start_logo_style,
        window_controls: profile.window_controls,
        panel_radius: profile.panel_radius.min(32),
        panel_opacity_pct: profile.panel_opacity_pct.clamp(10, 100),
        square_launcher: profile.square_launcher,
        monospace_launcher: profile.monospace_launcher,
    })
}

// ============================================================================
// 1. BỘ SINH LIQUID GLASS 9-SLICE SVG (CHUẨN `cc-tahoe/glass.py` CARAMOS GỐC)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassShape {
    Dock,
    Capsule,
    Module,
    Circle,
    Pill,
}

impl GlassShape {
    pub const ALL: [Self; 5] = [
        Self::Dock,
        Self::Capsule,
        Self::Module,
        Self::Circle,
        Self::Pill,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Dock => "dock",
            Self::Capsule => "capsule",
            Self::Module => "module",
            Self::Circle => "circle",
            Self::Pill => "pill",
        }
    }

    pub fn dimensions(self) -> (u32, u32) {
        match self {
            Self::Dock => (64, 24),
            Self::Capsule => (64, 32),
            Self::Module => (64, 22),
            Self::Circle => (64, 32),
            Self::Pill => (32, 16),
        }
    }
}

/// Dựng tệp SVG kính lỏng 9-slice (Liquid Glass) theo công thức của CaramOS macOS Tahoe:
/// lớp phủ mờ gradient, viền ngoài chống chìm nền sáng, viền phản xạ specular trên/dưới và độ dày thấu kính bên trong.
pub fn render_tahoe_glass_svg(shape: GlassShape, dark: bool, hover: bool) -> String {
    let (size, r) = shape.dimensions();
    let bump = if hover { 0.08_f64 } else { 0.0_f64 };

    let (top, bottom, line_a, rim_t, rim_m, rim_b, glow, lens, shade, under) = if dark {
        let under_svg = format!(
            r#"<rect x="1" y="1" width="{w}" height="{w}" rx="{rx}" fill="rgb(18,20,19)" fill-opacity="0.34"/>"#,
            w = size.saturating_sub(2),
            rx = r.saturating_sub(1)
        );
        (
            0.15 + bump,
            0.07 + bump,
            0.30,
            0.75,
            0.14,
            0.45,
            0.08,
            0.16,
            0.18,
            under_svg,
        )
    } else {
        (
            0.62 + bump,
            0.44 + bump,
            0.07,
            1.00,
            0.35,
            0.85,
            0.18,
            0.55,
            0.06,
            String::new(),
        )
    };

    let s2 = size.saturating_sub(2);
    let r1 = r.saturating_sub(1);
    let s1 = size.saturating_sub(1);
    let r05 = f64::from(r) - 0.5;
    let s35 = f64::from(size) - 3.5;
    let r175 = f64::from(r) - 1.75;
    let s7 = size.saturating_sub(7);
    let r35 = f64::from(r) - 3.5;

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 {size} {size}">
  <defs>
    <linearGradient id="tint" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="rgb(255,255,255)" stop-opacity="{top:.2}"/>
      <stop offset="1" stop-color="rgb(255,255,255)" stop-opacity="{bottom:.2}"/>
    </linearGradient>
    <linearGradient id="rim" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffffff" stop-opacity="{rim_t:.2}"/>
      <stop offset="0.28" stop-color="#ffffff" stop-opacity="{rim_m:.2}"/>
      <stop offset="0.72" stop-color="#ffffff" stop-opacity="{rim_m:.2}"/>
      <stop offset="1" stop-color="#ffffff" stop-opacity="{rim_b:.2}"/>
    </linearGradient>
    <linearGradient id="lens" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffffff" stop-opacity="{lens:.2}"/>
      <stop offset="0.35" stop-color="#ffffff" stop-opacity="0"/>
      <stop offset="0.75" stop-color="#000000" stop-opacity="0"/>
      <stop offset="1" stop-color="#000000" stop-opacity="{shade:.2}"/>
    </linearGradient>
    <linearGradient id="glow" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0.55" stop-color="#ffffff" stop-opacity="0"/>
      <stop offset="1" stop-color="#ffffff" stop-opacity="{glow:.2}"/>
    </linearGradient>
  </defs>
  {under}
  <rect x="1" y="1" width="{s2}" height="{s2}" rx="{r1}" fill="url(#tint)"/>
  <rect x="1" y="1" width="{s2}" height="{s2}" rx="{r1}" fill="url(#glow)"/>
  <rect x="0.5" y="0.5" width="{s1}" height="{s1}" rx="{r05:.2}" fill="none" stroke="rgb(0,0,0)" stroke-opacity="{line_a:.2}" stroke-width="1"/>
  <rect x="1.75" y="1.75" width="{s35:.2}" height="{s35:.2}" rx="{r175:.2}" fill="none" stroke="url(#rim)" stroke-width="1.5"/>
  <rect x="3.5" y="3.5" width="{s7}" height="{s7}" rx="{r35:.2}" fill="none" stroke="url(#lens)" stroke-width="2.5"/>
</svg>
"##
    )
}

pub fn write_tahoe_glass_assets(glass_dir: &Path) -> Result<usize, String> {
    fs::create_dir_all(glass_dir).map_err(|e| {
        format!(
            "Không tạo được thư mục glass '{}': {}",
            glass_dir.display(),
            e
        )
    })?;
    let mut written = 0usize;
    for shape in GlassShape::ALL {
        for dark in [false, true] {
            let v = if dark { "dark" } else { "light" };
            for hover in [false, true] {
                let suffix = if hover { "-hover" } else { "" };
                let fname = format!("{}-{}{}.svg", shape.slug(), v, suffix);
                let content = render_tahoe_glass_svg(shape, dark, hover);
                atomic_write_text_file(&glass_dir.join(fname), &content)?;
                written += 1;
            }
        }
    }
    Ok(written)
}

// ============================================================================
// 2. BỘ SINH CSS ĐỘNG CHO GNOME SHELL, GTK4/GTK3 & XFCE EDUCATION
// ============================================================================

fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
    let body = hex.trim().strip_prefix('#').unwrap_or("1f4f32");
    if body.len() == 6 {
        if let (Some(rs), Some(gs), Some(bs)) = (body.get(0..2), body.get(2..4), body.get(4..6)) {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(rs, 16),
                u8::from_str_radix(gs, 16),
                u8::from_str_radix(bs, 16),
            ) {
                return (r, g, b);
            }
        }
    }
    (31, 79, 50)
}

/// Dựng `~/.config/caramos/look/shell-look.css` nạp nóng vào GNOME Shell theo đúng từng phong cách.
pub fn render_shell_look_css(profile: &LookProfile, glass_dir: &Path) -> String {
    let slug = profile.preset_id.as_deref().unwrap_or("caramos");
    let dark = profile.dark_mode;
    let v = if dark { "dark" } else { "light" };
    let (ar, ag, ab) = parse_hex_rgb(&profile.accent_hex);
    let glass_uri = format!("file://{}", glass_dir.to_string_lossy().replace('\\', "/"));

    match slug {
        "macos" => {
            let fg = if dark { "#f5f5f7" } else { "#1d1d1f" };
            let shadow = if dark {
                "rgba(0, 0, 0, 0.34)"
            } else {
                "rgba(0, 0, 0, 0.14)"
            };
            let on_bg = if dark { "#ffffff" } else { "#0088ff" };
            let on_fg = if dark { "#0088ff" } else { "#ffffff" };
            format!(
                "/* CaramOS Looks: macOS Tahoe Liquid Glass ({v}) */\n\
                 #panel.caramos-look-macos.dashtopanelMainPanel #dashtopanelScrollview {{\n\
                   background-color: transparent;\n\
                   border-width: 0;\n\
                   border-radius: 24px;\n\
                   border-image: url(\"{glass_uri}/dock-{v}.svg\") 24 24 24 24;\n\
                   box-shadow: 0 10px 28px {shadow};\n\
                   padding: 0 14px;\n\
                 }}\n\
                 .quick-settings {{\n\
                   background-color: transparent;\n\
                   border-width: 0;\n\
                   border-radius: 24px;\n\
                   border-image: url(\"{glass_uri}/module-{v}.svg\") 22 22 22 22;\n\
                   box-shadow: 0 10px 28px {shadow};\n\
                   color: {fg};\n\
                 }}\n\
                 .quick-toggle,\n\
                 .quick-menu-toggle {{\n\
                   background-color: transparent;\n\
                   border-width: 0;\n\
                   border-radius: 32px;\n\
                   border-image: url(\"{glass_uri}/capsule-{v}.svg\") 32 32 32 32;\n\
                   box-shadow: 0 4px 14px {shadow};\n\
                   color: {fg};\n\
                 }}\n\
                 .quick-toggle:hover,\n\
                 .quick-menu-toggle:hover {{\n\
                   border-image: url(\"{glass_uri}/capsule-{v}-hover.svg\") 32 32 32 32;\n\
                 }}\n\
                 .quick-toggle:checked,\n\
                 .quick-menu-toggle:checked {{\n\
                   background-color: {on_bg};\n\
                   color: {on_fg};\n\
                 }}\n\
                 .popup-menu-content {{\n\
                   border-radius: 20px;\n\
                   border-image: url(\"{glass_uri}/module-{v}.svg\") 22 22 22 22;\n\
                   box-shadow: 0 12px 32px {shadow};\n\
                   color: {fg};\n\
                 }}\n\
                 .arcmenu-menu .popup-menu-content {{\n\
                   border-radius: 24px;\n\
                   border-image: url(\"{glass_uri}/module-{v}.svg\") 22 22 22 22;\n\
                 }}\n"
            )
        }
        "hyprland" => {
            let (bg, fg, accent, hover_bg, search_border) = if dark {
                ("#1e1e2e", "#cdd6f4", "#b4befe", "#28283b", "#5b4a8a")
            } else {
                ("#eff1f5", "#4c4f69", "#7287fd", "#e6e9ef", "#8c7ae6")
            };
            format!(
                "/* CaramOS Looks: Hyprland Catppuccin ({v}) */\n\
                 .arcmenu-menu .popup-menu-content {{\n\
                   background-color: {bg};\n\
                   color: {fg};\n\
                   border: 2px solid {accent};\n\
                   border-radius: 0px;\n\
                   font-family: \"JetBrains Mono\", \"Noto Sans Mono\", monospace;\n\
                   box-shadow: 0 12px 32px rgba(0, 0, 0, 0.36);\n\
                 }}\n\
                 .arcmenu-menu StEntry {{\n\
                   border-radius: 0px;\n\
                   border: 2px solid {search_border};\n\
                   background-color: {hover_bg};\n\
                   color: {fg};\n\
                 }}\n\
                 .arcmenu-menu .arcmenu-menu-item,\n\
                 .arcmenu-menu .arcmenu-button,\n\
                 .arcmenu-menu .ArcMenuIconGrid {{\n\
                   border-radius: 0px;\n\
                 }}\n\
                 .arcmenu-menu .arcmenu-menu-item:hover,\n\
                 .arcmenu-menu .arcmenu-menu-item:focus {{\n\
                   background-color: {hover_bg};\n\
                   border: 2px solid {accent};\n\
                   border-radius: 0px;\n\
                 }}\n\
                 .quick-settings,\n\
                 .popup-menu-content {{\n\
                   background-color: {bg};\n\
                   color: {fg};\n\
                   border: 1px solid rgba({ar}, {ag}, {ab}, 0.42);\n\
                   border-radius: 10px;\n\
                 }}\n"
            )
        }
        "windows" => {
            let (bg, fg, border, tile_off, active_bg, active_fg) = if dark {
                (
                    "rgba(40, 40, 40, 0.98)",
                    "#ffffff",
                    "rgba(255, 255, 255, 0.08)",
                    "rgba(255, 255, 255, 0.06)",
                    "#60cdff",
                    "#000000",
                )
            } else {
                (
                    "rgba(243, 243, 243, 0.98)",
                    "#1b1b1b",
                    "rgba(0, 0, 0, 0.10)",
                    "rgba(255, 255, 255, 0.78)",
                    "#005fb8",
                    "#ffffff",
                )
            };
            format!(
                "/* CaramOS Looks: Windows 11 Fluent 2 ({v}) */\n\
                 .quick-settings,\n\
                 .popup-menu-content,\n\
                 .arcmenu-menu .popup-menu-content {{\n\
                   background-color: {bg};\n\
                   color: {fg};\n\
                   border: 1px solid {border};\n\
                   border-radius: 8px;\n\
                   box-shadow: 0 8px 28px rgba(0, 0, 0, 0.24);\n\
                 }}\n\
                 .quick-toggle,\n\
                 .quick-menu-toggle {{\n\
                   border-radius: 6px;\n\
                   background-color: {tile_off};\n\
                   border: 1px solid {border};\n\
                   color: {fg};\n\
                 }}\n\
                 .quick-toggle:checked,\n\
                 .quick-menu-toggle:checked {{\n\
                   background-color: {active_bg};\n\
                   color: {active_fg};\n\
                 }}\n\
                 #panel.caramos-look-windows.dashtopanelMainPanel #dashtopanelScrollview .overview-icon {{\n\
                   border-radius: 6px;\n\
                 }}\n"
            )
        }
        "unity" => {
            let accent = &profile.accent_hex;
            format!(
                "/* CaramOS Looks: Ubuntu Unity ({v}) */\n\
                 #panel.caramos-look-unity.dashtopanelMainPanel #dashtopanelScrollview .overview-icon {{\n\
                   border-radius: 11px;\n\
                   background-color: rgba(255, 255, 255, 0.10);\n\
                   border: 1px solid rgba(255, 255, 255, 0.16);\n\
                 }}\n\
                 #panel.caramos-look-unity.dashtopanelMainPanel #dashtopanelScrollview .overview-icon:hover {{\n\
                   background-color: rgba(255, 255, 255, 0.18);\n\
                   border-color: {accent};\n\
                 }}\n\
                 .quick-toggle:checked,\n\
                 .quick-menu-toggle:checked {{\n\
                   background-color: {accent};\n\
                   color: #ffffff;\n\
                 }}\n"
            )
        }
        _ => {
            let accent = &profile.accent_hex;
            let (qbg, qfg, qline) = if dark {
                (
                    "rgba(30, 35, 32, 0.94)",
                    "#e9eee9",
                    "rgba(255, 255, 255, 0.08)",
                )
            } else {
                (
                    "rgba(247, 249, 247, 0.94)",
                    "#1a1f1b",
                    "rgba(0, 0, 0, 0.08)",
                )
            };
            format!(
                "/* CaramOS Looks: CaramOS ({v}) */\n\
                 .quick-settings {{\n\
                   background-color: {qbg};\n\
                   color: {qfg};\n\
                   border: 1px solid {qline};\n\
                   border-radius: 24px;\n\
                 }}\n\
                 .quick-toggle:checked,\n\
                 .quick-menu-toggle:checked {{\n\
                   background-color: {accent};\n\
                   color: #ffffff;\n\
                 }}\n\
                 #panel .caramos-right-seg .panel-button:hover {{\n\
                   background-color: rgba({ar}, {ag}, {ab}, 0.16);\n\
                 }}\n"
            )
        }
    }
}

/// Dựng CSS GTK4/GTK3 theo phong cách (nút đèn giao thông macOS `#ff5f57/#febc2e/#28c840`,
/// viền vuông/Catppuccin cho Hyprland, bo góc Fluent cho Windows 11, và CSS panel XFCE Education).
pub fn render_gtk_look_css(profile: &LookProfile, is_gtk4: bool, is_xfce: bool) -> String {
    let h = &profile.accent_hex;
    let slug = profile.preset_id.as_deref().unwrap_or("caramos");
    let dark = profile.dark_mode;

    let mut css = format!(
        "@define-color accent_bg_color {h};\n\
         @define-color accent_color {h};\n\
         @define-color accent_fg_color #ffffff;\n"
    );
    if is_gtk4 {
        css.push_str(&format!(
            ":root {{\n  --accent-bg-color: {h};\n  --accent-color: {h};\n  --accent-fg-color: #ffffff;\n}}\n"
        ));
    }

    if profile.window_controls == WindowControlStyle::TrafficLights || slug == "macos" {
        css.push_str(
            "\n/* CaramOS Looks: Nút cửa sổ đèn giao thông kiểu macOS Tahoe */\n\
             headerbar windowcontrols button.close,\n\
             headerbar windowcontrols button.minimize,\n\
             headerbar windowcontrols button.maximize {\n\
               min-width: 14px;\n\
               min-height: 14px;\n\
               padding: 0;\n\
               margin: 0 3px;\n\
               border-radius: 999px;\n\
               border: 1px solid rgba(0, 0, 0, 0.14);\n\
               color: transparent;\n\
               background-image: none;\n\
             }\n\
             headerbar windowcontrols button.close { background-color: #ff5f57; }\n\
             headerbar windowcontrols button.minimize { background-color: #febc2e; }\n\
             headerbar windowcontrols button.maximize { background-color: #28c840; }\n\
             headerbar windowcontrols button.close:hover,\n\
             headerbar windowcontrols button.minimize:hover,\n\
             headerbar windowcontrols button.maximize:hover {\n\
               color: rgba(0, 0, 0, 0.65);\n\
             }\n",
        );
    } else if slug == "hyprland" {
        let border_col = if dark { "#b4befe" } else { "#7287fd" };
        css.push_str(&format!(
            "\n/* CaramOS Looks: Hyprland Catppuccin cửa sổ sắc nét */\n\
             window.csd {{\n\
               border-radius: 10px;\n\
               border: 2px solid {border_col};\n\
             }}\n\
             popover.background > contents {{\n\
               border-radius: 10px;\n\
               border: 1px solid {border_col};\n\
             }}\n"
        ));
    } else if slug == "windows" {
        css.push_str(
            "\n/* CaramOS Looks: Windows 11 Fluent 2 */\n\
             window.csd {\n\
               border-radius: 8px;\n\
             }\n\
             popover.background > contents {\n\
               border-radius: 8px;\n\
             }\n",
        );
    }

    if is_xfce && !is_gtk4 {
        css.push_str(&render_xfce_panel_look_css(profile));
    }

    css
}

/// Dựng CSS đồng bộ cho XFCE Education (`xfce4-panel`, `#docklike-plugin`, `#whiskermenu-1`) theo đúng preset.
pub fn render_xfce_panel_look_css(profile: &LookProfile) -> String {
    let slug = profile.preset_id.as_deref().unwrap_or("caramos");
    let dark = profile.dark_mode;

    match slug {
        "macos" => {
            let (bg, fg, rim) = if dark {
                (
                    "rgba(24, 26, 30, 0.50)",
                    "#f5f5f7",
                    "rgba(255, 255, 255, 0.24)",
                )
            } else {
                (
                    "rgba(255, 255, 255, 0.36)",
                    "#1d1d1f",
                    "rgba(255, 255, 255, 0.72)",
                )
            };
            format!(
                "\n/* XFCE CaramOS Looks: macOS Tahoe Liquid Glass */\n\
                 #docklike-plugin {{\n\
                   background-color: {bg};\n\
                   border-radius: 24px;\n\
                   box-shadow: inset 0 1.5px 0 {rim}, inset 0 0 0 1px {rim}, 0 6px 18px rgba(0,0,0,0.22);\n\
                   padding: 0 12px;\n\
                 }}\n\
                 #whiskermenu-1 button,\n\
                 #systray-3 > box,\n\
                 #pulseaudio-button,\n\
                 #clock-button,\n\
                 #launcher-6 button,\n\
                 #showdesktop-button {{\n\
                   background-color: {bg};\n\
                   color: {fg};\n\
                 }}\n"
            )
        }
        "hyprland" => {
            let (bg, fg, accent) = if dark {
                ("#1e1e2e", "#cdd6f4", "#b4befe")
            } else {
                ("#eff1f5", "#4c4f69", "#7287fd")
            };
            format!(
                "\n/* XFCE CaramOS Looks: Hyprland Catppuccin 3 đảo bo 10px */\n\
                 #whiskermenu-1 button,\n\
                 #docklike-plugin,\n\
                 #systray-3 > box,\n\
                 #pulseaudio-button,\n\
                 #clock-button,\n\
                 #launcher-6 button,\n\
                 #showdesktop-button {{\n\
                   background-color: {bg};\n\
                   color: {fg};\n\
                   border-radius: 10px;\n\
                   box-shadow: inset 0 0 0 1px {accent};\n\
                 }}\n\
                 #whiskermenu-window {{\n\
                   background-color: {bg};\n\
                   color: {fg};\n\
                   border-radius: 0px;\n\
                   border: 2px solid {accent};\n\
                 }}\n"
            )
        }
        "windows" => {
            let (bg, fg, line) = if dark {
                (
                    "rgba(32, 32, 32, 0.94)",
                    "#ffffff",
                    "rgba(255, 255, 255, 0.08)",
                )
            } else {
                (
                    "rgba(243, 243, 243, 0.94)",
                    "#1b1b1b",
                    "rgba(0, 0, 0, 0.08)",
                )
            };
            format!(
                "\n/* XFCE CaramOS Looks: Windows 11 Fluent 2 */\n\
                 #XfcePanelWindow {{\n\
                   background-color: {bg};\n\
                   color: {fg};\n\
                   border-top: 1px solid {line};\n\
                 }}\n\
                 #whiskermenu-1 button,\n\
                 #docklike-plugin,\n\
                 #systray-3 > box,\n\
                 #pulseaudio-button,\n\
                 #clock-button,\n\
                 #launcher-6 button,\n\
                 #showdesktop-button {{\n\
                   background-color: transparent;\n\
                   border-radius: 6px;\n\
                   box-shadow: none;\n\
                   color: {fg};\n\
                 }}\n\
                 #whiskermenu-window {{\n\
                   border-radius: 8px;\n\
                 }}\n"
            )
        }
        "unity" => {
            let bg = if dark {
                "rgba(29, 28, 26, 0.84)"
            } else {
                "rgba(47, 46, 43, 0.84)"
            };
            format!(
                "\n/* XFCE CaramOS Looks: Ubuntu Unity */\n\
                 #docklike-plugin {{\n\
                   background-color: {bg};\n\
                   border-radius: 0px;\n\
                   border-right: 1px solid #343331;\n\
                 }}\n\
                 #docklike-plugin button {{\n\
                   border-radius: 11px;\n\
                   background-color: rgba(255, 255, 255, 0.10);\n\
                 }}\n"
            )
        }
        _ => String::new(),
    }
}

// ============================================================================
// 3. HIỆU ỨNG CHUYỂN ĐỘNG THEO PHẦN CỨNG (`motion.py` CARAMOS GỐC)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MotionChoice {
    #[default]
    Auto,
    Full,
    Light,
    Off,
}

impl MotionChoice {
    pub const ALL: [Self; 4] = [Self::Auto, Self::Full, Self::Light, Self::Off];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Tự động theo phần cứng (Khuyến nghị)",
            Self::Full => "Đầy đủ (Mọi hiệu ứng mượt mà)",
            Self::Light => "Nhẹ (Giảm hiệu ứng nặng cho máy RAM ≤ 4 GB)",
            Self::Off => "Tắt hẳn (Tiết kiệm CPU tối đa / máy ảo)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MotionLevel {
    Full,
    Light,
    Off,
}

impl MotionLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "Đầy đủ",
            Self::Light => "Nhẹ",
            Self::Off => "Tắt",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotionState {
    pub choice: MotionChoice,
    pub resolved: MotionLevel,
    pub reason: String,
}

/// Quyết định mức hiệu ứng chuyển động chuẩn CaramOS gốc (`motion.py`):
/// - Không có driver GPU phần cứng thật (`i915`, `xe`, `amdgpu`, `radeon`, `nouveau`, `nvidia`) → `Off`
/// - CPU ≤ 2 luồng hoặc RAM ≤ 4 GiB → `Light`
/// - Còn lại → `Full`
pub fn resolve_auto_motion_level(
    drm_drivers: &[String],
    cpu_threads: usize,
    mem_total_kib: u64,
) -> (MotionLevel, String) {
    let has_real_gpu = drm_drivers.iter().any(|drv| {
        let low = drv.trim().to_ascii_lowercase();
        REAL_GPU_DRIVERS.contains(&low.as_str())
    });
    if !has_real_gpu {
        return (
            MotionLevel::Off,
            "Không có driver GPU tăng tốc phần cứng thật (hoặc đang chạy máy ảo).".to_string(),
        );
    }
    if cpu_threads <= FEW_CPU_THREADS {
        return (
            MotionLevel::Light,
            format!(
                "CPU có {} luồng (≤ 2 luồng), giảm hiệu ứng để phản hồi nhanh.",
                cpu_threads
            ),
        );
    }
    if mem_total_kib > 0 && mem_total_kib <= LOW_MEMORY_KIB {
        return (
            MotionLevel::Light,
            "Bộ nhớ RAM ≤ 4 GiB, bật mức hiệu ứng nhẹ.".to_string(),
        );
    }
    (
        MotionLevel::Full,
        "Phần cứng có GPU thật và đủ RAM/CPU cho hiệu ứng đầy đủ.".to_string(),
    )
}

pub fn resolve_motion_state(
    choice: MotionChoice,
    drm_drivers: &[String],
    cpu_threads: usize,
    mem_total_kib: u64,
) -> MotionState {
    match choice {
        MotionChoice::Auto => {
            let (resolved, reason) =
                resolve_auto_motion_level(drm_drivers, cpu_threads, mem_total_kib);
            MotionState {
                choice,
                resolved,
                reason,
            }
        }
        MotionChoice::Full => MotionState {
            choice,
            resolved: MotionLevel::Full,
            reason: "Người dùng chọn bật đầy đủ hiệu ứng.".to_string(),
        },
        MotionChoice::Light => MotionState {
            choice,
            resolved: MotionLevel::Light,
            reason: "Người dùng chọn hiệu ứng nhẹ.".to_string(),
        },
        MotionChoice::Off => MotionState {
            choice,
            resolved: MotionLevel::Off,
            reason: "Người dùng chọn tắt toàn bộ hiệu ứng.".to_string(),
        },
    }
}

pub fn apply_motion_choice(choice: MotionChoice, de: DesktopKind) -> Result<MotionState, String> {
    let hw = crate::de_settings::read_performance_state().graphics;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2);
    let mem_kib = hw.mem_total_mib.saturating_mul(1024);
    let state = resolve_motion_state(choice, &hw.drm_drivers, threads, mem_kib);

    let enable_anim = state.resolved == MotionLevel::Full;
    let gtk_anim = state.resolved != MotionLevel::Off;

    match de {
        DesktopKind::Xfce => {
            xfconf_set_create(
                "xfce4-notifyd",
                "/do-fadeout",
                "bool",
                if enable_anim { "true" } else { "false" },
            );
            xfconf_set_create(
                "xsettings",
                "/Gtk/EnableAnimations",
                "bool",
                if gtk_anim { "true" } else { "false" },
            );
        }
        _ => {
            let _ = Command::new("gsettings")
                .args([
                    "set",
                    "org.gnome.desktop.interface",
                    "enable-animations",
                    if enable_anim { "true" } else { "false" },
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }

    let path = user_home().join(".config/caramos/look/motion.json");
    atomic_write_private_json(&path, &state)?;
    Ok(state)
}

pub fn read_motion_choice(home: &Path) -> MotionChoice {
    fs::read_to_string(home.join(".config/caramos/look/motion.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<MotionState>(&s).ok())
        .map(|m| m.choice)
        .unwrap_or(MotionChoice::Auto)
}

// ============================================================================
// 4. TỰ ĐỘNG ĐỔI SÁNG / TỐI THEO MẶT TRỜI MỌC LẶN (`autodark.py` CARAMOS GỐC)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AutoDarkMode {
    #[default]
    Off,
    Solar,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AutoDarkConfig {
    pub mode: AutoDarkMode,
    /// Phút trong ngày bật sáng (mặc định 06:00 = 360) khi `mode == Custom`.
    pub light_minute: u16,
    /// Phút trong ngày bật tối (mặc định 18:00 = 1080) khi `mode == Custom`.
    pub dark_minute: u16,
    /// Vĩ độ tính mặt trời mọc/lặn (mặc định Hà Nội 21.0285°N).
    pub latitude_deg: f64,
    /// Kinh độ tính mặt trời mọc/lặn (mặc định Hà Nội 105.8542°E).
    pub longitude_deg: f64,
    /// Múi giờ UTC+h (mặc định Việt Nam +7.0).
    pub tz_offset_hours: f64,
}

impl Default for AutoDarkConfig {
    fn default() -> Self {
        Self {
            mode: AutoDarkMode::Off,
            light_minute: 6 * 60,
            dark_minute: 18 * 60,
            latitude_deg: 21.0285,
            longitude_deg: 105.8542,
            tz_offset_hours: 7.0,
        }
    }
}

/// Tính phút mặt trời mọc và lặn theo phương trình NOAA gần đúng (đủ chính xác ±2 phút cho lịch sáng/tối).
/// Trả về `(sunrise_minute, sunset_minute)` trong khoảng `0..1440`.
pub fn compute_solar_times_minutes(
    day_of_year: u16,
    lat_deg: f64,
    lon_deg: f64,
    tz_offset_hours: f64,
) -> (u16, u16) {
    let d = f64::from(day_of_year.clamp(1, 366));
    let gamma = 2.0 * std::f64::consts::PI / 365.0 * (d - 1.0);
    let eqtime = 229.18
        * (0.000075 + 0.001868 * gamma.cos()
            - 0.032077 * gamma.sin()
            - 0.014615 * (2.0 * gamma).cos()
            - 0.040849 * (2.0 * gamma).sin());
    let decl = 0.006918 - 0.399912 * gamma.cos() + 0.070257 * gamma.sin()
        - 0.006758 * (2.0 * gamma).cos()
        + 0.000907 * (2.0 * gamma).sin()
        - 0.002697 * (3.0 * gamma).cos()
        + 0.00148 * (3.0 * gamma).sin();

    let lat_rad = lat_deg.clamp(-65.0, 65.0).to_radians();
    let zenith = 90.833_f64.to_radians();
    let cos_ha = ((zenith.cos() / (lat_rad.cos() * decl.cos())) - lat_rad.tan() * decl.tan())
        .clamp(-1.0, 1.0);
    let ha_deg = cos_ha.acos().to_degrees();

    let solar_noon = 720.0 - 4.0 * lon_deg - eqtime + tz_offset_hours * 60.0;
    let sunrise = (solar_noon - 4.0 * ha_deg).clamp(0.0, 1439.0).round() as u16;
    let sunset = (solar_noon + 4.0 * ha_deg).clamp(0.0, 1439.0).round() as u16;
    (sunrise, sunset)
}

/// Kiểm tra tại `minute_of_day` (`0..1440`) hệ thống nên ở chế độ tối hay sáng theo `AutoDarkConfig`.
pub fn should_be_dark_at_minute(
    cfg: &AutoDarkConfig,
    day_of_year: u16,
    minute_of_day: u16,
) -> Option<bool> {
    let cur = minute_of_day % 1440;
    match cfg.mode {
        AutoDarkMode::Off => None,
        AutoDarkMode::Solar => {
            let (rise, set) = compute_solar_times_minutes(
                day_of_year,
                cfg.latitude_deg,
                cfg.longitude_deg,
                cfg.tz_offset_hours,
            );
            Some(cur < rise || cur >= set)
        }
        AutoDarkMode::Custom => {
            let light = cfg.light_minute % 1440;
            let dark = cfg.dark_minute % 1440;
            if light < dark {
                Some(cur < light || cur >= dark)
            } else if light > dark {
                Some(cur >= dark && cur < light)
            } else {
                Some(false)
            }
        }
    }
}

pub fn save_auto_dark_config(home: &Path, cfg: &AutoDarkConfig) -> Result<(), String> {
    atomic_write_private_json(&home.join(".config/caramos/look/auto-dark.json"), cfg)
}

pub fn load_auto_dark_config(home: &Path) -> AutoDarkConfig {
    fs::read_to_string(home.join(".config/caramos/look/auto-dark.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<AutoDarkConfig>(&s).ok())
        .unwrap_or_default()
}

// ============================================================================
// 5. KHÓA GIAO DIỆN PHÒNG MÁY (`/etc/caramos/look/system.json` + `lock`)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemLookState {
    pub has_system_look: bool,
    pub locked: bool,
    pub preset_name: Option<String>,
}

pub fn read_system_look_state_in(etc_dir: &Path) -> SystemLookState {
    let sys_path = etc_dir.join("system.json");
    let lock_path = etc_dir.join("lock");
    let has_system_look = sys_path.is_file();
    let locked = has_system_look && lock_path.is_file();
    let preset_name = fs::read_to_string(&sys_path)
        .ok()
        .and_then(|s| serde_json::from_str::<LookProfile>(&s).ok())
        .map(|p| p.name);
    SystemLookState {
        has_system_look,
        locked,
        preset_name,
    }
}

pub fn read_system_look_state() -> SystemLookState {
    read_system_look_state_in(Path::new("/etc/caramos/look"))
}

// ============================================================================
// 6. BẢO VỆ 15 GIÂY ("GIỮ GIAO DIỆN NÀY?") & LỊCH SỬ HOÀN TÁC 10 BƯỚC
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingLookGuard {
    pub since_epoch_secs: u64,
    pub target_name: String,
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn undo_file_path(home: &Path) -> PathBuf {
    home.join(".config/caramos/looks-undo.json")
}

fn history_dir_path(home: &Path) -> PathBuf {
    home.join(".config/caramos/look/history")
}

fn pending_file_path(home: &Path) -> PathBuf {
    home.join(".config/caramos/look/pending.json")
}

fn active_file_path(home: &Path) -> PathBuf {
    home.join(".config/caramos/active-look.json")
}

pub fn begin_pending_look(home: &Path, target_name: &str) -> Result<PendingLookGuard, String> {
    let guard = PendingLookGuard {
        since_epoch_secs: now_epoch_secs(),
        target_name: target_name.to_string(),
    };
    atomic_write_private_json(&pending_file_path(home), &guard)?;
    Ok(guard)
}

pub fn confirm_pending_look(home: &Path) {
    let _ = fs::remove_file(pending_file_path(home));
}

pub fn read_pending_look(home: &Path) -> Option<PendingLookGuard> {
    let raw = fs::read_to_string(pending_file_path(home)).ok()?;
    serde_json::from_str::<PendingLookGuard>(&raw).ok()
}

pub fn has_expired_pending_look(home: &Path, now_secs: u64, expire_secs: u64) -> bool {
    read_pending_look(home).is_some_and(|p| {
        p.since_epoch_secs > 0 && now_secs.saturating_sub(p.since_epoch_secs) >= expire_secs
    })
}

pub fn push_undo_history(home: &Path, snapshot: &LookProfile) -> Result<(), String> {
    atomic_write_private_json(&undo_file_path(home), snapshot)?;

    let hdir = history_dir_path(home);
    fs::create_dir_all(&hdir)
        .map_err(|e| format!("Không tạo thư mục lịch sử '{}': {}", hdir.display(), e))?;

    let mut entries = list_history_files(&hdir);
    let next_seq = entries
        .last()
        .and_then(|p| p.file_stem()?.to_str()?.parse::<u64>().ok())
        .unwrap_or(0)
        .saturating_add(1);
    let dest = hdir.join(format!("{:08}.json", next_seq));
    atomic_write_private_json(&dest, snapshot)?;
    entries.push(dest);

    while entries.len() > MAX_UNDO_HISTORY {
        if let Some(oldest) = entries.first() {
            let _ = fs::remove_file(oldest);
        }
        entries.remove(0);
    }
    Ok(())
}

fn list_history_files(hdir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(hdir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_file())
                && p.extension().and_then(|e| e.to_str()) == Some("json")
        })
        .collect();
    files.sort();
    files
}

pub fn undo_history_depth(home: &Path) -> usize {
    let count = list_history_files(&history_dir_path(home)).len();
    if count > 0 {
        count
    } else if fs::symlink_metadata(undo_file_path(home)).is_ok_and(|m| m.file_type().is_file()) {
        1
    } else {
        0
    }
}

pub fn pop_undo_history(home: &Path) -> Result<LookProfile, String> {
    let hdir = history_dir_path(home);
    let mut files = list_history_files(&hdir);
    if let Some(latest) = files.pop() {
        let profile = import_look_file(&latest)?;
        let _ = fs::remove_file(&latest);
        if let Some(prev) = files.last() {
            if let Ok(prev_prof) = import_look_file(prev) {
                let _ = atomic_write_private_json(&undo_file_path(home), &prev_prof);
            }
        } else {
            let _ = fs::remove_file(undo_file_path(home));
        }
        return Ok(profile);
    }

    let legacy = undo_file_path(home);
    let profile = import_look_file(&legacy)?;
    let _ = fs::remove_file(&legacy);
    Ok(profile)
}

fn atomic_write_private_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| format!("Không mã hóa được JSON phong cách: {}", e))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| format!("Không tạo được '{}': {}", parent.display(), e))?;
    let mut tmp = NamedTempFile::new_in(parent)
        .map_err(|e| format!("Không tạo được tệp tạm tại '{}': {}", parent.display(), e))?;
    tmp.write_all(&bytes)
        .map_err(|e| format!("Không ghi được tệp tạm '{}': {}", path.display(), e))?;
    tmp.as_file()
        .sync_all()
        .map_err(|e| format!("Không đồng bộ được '{}': {}", path.display(), e))?;
    #[cfg(unix)]
    {
        let _ = tmp
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o600));
    }
    tmp.persist(path)
        .map_err(|e| format!("Không lưu được '{}': {}", path.display(), e.error))?;
    Ok(())
}

fn atomic_write_text_file(path: &Path, text: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| format!("Không tạo được '{}': {}", parent.display(), e))?;
    let mut tmp = NamedTempFile::new_in(parent)
        .map_err(|e| format!("Không tạo được tệp tạm tại '{}': {}", parent.display(), e))?;
    tmp.write_all(text.as_bytes())
        .map_err(|e| format!("Không ghi được '{}': {}", path.display(), e))?;
    tmp.as_file()
        .sync_all()
        .map_err(|e| format!("Không đồng bộ được '{}': {}", path.display(), e))?;
    #[cfg(unix)]
    {
        let _ = tmp
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o644));
    }
    tmp.persist(path)
        .map_err(|e| format!("Không lưu được '{}': {}", path.display(), e.error))?;
    Ok(())
}

fn read_cmd_stdout(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    }
}

fn dconf_write_raw(key: &str, val: &str) {
    let _ = Command::new("dconf")
        .args(["write", key, val])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn xfconf_set_create(channel: &str, prop: &str, typ: &str, val: &str) {
    let _ = Command::new("xfconf-query")
        .args(["-c", channel, "-p", prop, "--create", "-t", typ, "-s", val])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn has_undo_look(home: &Path) -> bool {
    undo_history_depth(home) > 0
}

fn is_xfce_pos_code(raw: &str, code: &str) -> bool {
    let t = raw.trim();
    t == code
        || t.strip_prefix(code)
            .is_some_and(|rest| rest.starts_with(';'))
}

pub(crate) fn parse_xfce_look_edge(
    panel1_pos: &str,
    panel2_pos: &str,
) -> (PanelEdge, Option<String>) {
    // Khớp enum _SnapPosition của xfce4-panel:
    // 2=NE, 4=SE, 6=NW, 7=WC (left-center), 8=SW, 9=NC (top-center), 10=SC (bottom-center)
    if is_xfce_pos_code(panel2_pos, "p=7") {
        (PanelEdge::Left, None)
    } else if is_xfce_pos_code(panel2_pos, "p=9") {
        (PanelEdge::Top, None)
    } else if is_xfce_pos_code(panel2_pos, "p=10") && is_xfce_pos_code(panel1_pos, "p=6") {
        (PanelEdge::Bottom, Some("macos".to_string()))
    } else {
        (PanelEdge::Bottom, None)
    }
}

pub fn rewrite_dtp_json_map_with_primary(
    existing_raw: Option<&str>,
    primary_monitor: Option<&str>,
    new_val: serde_json::Value,
) -> String {
    let mut map = existing_raw
        .and_then(|raw| {
            let trimmed = raw.trim().trim_matches('\'');
            serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(trimmed).ok()
        })
        .unwrap_or_default();
    map.insert("0".to_string(), new_val.clone());
    if let Some(pm) = primary_monitor
        .map(|s| s.trim().trim_matches('\''))
        .filter(|s| !s.is_empty())
    {
        map.entry(pm.to_string()).or_insert_with(|| new_val.clone());
    }
    let keys: Vec<String> = map.keys().cloned().collect();
    for k in keys {
        map.insert(k, new_val.clone());
    }
    let json = serde_json::to_string(&serde_json::Value::Object(map))
        .unwrap_or_else(|_| format!("{{\"0\":{}}}", new_val));
    format!("'{}'", json)
}

#[cfg(test)]
pub(crate) fn rewrite_dtp_json_map(
    existing_raw: Option<&str>,
    new_val: serde_json::Value,
) -> String {
    rewrite_dtp_json_map_with_primary(existing_raw, None, new_val)
}

pub(crate) fn gnome_look_panel_metrics(profile: &LookProfile) -> (i32, i32, &'static str) {
    match profile.preset_id.as_deref() {
        Some("windows") | Some("unity") => (0, 0, "0.0"),
        Some("hyprland") => (6, 10, "0.0"),
        _ => (8, 12, "0.0"),
    }
}

fn read_dtp_first_str(key: &str) -> Option<String> {
    let raw = read_cmd_stdout("dconf", &["read", key])?;
    let trimmed = raw.trim().trim_matches('\'');
    if let Ok(map) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(trimmed) {
        if let Some(s) = map.values().find_map(|v| v.as_str()) {
            return Some(s.to_string());
        }
    }
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn read_dtp_first_size(key: &str) -> Option<i32> {
    let raw = read_cmd_stdout("dconf", &["read", key])?;
    let trimmed = raw.trim().trim_matches('\'');
    if let Ok(map) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(trimmed) {
        if let Some(n) = map.values().find_map(|v| v.as_i64()) {
            return Some(n as i32);
        }
    }
    trimmed.parse::<i32>().ok()
}

fn apply_gnome_look_panels(profile: &LookProfile, home: &Path) {
    let align_str = if profile.panel_align_left {
        "left\n"
    } else {
        "center\n"
    };
    let align_path = home.join(".config/caramos/panel-align");
    if let Some(parent) = align_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&align_path, align_str);

    let size = profile.panel_size.clamp(32, 64);
    set_panel_size(size);

    let edge_str = match profile.panel_edge {
        PanelEdge::Bottom => "BOTTOM",
        PanelEdge::Top => "TOP",
        PanelEdge::Left => "LEFT",
    };
    let pos_val = format!("'{}'", edge_str);
    let primary_monitor = read_cmd_stdout(
        "dconf",
        &[
            "read",
            "/org/gnome/shell/extensions/dash-to-panel/primary-monitor",
        ],
    );
    let existing_pos = read_cmd_stdout(
        "dconf",
        &[
            "read",
            "/org/gnome/shell/extensions/dash-to-panel/panel-positions",
        ],
    );
    let pos_map = rewrite_dtp_json_map_with_primary(
        existing_pos.as_deref(),
        primary_monitor.as_deref(),
        serde_json::json!(edge_str),
    );
    dconf_write_raw(
        "/org/gnome/shell/extensions/dash-to-panel/panel-position",
        &pos_val,
    );
    dconf_write_raw(
        "/org/gnome/shell/extensions/dash-to-panel/panel-positions",
        &pos_map,
    );

    let slug = profile.preset_id.as_deref().unwrap_or("caramos");
    let taskbar_pos = if profile.panel_edge == PanelEdge::Left || profile.panel_align_left {
        "stackedTL"
    } else {
        "centerMonitor"
    };
    // Hyprland đưa đồng hồ vào đảo giữa giống Waybar; Windows/macOS/CaramOS giữ taskbar giữa
    let elem_arr = if slug == "hyprland" {
        serde_json::json!([
            {"element": "showAppsButton", "visible": false, "position": "stackedTL"},
            {"element": "activitiesButton", "visible": false, "position": "stackedTL"},
            {"element": "leftBox", "visible": true, "position": "stackedTL"},
            {"element": "taskbar", "visible": true, "position": "stackedTL"},
            {"element": "dateMenu", "visible": true, "position": "centerMonitor"},
            {"element": "rightBox", "visible": true, "position": "stackedBR"},
            {"element": "systemMenu", "visible": true, "position": "stackedBR"},
            {"element": "centerBox", "visible": true, "position": "stackedBR"},
            {"element": "desktopButton", "visible": false, "position": "stackedBR"}
        ])
    } else {
        serde_json::json!([
            {"element": "showAppsButton", "visible": false, "position": "stackedTL"},
            {"element": "activitiesButton", "visible": false, "position": "stackedTL"},
            {"element": "leftBox", "visible": true, "position": "stackedTL"},
            {"element": "taskbar", "visible": true, "position": taskbar_pos},
            {"element": "rightBox", "visible": true, "position": "stackedBR"},
            {"element": "dateMenu", "visible": true, "position": "stackedBR"},
            {"element": "systemMenu", "visible": true, "position": "stackedBR"},
            {"element": "centerBox", "visible": true, "position": "stackedBR"},
            {"element": "desktopButton", "visible": false, "position": "stackedBR"}
        ])
    };
    let existing_elems = read_cmd_stdout(
        "dconf",
        &[
            "read",
            "/org/gnome/shell/extensions/dash-to-panel/panel-element-positions",
        ],
    );
    let elems_map = rewrite_dtp_json_map_with_primary(
        existing_elems.as_deref(),
        primary_monitor.as_deref(),
        elem_arr,
    );
    dconf_write_raw(
        "/org/gnome/shell/extensions/dash-to-panel/panel-element-positions",
        &elems_map,
    );

    let (tb_margin, side_margin, opacity_str) = gnome_look_panel_metrics(profile);
    dconf_write_raw(
        "/org/gnome/shell/extensions/dash-to-panel/panel-top-bottom-margins",
        &tb_margin.to_string(),
    );
    dconf_write_raw(
        "/org/gnome/shell/extensions/dash-to-panel/panel-side-margins",
        &side_margin.to_string(),
    );
    dconf_write_raw(
        "/org/gnome/shell/extensions/dash-to-panel/trans-use-custom-opacity",
        "true",
    );
    dconf_write_raw(
        "/org/gnome/shell/extensions/dash-to-panel/trans-panel-opacity",
        opacity_str,
    );
    dconf_write_raw(
        "/org/gnome/shell/extensions/dash-to-panel/intellihide",
        if profile.panel_intellihide {
            "true"
        } else {
            "false"
        },
    );

    // Đồng bộ dấu ứng dụng chạy & bố cục ArcMenu theo đúng phong cách
    let (dot_style, arc_layout, arc_radius, arc_border_w) = match slug {
        "macos" => ("'DOTS'", "'Launcher'", "24", "1"),
        "hyprland" => ("'SEGMENTED'", "'Runner'", "0", "2"),
        "windows" => ("'DASHES'", "'Eleven'", "8", "1"),
        "unity" => ("'SOLID'", "'Launcher'", "12", "1"),
        _ => ("'DOTS'", "'Eleven'", "20", "1"),
    };
    dconf_write_raw(
        "/org/gnome/shell/extensions/dash-to-panel/dot-style-focused",
        dot_style,
    );
    dconf_write_raw(
        "/org/gnome/shell/extensions/arcmenu/menu-layout",
        arc_layout,
    );
    dconf_write_raw(
        "/org/gnome/shell/extensions/arcmenu/menu-border-radius",
        arc_radius,
    );
    dconf_write_raw(
        "/org/gnome/shell/extensions/arcmenu/menu-border-width",
        arc_border_w,
    );

    set_ding_options(
        profile.show_desktop_icons,
        profile.show_desktop_icons,
        profile.show_desktop_icons,
        "standard",
    );
}

pub fn capture_current_look_profile(de: DesktopKind) -> LookProfile {
    let appearance = read_appearance_state(de);
    let panel = read_panel_and_window_state_for(de);

    if let Ok(raw) = fs::read_to_string(active_file_path(&user_home())) {
        if let Ok(mut saved) = serde_json::from_str::<LookProfile>(&raw) {
            saved.name = "Bản sao lưu trước đó".to_string();
            saved.dark_mode = appearance.is_dark;
            if is_valid_hex_color(&appearance.accent_hex) {
                saved.accent_hex = appearance.accent_hex.clone();
            }
            if let Ok(valid) = validate_look_profile(&saved) {
                return valid;
            }
        }
    }

    let (panel_edge, preset_id, panel_intellihide, show_desktop_icons) = match de {
        DesktopKind::Xfce => {
            let p1_pos = read_cmd_stdout(
                "xfconf-query",
                &["-c", "xfce4-panel", "-p", "/panels/panel-1/position"],
            )
            .unwrap_or_default();
            let p2_pos = read_cmd_stdout(
                "xfconf-query",
                &["-c", "xfce4-panel", "-p", "/panels/panel-2/position"],
            )
            .unwrap_or_default();
            let (edge, captured_preset) = parse_xfce_look_edge(&p1_pos, &p2_pos);
            let autohide = read_cmd_stdout(
                "xfconf-query",
                &[
                    "-c",
                    "xfce4-panel",
                    "-p",
                    "/panels/panel-2/autohide-behavior",
                ],
            )
            .map(|s| s.trim() == "1" || s.trim() == "2")
            .unwrap_or(false);
            let desktop_icons = read_cmd_stdout(
                "xfconf-query",
                &["-c", "xfce4-desktop", "-p", "/desktop-icons/style"],
            )
            .map(|s| s.trim() != "0")
            .unwrap_or(true);
            (edge, captured_preset, autohide, desktop_icons)
        }
        _ => {
            let pos_raw =
                read_dtp_first_str("/org/gnome/shell/extensions/dash-to-panel/panel-positions")
                    .or_else(|| {
                        read_dtp_first_str(
                            "/org/gnome/shell/extensions/dash-to-panel/panel-position",
                        )
                    })
                    .unwrap_or_default()
                    .to_ascii_uppercase();
            let edge = if pos_raw.contains("TOP") {
                PanelEdge::Top
            } else if pos_raw.contains("LEFT") {
                PanelEdge::Left
            } else {
                PanelEdge::Bottom
            };
            let intellihide = read_cmd_stdout(
                "dconf",
                &[
                    "read",
                    "/org/gnome/shell/extensions/dash-to-panel/intellihide",
                ],
            )
            .map(|s| s.trim() == "true")
            .unwrap_or(false);
            let tb = read_cmd_stdout(
                "dconf",
                &[
                    "read",
                    "/org/gnome/shell/extensions/dash-to-panel/panel-top-bottom-margins",
                ],
            )
            .and_then(|s| s.trim().parse::<i32>().ok());
            let active_preset = if tb == Some(0) {
                Some(if edge == PanelEdge::Left {
                    "unity".to_string()
                } else {
                    "windows".to_string()
                })
            } else {
                None
            };
            (
                edge,
                active_preset,
                intellihide,
                panel.ding_show_home || panel.ding_show_trash || panel.ding_show_volumes,
            )
        }
    };

    let captured_size = match de {
        DesktopKind::Xfce => panel.panel_size.clamp(32, 64),
        _ => read_dtp_first_size("/org/gnome/shell/extensions/dash-to-panel/panel-sizes")
            .unwrap_or(panel.panel_size)
            .clamp(32, 64),
    };

    let mut base = preset_id
        .as_deref()
        .and_then(LookPresetId::from_slug)
        .map(|id| preset_profile(id, appearance.is_dark))
        .unwrap_or_else(|| preset_profile(LookPresetId::CaramOs, appearance.is_dark));
    base.name = "Bản sao lưu trước đó".to_string();
    base.preset_id = preset_id;
    base.dark_mode = appearance.is_dark;
    base.accent_hex = if is_valid_hex_color(&appearance.accent_hex) {
        appearance.accent_hex
    } else {
        "#1f4f32".to_string()
    };
    base.panel_edge = panel_edge;
    base.panel_align_left = panel.panel_align_left;
    base.panel_size = captured_size;
    base.panel_intellihide = panel_intellihide;
    base.buttons_left = panel.buttons_left;
    base.hot_corners = panel.enable_hot_corners;
    base.show_desktop_icons = show_desktop_icons;
    base
}

fn apply_xfce_look_panels(profile: &LookProfile) {
    let size_s = profile.panel_size.clamp(32, 64).to_string();
    let autohide_s = if profile.panel_intellihide { "1" } else { "0" };

    for pid in [1, 2, 3] {
        xfconf_set_create(
            "xfce4-panel",
            &format!("/panels/panel-{}/mode", pid),
            "uint",
            "0",
        );
        xfconf_set_create(
            "xfce4-panel",
            &format!("/panels/panel-{}/autohide-behavior", pid),
            "uint",
            "0",
        );
        xfconf_set_create(
            "xfce4-panel",
            &format!("/panels/panel-{}/size", pid),
            "uint",
            &size_s,
        );
    }

    let is_macos = profile.preset_id.as_deref() == Some("macos");
    match profile.panel_edge {
        PanelEdge::Bottom if is_macos => {
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-1/position",
                "string",
                "p=6;x=0;y=0",
            );
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-2/position",
                "string",
                "p=10;x=0;y=0",
            );
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-2/autohide-behavior",
                "uint",
                autohide_s,
            );
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-3/position",
                "string",
                "p=2;x=0;y=0",
            );
        }
        PanelEdge::Bottom => {
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-1/position",
                "string",
                "p=8;x=0;y=0",
            );
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-2/position",
                "string",
                "p=10;x=0;y=0",
            );
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-2/autohide-behavior",
                "uint",
                autohide_s,
            );
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-3/position",
                "string",
                "p=4;x=0;y=0",
            );
        }
        PanelEdge::Top => {
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-1/position",
                "string",
                "p=6;x=0;y=0",
            );
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-2/position",
                "string",
                "p=9;x=0;y=0",
            );
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-2/autohide-behavior",
                "uint",
                autohide_s,
            );
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-3/position",
                "string",
                "p=2;x=0;y=0",
            );
        }
        PanelEdge::Left => {
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-1/position",
                "string",
                "p=6;x=0;y=0",
            );
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-2/position",
                "string",
                "p=7;x=0;y=0",
            );
            xfconf_set_create("xfce4-panel", "/panels/panel-2/mode", "uint", "1");
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-2/autohide-behavior",
                "uint",
                autohide_s,
            );
            xfconf_set_create(
                "xfce4-panel",
                "/panels/panel-3/position",
                "string",
                "p=2;x=0;y=0",
            );
        }
    }

    xfconf_set_create(
        "xfce4-desktop",
        "/desktop-icons/style",
        "int",
        if profile.show_desktop_icons { "2" } else { "0" },
    );
}

pub fn apply_look_profile(
    profile: &LookProfile,
    de: DesktopKind,
    save_undo: bool,
) -> Result<(), String> {
    let valid = validate_look_profile(profile)?;
    let sys_state = read_system_look_state();
    if sys_state.locked {
        return Err(
            "Quản trị viên đã khóa giao diện chung cho mọi tài khoản trên máy này.".to_string(),
        );
    }

    let home = user_home();
    if save_undo {
        let snapshot = capture_current_look_profile(de);
        push_undo_history(&home, &snapshot)?;
    }

    apply_dark_mode(valid.dark_mode);
    apply_accent_color(&valid.accent_hex)?;
    set_window_behavior(de, valid.buttons_left, true, valid.hot_corners);

    // Sinh bộ 9-slice Liquid Glass SVG & shell-look.css nạp nóng vào GNOME Shell + GTK4/GTK3
    let glass_dir = home.join(".config/caramos/look/glass");
    write_tahoe_glass_assets(&glass_dir)?;
    let shell_look_css = render_shell_look_css(&valid, &glass_dir);
    atomic_write_text_file(
        &home.join(".config/caramos/look/shell-look.css"),
        &shell_look_css,
    )?;

    let is_xfce = de == DesktopKind::Xfce;
    let gtk4_css = render_gtk_look_css(&valid, true, is_xfce);
    let gtk3_css = render_gtk_look_css(&valid, false, is_xfce);
    atomic_write_text_file(&home.join(".config/gtk-4.0/gtk.css"), &gtk4_css)?;
    atomic_write_text_file(&home.join(".config/gtk-3.0/gtk.css"), &gtk3_css)?;

    match de {
        DesktopKind::Xfce => {
            apply_xfce_look_panels(&valid);
        }
        _ => {
            apply_gnome_look_panels(&valid, &home);
        }
    }

    atomic_write_private_json(&active_file_path(&home), &valid)?;
    Ok(())
}

pub fn undo_last_look(de: DesktopKind) -> Result<LookProfile, String> {
    let home = user_home();
    let profile = pop_undo_history(&home)?;
    confirm_pending_look(&home);
    apply_look_profile(&profile, de, false)?;
    Ok(profile)
}

pub fn undo_pending_if_present(de: DesktopKind) -> Result<Option<LookProfile>, String> {
    let home = user_home();
    if read_pending_look(&home).is_none() {
        return Ok(None);
    }
    let restored = undo_last_look(de)?;
    Ok(Some(restored))
}

pub fn export_look_file(path: &Path, profile: &LookProfile) -> Result<(), String> {
    let valid = validate_look_profile(profile)?;
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err("Từ chối ghi đè lên liên kết tượng trưng (symlink).".to_string());
        }
    }
    atomic_write_private_json(path, &valid)
}

pub fn import_look_file(path: &Path) -> Result<LookProfile, String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("Không kiểm tra được tệp '{}': {}", path.display(), e))?;
    if !meta.file_type().is_file() {
        return Err(
            "Tệp .caramos-look phải là tệp thường (không phải symlink/thư mục).".to_string(),
        );
    }
    if meta.len() > MAX_LOOK_FILE_BYTES {
        return Err("Tệp .caramos-look vượt quá giới hạn an toàn 64 KiB.".to_string());
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Không đọc được tệp '{}': {}", path.display(), e))?;
    let parsed: LookProfile = serde_json::from_str(&raw)
        .map_err(|e| format!("Định dạng JSON .caramos-look không hợp lệ: {}", e))?;
    validate_look_profile(&parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_xfce_look_edge_distinguishes_all_presets_without_p1_p10_collision() {
        assert_eq!(
            parse_xfce_look_edge("p=8;x=0;y=0", "p=10;x=0;y=0"),
            (PanelEdge::Bottom, None)
        );
        assert_eq!(
            parse_xfce_look_edge("p=6;x=0;y=0", "p=10;x=0;y=0"),
            (PanelEdge::Bottom, Some("macos".to_string()))
        );
        assert_eq!(
            parse_xfce_look_edge("p=6;x=0;y=0", "p=9;x=0;y=0"),
            (PanelEdge::Top, None)
        );
        assert_eq!(
            parse_xfce_look_edge("p=6;x=0;y=0", "p=7;x=0;y=0"),
            (PanelEdge::Left, None)
        );
        assert_eq!(
            parse_xfce_look_edge("p=10;x=0;y=0", "p=10;x=0;y=0"),
            (PanelEdge::Bottom, None)
        );
    }

    #[test]
    fn rewrite_dtp_json_map_updates_all_monitor_keys_and_metrics() {
        let updated = rewrite_dtp_json_map(
            Some("'{\"0\":\"BOTTOM\",\"HDMI-1\":\"BOTTOM\",\"eDP-1\":\"BOTTOM\"}'"),
            serde_json::json!("TOP"),
        );
        assert!(updated.starts_with('\'') && updated.ends_with('\''));
        assert!(updated.contains("\"0\":\"TOP\""));
        assert!(updated.contains("\"HDMI-1\":\"TOP\""));
        assert!(updated.contains("\"eDP-1\":\"TOP\""));

        let fallback = rewrite_dtp_json_map(None, serde_json::json!(34));
        assert_eq!(fallback, "'{\"0\":34}'");

        assert_eq!(
            gnome_look_panel_metrics(&preset_profile(LookPresetId::Windows, false)),
            (0, 0, "0.0")
        );
        assert_eq!(
            gnome_look_panel_metrics(&preset_profile(LookPresetId::Unity, true)),
            (0, 0, "0.0")
        );
        assert_eq!(
            gnome_look_panel_metrics(&preset_profile(LookPresetId::Hyprland, true)),
            (6, 10, "0.0")
        );
        assert_eq!(
            gnome_look_panel_metrics(&preset_profile(LookPresetId::CaramOs, false)),
            (8, 12, "0.0")
        );
    }
}
