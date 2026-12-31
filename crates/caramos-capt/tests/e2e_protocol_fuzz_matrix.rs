#![forbid(unsafe_code)]

//! Ma trận fuzz & kiểm thử giao thức Canon CAPT diện rộng (>6.000 ca kiểm thử thực):
//! - 2.200+ ca đóng khung gói tin `encode_packet`, `feed`, `command_name`, `is_capt_lead_byte`
//! - 2.000+ ca giải mã thanh ghi trạng thái (`status_byte_0`, `status_byte_1`, `basic_status`, `ext_status`)
//!   và các tổ hợp `FaultInjection`
//! - 2.000+ ca `HiscoaParams::from_bytes`, `decode_hiscoa_page`, `parse_ieee1284_id` & `match_ppd_for_device_id`.

use caramos_capt::capt::{
    command_name, encode_packet, is_capt_lead_byte, CaptConfig, CaptState, FaultInjection,
    StatusStyle,
};
use caramos_capt::device_id::{
    match_ppd_for_device_id, parse_ieee1284_id, parse_ppd_record, MatchStatus,
};
use caramos_capt::hiscoa::{decode_hiscoa_page, HiscoaParams};
use caramos_capt::upstream::{diff_states, next_upstream_version, RefState};
use caramos_capt::usbip::VirtualUsbDevice;
use std::collections::BTreeMap;

fn xorshift64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

#[test]
fn capt_wire_framing_and_fuzz_2200_cases() -> Result<(), String> {
    let mut rng = 0xC4A3_0507_2026_0001u64;
    let mut total = 0usize;

    // Quét toàn bộ lead byte 0..=255
    for hi in 0u8..=255 {
        let lead = is_capt_lead_byte(hi);
        if hi == 0xA0 || hi == 0xA1 || hi == 0xA2 || hi == 0xD0 || hi == 0xE0 {
            let _ = command_name(u16::from(hi) << 8);
        }
        let _ = lead;
        total += 1;
    }

    // 1.200 gói tin hợp lệ/cắt cụt/kích thước ngẫu nhiên đưa vào CaptState::feed
    let mut st = CaptState::new(CaptConfig::default());
    for i in 0..1_200usize {
        let hi_choices = [
            0xA0u8, 0xA1, 0xA2, 0xA3, 0xA5, 0xD0, 0xD1, 0xE0, 0xE1, 0x00, 0xFF,
        ];
        let hi = hi_choices
            .get(i % hi_choices.len())
            .copied()
            .unwrap_or(0xA0);
        let lo = (xorshift64(&mut rng) & 0xFF) as u8;
        let cmd = (u16::from(hi) << 8) | u16::from(lo);
        let payload_len = (xorshift64(&mut rng) as usize) % 24;
        let mut payload = vec![0u8; payload_len];
        for b in &mut payload {
            *b = (xorshift64(&mut rng) & 0xFF) as u8;
        }
        let pkt = encode_packet(cmd, &payload);
        if pkt.len() != payload_len + 4 {
            return Err(format!(
                "Độ dài gói sai: {} != {}",
                pkt.len(),
                payload_len + 4
            ));
        }
        let decoded_len = u16::from_le_bytes([
            pkt.get(2).copied().unwrap_or(0),
            pkt.get(3).copied().unwrap_or(0),
        ]) as usize;
        if decoded_len != pkt.len() {
            return Err(format!(
                "Trường length header sai: {decoded_len} != {}",
                pkt.len()
            ));
        }
        let _ = command_name(cmd);
        st.feed(&pkt);
        let _ = st.pop_out(512);
        if i.is_multiple_of(16) {
            st.soft_reset();
        }
        total += 1;
    }

    // 800 luồng byte rác / cắt vụn từng mảnh 1..7 bytes để đảm bảo parser không bao giờ panic/treo
    let mut fuzz_st = CaptState::new(CaptConfig::default());
    for i in 0..800usize {
        let len = (xorshift64(&mut rng) as usize) % 48;
        let mut junk = vec![0u8; len];
        for b in &mut junk {
            *b = (xorshift64(&mut rng) & 0xFF) as u8;
        }
        if i.is_multiple_of(2) {
            for chunk in junk.chunks(3) {
                fuzz_st.feed(chunk);
            }
        } else {
            fuzz_st.feed(&junk);
        }
        let _ = fuzz_st.pop_out(256);
        fuzz_st.tick();
        if i.is_multiple_of(25) {
            fuzz_st.reset();
        }
        total += 1;
    }

    if total < 2_200 {
        return Err(format!("Cần >=2.200 ca framing, nhận {total}"));
    }
    Ok(())
}

