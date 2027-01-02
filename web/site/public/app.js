(() => {
  "use strict";

  const REPO = "LocShadowVN/CaramOS-debian";
  const RELEASES_API = `https://api.github.com/repos/${REPO}/releases?per_page=15`;
  const FALLBACK_URL = `https://github.com/${REPO}/releases`;
  const REDUCED_MOTION =
    window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  // 1. Sáng / Tối (monochrome SVG, không emoji)
  const htmlEl = document.documentElement;
  const themeBtn = document.getElementById("theme-toggle");

  function applyTheme(theme) {
    htmlEl.setAttribute("data-theme", theme);
    if (themeBtn) {
      themeBtn.setAttribute(
        "aria-label",
        theme === "dark" ? "Chuyển sang giao diện Sáng" : "Chuyển sang giao diện Tối"
      );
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

  // 3. Thanh trượt nền cho nhóm tab (sliding segmented pill)
  function initSegmented(container) {
    if (!container) return () => {};
    const thumb = container.querySelector(".segmented-thumb");
    const sync = () => {
      const active = container.querySelector(".seg-btn.active");
      if (!thumb || !active) return;
      const x = active.offsetLeft;
      const w = active.offsetWidth;
      thumb.style.width = `${w}px`;
      thumb.style.transform = `translate3d(${x}px, 0, 0)`;
      thumb.style.opacity = "1";
    };
    window.requestAnimationFrame(sync);
    if ("ResizeObserver" in window) {
      const ro = new ResizeObserver(sync);
      ro.observe(container);
    } else {
      window.addEventListener("resize", sync, { passive: true });
    }
    return sync;
  }

  // 4. Thanh tiến độ cuộn + header + parallax nhẹ cho khung Hero
  const progressBar = document.getElementById("scroll-progress");
  const siteHeader = document.getElementById("site-header");
  const heroFrame = document.getElementById("hero-frame");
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
      siteHeader.classList.toggle("scrolled", scrollTop > 14);
    }
    if (heroFrame && !REDUCED_MOTION && window.innerWidth > 980) {
      const shift = Math.min(28, scrollTop * 0.055);
      heroFrame.style.transform = `translate3d(0, ${shift.toFixed(1)}px, 0)`;
    } else if (heroFrame) {
      heroFrame.style.transform = "";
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

  // 5. Hiệu ứng xuất hiện khi cuộn (IntersectionObserver)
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
      { threshold: 0.12, rootMargin: "0px 0px -32px 0px" }
    );
    revealNodes.forEach((el) => io.observe(el));
  }

  // 6. Ánh sáng viền tinh tế theo con trỏ chuột (không nghiêng 3D gây méo chữ)
  const supportsFinePointer =
    window.matchMedia && window.matchMedia("(hover: hover) and (pointer: fine)").matches;
  if (!REDUCED_MOTION && supportsFinePointer) {
    document.querySelectorAll(".surface-card").forEach((card) => {
      card.addEventListener("pointermove", (ev) => {
        const rect = card.getBoundingClientRect();
        if (rect.width <= 0 || rect.height <= 0) return;
        const x = ((ev.clientX - rect.left) / rect.width) * 100;
        const y = ((ev.clientY - rect.top) / rect.height) * 100;
        card.style.setProperty("--mx", `${x.toFixed(1)}%`);
        card.style.setProperty("--my", `${y.toFixed(1)}%`);
      });
    });
  }

  // 7. Thanh kéo so sánh Sáng ↔ Tối tương tác trong Hero
  const compareStage = document.getElementById("compare-stage");
  const compareDivider = document.getElementById("compare-divider");
  const heroModeSwitch = document.getElementById("hero-mode-switch");
  const heroCaption = document.getElementById("hero-preview-caption");
  const syncHeroSegmented = initSegmented(heroModeSwitch);
  let splitPct = 50;
  let dragging = false;

  function setCompareSplit(pct, animate) {
    splitPct = Math.min(100, Math.max(0, pct));
    if (!compareStage) return;
    compareStage.classList.toggle("is-animating", Boolean(animate) && !REDUCED_MOTION);
    compareStage.style.setProperty("--split", `${splitPct.toFixed(2)}%`);
    if (compareDivider) {
      compareDivider.setAttribute("aria-valuenow", String(Math.round(splitPct)));
    }
    if (heroCaption) {
      if (splitPct >= 96) {
        heroCaption.textContent = "Chế độ Sáng (QEMU/KVM): nền sáng sạch, chữ tương phản cao và thanh 3 cụm đảo nổi.";
      } else if (splitPct <= 4) {
        heroCaption.textContent = "Chế độ Tối (QEMU/KVM): đồng bộ GNOME Shell, thanh đảo nổi và toàn bộ ứng dụng GTK4.";
      } else {
        heroCaption.textContent = "Ảnh chụp trực tiếp từ máy ảo QEMU/KVM — kéo thanh giữa để đối chiếu chế độ Sáng và Tối.";
      }
    }
  }

  function updateHeroModeButtons(mode) {
    if (!heroModeSwitch) return;
    heroModeSwitch.querySelectorAll(".seg-btn").forEach((btn) => {
      const active = btn.getAttribute("data-compare") === mode;
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-selected", String(active));
    });
    syncHeroSegmented();
  }

  if (heroModeSwitch) {
    heroModeSwitch.querySelectorAll(".seg-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        const mode = btn.getAttribute("data-compare");
        updateHeroModeButtons(mode);
        if (mode === "light") setCompareSplit(100, true);
        else if (mode === "dark") setCompareSplit(0, true);
        else setCompareSplit(50, true);
      });
    });
  }

  if (compareStage) {
    const updateFromClientX = (clientX) => {
      const rect = compareStage.getBoundingClientRect();
      if (rect.width <= 0) return;
      const pct = ((clientX - rect.left) / rect.width) * 100;
      setCompareSplit(pct, false);
      if (pct > 92) updateHeroModeButtons("light");
      else if (pct < 8) updateHeroModeButtons("dark");
      else updateHeroModeButtons("split");
    };

    compareStage.addEventListener("pointerdown", (ev) => {
      dragging = true;
      compareStage.classList.add("is-dragging");
      if (compareStage.setPointerCapture) {
        try {
          compareStage.setPointerCapture(ev.pointerId);
        } catch {
          // ignore
        }
      }
      updateFromClientX(ev.clientX);
    });

    compareStage.addEventListener("pointermove", (ev) => {
      if (!dragging) return;
      updateFromClientX(ev.clientX);
    });

    const endDrag = () => {
      if (!dragging) return;
      dragging = false;
      compareStage.classList.remove("is-dragging");
    };
    compareStage.addEventListener("pointerup", endDrag);
    compareStage.addEventListener("pointercancel", endDrag);
  }

  if (compareDivider) {
    compareDivider.addEventListener("keydown", (ev) => {
      if (ev.key === "ArrowLeft") {
        ev.preventDefault();
        setCompareSplit(splitPct - 5, false);
      } else if (ev.key === "ArrowRight") {
        ev.preventDefault();
        setCompareSplit(splitPct + 5, false);
      } else if (ev.key === "Home") {
        ev.preventDefault();
        setCompareSplit(0, true);
        updateHeroModeButtons("dark");
      } else if (ev.key === "End") {
        ev.preventDefault();
        setCompareSplit(100, true);
        updateHeroModeButtons("light");
      }
    });
  }

  // 8. Thư viện ảnh chụp thật từ QEMU/KVM + Lightbox toàn màn hình
  const SHOT_ORDER = [
    "desktop-light",
    "control-center",
    "app-center",
    "task-manager",
    "driver-check",
    "update-center",
    "settings-looks",
    "help-center",
    "education",
    "boot-menu",
  ];

  const SHOTS = {
    "desktop-light": {
      img: "/assets/screenshots/desktop-light.webp",
      alt: "Ảnh chụp QEMU thật CaramOS Debian 13 Desktop chế độ Sáng",
      title: "CaramOS Desktop — GNOME 48 Wayland & 3 cụm đảo nổi",
      desc: "Màn hình Desktop thật trên Debian 13 (Trixie): tách gọn 3 cụm đảo nổi (Start Menu bên trái, ứng dụng ở giữa, khay hệ thống bên phải) kèm font Be Vietnam Pro.",
      bullets: [
        "Giữ bố cục quen tay cho người chuyển từ Windows 10/11",
        "Đổi nhanh Giữa ↔ Trái trực tiếp từ Quick Settings",
        "Phím tắt sẵn: Super mở menu, Ctrl+Alt+T mở terminal, Ctrl+Shift+Esc mở Task Manager",
      ],
    },
    "control-center": {
      img: "/assets/screenshots/control-center-dark.webp",
      alt: "Ảnh chụp QEMU thật CaramOS Debian 13 chế độ Tối và bảng điều khiển nhanh",
      title: "Chế độ Tối & Bảng điều khiển nhanh GNOME 48",
      desc: "Gom Wi-Fi, âm lượng, Ánh sáng đêm và nút chuyển Sáng ↔ Tối đồng bộ giữa GNOME Shell, thanh 3 đảo nổi và toàn bộ ứng dụng GTK4.",
      bullets: [
        "Đồng bộ màu nền và độ tương phản dịu mắt khi làm việc buổi tối",
        "Hỗ trợ đổi màu nhấn thực vật Việt Nam trong caramos-settings",
        "Tự chọn GSK_RENDERER phù hợp phần cứng cho cả máy ảo và GPU cũ",
      ],
    },
    "app-center": {
      img: "/assets/screenshots/app-center.webp",
      alt: "Ảnh chụp QEMU thật ứng dụng App Center CaramOS viết bằng Rust GTK4",
      title: "App Center, Cài tệp .deb & Thiết lập lần đầu",
      desc: "Chọn nhiều ứng dụng cùng lúc (ONLYOFFICE, LibreOffice, Chrome, Zalo, Scratch 3...) rồi cài trong một lượt với một lần nhập mật khẩu quản trị.",
      bullets: [
        "Bấm đúp trực tiếp tệp .deb để xem thông tin và tự kéo đủ gói phụ thuộc",
        "Tab Quản lý gói hỗ trợ tìm, cài, gỡ cả APT lẫn Flatpak/Flathub",
        "Chế độ --first-run hiển thị thẻ thiết lập nhanh sau lần cài đặt đầu tiên",
      ],
    },
    "task-manager": {
      img: "/assets/screenshots/task-manager.webp",
      alt: "Ảnh chụp QEMU thật Trình quản lý tác vụ caramos-task-manager viết bằng Rust",
      title: "Trình quản lý tác vụ bản địa (caramos-task-manager)",
      desc: "Ứng dụng Rust + GTK4 theo dõi biểu đồ thời gian thực 60 giây cho CPU, RAM/ZRAM, ổ đĩa (SMART), mạng và GPU; đo bộ nhớ thực theo PSS.",
      bullets: [
        "Gom nhóm tiến trình theo ứng dụng giúp dễ đọc hơn danh sách PID rời rạc",
        "Quản lý ứng dụng khởi động cùng máy và kiểm tra nhanh dịch vụ systemd",
        "Nút Dồn RAM (drop cache / tối ưu ZRAM) dành cho máy 4 GB RAM",
      ],
    },
    "driver-check": {
      img: "/assets/screenshots/driver-check.webp",
      alt: "Ảnh chụp QEMU thật ứng dụng Kiểm tra Driver và Doctor trên CaramOS",
      title: "Kiểm tra Driver & Chẩn đoán hệ thống (Doctor)",
      desc: "Tự động rà Wi-Fi, đồ họa, âm thanh, Bluetooth và máy in USB; tích hợp sẵn nút Doctor chạy caramos-ui doctor ngay trên thanh tiêu đề.",
      bullets: [
        "Hỗ trợ nhận diện và cài nhanh driver cho 25 mẫu Canon CAPT (LBP2900/3000...)",
        "Nút Doctor kiểm tra ZRAM, systemd, Fcitx5, mạng và cho phép sao chép kết quả",
        "Xuất báo cáo phần cứng đã ẩn thông tin nhạy cảm để gửi hỗ trợ",
      ],
    },
    "update-center": {
      img: "/assets/screenshots/update-center.webp",
      alt: "Ảnh chụp QEMU thật Trung tâm Cập nhật OTA CaramOS",
      title: "Trung tâm Cập nhật OTA có điểm khôi phục tự động",
      desc: "Tách riêng gói cập nhật OTA theo từng phiên bản (Desktop / Education / Server), kiểm tra SHA-256 bắt buộc và tự tạo snapshot trước khi giải nén.",
      bullets: [
        "Đối chiếu /etc/caramos-edition để không ghi đè nhầm gói OTA giữa các bản",
        "Tự chạy caramos-ui snapshot create --label pre-ota trước mỗi lần cập nhật",
        "Gộp cập nhật bảo mật Debian 13 và ứng dụng Flatpak trong cùng cửa sổ",
      ],
    },
    "settings-looks": {
      img: "/assets/screenshots/settings-looks.webp",
      alt: "Ảnh chụp QEMU thật ứng dụng CaramOS Settings và CaramOS Looks",
      title: "CaramOS Settings — Bố cục Looks & Tiện ích Việt Nam",
      desc: "Đổi nhanh 6 bố cục màn hình quen thuộc (CaramOS, Windows, macOS, Unity...), chỉnh màu nhấn và truy cập công cụ văn phòng Việt Nam tại một nơi.",
      bullets: [
        "Mọi thay đổi bố cục đều có nút Hoàn tác an toàn",
        "Tích hợp công cụ chuyển mã TCVN3/VNI ↔ Unicode và mẫu văn bản Nghị định 30",
        "Cấu hình bộ gõ tiếng Việt và chuyển dữ liệu từ phân vùng Windows chỉ-đọc",
      ],
    },
    "help-center": {
      img: "/assets/screenshots/help-center.webp",
      alt: "Ảnh chụp QEMU thật ứng dụng Báo lỗi và Góp ý CaramOS",
      title: "Báo lỗi & Hỗ trợ kỹ thuật không cần GitHub",
      desc: "Mở nhanh từ biểu tượng ? trên thanh tác vụ để gửi báo lỗi hoặc yêu cầu hỗ trợ driver và nhận ngay mã phiếu theo dõi.",
      bullets: [
        "Tự ẩn danh tên người dùng, hostname và địa chỉ mạng nội bộ trong log",
        "Tra cứu trạng thái phản hồi qua cổng caramos-report.pages.dev",
        "Hoàn toàn không yêu cầu đăng nhập tài khoản GitHub",
      ],
    },
    education: {
      img: "/assets/screenshots/education-freeze.webp",
      alt: "Ảnh chụp QEMU thật CaramOS Education XFCE và ứng dụng Đóng băng ổ đĩa",
      title: "CaramOS Education — XFCE nhẹ RAM & Đóng băng ổ đĩa",
      desc: "Phiên bản dành riêng cho phòng máy trường học và máy cũ 2 GB RAM, tích hợp ứng dụng đóng băng OverlayFS (caramos-freeze) và phát cài LAN PXE.",
      bullets: [
        "Mở băng 1 phiên (thaw-once) để giáo viên cập nhật rồi tự đóng băng lại",
        "Giữ bền vững thư mục ~/Bai-tap khi dùng vùng đệm ổ cứng",
        "Tiêu thụ RAM thấp hơn đáng kể so với môi trường GNOME",
      ],
    },
    "boot-menu": {
      img: "/assets/screenshots/boot-menu.webp",
      alt: "Ảnh chụp QEMU thật menu khởi động GRUB CaramOS Debian 13",
      title: "Menu khởi động GRUB UEFI/BIOS & Cứu hộ tự động",
      desc: "Chụp trực tiếp khi khởi động ảnh ISO CaramOS trên QEMU OVMF UEFI: hỗ trợ cả Legacy BIOS lẫn UEFI, có sẵn mục đồ họa tương thích (nomodeset).",
      bullets: [
        "Xuất nhật ký serial song song để GitHub Actions tự kiểm thử boot trên QEMU",
        "Cơ chế caramos-boot-success tự giữ menu 10 giây nếu lần khởi động trước gặp lỗi",
        "Bản Server dùng giao diện GRUB văn bản + serial console không ẩn log nhân",
      ],
    },
  };

  const galleryTabs = document.querySelectorAll(".gallery-tab");
  const galleryImg = document.getElementById("gallery-img");
  const galleryTitle = document.getElementById("gallery-title");
  const galleryDesc = document.getElementById("gallery-desc");
  const galleryBullets = document.getElementById("gallery-bullets");
  const galleryCounter = document.getElementById("gallery-counter");
  const galleryPrev = document.getElementById("gallery-prev");
  const galleryNext = document.getElementById("gallery-next");
  let activeShotIndex = 0;

  function renderShot(key) {
    const idx = SHOT_ORDER.indexOf(key);
    if (idx === -1) return;
    activeShotIndex = idx;
    const item = SHOTS[key];
    if (!item || !galleryImg) return;

    galleryImg.classList.add("swapping");
    window.setTimeout(() => {
      galleryImg.src = item.img;
      galleryImg.alt = item.alt;
      galleryImg.classList.remove("swapping");
    }, REDUCED_MOTION ? 0 : 120);

    if (galleryCounter) {
      galleryCounter.textContent = `${String(idx + 1).padStart(2, "0")} / ${String(SHOT_ORDER.length).padStart(2, "0")}`;
    }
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
  if (galleryPrev) {
    galleryPrev.addEventListener("click", () => {
      const prev = (activeShotIndex - 1 + SHOT_ORDER.length) % SHOT_ORDER.length;
      renderShot(SHOT_ORDER[prev]);
    });
  }
  if (galleryNext) {
    galleryNext.addEventListener("click", () => {
      const next = (activeShotIndex + 1) % SHOT_ORDER.length;
      renderShot(SHOT_ORDER[next]);
    });
  }
  renderShot(SHOT_ORDER[0]);

  // 9. Lightbox toàn màn hình
  const lightbox = document.getElementById("lightbox");
  const lightboxImg = document.getElementById("lightbox-img");
  const lightboxTitle = document.getElementById("lightbox-title");
  const lightboxDesc = document.getElementById("lightbox-desc");
  const lightboxCounter = document.getElementById("lightbox-counter");
  const lightboxPrev = document.getElementById("lightbox-prev");
  const lightboxNext = document.getElementById("lightbox-next");
  const galleryZoomTrigger = document.getElementById("gallery-zoom-trigger");
  const heroExpandBtn = document.getElementById("hero-expand-btn");
  let lightboxIndex = 0;

  function syncLightbox(idx) {
    lightboxIndex = (idx + SHOT_ORDER.length) % SHOT_ORDER.length;
    const item = SHOTS[SHOT_ORDER[lightboxIndex]];
    if (!item) return;
    if (lightboxImg) {
      lightboxImg.src = item.img;
      lightboxImg.alt = item.alt;
    }
    if (lightboxTitle) lightboxTitle.textContent = item.title;
    if (lightboxDesc) lightboxDesc.textContent = item.desc;
    if (lightboxCounter) {
      lightboxCounter.textContent = `${String(lightboxIndex + 1).padStart(2, "0")} / ${String(SHOT_ORDER.length).padStart(2, "0")}`;
    }
  }

  function openLightbox(idx) {
    if (!lightbox) return;
    syncLightbox(idx);
    lightbox.hidden = false;
    window.requestAnimationFrame(() => lightbox.classList.add("open"));
    document.body.style.overflow = "hidden";
  }

  function closeLightbox() {
    if (!lightbox || lightbox.hidden) return;
    lightbox.classList.remove("open");
    document.body.style.overflow = "";
    window.setTimeout(() => {
      lightbox.hidden = true;
    }, REDUCED_MOTION ? 0 : 180);
  }

  if (galleryZoomTrigger) {
    galleryZoomTrigger.addEventListener("click", () => openLightbox(activeShotIndex));
  }
  if (heroExpandBtn) {
    heroExpandBtn.addEventListener("click", () => {
      openLightbox(splitPct < 20 ? 1 : 0);
    });
  }
  if (lightbox) {
    lightbox.querySelectorAll("[data-lightbox-close]").forEach((el) => {
      el.addEventListener("click", closeLightbox);
    });
  }
  if (lightboxPrev) {
    lightboxPrev.addEventListener("click", () => syncLightbox(lightboxIndex - 1));
  }
  if (lightboxNext) {
    lightboxNext.addEventListener("click", () => syncLightbox(lightboxIndex + 1));
  }
  document.addEventListener("keydown", (ev) => {
    if (!lightbox || lightbox.hidden) return;
    if (ev.key === "Escape") closeLightbox();
    else if (ev.key === "ArrowLeft") syncLightbox(lightboxIndex - 1);
    else if (ev.key === "ArrowRight") syncLightbox(lightboxIndex + 1);
  });

  // 10. Terminal tương tác có hiệu ứng xuất hiện từng dòng mượt
  const TERM_DEMOS = {
    doctor: {
      cmd: "caramos-ui doctor",
      lines: [
        { cls: "t-cmd", text: "$ caramos-ui doctor" },
        { cls: "t-dim", text: "" },
        { cls: "t-head", text: "CaramOS Doctor — desktop (Debian 13) · Đã cài đặt · Kernel 6.12-amd64" },
        { cls: "t-dim", text: "Tổng kết: 7 đạt · 0 cảnh báo · 0 lỗi" },
        { cls: "t-dim", text: "" },
        { cls: "t-ok", text: "  [ĐẠT] Bộ nhớ ảo ZRAM / Swap — Đang hoạt động" },
        { cls: "t-ok", text: "  [ĐẠT] Dung lượng phân vùng gốc (/) — Đã dùng 28%" },
        { cls: "t-ok", text: "  [ĐẠT] Dịch vụ nền systemd — 0 dịch vụ lỗi" },
        { cls: "t-ok", text: "  [ĐẠT] Quản lý mạng (NetworkManager) — active" },
        { cls: "t-ok", text: "  [ĐẠT] Trình đăng nhập GDM3 (GNOME Wayland) — active" },
        { cls: "t-ok", text: "  [ĐẠT] Bộ gõ Tiếng Việt (Fcitx5 + GTK_IM_MODULE) — sẵn sàng" },
        { cls: "t-ok", text: "  [ĐẠT] Hệ thống âm thanh PipeWire — hoạt động" },
      ],
    },
    snapshot: {
      cmd: "sudo caramos-ui snapshot list",
      lines: [
        { cls: "t-cmd", text: "$ sudo caramos-ui snapshot create --label pre-ota" },
        { cls: "t-ok", text: "  [OK] Đã tạo điểm khôi phục '1798796400-pre-ota' (14 tệp, phạm vi: system)" },
        { cls: "t-dim", text: "" },
        { cls: "t-cmd", text: "$ sudo caramos-ui snapshot list" },
        { cls: "t-out", text: "  - 1798796400-pre-ota   [system]   14 tệp" },
        { cls: "t-out", text: "  - 1798710200-manual    [system]   14 tệp" },
        { cls: "t-dim", text: "" },
        { cls: "t-cmd", text: "$ sudo caramos-ui snapshot restore latest" },
        { cls: "t-ok", text: "  [OK] Đã khôi phục 14 tệp cấu hình từ điểm 'latest'" },
      ],
    },
    freeze: {
      cmd: "sudo caramos-freeze status",
      lines: [
        { cls: "t-cmd", text: "$ sudo caramos-freeze status" },
        { cls: "t-head", text: "Trạng thái hiện tại : ĐANG ĐÓNG BĂNG (overlayfs)" },
        { cls: "t-out", text: "Vùng đệm đang dùng  : disk-image (/var/lib/caramos-freeze/scratch.img · 4 GiB)" },
        { cls: "t-ok", text: "Giữ ~/Bai-tap       : CÓ (bền vững qua cả frozen, thaw-once và thawed)" },
        { cls: "t-out", text: "Lần khởi động tới   : frozen" },
        { cls: "t-dim", text: "" },
        { cls: "t-dim", text: "# Mở băng đúng 1 phiên để cập nhật rồi tự đóng băng lại:" },
        { cls: "t-cmd", text: "$ sudo caramos-freeze thaw-once && sudo reboot" },
      ],
    },
    server: {
      cmd: "sudo caramos-server audit",
      lines: [
        { cls: "t-cmd", text: "$ sudo caramos-server audit" },
        { cls: "t-dim", text: "" },
        { cls: "t-head", text: "CaramOS Server Security & Health Audit — Điểm: 100/100 (6/6 đạt)" },
        { cls: "t-dim", text: "" },
        { cls: "t-ok", text: "  [ĐẠT] OpenSSH khóa đăng nhập root (no)" },
        { cls: "t-ok", text: "  [ĐẠT] Tường lửa UFW (active — mở 22/tcp, 9090/tcp)" },
        { cls: "t-ok", text: "  [ĐẠT] Chống dò mật khẩu Fail2ban (active — backend=systemd)" },
        { cls: "t-ok", text: "  [ĐẠT] Cập nhật bảo mật tự động (active)" },
        { cls: "t-ok", text: "  [ĐẠT] Dịch vụ nền systemd (0 lỗi)" },
        { cls: "t-ok", text: "  [ĐẠT] Dung lượng phân vùng gốc / (18%)" },
      ],
    },
  };

  const termOutput = document.getElementById("terminal-output");
  const termTabsWrap = document.getElementById("terminal-tabs");
  const termCopyBtn = document.getElementById("term-copy-btn");
  const syncTermSegmented = initSegmented(termTabsWrap);
  let activeTermKey = "doctor";

  function renderTerminal(key) {
    const demo = TERM_DEMOS[key];
    if (!demo || !termOutput) return;
    activeTermKey = key;
    termOutput.innerHTML = "";
    demo.lines.forEach((line, i) => {
      const row = document.createElement("div");
      row.className = `term-line ${line.cls}`;
      if (!REDUCED_MOTION) {
        row.style.animationDelay = `${i * 22}ms`;
      }
      row.textContent = line.text || "\u00a0";
      termOutput.appendChild(row);
    });
    if (termTabsWrap) {
      termTabsWrap.querySelectorAll(".seg-btn").forEach((btn) => {
        const active = btn.getAttribute("data-term") === key;
        btn.classList.toggle("active", active);
        btn.setAttribute("aria-selected", String(active));
      });
      syncTermSegmented();
    }
  }

  if (termTabsWrap) {
    termTabsWrap.querySelectorAll(".seg-btn").forEach((btn) => {
      btn.addEventListener("click", () => renderTerminal(btn.getAttribute("data-term")));
    });
  }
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

  // 11. Tab hướng dẫn cài đặt + sao chép
  const installTabsWrap = document.getElementById("install-tabs");
  const syncInstallSegmented = initSegmented(installTabsWrap);
  const installPanels = {
    usb: document.getElementById("install-panel-usb"),
    sha: document.getElementById("install-panel-sha"),
    pxe: document.getElementById("install-panel-pxe"),
  };

  if (installTabsWrap) {
    installTabsWrap.querySelectorAll(".seg-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        const key = btn.getAttribute("data-install");
        installTabsWrap.querySelectorAll(".seg-btn").forEach((t) => {
          const active = t.getAttribute("data-install") === key;
          t.classList.toggle("active", active);
          t.setAttribute("aria-selected", String(active));
        });
        syncInstallSegmented();
        Object.entries(installPanels).forEach(([k, panel]) => {
          if (panel) panel.hidden = k !== key;
        });
      });
    });
  }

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

  // 12. Đồng bộ trạng thái phát hành thật từ GitHub Releases API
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
      const data =
        published.find((r) => Array.isArray(r.assets) && r.assets.length > 0) || published[0];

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
