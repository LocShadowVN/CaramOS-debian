//! Trình sinh biến môi trường đồ họa thuần Rust cho `systemd --user` (`60-caramos-graphics`)
//! và lệnh chẩn đoán `caramos-ui graphics-env [--json]`.
//!
//! Ngăn triệt để lỗi treo cứng phiên GNOME 48 Wayland khi mở Trình quản lý tệp tin (Nautilus)
//! hoặc các ứng dụng GTK 4.18 trên máy BIOS cũ / RAM ≤ 8.5 GiB / iGPU đời cũ (`i915` BIOS,
//! `nouveau`, `radeon`, `simpledrm`, `nomodeset`) — nơi backend Vulkan/NGL mặc định của GTK4
//! có thể khóa cứng bộ ghép hình Wayland/Mutter hoặc tràn VRAM/RAM trên USB Live.

use crate::CaramUiError;
use serde::Serialize;
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::Path;

/// Các trình điều khiển DRM hiện đại đủ ổn định cho GTK4 Vulkan/NGL trên máy UEFI > 8.5 GiB RAM.
/// Cố ý loại trừ `nouveau` và `radeon` (driver nhân đời cũ dễ treo phiên Wayland với GTK 4.18).
const MODERN_HARDWARE_GPU_DRIVERS: &[&str] = &["i915", "xe", "amdgpu", "nvidia"];
const LEGACY_UNSTABLE_GPU_DRIVERS: &[&str] = &["nouveau", "radeon"];
const CAIRO_MEMORY_THRESHOLD_KIB: u64 = 8 * 1024 * 1024 + 512 * 1024;
const LOW_RAM_LIVE_KIB: u64 = 4 * 1024 * 1024 + 512 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct GraphicsEnvProbe {
    pub existing_gsk_renderer: Option<String>,
    pub existing_gdk_disable: Option<String>,
    pub existing_qt_quick_backend: Option<String>,
    pub existing_libgl_dri3_disable: Option<String>,
    pub existing_clutter_paint: Option<String>,
    pub existing_mutter_kms_mode: Option<String>,
    pub existing_mutter_kms_thread: Option<String>,
    pub drm_drivers: BTreeSet<String>,
    pub mem_total_kib: Option<u64>,
    pub is_uefi: bool,
    pub is_live: bool,
    pub has_nomodeset: bool,
    pub has_safemode: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GraphicsEnvDecision {
    pub env_vars: Vec<(String, String)>,
    pub reason: String,
}

fn non_empty_env(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

pub fn parse_mem_total_kib(meminfo: &str) -> Option<u64> {
    for line in meminfo.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            return rest.split_whitespace().next()?.parse::<u64>().ok();
        }
    }
    None
}

pub fn detect_drm_drivers_in(drm_dir: &Path) -> BTreeSet<String> {
    let mut drivers = BTreeSet::new();
    let Ok(rd) = fs::read_dir(drm_dir) else {
        return drivers;
    };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(rest) = name.strip_prefix("card") else {
            continue;
        };
        if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Ok(resolved) = fs::canonicalize(entry.path().join("device/driver")) {
            if let Some(drv) = resolved.file_name().and_then(|n| n.to_str()) {
                drivers.insert(drv.to_string());
            }
        }
    }
    drivers
}