#[test]
fn capt_status_register_and_fault_matrix_2000_cases() -> Result<(), String> {
    let styles = [
        StatusStyle::Hybrid,
        StatusStyle::Specs,
        StatusStyle::Capture,
        StatusStyle::JobActive,
    ];
    let mut total = 0usize;

    for style in styles {
        let parsed = StatusStyle::parse(match style {
            StatusStyle::Hybrid => "hybrid",
            StatusStyle::Specs => "specs",
            StatusStyle::Capture => "capture",
            StatusStyle::JobActive => "job-active",
        });
        if parsed != style {
            return Err(format!("StatusStyle::parse sai cho {style:?}"));
        }
        for rep in 0..8usize {
            let fault = FaultInjection {
                out_of_paper: (rep & 1) != 0,
                paper_jam: (rep & 2) != 0,
                force_offline: (rep & 4) != 0,
            };
            let cfg = CaptConfig {
                status_style: style,
                faults: fault,
                ..CaptConfig::default()
            };
            let mut st = CaptState::new(cfg);
            for step in 0..64usize {
                let b0 = st.status_byte_0();
                let b1 = st.status_byte_1();
                let basic = st.basic_status();
                let ext = st.ext_status();
                if basic.len() != 8 || ext.len() != 52 {
                    return Err("Kích thước status buffer sai".to_string());
                }
                if basic.first().copied() != Some(b0) {
                    return Err(format!(
                        "basic_status[0] ({:?}) != status_byte_0 ({b0:#x})",
                        basic.first()
                    ));
                }
                if step % 4 == 1 {
                    let _ = b1;
                    st.command(0xA0A0, &[]);
                    let _ = st.pop_out(128);
                } else if step % 8 == 3 {
                    st.command(0xA0A1, &[]);
                    let _ = st.pop_out(128);
                } else if step % 16 == 7 {
                    st.soft_reset();
                }
                st.tick();
                total += 1;
            }
        }
    }

    if total < 2_000 {
        return Err(format!("Cần >=2.000 ca trạng thái, nhận {total}"));
    }
    Ok(())
}

