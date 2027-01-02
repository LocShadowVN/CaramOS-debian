<p align="center">
  <img src="assets/CaramOS_logo.png" alt="CaramOS Logo" width="180" />
</p>

<h1 align="center">CaramOS Debian Edition</h1>

<p align="center">
  <strong>Linux tiếng Việt gọn nhẹ trên nền Debian 13 (Trixie), với bộ công cụ hệ thống viết thuần bằng Rust.</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Channel-Testing_(Pre--release)-F59F22?style=for-the-badge" alt="Testing" />
  <img src="https://img.shields.io/badge/Base-Debian_13_(Trixie)-A81D33?style=for-the-badge&logo=debian&logoColor=white" alt="Debian 13 Trixie" />
  <img src="https://img.shields.io/badge/Core-100%25_Rust-0F172A?style=for-the-badge&logo=rust&logoColor=white" alt="100% Rust" />
  <img src="https://img.shields.io/badge/Editions-Desktop_%7C_Education_%7C_Server-1F4F32?style=for-the-badge" alt="3 Editions" />
  <img src="https://img.shields.io/badge/License-GPL--3.0-2F7148?style=for-the-badge" alt="GPL-3.0" />
</p>

> [!NOTE]
> **Dự án đang trong giai đoạn thử nghiệm (Testing / Pre-release).**
> Nhánh Debian 13 này vẫn đang được kiểm thử cài đặt thực tế trên máy thật và máy ảo (QEMU/KVM cả UEFI lẫn Legacy BIOS). Bạn nên dùng thử trên máy ảo hoặc Live USB trước; nếu cần một bản CaramOS ổn định để làm việc hằng ngày ngay bây giờ, hãy tải **CaramOS gốc** tại [caramos.vietnamlinuxfamily.net](https://caramos.vietnamlinuxfamily.net).

---

## Giới thiệu

**CaramOS Debian Edition** là nhánh phát triển thử nghiệm kế thừa tinh thần của **CaramOS (Vietnam Linux Family)**: mang đến một hệ điều hành Linux dễ tiếp cận cho người Việt — cài xong là có sẵn bộ gõ tiếng Việt, giao diện quen mắt, driver máy in phổ biến và đầy đủ công cụ văn phòng mà không cần tự mày mò dòng lệnh.

Khác với nhánh chính xây trên Linux Mint/Ubuntu, nhánh này dựng trực tiếp từ **Debian 13 (Trixie)**, bỏ toàn bộ script Python rải rác và viết lại toàn bộ ứng dụng cùng công cụ lõi bằng **Rust** (`#![forbid(unsafe_code)]`), tách rõ thành ba phiên bản cho ba nhu cầu khác nhau.

---

## Ba phiên bản

### 1. Desktop (`EDITION=desktop`) — Máy cá nhân & văn phòng
Chạy **GNOME 48 Wayland** (tinh giản, bỏ các dịch vụ nền nặng như `gnome-software`, `evolution`, `tracker` ăn RAM) và trình cài đặt **Calamares Qt6**:
- Thanh tác vụ 3 đảo nổi thích ứng Sáng/Tối, nút Start hình khế tròn xoay nhẹ khi trỏ chuột.
- **CaramOS Looks:** đổi nhanh giữa 6 phong cách quen thuộc — *CaramOS mới*, *CaramOS cổ điển*, *Windows 11 Fluent*, *macOS Tahoe Liquid Glass* (thanh menu trên, Dock kính nổi, nút cửa sổ đèn giao thông bên trái), *Hyprland Catppuccin* (3 đảo bo 10px, thanh chuyển workspace tương tác, menu vuông monospace) và *Unity*. Mỗi lần đổi đều có bộ đếm xác nhận 15 giây (tự quay về nếu bạn không bấm Giữ) và lịch sử hoàn tác 10 bước.
- **Hành chính & văn phòng Việt Nam:** bộ gõ **Fcitx5 Lotus** sẵn sau cài; **Âm lịch Việt Nam (1800–2199)** kèm widget *Hôm nay* có hình pha mặt trăng; đủ **8 mẫu văn bản Nghị định 30**; chuyển mã ngoại tuyến **TCVN3 / VNI ↔ Unicode** cho `.docx`, `.xlsx`, `.pptx`, `.odt`, `.ods`, `.odp`, `.html`, `.txt`; cấu hình **USB Token chữ ký số** (PC/SC + PKCS#11) cho Firefox ESR.
- **Chuyển dữ liệu từ Windows:** gắn phân vùng Windows ở chế độ chỉ-đọc, phát hiện sớm BitLocker / Fast Startup, chép thư mục cá nhân, tệp Zalo, dấu trang trình duyệt và phông chữ an toàn.

### 2. Education (`EDITION=education`) — Máy cấu hình yếu (từ 2 GB RAM) & phòng máy trường học
Chạy **XFCE 3 cụm đảo nổi** gọn nhẹ, giữ đồng bộ giao diện với bản Desktop:
- **Đóng băng ổ đĩa (`caramos-freeze`):** dùng `overlayfs` ngay từ `initramfs`; học sinh thao tác thoải mái, khởi động lại là máy về nguyên trạng sạch sẽ.
- **Cài đồng loạt qua mạng LAN (`caramos-netboot`):** máy chủ Proxy-DHCP + HTTP PXE/iPXE tích hợp sẵn, chỉ cần một máy phát để cài cả phòng máy không phải cắm từng USB.
- **Chuyển nhanh ngôn ngữ Tiếng Việt ↔ Tiếng Anh** theo nhu cầu dạy học SGK Tin học, hỗ trợ cài **Veyon** 1 chạm trong App Center (không cài sẵn để giữ RAM nhẹ).

### 3. Server (`EDITION=server`) — Máy chủ không giao diện
Debian 13 tối giản **0 gói đồ họa**, cài đặt qua trình cài TUI thuần Rust (**`caramos-server-install`**) và quản trị bằng **`caramos-server`**:
- Cấu hình sẵn OpenSSH cứng hóa (tự sinh khóa riêng), tường lửa UFW, `fail2ban`, **Cockpit Web UI (`:9090`)**, Podman, WireGuard, Restic, giám sát SMART/NVMe và phát cài LAN PXE.

---

## Những chi tiết làm nên trải nghiệm ổn định

- **Tự thích ứng với máy cũ & phần cứng đa dạng:**
  - Tự chuyển sang `GSK_RENDERER=cairo` trên máy thiếu GPU phần cứng hoặc bộ nhớ thấp để tránh lỗi OpenGL và tiết kiệm RAM.
  - Tự điều chỉnh mức hiệu ứng chuyển động (`Tự động / Đầy đủ / Nhẹ / Tắt`) theo driver GPU, số luồng CPU và dung lượng RAM.
  - Tự đổi Sáng/Tối theo giờ mặt trời mọc–lặn tại Việt Nam (UTC+7) hoặc khung giờ bạn tự đặt.
  - `caramos-sound-level` giữ âm lượng loa HDMI/USB ở mức an toàn mỗi khi khởi động; Terminal tự lùi về `gnome-console` hoặc `xfce4-terminal` trên iGPU đời cũ.
- **Hỗ trợ máy in thực tế tại Việt Nam:** nhận diện máy in USB phổ thông, máy in hóa đơn nhiệt **Xprinter/POS**, 25 dòng **Canon CAPT** (bao gồm **LBP2900 / LBP3000** mã nguồn mở), kèm kiểm tra hàng đợi in CUPS.
- **Khởi động & cập nhật an toàn:** giao diện GRUB2 hoa sen hỗ trợ Secure Boot (BIOS + UEFI), có `caramos-boot-success` tự mở menu cứu hộ 30 giây nếu lần khởi động trước gặp lỗi; hỗ trợ tùy chọn `--bootloader limine`. Gói cập nhật OTA tách riêng theo từng phiên bản (`/etc/caramos-edition`), kiểm tra SHA-256 trước khi áp dụng, và App Center hỗ trợ xuất/nhập danh sách ứng dụng `.caramos-apps` giữa các máy.

---

## Cấu trúc mã nguồn (Cargo Workspace — 4 Crates)

Toàn bộ công cụ hệ thống và ứng dụng nằm trong một Cargo workspace duy nhất, không phụ thuộc Python:

| Crate | Binary cài đặt | Nhiệm vụ |
|---|---|---|
| `crates/caramos-ctl` | `caramos-ctl`, `caramos-server-install`, `caramos-server`, `caramos-netboot` | Dựng ảnh ISO đa phiên bản qua `mmdebstrap` (`grub` / `limine`), trình cài TUI Server, CLI quản trị máy chủ và máy chủ phát cài LAN PXE/iPXE. |
| `crates/caramos-ui` | `caramos-ui` | Đóng gói tài nguyên nhận diện (GRUB, Limine, Plymouth, Calamares), áp giao diện GNOME/XFCE, quản lý vòng đời Live/Post-Install, cứu hộ boot, bảo vệ âm lượng, hình nền động và OTA CLI. |
| `crates/caramos-desktop` | `caramos-app-center`, `caramos-settings`, `caramos-driver-check`, `caramos-update-center`, `caramos-help`, `caramos-task-manager`, `caramos-freeze`, `caramos-netboot-gui` | 8 ứng dụng GTK4 + libadwaita thuần Rust: App Center (cài `.deb`, APT, Flatpak, `.caramos-apps`, tìm nhanh `Alt+Space`), Trung tâm Tùy biến & CaramOS Looks, Kiểm tra Driver & Máy in, Cập nhật OTA, Góp ý & Hỗ trợ, Quản lý tác vụ, Đóng băng ổ đĩa và Giao diện phát cài LAN. |
| `crates/caramos-capt` | `caramos-capt` *(dev/test)* | Bộ giả lập USB/IP Canon LBP2900 (giao thức CAPT + Hi-SCoA), khớp PPD IEEE 1284 và theo dõi upstream cho `printer-driver-captdriver`. |

Trang giới thiệu tĩnh nằm tại `web/site/` và cổng gửi báo lỗi không cần tài khoản GitHub nằm tại `web/report-portal/`.

---

## Dựng và kiểm thử

```bash
# Kiểm tra định dạng, Clippy nghiêm ngặt, chạy toàn bộ kiểm thử và biên dịch release
make all

# Kiểm thử dry-run đủ cả 3 phiên bản (Desktop, Education, Server) và Limine
make dry-run-all

# Dựng ảnh ISO (EDITION=desktop|education|server, BOOTLOADER=grub|limine)
make build EDITION=desktop
make build EDITION=education
make build EDITION=server
make build EDITION=desktop BOOTLOADER=limine LIMINE_DIR=/path/to/limine
```

Ảnh ISO đầu ra nằm tại `./build/CaramOS-<VERSION>-<EDITION>-debian-trixie-amd64.iso` kèm tệp kiểm tổng `.sha256`. Các bản dựng thử nghiệm mới nhất được đăng tại mục [Releases](../../releases).

---

## Đóng góp, ghi nhận & giấy phép

- Quy chuẩn mã nguồn Rust và hướng dẫn gửi PR xem trong [CONTRIBUTING.md](CONTRIBUTING.md).
- Dự án gốc: **CaramOS — Vietnam Linux Family (VNLF)** ([caramos.vietnamlinuxfamily.net](https://caramos.vietnamlinuxfamily.net)).
- Phát hành theo giấy phép **GNU General Public License v3.0** ([LICENSE](LICENSE)).