pub fn probe_host_graphics() -> GraphicsEnvProbe {
    let cmdline = fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let tokens: Vec<&str> = cmdline.split_whitespace().collect();
    let is_live = Path::new("/run/live/medium").exists()
        || Path::new("/lib/live/mount/medium").exists()
        || tokens.contains(&"boot=live");
    let has_nomodeset = tokens
        .iter()
        .any(|t| *t == "nomodeset" || *t == "i915.modeset=0" || *t == "nouveau.modeset=0");
    let has_safemode = tokens
        .iter()
        .any(|t| *t == "caramos.safemode=1" || *t == "caramos.lowram=1");
    let mem_total_kib = fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| parse_mem_total_kib(&s));

    GraphicsEnvProbe {
        existing_gsk_renderer: non_empty_env("GSK_RENDERER"),
        existing_gdk_disable: non_empty_env("GDK_DISABLE"),
        existing_qt_quick_backend: non_empty_env("QT_QUICK_BACKEND"),
        existing_libgl_dri3_disable: non_empty_env("LIBGL_DRI3_DISABLE"),
        existing_clutter_paint: non_empty_env("CLUTTER_PAINT"),
        existing_mutter_kms_mode: non_empty_env("MUTTER_DEBUG_FORCE_KMS_MODE"),
        existing_mutter_kms_thread: non_empty_env("MUTTER_DEBUG_KMS_THREAD_TYPE"),
        drm_drivers: detect_drm_drivers_in(Path::new("/sys/class/drm")),
        mem_total_kib,
        is_uefi: Path::new("/sys/firmware/efi").is_dir(),
        is_live,
        has_nomodeset,
        has_safemode,
    }
}

/// Xác định máy Live Desktop nên khởi động bằng phiên GNOME Xorg thay vì Wayland để tránh đơ cứng
/// trên máy BIOS cũ / không có GPU hiện đại / `nomodeset` / `caramos.safemode=1`.
/// Máy UEFI GPU hiện đại và QEMU `virtio_gpu` vẫn giữ mặc định Wayland.
pub fn should_prefer_xorg_for_live(probe: &GraphicsEnvProbe) -> bool {
    let has_modern_hw_gpu = probe
        .drm_drivers
        .iter()
        .any(|d| MODERN_HARDWARE_GPU_DRIVERS.contains(&d.as_str()));
    let has_legacy_unstable_gpu = probe
        .drm_drivers
        .iter()
        .any(|d| LEGACY_UNSTABLE_GPU_DRIVERS.contains(&d.as_str()));
    let has_virtio_gpu = probe.drm_drivers.contains("virtio_gpu");

    probe.has_nomodeset
        || probe.has_safemode
        || has_legacy_unstable_gpu
        || (!probe.is_uefi && !has_modern_hw_gpu && !has_virtio_gpu)
}