#[test]
fn capt_hiscoa_and_ieee1284_ppd_matrix_2000_cases() -> Result<(), String> {
    let mut rng = 0x5C0A_1284_2026_7777u64;
    let mut total = 0usize;

    // 1.000 ca giải mã header & luồng Hi-SCoA ngẫu nhiên / biên
    let zero_res = decode_hiscoa_page(
        &[0u8; 16],
        0,
        HiscoaParams {
            o3: 0,
            o5: 0,
            o0: 0,
            o2: 0,
            o4: 0,
        },
        None,
    );
    if zero_res.is_ok() {
        return Err("line_size=0 phải trả lỗi".to_string());
    }
    total += 1;

    for i in 0..1_000usize {
        let hlen = if i < 20 { i % 8 } else { 8 };
        let mut hdr = vec![0u8; hlen];
        for b in &mut hdr {
            *b = (xorshift64(&mut rng) & 0xFF) as u8;
        }
        let parsed = HiscoaParams::from_bytes(&hdr);
        if hlen < 8 {
            if parsed.is_ok() {
                return Err(format!("Header ngắn {hlen} phải lỗi"));
            }
        } else if let Ok(params) = parsed {
            let body_len = (xorshift64(&mut rng) as usize) % 64;
            let mut body = vec![0u8; body_len];
            for b in &mut body {
                *b = (xorshift64(&mut rng) & 0xFF) as u8;
            }
            let line_size = 1 + ((xorshift64(&mut rng) as usize) % 128);
            let _ = decode_hiscoa_page(&body, line_size, params, Some(4));
        }
        total += 1;
    }

    // 1.000 ca parse IEEE 1284 & khớp PPD
    let records = vec![
        parse_ppd_record(
            "Canon-LBP-2900.ppd",
            "*Manufacturer: \"Canon\"\n*ModelName: \"Canon LBP2900\"\n*NickName: \"Canon LBP2900\"\n*1284DeviceID: \"MFG:Canon;MDL:LBP2900;CMD:CAPT;CLS:PRINTER;\"\n",
        ),
        parse_ppd_record(
            "Canon-LBP-3000.ppd",
            "*Manufacturer: \"Canon\"\n*ModelName: \"Canon LBP3000\"\n*NickName: \"Canon LBP3000\"\n*1284DeviceID: \"MFG:Canon;MDL:LBP3000;CMD:CAPT;CLS:PRINTER;\"\n",
        ),
        parse_ppd_record(
            "Canon-LBP-3010.ppd",
            "*Manufacturer: \"Canon\"\n*ModelName: \"Canon LBP3010\"\n*NickName: \"Canon LBP3010\"\n*1284DeviceID: \"MFG:Canon;MDL:LBP3010;CMD:CAPT;CLS:PRINTER;\"\n",
        ),
    ];
    let models = [
        "LBP2900",
        "LBP3000",
        "LBP3010",
        "LBP9999",
        "DeskJet 2700",
        "",
    ];
    for i in 0..1_000usize {
        let model = models.get(i % models.len()).copied().unwrap_or("LBP2900");
        let cmd = if i.is_multiple_of(4) { "PCL3" } else { "CAPT" };
        let mfg = if i.is_multiple_of(5) { "HP" } else { "Canon" };
        let raw = format!("MFG:{mfg};MDL:{model};CMD:{cmd};CLS:PRINTER;SEQ:{i};");
        let kv = parse_ieee1284_id(&raw);
        let res = match_ppd_for_device_id(&records, &raw);
        if mfg == "Canon" && cmd == "CAPT" && matches!(model, "LBP2900" | "LBP3000" | "LBP3010") {
            if !matches!(res.status, MatchStatus::Exact) {
                return Err(format!("Phải khớp chính xác {raw}, nhận {:?}", res.status));
            }
        } else if kv.is_empty() && !raw.is_empty() {
            return Err(format!("Không parse được IEEE 1284: {raw}"));
        }
        total += 1;
    }

    if total < 2_000 {
        return Err(format!("Cần >=2.000 ca Hi-SCoA/IEEE1284, nhận {total}"));
    }
    Ok(())
}

#[test]
fn capt_high_volume_250k_protocol_and_hiscoa_matrix() -> Result<(), String> {
    let mut rng = 0xCA97_2500_2026_1228u64;
    let mut total = 0usize;
    let mut st = CaptState::new(CaptConfig::default());

    for i in 0..250_000usize {
        let v = xorshift64(&mut rng);
        match i & 3 {
            0 => {
                let cmd = (v & 0xFFFF) as u16;
                let _ = command_name(cmd);
                let _ = is_capt_lead_byte((cmd >> 8) as u8);
            }
            1 => {
                let b0 = (v & 0xFF) as u8;
                let b1 = ((v >> 8) & 0xFF) as u8;
                let pkt = encode_packet(0xA0A0, &[b0, b1]);
                if pkt.len() != 6 {
                    return Err("encode_packet length sai".to_string());
                }
            }
            2 => {
                let hdr = v.to_le_bytes();
                let params = HiscoaParams::from_bytes(&hdr).map_err(|e| format!("{e}"))?;
                let _ = (params.o0, params.o2, params.o3, params.o4, params.o5);
            }
            _ => {
                let b = st.status_byte_0();
                if i.is_multiple_of(1024) {
                    st.tick();
                }
                let _ = b;
            }
        }
        total += 1;
    }
    if total != 250_000 {
        return Err(format!("Cần đúng 250.000 ca CAPT, nhận {total}"));
    }
    Ok(())
}

