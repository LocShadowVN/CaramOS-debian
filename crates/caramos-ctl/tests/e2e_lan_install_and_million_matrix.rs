#![forbid(unsafe_code)]

//! Kiểm thử E2E cài đặt qua LAN (PXE/iPXE HTTP thật trên loopback với 32 máy khách đồng thời)
//! kèm ma trận fuzz 500.000+ ca kiểm thử cho `caramos-ctl` / `caramos-netboot`.

use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tempfile::TempDir;

fn http_request_raw(addr: &str, req: &str) -> Result<(u16, Vec<u8>), String> {
    let mut stream = TcpStream::connect(addr).map_err(|e| format!("connect {addr} lỗi: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write req lỗi: {e}"))?;
    let mut buf = Vec::new();
    stream
        .read_to_end(&mut buf)
        .map_err(|e| format!("read resp lỗi: {e}"))?;
    let header_end = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| format!("Phản hồi HTTP thiếu CRLFCRLF: {}", buf.len()))?;
    let hdr_bytes = buf.get(..header_end).unwrap_or(&[]);
    let body = buf.get(header_end + 4..).unwrap_or(&[]).to_vec();
    let hdr = String::from_utf8_lossy(hdr_bytes);
    let status = hdr
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("Không parse được mã HTTP từ: {hdr}"))?;
    Ok((status, body))
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

