(() => {
  "use strict";

  const REPO = "LocShadowVN/CaramOS-debian";
  const RELEASES_API = `https://api.github.com/repos/${REPO}/releases?per_page=15`;
  const FALLBACK_URL = `https://github.com/${REPO}/releases`;
  const REDUCED_MOTION =
    window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  // 1. Sáng / Tối (lưu localStorage, tôn trọng prefers-color-scheme)
  const htmlEl = document.documentElement;
  const themeBtn = document.getElementById("theme-toggle");
  const themeIcon = document.getElementById("theme-icon");

  function applyTheme(theme) {
    htmlEl.setAttribute("data-theme", theme);
    if (themeIcon) {
      themeIcon.textContent = theme === "dark" ? "☀️" : "🌙";
    }
  }

  const savedTheme = localStorage.getItem("caramos-site-theme");
  const prefersDark =
    window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches;
  applyTheme(savedTheme || (prefersDark ? "dark" : "light"));

  if (themeBtn) {
    themeBtn.addEventListener("click", () => {
      const next = htmlEl.getAttribute("data-theme") === "dark" ? "light" : "dark";
      applyTheme(next);
      localStorage.setItem("caramos-site-theme", next);
    });
  }

  // 2. Menu di động
  const menuToggle = document.getElementById("menu-toggle");
  const primaryNav = document.getElementById("primary-nav");
  if (menuToggle && primaryNav) {
    menuToggle.addEventListener("click", () => {
      const open = primaryNav.classList.toggle("open");
      menuToggle.setAttribute("aria-expanded", String(open));
    });
    primaryNav.querySelectorAll("a").forEach((link) => {
      link.addEventListener("click", () => {
        primaryNav.classList.remove("open");
        menuToggle.setAttribute("aria-expanded", "false");
      });
    });
  }

  // 3. Thanh tiến độ cuộn + bóng header động (GPU transform)
  const progressBar = document.getElementById("scroll-progress");
  const siteHeader = document.getElementById("site-header");
  let scrollRaf = 0;

  function updateScrollUi() {
    scrollRaf = 0;
    const scrollTop = window.scrollY || document.documentElement.scrollTop || 0;
    const docHeight =
      document.documentElement.scrollHeight - document.documentElement.clientHeight;
    const ratio = docHeight > 0 ? Math.min(1, Math.max(0, scrollTop / docHeight)) : 0;
    if (progressBar) {
      progressBar.style.transform = `scaleX(${ratio.toFixed(4)})`;
    }
    if (siteHeader) {
      siteHeader.classList.toggle("scrolled", scrollTop > 16);
    }
  }

  window.addEventListener(
    "scroll",
    () => {
      if (!scrollRaf) {
        scrollRaf = window.requestAnimationFrame(updateScrollUi);
      }
    },
    { passive: true }
  );
  updateScrollUi();

  // 4. Hiệu ứng xuất hiện khi cuộn (IntersectionObserver, tôn trọng reduced-motion)
  const revealNodes = document.querySelectorAll("[data-reveal]");
  if (REDUCED_MOTION || !("IntersectionObserver" in window)) {
    revealNodes.forEach((el) => el.classList.add("revealed"));
  } else {
    const io = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            const delay = Number(entry.target.getAttribute("data-reveal-delay") || 0);
            if (delay > 0) {
              entry.target.style.transitionDelay = `${delay}ms`;
            }
            entry.target.classList.add("revealed");
            io.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.12, rootMargin: "0px 0px -36px 0px" }
    );
    revealNodes.forEach((el) => io.observe(el));
  }

  // 5. Hiệu ứng nghiêng nhẹ & ánh sáng theo con trỏ trên desktop (chỉ chạy khi có chuột chính xác)
  const supportsFinePointer =
    window.matchMedia && window.matchMedia("(hover: hover) and (pointer: fine)").matches;
  if (!REDUCED_MOTION && supportsFinePointer) {
    document.querySelectorAll(".tilt-surface").forEach((card) => {
      let frameId = 0;
      let nextX = 0.5;
      let nextY = 0.5;

      const applyTilt = () => {
        frameId = 0;
        const rx = (0.5 - nextY) * 5.5;
        const ry = (nextX - 0.5) * 6.5;
        card.style.setProperty("--mx", `${(nextX * 100).toFixed(1)}%`);
        card.style.setProperty("--my", `${(nextY * 100).toFixed(1)}%`);
        card.style.transform = `perspective(1000px) rotateX(${rx.toFixed(2)}deg) rotateY(${ry.toFixed(2)}deg) translateY(-2px)`;
      };

      card.addEventListener("pointermove", (ev) => {
        const rect = card.getBoundingClientRect();
        if (rect.width <= 0 || rect.height <= 0) return;
        nextX = Math.min(1, Math.max(0, (ev.clientX - rect.left) / rect.width));
        nextY = Math.min(1, Math.max(0, (ev.clientY - rect.top) / rect.height));
        if (!frameId) {
          frameId = window.requestAnimationFrame(applyTilt);
        }
      });

      card.addEventListener("pointerleave", () => {
        if (frameId) {
          window.cancelAnimationFrame(frameId);
          frameId = 0;
        }
        card.style.transform = "";
      });
    });
  }

  // 6. Chuyển xem trước Hero Sáng / Tối (crossfade mượt)
  const heroLightBtn = document.getElementById("hero-light-btn");
  const heroDarkBtn = document.getElementById("hero-dark-btn");
  const heroImg = document.getElementById("hero-preview-img");
  const heroCaption = document.getElementById("hero-preview-caption");

  function setHeroPreview(mode) {
    if (!heroImg) return;
    const isDark = mode === "dark";
    heroImg.classList.add("swapping");
    window.setTimeout(() => {
      heroImg.src = isDark
        ? "/assets/screenshots/desktop-dark.webp"
        : "/assets/screenshots/first-login.webp";
      heroImg.alt = isDark
        ? "Ảnh chụp màn hình CaramOS chế độ Tối"
        : "Ảnh chụp màn hình CaramOS chế độ Sáng";
      if (heroCaption) {
        heroCaption.textContent = isDark
          ? "Chế độ Tối dịu mắt: thanh 3 cụm đảo nổi và bảng màu tương phản dễ đọc ban đêm."
          : "Màn hình sau cài đặt: thanh 3 cụm đảo nổi, App Center và Kiểm tra Driver.";
      }
      heroImg.classList.remove("swapping");
    }, REDUCED_MOTION ? 0 : 120);

    if (heroLightBtn && heroDarkBtn) {
      heroLightBtn.classList.toggle("active", !isDark);
      heroLightBtn.setAttribute("aria-selected", String(!isDark));
      heroDarkBtn.classList.toggle("active", isDark);
      heroDarkBtn.setAttribute("aria-selected", String(isDark));
    }
  }

  if (heroLightBtn) heroLightBtn.addEventListener("click", () => setHeroPreview("light"));
  if (heroDarkBtn) heroDarkBtn.addEventListener("click", () => setHeroPreview("dark"));

  // 7. Thư viện ảnh chụp thực tế
  const SHOTS = {
    desktop: {
      img: "/assets/screenshots/island-dock.webp",
      alt: "Thanh tác vụ 3 cụm đảo nổi của CaramOS",
      title: "Thanh tác vụ 3 cụm đảo nổi & Start Menu",
      desc: "Tách rõ 3 khu vực: Start Menu bên trái, cửa sổ ứng dụng ở giữa và khay hệ thống bên phải. Hỗ trợ đổi bố cục Giữa ↔ Trái trực tiếp từ Quick Settings.",
      bullets: [
        "Giữ quen tay cho người chuyển từ Windows 10/11",
        "Đổi nhanh 6 phong cách bố cục bằng CaramOS Looks kèm nút Hoàn tác",
        "Phím tắt sẵn: Super mở menu, Ctrl+Shift đổi gõ tiếng Việt, Ctrl+Shift+Esc mở Task Manager",
      ],
    },
    "app-center": {
      img: "/assets/screenshots/app-center.webp",
      alt: "Ứng dụng App Center CaramOS",
      title: "App Center, Cài tệp .deb & Thiết lập lần đầu",
      desc: "Tích chọn nhiều ứng dụng cần dùng (ONLYOFFICE, LibreOffice, Chrome, Zalo, Scratch 3...) rồi cài trong một lượt với một lần nhập mật khẩu quản trị.",
      bullets: [
        "Bấm đúp trực tiếp tệp .deb để xem thông tin và cài tự động đủ gói phụ thuộc",
        "Tab Quản lý gói hỗ trợ tìm, cài, gỡ cả APT lẫn Flatpak/Flathub",
        "Chế độ --first-run hiển thị thẻ thiết lập nhanh sau lần cài đặt đầu tiên",
      ],
    },
    "task-manager": {
      img: "/assets/screenshots/task-manager.svg",
      alt: "Trình quản lý tác vụ CaramOS viết bằng Rust",
      title: "Trình quản lý tác vụ bản địa (caramos-task-manager)",
      desc: "Biểu đồ theo dõi 60 giây theo thời gian thực cho CPU, RAM/ZRAM, ổ đĩa (SMART), mạng và GPU; đo RAM thực theo PSS.",
      bullets: [
        "Gom nhóm tiến trình theo ứng dụng (Firefox ESR, GNOME Shell...) để dễ theo dõi",
        "Quản lý ứng dụng khởi động cùng máy và kiểm tra nhanh dịch vụ nền",
        "Nút Dồn RAM (drop cache / nén ZRAM) dành cho máy 4 GB RAM",
      ],
    },
    "driver-check": {
      img: "/assets/screenshots/driver-check.webp",
      alt: "Ứng dụng Kiểm tra Driver CaramOS",
      title: "Kiểm tra Driver & Chẩn đoán hệ thống (Doctor)",
      desc: "Tự động kiểm tra Wi-Fi, đồ họa NVIDIA/AMD/Intel, âm thanh, Bluetooth và máy in USB; tích hợp sẵn nút Doctor để rà lỗi dịch vụ nền trong một cú nhấp.",
      bullets: [
        "Hỗ trợ nhận diện và cài nhanh driver cho 25 mẫu Canon CAPT (LBP2900/3000...)",
        "Nút Doctor chạy `caramos-ui doctor` ngay trên giao diện và cho phép sao chép kết quả",
        "Xuất báo cáo phần cứng đã ẩn thông tin nhạy cảm để gửi hỗ trợ",
      ],
    },
    "update-center": {
      img: "/assets/screenshots/update-center.webp",
      alt: "Trung tâm Cập nhật OTA CaramOS",
      title: "Trung tâm Cập nhật OTA có điểm khôi phục tự động",
      desc: "Tách riêng gói cập nhật OTA theo từng phiên bản (Desktop / Education / Server), kiểm tra SHA-256 bắt buộc và tự tạo snapshot cấu hình trước khi giải nén.",
      bullets: [
        "Kiểm tra chéo phiên bản trong /etc/caramos-edition để không ghi đè nhầm bản",
        "Tự chạy `caramos-ui snapshot create --label pre-ota` trước khi áp dụng OTA",
        "Gộp cập nhật gói bảo mật Debian 13 và ứng dụng Flatpak trong cùng cửa sổ",
      ],
    },
    "control-center": {
      img: "/assets/screenshots/control-center-dark.webp",
      alt: "Bảng điều khiển nhanh Sáng/Tối CaramOS",
      title: "Bảng điều khiển nhanh & Đồng bộ màu nhấn",
      desc: "Gom Wi-Fi, Bluetooth, âm lượng, chế độ Sáng/Tối, Ánh sáng đêm và nút chuyển thanh tác vụ Giữa ↔ Trái ngay góc phải màn hình.",
      bullets: [
        "Chuyển Sáng ↔ Tối đồng bộ giữa GNOME Shell, thanh đảo nổi và ứng dụng GTK4",
        "Tùy chỉnh màu nhấn thực vật Việt Nam trong `caramos-settings`",
        "Tự chọn GSK_RENDERER phù hợp phần cứng trên máy GPU đời cũ",
      ],
    },
    help: {
      img: "/assets/screenshots/help-form.webp",
      alt: "Ứng dụng Góp ý và Hỗ trợ CaramOS",
      title: "Gửi báo lỗi & Theo dõi phiếu không cần GitHub",
      desc: "Nhấn biểu tượng ? trên thanh tác vụ để gửi báo lỗi hoặc yêu cầu hỗ trợ driver; hệ thống trả về mã phiếu theo dõi trực tiếp.",
      bullets: [
        "Tự ẩn danh tên người dùng/hostname/địa chỉ nội bộ trong nhật ký gửi đi",
        "Theo dõi trạng thái mở/đã trả lời qua cổng web caramos-report.pages.dev",
        "Không yêu cầu đăng nhập tài khoản GitHub",
      ],
    },
    boot: {
      img: "/assets/screenshots/boot-menu.webp",
      alt: "Menu khởi động GRUB và Limine CaramOS",
      title: "Menu khởi động BIOS + UEFI & Cứu hộ tự động",
      desc: "Hỗ trợ khởi động song song Legacy BIOS và UEFI (GRUB2 mặc định, tùy chọn Limine), có sẵn mục đồ họa tương thích (nomodeset) và chế độ an toàn cho máy cũ.",
      bullets: [
        "Tự động xuất nhật ký ra cổng serial để CI kiểm thử boot trên QEMU trước khi phát hành",
        "Bộ đếm `caramos-boot-success` mở menu cứu hộ 10 giây nếu lần khởi động trước gặp sự cố",
        "Bản Server dùng giao diện GRUB văn bản + serial console, không ẩn log nhân Linux",
      ],
    },
  };

  const galleryTabs = document.querySelectorAll(".gallery-tab");
  const galleryImg = document.getElementById("gallery-img");
  const galleryTitle = document.getElementById("gallery-title");
  const galleryDesc = document.getElementById("gallery-desc");
  const galleryBullets = document.getElementById("gallery-bullets");

  function renderShot(key) {
    const item = SHOTS[key];
    if (!item || !galleryImg) return;
    galleryImg.classList.add("swapping");
    window.setTimeout(() => {
      galleryImg.src = item.img;
      galleryImg.alt = item.alt;
      galleryImg.classList.remove("swapping");
    }, REDUCED_MOTION ? 0 : 110);

    if (galleryTitle) galleryTitle.textContent = item.title;
    if (galleryDesc) galleryDesc.textContent = item.desc;
    if (galleryBullets) {
      galleryBullets.innerHTML = "";
      item.bullets.forEach((txt) => {
        const li = document.createElement("li");
        li.textContent = txt;
        galleryBullets.appendChild(li);
      });
    }

    galleryTabs.forEach((btn) => {
      const active = btn.getAttribute("data-shot") === key;
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-selected", String(active));
    });
  }

  galleryTabs.forEach((btn) => {
    btn.addEventListener("click", () => renderShot(btn.getAttribute("data-shot")));
  });
  renderShot("desktop");

  // 8. Terminal tương tác cho các công cụ Rust thật
  const TERM_DEMOS = {
    doctor: {
      cmd: "caramos-ui doctor",
      output: `$ caramos-ui doctor

CaramOS Doctor — desktop (0.1.2-rc.3) · Đã cài đặt · Kernel 6.12.22-amd64
Tổng kết: 7 đạt · 0 cảnh báo · 0 lỗi

  [ĐẠT] Bộ nhớ ảo ZRAM / Swap — Đang hoạt động
  [ĐẠT] Dung lượng phân vùng gốc (/) — Phân vùng / đã dùng 28%
  [ĐẠT] Dịch vụ nền systemd — 0 dịch vụ lỗi
  [ĐẠT] Quản lý mạng (NetworkManager) — active
  [ĐẠT] Trình đăng nhập GDM3 (GNOME Wayland) — active
  [ĐẠT] Bộ gõ Tiếng Việt (Fcitx5 + GTK_IM_MODULE) — fcitx5=true, GTK_IM_MODULE=fcitx: true
  [ĐẠT] Hệ thống âm thanh PipeWire — Đã cài sẵn`,
    },
    snapshot: {
      cmd: "sudo caramos-ui snapshot list",
      output: `$ sudo caramos-ui snapshot create --label pre-ota
✔ Đã tạo điểm khôi phục '1798796400-pre-ota' (14 tệp, phạm vi: system).

$ sudo caramos-ui snapshot list
  • 1798796400-pre-ota  [system]  14 tệp  (unix=1798796400)
  • 1798710200-manual   [system]  14 tệp  (unix=1798710200)

$ sudo caramos-ui snapshot restore latest
✔ Đã khôi phục 14 tệp cấu hình từ điểm 'latest'.`,
    },
    freeze: {
      cmd: "sudo caramos-freeze status",
      output: `$ sudo caramos-freeze status
Trạng thái hiện tại : ĐANG ĐÓNG BĂNG (overlayfs)
Vùng đệm đang dùng  : disk-image (/var/lib/caramos-freeze/scratch.img · 4 GiB)
Giữ ~/Bai-tap       : CÓ (bền vững qua cả frozen, thaw-once và thawed)
Lần khởi động tới   : frozen

# Mở băng đúng 1 phiên để cập nhật rồi tự đóng băng lại:
$ sudo caramos-freeze thaw-once && sudo reboot`,
    },
    server: {
      cmd: "sudo caramos-server audit",
      output: `$ sudo caramos-server audit

  CaramOS Server Security & Health Audit — Điểm: 100/100 (8/8 đạt)

  [ĐẠT] OpenSSH khóa đăng nhập root (no)
  [ĐẠT] Tường lửa UFW (active — mở 22/tcp, 9090/tcp)
  [ĐẠT] Chống dò mật khẩu Fail2ban (active — backend=systemd)
  [ĐẠT] Cập nhật bảo mật tự động (active)
  [ĐẠT] Dịch vụ nền systemd (0 lỗi)
  [ĐẠT] Dung lượng phân vùng gốc / (18%)`,
    },
  };

  const termOutput = document.getElementById("terminal-output");
  const termTabs = document.querySelectorAll(".term-tab");
  const termCopyBtn = document.getElementById("term-copy-btn");
  let activeTermKey = "doctor";

  function renderTerminal(key) {
    const demo = TERM_DEMOS[key];
    if (!demo || !termOutput) return;
    activeTermKey = key;
    termOutput.textContent = demo.output;
    termTabs.forEach((btn) => {
      const active = btn.getAttribute("data-term") === key;
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-selected", String(active));
    });
  }

  termTabs.forEach((btn) => {
    btn.addEventListener("click", () => renderTerminal(btn.getAttribute("data-term")));
  });
  if (termCopyBtn) {
    termCopyBtn.addEventListener("click", async () => {
      const cmd = TERM_DEMOS[activeTermKey]?.cmd || "";
      if (!cmd) return;
      try {
        await navigator.clipboard.writeText(cmd);
        termCopyBtn.textContent = "Đã chép";
        window.setTimeout(() => {
          termCopyBtn.textContent = "Chép lệnh";
        }, 1600);
      } catch {
        termCopyBtn.textContent = "Không chép được";
      }
    });
  }
  renderTerminal("doctor");

  // 9. Tab hướng dẫn cài đặt + nút sao chép
  const installTabs = document.querySelectorAll(".install-tab");
  const installPanels = {
    usb: document.getElementById("install-panel-usb"),
    sha: document.getElementById("install-panel-sha"),
    pxe: document.getElementById("install-panel-pxe"),
  };

  installTabs.forEach((btn) => {
    btn.addEventListener("click", () => {
      const key = btn.getAttribute("data-install");
      installTabs.forEach((t) => {
        const active = t.getAttribute("data-install") === key;
        t.classList.toggle("active", active);
        t.setAttribute("aria-selected", String(active));
      });
      Object.entries(installPanels).forEach(([k, panel]) => {
        if (panel) panel.hidden = k !== key;
      });
    });
  });

  document.querySelectorAll(".copy-btn").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const targetId = btn.getAttribute("data-copy-target");
      const el = targetId ? document.getElementById(targetId) : null;
      if (!el) return;
      try {
        await navigator.clipboard.writeText(el.textContent.trim());
        btn.textContent = "Đã chép";
        window.setTimeout(() => {
          btn.textContent = "Sao chép";
        }, 1600);
      } catch {
        btn.textContent = "Lỗi sao chép";
      }
    });
  });

  // 10. Tự đồng bộ trạng thái bản phát hành thật từ GitHub Releases API (xử lý minh bạch khi rỗng)
  function formatGiB(bytes) {
    if (!Number.isFinite(bytes) || bytes <= 0) return "";
    const gib = bytes / (1024 * 1024 * 1024);
    if (gib >= 1) return `${gib.toFixed(2)} GiB`;
    return `${(bytes / (1024 * 1024)).toFixed(0)} MiB`;
  }

  async function hydrateLatestRelease() {
    const summaryEl = document.getElementById("release-summary");
    const emptyState = document.getElementById("release-empty-state");
    const readyState = document.getElementById("release-ready-state");
    const heroStatus = document.getElementById("hero-status-text");

    try {
      const res = await fetch(RELEASES_API, {
        headers: { Accept: "application/vnd.github+json" },
      });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const list = await res.json();
      const published = Array.isArray(list) ? list.filter((r) => r && !r.draft) : [];
      const data = published.find((r) => Array.isArray(r.assets) && r.assets.length > 0) || published[0];

      if (!data) {
        if (emptyState) emptyState.hidden = false;
        if (readyState) readyState.hidden = true;
        if (summaryEl) {
          summaryEl.textContent =
            "Hiện chưa có bản Pre-release công khai. Nhóm phát triển đang kiểm thử nội bộ và sẽ mở tải ngay khi cả 3 bản đạt chuẩn boot + cài đặt.";
        }
        return;
      }

      const tag = data.tag_name || "";
      const isPre = Boolean(data.prerelease);
      const label = isPre ? "Pre-release (Đạt chuẩn cơ bản)" : "Bản phát hành";

      if (emptyState) emptyState.hidden = true;
      if (readyState) readyState.hidden = false;
      if (heroStatus) {
        heroStatus.textContent = `${tag} · ${label} · Debian 13 (Trixie)`;
      }
      if (summaryEl) {
        summaryEl.textContent = `Bản mới nhất hiện có: ${tag} (${label}). Luôn kiểm tra mã băm SHA-256 trước khi ghi ra USB.`;
      }

      const assets = Array.isArray(data.assets) ? data.assets : [];
      ["desktop", "education", "server"].forEach((ed) => {
        const isoAsset = assets.find(
          (a) =>
            typeof a.name === "string" &&
            a.name.includes(`-${ed}-`) &&
            a.name.endsWith(".iso")
        );
        const shaAsset = assets.find(
          (a) =>
            typeof a.name === "string" &&
            a.name.includes(`-${ed}-`) &&
            a.name.endsWith(".iso.sha256")
        );
        const dlBtn = document.getElementById(`dl-btn-${ed}`);
        const shaBtn = document.getElementById(`dl-sha-${ed}`);
        const sizeEl = document.getElementById(`dl-size-${ed}`);
        const metaEl = document.querySelector(`[data-iso-meta="${ed}"]`);
        const cardLink = document.querySelector(`[data-iso-link="${ed}"]`);

        if (isoAsset && isoAsset.browser_download_url) {
          if (dlBtn) dlBtn.href = isoAsset.browser_download_url;
          if (cardLink) {
            cardLink.href = isoAsset.browser_download_url;
            cardLink.target = "_blank";
            cardLink.rel = "noopener";
          }
          if (metaEl) metaEl.textContent = isoAsset.name;
          if (sizeEl) {
            const sz = formatGiB(Number(isoAsset.size));
            sizeEl.textContent = sz ? `${isoAsset.name} · ${sz}` : isoAsset.name;
          }
        }
        if (shaAsset && shaAsset.browser_download_url && shaBtn) {
          shaBtn.href = shaAsset.browser_download_url;
        } else if (shaBtn && data.html_url) {
          shaBtn.href = data.html_url;
        }
      });
    } catch {
      if (emptyState) emptyState.hidden = false;
      if (readyState) readyState.hidden = true;
      if (summaryEl) {
        summaryEl.textContent =
          "Không đọc được danh sách phát hành từ GitHub lúc này. Bạn có thể kiểm tra trực tiếp trên trang Releases của kho mã nguồn.";
      }
      ["desktop", "education", "server"].forEach((ed) => {
        const dlBtn = document.getElementById(`dl-btn-${ed}`);
        if (dlBtn && !dlBtn.href) dlBtn.href = FALLBACK_URL;
      });
    }
  }

  hydrateLatestRelease();
})();