pub fn compute_graphics_env(probe: &GraphicsEnvProbe) -> GraphicsEnvDecision {
    let has_modern_hw_gpu = probe
        .drm_drivers
        .iter()
        .any(|d| MODERN_HARDWARE_GPU_DRIVERS.contains(&d.as_str()));
    let has_legacy_unstable_gpu = probe
        .drm_drivers
        .iter()
        .any(|d| LEGACY_UNSTABLE_GPU_DRIVERS.contains(&d.as_str()));
    let has_virtio_gpu = probe.drm_drivers.contains("virtio_gpu");
    let low_ram = probe
        .mem_total_kib
        .is_some_and(|kib| kib <= CAIRO_MEMORY_THRESHOLD_KIB);
    let low_ram_4gb = probe
        .mem_total_kib
        .is_some_and(|kib| kib <= LOW_RAM_LIVE_KIB);
    let legacy_bios_intel = !probe.is_uefi && probe.drm_drivers.contains("i915");

    let reason = if probe.has_nomodeset {
        Some("Khởi động ở chế độ tương thích nomodeset (không có tăng tốc GPU phần cứng)")
    } else if probe.has_safemode {
        Some("Khởi động ở chế độ An toàn CaramOS (BIOS cũ / RAM yếu) — ép Cairo/Mutter an toàn & tắt Vulkan")
    } else if has_legacy_unstable_gpu {
        Some("Phát hiện driver đồ họa đời cũ (nouveau/radeon) — ép GTK4 Cairo & tắt Vulkan để tránh treo phiên Wayland")
    } else if !has_modern_hw_gpu {
        Some("Không có driver GPU hiện đại (simpledrm/VM/VESA) — dùng GTK4 Cairo và tắt Vulkan")
    } else if legacy_bios_intel {
        Some("Máy BIOS truyền thống dùng Intel i915 — ép GTK4 Cairo & tắt Vulkan để tránh kẹt khung hình Nautilus/Wayland")
    } else if low_ram {
        Some("Bộ nhớ RAM ≤ 8.5 GiB — dùng GTK4 Cairo & tắt Vulkan để giảm RAM nền và giữ ổn định phiên Live/Desktop")
    } else {
        None
    };

    let mut env_vars: Vec<(String, String)> = Vec::new();
    let Some(reason_str) = reason else {
        return GraphicsEnvDecision {
            env_vars,
            reason: "Máy UEFI > 8.5 GiB RAM với GPU hiện đại — giữ nguyên tăng tốc phần cứng GTK4"
                .to_string(),
        };
    };

    if probe.existing_gsk_renderer.is_none() {
        env_vars.push(("GSK_RENDERER".to_string(), "cairo".to_string()));
    }
    if probe.existing_gdk_disable.is_none() {
        env_vars.push(("GDK_DISABLE".to_string(), "vulkan".to_string()));
    }

    // Bảo vệ Mutter 48 frame scheduler trên GPU đời cũ / BIOS cũ / Live ≤ 4.5 GiB
    let need_clutter_guard = probe.has_nomodeset
        || probe.has_safemode
        || has_legacy_unstable_gpu
        || legacy_bios_intel
        || !has_modern_hw_gpu
        || (probe.is_live && low_ram_4gb);
    if need_clutter_guard && probe.existing_clutter_paint.is_none() {
        env_vars.push((
            "CLUTTER_PAINT".to_string(),
            "disable-dynamic-max-render-time".to_string(),
        ));
    }

    // Ngăn treo atomic KMS và luồng KMS RT trên Legacy BIOS / GPU đời cũ / nomodeset / safemode
    let need_kms_guard =
        probe.has_nomodeset || probe.has_safemode || has_legacy_unstable_gpu || !probe.is_uefi;
    if need_kms_guard {
        if probe.existing_mutter_kms_mode.is_none() {
            env_vars.push((
                "MUTTER_DEBUG_FORCE_KMS_MODE".to_string(),
                "simple".to_string(),
            ));
        }
        if probe.existing_mutter_kms_thread.is_none() {
            env_vars.push((
                "MUTTER_DEBUG_KMS_THREAD_TYPE".to_string(),
                "user".to_string(),
            ));
        }
    }

    // Bảo vệ Qt6 QML (Calamares) & XWayland DRI3 khỏi đứng khung hình trên BIOS cũ / Live 4 GB / GPU cũ.
    let need_qt_software = probe.has_nomodeset
        || probe.has_safemode
        || !probe.is_uefi
        || has_legacy_unstable_gpu
        || (probe.is_live && low_ram_4gb)
        || (!has_modern_hw_gpu && !has_virtio_gpu);
    if need_qt_software && probe.existing_qt_quick_backend.is_none() {
        env_vars.push(("QT_QUICK_BACKEND".to_string(), "software".to_string()));
    }
    if (probe.has_nomodeset || probe.has_safemode || has_legacy_unstable_gpu)
        && probe.existing_libgl_dri3_disable.is_none()
    {
        env_vars.push(("LIBGL_DRI3_DISABLE".to_string(), "1".to_string()));
    }

    GraphicsEnvDecision {
        env_vars,
        reason: reason_str.to_string(),
    }
}

/// Chạy ở chế độ `systemd.environment-generator(7)`: chỉ xuất các dòng `KEY=VALUE` ra stdout.
pub fn run_systemd_env_generator() -> Result<(), CaramUiError> {
    let probe = probe_host_graphics();
    let decision = compute_graphics_env(&probe);
    for (k, v) in decision.env_vars {
        println!("{}={}", k, v);
    }
    Ok(())
}