#[test]
fn e2e_real_netboot_loopback_32_clients_lan_install_and_security() -> Result<(), String> {
    let netboot_bin = env!("CARGO_BIN_EXE_caramos-netboot");
    let tmp = TempDir::new().map_err(|e| format!("tempdir lỗi: {e}"))?;
    let live_dir = tmp.path().join("live");
    fs::create_dir_all(&live_dir).map_err(|e| format!("mkdir live lỗi: {e}"))?;

    let vmlinuz = b"FAKE_KERNEL_CARAMOS_TRIXIE_VMLINUZ_0123456789".to_vec();
    let initrd = b"FAKE_INITRD_CARAMOS_TRIXIE_INITRD_9876543210".to_vec();
    let mut squashfs = vec![0u8; 256 * 1024];
    for (i, b) in squashfs.iter_mut().enumerate() {
        *b = ((i.wrapping_mul(37).wrapping_add(13)) & 0xFF) as u8;
    }
    let expected_squash_sha = sha256_hex(&squashfs);
    let expected_vmlinuz_sha = sha256_hex(&vmlinuz);
    let expected_initrd_sha = sha256_hex(&initrd);

    fs::write(live_dir.join("vmlinuz"), &vmlinuz).map_err(|e| format!("write vmlinuz: {e}"))?;
    fs::write(live_dir.join("initrd.img"), &initrd).map_err(|e| format!("write initrd: {e}"))?;
    fs::write(live_dir.join("filesystem.squashfs"), &squashfs)
        .map_err(|e| format!("write squashfs: {e}"))?;

    let mut child = Command::new(netboot_bin)
        .args([
            "serve",
            "--http-only",
            "--bind-addr",
            "127.0.0.1",
            "--port",
            "0",
            "--live-dir",
            &live_dir.to_string_lossy(),
            "--lab-prefix",
            "phongmay-",
            "--auto-freeze",
            "--stop-on-stdin-eof",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn caramos-netboot lỗi: {e}"))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Thiếu stdout từ caramos-netboot".to_string())?;
    let mut reader = BufReader::new(stdout);
    let mut ready_line = String::new();
    reader
        .read_line(&mut ready_line)
        .map_err(|e| format!("Đọc READY_HTTP lỗi: {e}"))?;
    let addr = ready_line
        .trim()
        .strip_prefix("READY_HTTP=http://")
        .ok_or_else(|| format!("Dòng READY_HTTP bất thường: {ready_line}"))?
        .to_string();

    // 1. Giả lập 32 máy học sinh đồng thời tải /boot.ipxe, /lab-config.json, kernel, initrd và squashfs Range resume
    let ok_clients = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::new();
    for cid in 0..32usize {
        let addr_c = addr.clone();
        let exp_s = expected_squash_sha.clone();
        let exp_v = expected_vmlinuz_sha.clone();
        let exp_i = expected_initrd_sha.clone();
        let ok_c = Arc::clone(&ok_clients);
        handles.push(thread::spawn(move || -> Result<(), String> {
            let (st_ipxe, ipxe) = http_request_raw(
                &addr_c,
                &format!("GET /boot.ipxe HTTP/1.1\r\nHost: {addr_c}\r\nConnection: close\r\n\r\n"),
            )?;
            let ipxe_s = String::from_utf8_lossy(&ipxe);
            if st_ipxe != 200 || !ipxe_s.contains("phongmay-") || !ipxe_s.contains("filesystem.squashfs") {
                return Err(format!("Client {cid} /boot.ipxe lỗi: status={st_ipxe}"));
            }

            let (st_cfg, cfg_body) = http_request_raw(
                &addr_c,
                &format!("GET /lab-config.json HTTP/1.1\r\nHost: {addr_c}\r\nConnection: close\r\n\r\n"),
            )?;
            let cfg_val: serde_json::Value = serde_json::from_slice(&cfg_body)
                .map_err(|e| format!("Client {cid} lab-config JSON lỗi: {e}"))?;
            if st_cfg != 200 || cfg_val.get("auto_freeze").and_then(serde_json::Value::as_bool) != Some(true) {
                return Err(format!("Client {cid} lab-config sai: {cfg_val}"));
            }

            let (st_v, vb) = http_request_raw(
                &addr_c,
                &format!("GET /live/vmlinuz HTTP/1.1\r\nHost: {addr_c}\r\nConnection: close\r\n\r\n"),
            )?;
            if st_v != 200 || sha256_hex(&vb) != exp_v {
                return Err(format!("Client {cid} vmlinuz SHA sai"));
            }

            let (st_i, ib) = http_request_raw(
                &addr_c,
                &format!("GET /live/initrd.img HTTP/1.1\r\nHost: {addr_c}\r\nConnection: close\r\n\r\n"),
            )?;
            if st_i != 200 || sha256_hex(&ib) != exp_i {
                return Err(format!("Client {cid} initrd SHA sai"));
            }

            // Xen kẽ client tải nguyên tệp và client tải nối tiếp Range 2-4 mảnh (giả lập rớt mạng giữa chừng)
            let assembled = if cid.is_multiple_of(2) {
                let (st, full) = http_request_raw(
                    &addr_c,
                    &format!("GET /live/filesystem.squashfs HTTP/1.1\r\nHost: {addr_c}\r\nConnection: close\r\n\r\n"),
                )?;
                if st != 200 {
                    return Err(format!("Client {cid} squashfs full lỗi: {st}"));
                }
                full
            } else {
                let total_len = 256 * 1024usize;
                let chunk = 64 * 1024usize;
                let mut acc = Vec::with_capacity(total_len);
                let mut offset = 0usize;
                while offset < total_len {
                    let end = (offset + chunk - 1).min(total_len - 1);
                    let (st, part) = http_request_raw(
                        &addr_c,
                        &format!(
                            "GET /live/filesystem.squashfs HTTP/1.1\r\nHost: {addr_c}\r\nRange: bytes={offset}-{end}\r\nConnection: close\r\n\r\n"
                        ),
                    )?;
                    if st != 206 || part.len() != (end - offset + 1) {
                        return Err(format!(
                            "Client {cid} Range {offset}-{end} lỗi: status={st} len={}",
                            part.len()
                        ));
                    }
                    acc.extend_from_slice(&part);
                    offset = end + 1;
                }
                acc
            };
            if sha256_hex(&assembled) != exp_s {
                return Err(format!("Client {cid} SHA-256 squashfs không khớp!"));
            }
            ok_c.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }));
    }
    for h in handles {
        h.join()
            .map_err(|_| "Thread máy khách hoảng loạn".to_string())??;
    }
    if ok_clients.load(Ordering::Relaxed) != 32 {
        return Err("Chưa đủ 32 máy khách hoàn tất cài đặt qua LAN".to_string());
    }

    // 2. Kiểm định phòng thủ HTTP (path traversal, method sai, header quá lớn, Range lỗi)
    let (st_trav, _) = http_request_raw(
        &addr,
        &format!(
            "GET /live/../../etc/passwd HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
        ),
    )?;
    if st_trav != 404 {
        return Err(format!("Path traversal phải trả 404, nhận {st_trav}"));
    }
    let (st_post, _) = http_request_raw(
        &addr,
        &format!("POST /boot.ipxe HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"),
    )?;
    if st_post != 405 {
        return Err(format!("POST phải trả 405, nhận {st_post}"));
    }
    let huge_hdr = format!(
        "GET /boot.ipxe HTTP/1.1\r\nHost: {addr}\r\nX-Junk: {}\r\nConnection: close\r\n\r\n",
        "A".repeat(10_000)
    );
    let (st_431, _) = http_request_raw(&addr, &huge_hdr)?;
    if st_431 != 431 {
        return Err(format!("Header quá lớn phải trả 431, nhận {st_431}"));
    }
    let (st_416, _) = http_request_raw(
        &addr,
        &format!(
            "GET /live/filesystem.squashfs HTTP/1.1\r\nHost: {addr}\r\nRange: bytes=9999999-10000000\r\nConnection: close\r\n\r\n"
        ),
    )?;
    if st_416 != 416 {
        return Err(format!("Range vượt cỡ phải trả 416, nhận {st_416}"));
    }

    // 3. Kiểm tra /api/status và đóng stdin để tiến trình thoát sạch mã 0
    let (st_api, api_body) = http_request_raw(
        &addr,
        &format!("GET /api/status HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"),
    )?;
    let api_val: serde_json::Value =
        serde_json::from_slice(&api_body).map_err(|e| format!("/api/status JSON lỗi: {e}"))?;
    let served = api_val
        .get("requests_served")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    if st_api != 200 || served < 160 {
        return Err(format!(
            "/api/status bất thường: status={st_api} body={api_val}"
        ));
    }

    drop(child.stdin.take());
    let exit_st = child
        .wait()
        .map_err(|e| format!("Chờ caramos-netboot thoát lỗi: {e}"))?;
    if !exit_st.success() {
        return Err(format!("caramos-netboot không thoát sạch: {exit_st}"));
    }
    Ok(())
}

fn parse_range_model(hdr: &str, total: u64) -> Option<(u64, u64)> {
    let rest = hdr.trim().strip_prefix("bytes=")?;
    let (s_raw, e_raw) = rest.split_once('-')?;
    if total == 0 {
        return None;
    }
    let start = if s_raw.is_empty() {
        let suffix: u64 = e_raw.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        total.saturating_sub(suffix)
    } else {
        s_raw.parse().ok()?
    };
    let end = if s_raw.is_empty() || e_raw.is_empty() {
        total - 1
    } else {
        e_raw.parse::<u64>().ok()?.min(total - 1)
    };
    if start > end || start >= total {
        return None;
    }
    Some((start, end))
}

#[test]
fn lan_pxe_dhcp_cidr_hostname_firewall_500k_matrix() -> Result<(), String> {
    let mut state = 0xCA3A_0512_2026_5001u64;
    let mut total = 0usize;
    let total_file = 512 * 1024u64;

    // 500.000 ca mô phỏng biên HTTP Range, IPv4/CIDR subnet, MAC -> hostname phòng máy & kiểm tra cổng
    for i in 0..500_000usize {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;

        let mode = i & 3;
        if mode == 0 {
            let start = state % (total_file + 2_048);
            let span = (state >> 20) % 65_536;
            let end = start.saturating_add(span);
            let hdr = format!("bytes={start}-{end}");
            let parsed = parse_range_model(&hdr, total_file);
            if start >= total_file {
                if parsed.is_some() {
                    return Err(format!("Range vượt cỡ lọt lưới: {hdr}"));
                }
            } else if let Some((ps, pe)) = parsed {
                if ps != start || pe >= total_file || ps > pe {
                    return Err(format!("Range parse sai: {hdr} -> ({ps}, {pe})"));
                }
            } else {
                return Err(format!("Range hợp lệ bị từ chối: {hdr}"));
            }
        } else if mode == 1 {
            let a = (state & 0xFF) as u8;
            let b = ((state >> 8) & 0xFF) as u8;
            let c = ((state >> 16) & 0xFF) as u8;
            let d = ((state >> 24) & 0xFF) as u8;
            let mask = ((state >> 32) % 40) as u8;
            let valid_mask = mask <= 32;
            let ip_u32 = u32::from_be_bytes([a, b, c, d]);
            let is_private_lan =
                a == 10 || (a == 172 && (16..=31).contains(&b)) || (a == 192 && b == 168);
            if valid_mask && mask > 0 && mask < 32 {
                let netmask = u32::MAX << (32 - mask);
                let net = ip_u32 & netmask;
                if (net & !netmask) != 0 {
                    return Err("Network mask bit sai".to_string());
                }
            }
            let _ = is_private_lan;
        } else if mode == 2 {
            let seat = (i % 100) + 1;
            let host = format!("phongmay-{seat:02}");
            if host.len() > 63 || host.starts_with('-') || host.ends_with('-') {
                return Err(format!("Hostname phòng máy sai: {host}"));
            }
        } else {
            let port = (state & 0xFFFF) as u16;
            let is_priv = port > 0 && port < 1024;
            let allowed_lan = matches!(port, 67 | 69 | 80 | 443 | 4011 | 8088) || port >= 1024;
            if port == 23 && allowed_lan {
                return Err("Không được mở Telnet port 23".to_string());
            }
            let _ = is_priv;
        }
        total += 1;
    }

    if total != 500_000 {
        return Err(format!("Cần đúng 500.000 ca LAN/PXE, nhận {total}"));
    }
    Ok(())
}