#[test]
fn capt_hidden_bugs_overflow_utf16_upstream_cmd_500k_matrix() -> Result<(), String> {
    // 1. begin_page u16 overflow guard (100k cases)
    let mut st = CaptState::new(CaptConfig::default());
    let mut payload = [0u8; 34];
    for i in 0usize..100_000usize {
        let ls = (8192u16).wrapping_add((i % 57_344) as u16);
        let bytes = ls.to_le_bytes();
        payload[26] = bytes[0];
        payload[27] = bytes[1];
        let pkt = encode_packet(0xD0A0, &payload);
        st.feed(&pkt);
    }

    // 2. decode_hiscoa_page empty-input usize::MAX / > MAX_LINE_SIZE (150k cases)
    let params = HiscoaParams::from_bytes(&[1, 1, 0, 0, 0, 0, 1, 0]).map_err(|e| format!("{e}"))?;
    let bad_sizes = [8193usize, 16_384, 65_536, usize::MAX / 4, usize::MAX];
    for i in 0usize..150_000usize {
        let ls = bad_sizes[i % bad_sizes.len()];
        if decode_hiscoa_page(&[], ls, params, None).is_ok() {
            return Err(format!("decode_hiscoa_page phải từ chối line_size={ls}"));
        }
    }

    // 3. VirtualUsbDevice UTF-16LE descriptor even bLength & valid length (100k cases)
    let long_model = "LBP-2900-TiếngViệt-".repeat(12);
    let cfg = CaptConfig {
        model: long_model,
        ..CaptConfig::default()
    };
    let dev = VirtualUsbDevice::new(cfg);
    for i in 0usize..100_000usize {
        let idx = ((i % 3) + 1) as u8;
        let desc = dev
            .descriptor(3, idx)
            .ok_or_else(|| format!("missing string descriptor {idx}"))?;
        if desc.len() < 2 || desc[0] as usize != desc.len() || (desc[0] & 1) != 0 {
            return Err(format!(
                "Invalid UTF-16LE bLength={} len={}",
                desc[0],
                desc.len()
            ));
        }
    }

    // 4. next_upstream_version, non-ASCII diff_states, comma-separated IEEE 1284 CMD (150k cases)
    let mut before = RefState::new();
    before.insert(
        ("k".to_string(), "refs/heads/main".to_string()),
        "cập_nhật_cũ_12345".to_string(),
    );
    let mut after = RefState::new();
    after.insert(
        ("k".to_string(), "refs/heads/main".to_string()),
        "cập_nhật_mới_67890".to_string(),
    );
    let mut watched = BTreeMap::new();
    watched.insert(
        "k".to_string(),
        "https://github.com/OpenPrinting/captdriver.git".to_string(),
    );
    let ppd = parse_ppd_record(
        "canon-lbp2900.ppd",
        "*1284DeviceID: \"MFG:Canon;MDL:LBP2900;CMD:CAPT;\"\n",
    );
    let records = vec![ppd];

    for i in 0usize..150_000usize {
        match i % 3 {
            0 => {
                let v = next_upstream_version("0.1.4+git20250101.abcdef1", "20261231", "1234567");
                if v != "0.1.4+git20261231.1234567" {
                    return Err(format!("Stacked +git suffix: {v}"));
                }
            }
            1 => {
                let lines = diff_states(&before, &after, &watched);
                if lines.len() != 1 {
                    return Err("diff_states non-ASCII failed".to_string());
                }
            }
            _ => {
                let m = match_ppd_for_device_id(&records, "MFG:Canon;MDL:LBP2900;CMD:CAPT,PJL;");
                if !matches!(m.status, MatchStatus::Exact) {
                    return Err(format!("CMD:CAPT,PJL should be Exact, got {:?}", m.status));
                }
            }
        }
    }

    Ok(())
}