/// Chạy lệnh CLI `caramos-ui graphics-env [--json]` phục vụ chẩn đoán & kiểm thử.
pub fn run_graphics_env_command(json: bool) -> Result<(), CaramUiError> {
    let probe = probe_host_graphics();
    let decision = compute_graphics_env(&probe);
    if json {
        #[derive(Serialize)]
        struct Report {
            probe: GraphicsEnvProbe,
            decision: GraphicsEnvDecision,
        }
        let body = serde_json::to_string_pretty(&Report { probe, decision }).map_err(|e| {
            CaramUiError::InvalidArgs(format!("Không thể mã hóa JSON graphics-env: {}", e))
        })?;
        println!("{}", body);
    } else {
        for (k, v) in &decision.env_vars {
            println!("{}={}", k, v);
        }
        eprintln!("# {}", decision.reason);
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn mk_probe(
        drivers: &[&str],
        ram_gib: u64,
        is_uefi: bool,
        has_nomodeset: bool,
    ) -> GraphicsEnvProbe {
        GraphicsEnvProbe {
            existing_gsk_renderer: None,
            existing_gdk_disable: None,
            existing_qt_quick_backend: None,
            existing_libgl_dri3_disable: None,
            existing_clutter_paint: None,
            existing_mutter_kms_mode: None,
            existing_mutter_kms_thread: None,
            drm_drivers: drivers.iter().map(|s| s.to_string()).collect(),
            mem_total_kib: Some(ram_gib * 1024 * 1024),
            is_uefi,
            is_live: true,
            has_nomodeset,
            has_safemode: false,
        }
    }

    #[test]
    fn legacy_bios_4gb_intel_forces_cairo_and_disables_vulkan() {
        let dec = compute_graphics_env(&mk_probe(&["i915"], 4, false, false));
        assert!(dec
            .env_vars
            .contains(&("GSK_RENDERER".to_string(), "cairo".to_string())));
        assert!(dec
            .env_vars
            .contains(&("GDK_DISABLE".to_string(), "vulkan".to_string())));
    }

    #[test]
    fn legacy_bios_16gb_intel_still_guards_old_i915() {
        let dec = compute_graphics_env(&mk_probe(&["i915"], 16, false, false));
        assert!(dec
            .env_vars
            .contains(&("GSK_RENDERER".to_string(), "cairo".to_string())));
        assert!(dec
            .env_vars
            .contains(&("GDK_DISABLE".to_string(), "vulkan".to_string())));
    }

    #[test]
    fn nouveau_and_radeon_always_disable_vulkan_and_dri3() {
        for drv in ["nouveau", "radeon"] {
            let dec = compute_graphics_env(&mk_probe(&[drv], 16, true, false));
            assert!(dec
                .env_vars
                .contains(&("GSK_RENDERER".to_string(), "cairo".to_string())));
            assert!(dec
                .env_vars
                .contains(&("GDK_DISABLE".to_string(), "vulkan".to_string())));
            assert!(dec
                .env_vars
                .contains(&("LIBGL_DRI3_DISABLE".to_string(), "1".to_string())));
        }
    }

    #[test]
    fn nomodeset_sets_cairo_no_vulkan_and_qt_software() {
        let dec = compute_graphics_env(&mk_probe(&["simpledrm"], 4, false, true));
        assert!(dec
            .env_vars
            .contains(&("GSK_RENDERER".to_string(), "cairo".to_string())));
        assert!(dec
            .env_vars
            .contains(&("GDK_DISABLE".to_string(), "vulkan".to_string())));
        assert!(dec
            .env_vars
            .contains(&("QT_QUICK_BACKEND".to_string(), "software".to_string())));
        assert!(dec
            .env_vars
            .contains(&("LIBGL_DRI3_DISABLE".to_string(), "1".to_string())));
    }

    #[test]
    fn modern_uefi_16gb_amdgpu_keeps_hardware_acceleration() {
        let dec = compute_graphics_env(&mk_probe(&["amdgpu"], 16, true, false));
        assert!(dec.env_vars.is_empty());
    }

    #[test]
    fn respects_existing_user_override() {
        let mut probe = mk_probe(&["i915"], 4, false, false);
        probe.existing_gsk_renderer = Some("ngl".to_string());
        let dec = compute_graphics_env(&probe);
        assert!(!dec.env_vars.iter().any(|(k, _)| k == "GSK_RENDERER"));
        assert!(dec
            .env_vars
            .contains(&("GDK_DISABLE".to_string(), "vulkan".to_string())));
    }

    #[test]
    fn legacy_bios_4gb_and_hardware_diversity_60k_matrix() {
        let driver_combos: &[&[&str]] = &[
            &[],
            &["simpledrm"],
            &["efifb"],
            &["vesafb"],
            &["i915"],
            &["xe"],
            &["amdgpu"],
            &["nvidia"],
            &["nouveau"],
            &["radeon"],
            &["virtio_gpu"],
            &["i915", "nouveau"],
        ];
        let ram_levels: &[u64] = &[1, 2, 3, 4, 5, 6, 8, 9, 16, 32, 64];
        let mut tested = 0usize;

        for combo in driver_combos {
            for &ram_gib in ram_levels {
                for &is_uefi in &[false, true] {
                    for &is_live in &[false, true] {
                        for &has_nomodeset in &[false, true] {
                            for &has_safemode in &[false, true] {
                                for override_mask in 0u8..29u8 {
                                    let mut p = mk_probe(combo, ram_gib, is_uefi, has_nomodeset);
                                    p.is_live = is_live;
                                    p.has_safemode = has_safemode;
                                    if override_mask & 1 != 0 {
                                        p.existing_gsk_renderer = Some("ngl".to_string());
                                    }
                                    if override_mask & 2 != 0 {
                                        p.existing_gdk_disable = Some("gl".to_string());
                                    }
                                    if override_mask & 4 != 0 {
                                        p.existing_clutter_paint = Some("custom".to_string());
                                    }
                                    if override_mask & 8 != 0 {
                                        p.existing_mutter_kms_mode = Some("atomic".to_string());
                                    }
                                    if override_mask & 16 != 0 {
                                        p.existing_qt_quick_backend = Some("rhi".to_string());
                                    }

                                    let dec = compute_graphics_env(&p);
                                    let xorg = should_prefer_xorg_for_live(&p);
                                    let has_modern = combo
                                        .iter()
                                        .any(|d| matches!(*d, "i915" | "xe" | "amdgpu" | "nvidia"));
                                    let has_legacy =
                                        combo.iter().any(|d| matches!(*d, "nouveau" | "radeon"));
                                    let has_virtio = combo.contains(&"virtio_gpu");

                                    if has_nomodeset || has_safemode || has_legacy {
                                        assert!(xorg, "expected xorg for {:?}", p);
                                        if p.existing_mutter_kms_mode.is_none() {
                                            assert!(dec.env_vars.contains(&(
                                                "MUTTER_DEBUG_FORCE_KMS_MODE".to_string(),
                                                "simple".to_string()
                                            )));
                                        }
                                        if p.existing_clutter_paint.is_none() {
                                            assert!(dec.env_vars.contains(&(
                                                "CLUTTER_PAINT".to_string(),
                                                "disable-dynamic-max-render-time".to_string()
                                            )));
                                        }
                                    }
                                    if is_uefi
                                        && !has_nomodeset
                                        && !has_safemode
                                        && !has_legacy
                                        && has_modern
                                        && ram_gib >= 9
                                    {
                                        assert!(dec.env_vars.is_empty());
                                        assert!(!xorg);
                                    }
                                    if is_uefi
                                        && !has_nomodeset
                                        && !has_safemode
                                        && !has_legacy
                                        && has_virtio
                                    {
                                        assert!(!xorg);
                                    }
                                    if !is_uefi
                                        && !has_modern
                                        && !has_virtio
                                        && !has_nomodeset
                                        && !has_safemode
                                    {
                                        assert!(xorg);
                                    }
                                    if !is_uefi && ram_gib <= 4 && is_live {
                                        if p.existing_qt_quick_backend.is_none() {
                                            assert!(dec.env_vars.contains(&(
                                                "QT_QUICK_BACKEND".to_string(),
                                                "software".to_string()
                                            )));
                                        }
                                        if p.existing_clutter_paint.is_none() {
                                            assert!(dec.env_vars.contains(&(
                                                "CLUTTER_PAINT".to_string(),
                                                "disable-dynamic-max-render-time".to_string()
                                            )));
                                        }
                                    }
                                    tested += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(tested >= 60_000, "only tested {tested} permutations");
    }
}
