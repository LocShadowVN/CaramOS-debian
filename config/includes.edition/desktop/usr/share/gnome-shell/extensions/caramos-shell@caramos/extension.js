import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Gio from 'gi://Gio';
import St from 'gi://St';
import Cairo from 'gi://cairo';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import * as QuickSettings from 'resource:///org/gnome/shell/ui/quickSettings.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const RIGHT_PILL_CLASSES = [
    'caramos-right-seg',
    'caramos-right-first',
    'caramos-right-mid',
    'caramos-right-last',
    'caramos-right-only',
];

const LOOK_PANEL_CLASSES = [
    'caramos-look-caramos',
    'caramos-look-caramos-classic',
    'caramos-look-windows',
    'caramos-look-macos',
    'caramos-look-hyprland',
    'caramos-look-unity',
    'caramos-look-dark',
];

const LEFT_PILL_CLASS = 'caramos-left-pill';
const ARCMENU_SCHEMA_DIR = '/usr/share/gnome-shell/extensions/arcmenu@arcmenu.com/schemas';
const DING_SCHEMA_DIR = '/usr/share/gnome-shell/extensions/ding@rastersoft.com/schemas';
const DTP_SCHEMA_DIR = '/usr/share/gnome-shell/extensions/dash-to-panel@jderose9.github.com/schemas';
const SPIN_DURATION_MS = 300;

// Bảng âm lịch Việt Nam 400 năm (1800–2199, UTC+7) đồng bộ CaramOS gốc
const LUNAR_FIRST_YEAR = 1800;
const LUNAR_YEARS = [
    0x4ad518, 0x2b582b, 0x1b5021, 0x36a496, 0x3b2429, 0x3a49de, 0x1a4c30, 0x149c25, 0x295d5a, 0x256c2c,
    0x2d6822, 0x5b50d8, 0x1d502b, 0x1d241f, 0x5a4c94, 0x2a4c27, 0x54ad9c, 0x14b42e, 0x25b423, 0x2da919,
    0x36a82c, 0x2e9021, 0x6d24d6, 0x352429, 0x6a55de, 0x2a5830, 0x14b825, 0x2ab55a, 0x2b542d, 0x36a822,
    0x769118, 0x3a902b, 0x752a60, 0x352832, 0x2a5827, 0x54d99c, 0x15682f, 0x2b5423, 0x5b4919, 0x1d482c,
    0x3a9421, 0x5928d6, 0x192c28, 0x2a6ddd, 0x2ab430, 0x15a825, 0x2d655a, 0x2ea42d, 0x2d4823, 0x6c9517,
    0x2c942a, 0x692e1f, 0x295432, 0x2ab426, 0x55b1dc, 0x16d02f, 0x36a424, 0x764959, 0x3a482c, 0x349421,
    0x6934d6, 0x295828, 0x4ada1d, 0x2b6830, 0x1b5026, 0x3aa55a, 0x3d242d, 0x3a4823, 0x349918, 0x14ac29,
    0x295e9e, 0x256c31, 0x2d6827, 0x5b519c, 0x1d902f, 0x1d2424, 0x5a4d59, 0x2a4c2b, 0x14ac20, 0x296cd5,
    0x2ab428, 0x55a9dd, 0x36a830, 0x2e9026, 0x6d255b, 0x35242d, 0x2a5422, 0x54b517, 0x14d82a, 0x2ab41e,
    0x56a894, 0x16c827, 0x36959c, 0x3a942e, 0x352824, 0x2a5959, 0x2a5c2b, 0x155820, 0x2ad4d5, 0x2b5428,
    0x5b4a1e, 0x1d4831, 0x1a9426, 0x592d5b, 0x192c2e, 0x326c22, 0x556918, 0x15a82b, 0x2da420, 0x5d4895,
    0x2d4828, 0x6c959d, 0x2c9430, 0x292c24, 0x52ad59, 0x0ab42c, 0x15b421, 0x2da4d6, 0x36a429, 0x7649df,
    0x3a4832, 0x349426, 0x69359b, 0x29582e, 0x0ad823, 0x56d517, 0x1b502b, 0x3aa420, 0x7a4896, 0x3a4828,
    0x34999d, 0x14ac2f, 0x295c24, 0x535959, 0x0d682c, 0x1b5421, 0x5b24d7, 0x1d2429, 0x5a4e1e, 0x2a5431,
    0x14ac26, 0x296d9a, 0x2ab42d, 0x15a823, 0x6d5518, 0x2e902b, 0x2d2420, 0x6a5495, 0x2a5428, 0x54b5dc,
    0x15582f, 0x2ad424, 0x56a95a, 0x17482c, 0x369421, 0x7528d7, 0x39282a, 0x325a1e, 0x2a5c30, 0x155826,
    0x2ad59b, 0x2b642d, 0x1b4823, 0x3a9518, 0x1c942b, 0x192c1f, 0x325cd4, 0x126c27, 0x156ddc, 0x15ac2e,
    0x2da424, 0x5d495a, 0x2d482d, 0x2c9421, 0x692d16, 0x293429, 0x52ae1e, 0x0ab430, 0x16b425, 0x2da99b,
    0x36a42e, 0x364823, 0x749518, 0x34942b, 0x295420, 0x52b494, 0x12d827, 0x16d5dc, 0x1b542f, 0x3b2424,
    0x7a495a, 0x3a482d, 0x349822, 0x2958d6, 0x295c28, 0x555a1e, 0x15a831, 0x2d5425, 0x5b255b, 0x1d242e,
    0x1a4c23, 0x54ad17, 0x14ac2a, 0x296c1f, 0x556895, 0x15a827, 0x2d95dc, 0x2e942f, 0x352425, 0x6a5559,
    0x2a542c, 0x14b421, 0x2ab516, 0x2ad428, 0x56aa5e, 0x174831, 0x369426, 0x75299b, 0x39282e, 0x325823,
    0x64b918, 0x15582a, 0x2ad41f, 0x56c895, 0x1b4828, 0x3a959c, 0x1c942f, 0x192c24, 0x325d59, 0x12ac2b,
    0x156c20, 0x2b68d6, 0x2da829, 0x5d4ade, 0x2e4831, 0x2c9426, 0x692d9b, 0x29342d, 0x12b422, 0x256d57,
    0x16b42a, 0x2ea81f, 0x6d4895, 0x364828, 0x7495dd, 0x34942f, 0x295424, 0x52b559, 0x12d82c, 0x1ad420,
    0x36a8d6, 0x3b2829, 0x3a4a1f, 0x3a4c30, 0x349826, 0x29599b, 0x296c2d, 0x156822, 0x2b5517, 0x2d542a,
    0x1d2820, 0x3a4cd4, 0x2a4c27, 0x54addc, 0x14ac2f, 0x2a6c23, 0x556959, 0x15a82c, 0x2d9421, 0x5d2916,
    0x352829, 0x6a561e, 0x325431, 0x24b425, 0x2ab59a, 0x2ad42d, 0x16a823, 0x369517, 0x3a942a, 0x352820,
    0x7454d5, 0x325827, 0x6559dc, 0x15582f, 0x2ad424, 0x5ad159, 0x1b502c, 0x3a9421, 0x3a2917, 0x1a2c28,
    0x525e1d, 0x12ac30, 0x256c25, 0x2b699a, 0x2da82d, 0x1d5023, 0x5c9518, 0x2d142a, 0x2a2c1f, 0x54ac94,
    0x12b427, 0x25addc, 0x16d42f, 0x36a825, 0x6d515b, 0x36882d, 0x351422, 0x6a3517, 0x2a542a, 0x52b65e,
    0x135831, 0x2ad426, 0x36a99c, 0x3b282e, 0x3a8824, 0x751919, 0x35282c, 0x2a5820, 0x54d8d5, 0x156828,
    0x2b55dd, 0x2d942f, 0x1d4825, 0x3a955a, 0x2a942d, 0x152c21, 0x2a5d16, 0x2aac29, 0x556adf, 0x15a831,
    0x2da426, 0x6d499c, 0x35482f, 0x2c5423, 0x692d58, 0x25342b, 0x2ab420, 0x55a895, 0x16c828, 0x36a5dd,
    0x3aa430, 0x364825, 0x74555a, 0x34982d, 0x255822, 0x4ab516, 0x2b5829, 0x1b501f, 0x36a454, 0x3aa426,
    0x3a499c, 0x1a2c2e, 0x149c23, 0x255d57, 0x256c2a, 0x2b6820, 0x5b50d6, 0x1d5028, 0x5d25dd, 0x2d2430,
    0x2a4c25, 0x54ad99, 0x14b42c, 0x25b421, 0x4da917, 0x36a829, 0x6e929f, 0x369032, 0x352427, 0x6a559b,
    0x2a582e, 0x14b823, 0x2ab558, 0x2ad42a, 0x16a820, 0x7694d5, 0x3a9029, 0x7529dd, 0x352830, 0x2a5825,
    0x54d99a, 0x15682c, 0x2b5421, 0x5b2917, 0x1d482a, 0x3a941e, 0x592894, 0x192c26, 0x2a5d9b, 0x2aac2d,
    0x156823, 0x2d5558, 0x2ea42b, 0x2d4820, 0x6c94d5, 0x2c9428, 0x692ddd, 0x29342f, 0x0ab424, 0x55ad99,
];

function gregorianMonthLen(year, month) {
    if (month === 2) {
        return (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0 ? 29 : 28;
    }
    return month === 4 || month === 6 || month === 9 || month === 11 ? 30 : 31;
}

function caramosLunar(day, month, year) {
    if (year < LUNAR_FIRST_YEAR || year > LUNAR_FIRST_YEAR + LUNAR_YEARS.length) return null;
    if (month < 1 || month > 12 || day < 1 || day > gregorianMonthLen(year, month)) return null;
    let days = day - 1;
    for (let m = 1; m < month; m += 1) days += gregorianMonthLen(year, m);
    let idx = year - LUNAR_FIRST_YEAR;
    let lYear = year;
    if (idx === LUNAR_YEARS.length || days < (LUNAR_YEARS[idx] & 63)) {
        idx -= 1;
        lYear -= 1;
        days += gregorianMonthLen(lYear, 2) === 29 ? 366 : 365;
    }
    if (idx < 0) return null;
    const entry = LUNAR_YEARS[idx];
    days -= (entry & 63);
    const leapMonth = (entry >> 6) & 15;
    const count = leapMonth > 0 ? 13 : 12;
    for (let place = 0; place < count; place += 1) {
        const len = 29 + ((entry >> (10 + place)) & 1);
        if (days < len) {
            const lMonth = leapMonth > 0 && place >= leapMonth ? place : place + 1;
            const leap = leapMonth > 0 && place === leapMonth;
            return {day: days + 1, month: lMonth, year: lYear, leap};
        }
        days -= len;
    }
    return null;
}

function formatLunarShort(lunar) {
    if (!lunar) return '';
    const mName = lunar.month === 1 ? 'Giêng' : lunar.month === 12 ? 'Chạp' : String(lunar.month);
    const leap = lunar.leap ? ' nhuận' : '';
    if (lunar.day === 1) return `Mùng 1 tháng ${mName}${leap}`;
    if (lunar.day === 15) return `Rằm tháng ${mName}${leap}`;
    return `${lunar.day}/${lunar.month}${leap} âm lịch`;
}

function settingsHasKey(settings, key) {
    try {
        return Boolean(settings?.settings_schema?.has_key(key));
    } catch {
        return false;
    }
}

function loadOptionalSettings(schemaId, fallbackDir = null) {
    try {
        const defaultSource = Gio.SettingsSchemaSource.get_default();
        let schema = defaultSource ? defaultSource.lookup(schemaId, true) : null;
        if (!schema && fallbackDir && GLib.file_test(fallbackDir, GLib.FileTest.IS_DIR)) {
            const extSource = Gio.SettingsSchemaSource.new_from_directory(
                fallbackDir,
                defaultSource,
                false
            );
            schema = extSource.lookup(schemaId, true);
        }
        if (schema) {
            return new Gio.Settings({settings_schema: schema});
        }
    } catch (e) {
        console.warn(`[caramos-shell] Không nạp được schema ${schemaId}:`, e);
    }
    return null;
}

function spawnCaramCommand(argv) {
    try {
        const proc = Gio.Subprocess.new(argv, Gio.SubprocessFlags.NONE);
        proc.wait_async(null, () => {});
    } catch (e) {
        console.error(`[caramos-shell] Không thể chạy lệnh: ${argv.join(' ')}`, e);
    }
}

function readPanelAlignIsLeft() {
    try {
        const path = GLib.build_filenamev([GLib.get_home_dir(), '.config', 'caramos', 'panel-align']);
        const [ok, bytes] = GLib.file_get_contents(path);
        if (ok && bytes) {
            return new TextDecoder().decode(bytes).trim() === 'left';
        }
    } catch {
        // Mặc định căn giữa
    }
    return false;
}

function readActiveLookConfig() {
    try {
        const path = GLib.build_filenamev([GLib.get_home_dir(), '.config', 'caramos', 'active-look.json']);
        const [ok, bytes] = GLib.file_get_contents(path);
        if (ok && bytes) {
            const parsed = JSON.parse(new TextDecoder().decode(bytes));
            if (parsed && typeof parsed === 'object') {
                return parsed;
            }
        }
    } catch {
        // Chưa có active-look.json -> mặc định CaramOS
    }
    return null;
}

function readRecentHelpRequests() {
    try {
        const statePath = GLib.build_filenamev([
            GLib.get_user_state_dir(),
            'caramos-help',
            'requests.json',
        ]);
        const legacyPath = GLib.build_filenamev([
            GLib.get_home_dir(),
            '.local',
            'share',
            'caramos-help',
            'requests.json',
        ]);
        const path = GLib.file_test(statePath, GLib.FileTest.EXISTS)
            ? statePath
            : legacyPath;
        const [ok, bytes] = GLib.file_get_contents(path);
        if (!ok || !bytes) return [];
        const parsed = JSON.parse(new TextDecoder().decode(bytes));
        const list = Array.isArray(parsed)
            ? parsed
            : (Array.isArray(parsed?.requests) ? parsed.requests : []);
        return list.slice(0, 3);
    } catch {
        return [];
    }
}

function findFirstIconActor(actor) {
    if (!actor) return null;
    if (actor instanceof St.Icon) return actor;
    if (typeof actor.get_children === 'function') {
        for (const child of actor.get_children()) {
            const found = findFirstIconActor(child);
            if (found) return found;
        }
    }
    return null;
}

// ---------------------------------------------------------------------------
// 1. Thanh menu trên cùng (macOS Tahoe Liquid Glass / Unity Classic)
// ---------------------------------------------------------------------------
const CaramTopBar = GObject.registerClass(
class CaramTopBar extends St.BoxLayout {
    _init(onOpenLauncher) {
        super._init({
            style_class: 'caramos-topbar',
            reactive: true,
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._onOpenLauncher = onOpenLauncher;
        this._signals = [];
        this._timerId = 0;

        this._leftBox = new St.BoxLayout({
            x_align: Clutter.ActorAlign.START,
            y_align: Clutter.ActorAlign.CENTER,
            x_expand: true,
        });

        this._logoBtn = new St.Button({
            style_class: 'caramos-topbar-btn',
            reactive: true,
            can_focus: true,
            child: new St.Icon({
                icon_name: 'caramos-logo-symbolic',
                fallback_icon_name: 'start-here-symbolic',
                icon_size: 16,
            }),
        });
        this._logoBtn.connect('clicked', () => {
            if (typeof this._onOpenLauncher === 'function') {
                this._onOpenLauncher();
            }
        });
        this._leftBox.add_child(this._logoBtn);

        this._appLabel = new St.Label({
            text: 'CaramOS',
            style_class: 'caramos-topbar-appname',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._leftBox.add_child(this._appLabel);

        this._menuHintBox = new St.BoxLayout({y_align: Clutter.ActorAlign.CENTER});
        for (const label of ['Tệp', 'Sửa', 'Xem', 'Cửa sổ', 'Trợ giúp']) {
            this._menuHintBox.add_child(new St.Label({
                text: label,
                style_class: 'caramos-topbar-menu-item',
                y_align: Clutter.ActorAlign.CENTER,
            }));
        }
        this._leftBox.add_child(this._menuHintBox);

        this._rightBox = new St.BoxLayout({
            x_align: Clutter.ActorAlign.END,
            y_align: Clutter.ActorAlign.CENTER,
        });

        this._settingsBtn = new St.Button({
            style_class: 'caramos-topbar-btn',
            reactive: true,
            child: new St.Icon({
                icon_name: 'preferences-system-symbolic',
                icon_size: 14,
            }),
        });
        this._settingsBtn.connect('clicked', () => {
            spawnCaramCommand(['/usr/local/bin/caramos-settings', '--page', 'looks']);
        });
        this._rightBox.add_child(this._settingsBtn);

        this._clockLabel = new St.Label({
            text: '',
            style_class: 'caramos-topbar-clock',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._clockBtn = new St.Button({
            style_class: 'caramos-topbar-btn',
            reactive: true,
            child: this._clockLabel,
        });
        this._clockBtn.connect('clicked', () => {
            try {
                Main.panel?.statusArea?.dateMenu?.menu?.toggle();
            } catch {
                // Bỏ qua nếu dateMenu chưa sẵn sàng
            }
        });
        this._rightBox.add_child(this._clockBtn);

        this.add_child(this._leftBox);
        this.add_child(this._rightBox);

        this._connect(global.display, 'notify::focus-window', () => this._updateFocusedApp());
        this._updateFocusedApp();
        this._updateClock();
        this._timerId = GLib.timeout_add_seconds(GLib.PRIORITY_LOW, 15, () => {
            this._updateClock();
            return GLib.SOURCE_CONTINUE;
        });
    }

    _connect(obj, sig, fn) {
        if (!obj) return;
        const id = obj.connect(sig, fn);
        this._signals.push([obj, id]);
    }

    applyStyle(mode, isDark) {
        this.remove_style_class_name('caramos-topbar-dark');
        this.remove_style_class_name('caramos-topbar-unity');
        const isUnity = mode === 'unity';
        if (isUnity) {
            this.add_style_class_name('caramos-topbar-unity');
            this._logoBtn.visible = false;
            this._menuHintBox.visible = false;
        } else {
            if (isDark) this.add_style_class_name('caramos-topbar-dark');
            this._logoBtn.visible = true;
            this._menuHintBox.visible = true;
        }
        this._mode = mode;
        this._updateFocusedApp();
        this._updateClock();
    }

    syncGeometry() {
        const mon = Main.layoutManager?.primaryMonitor;
        if (!mon) return;
        this.set_position(mon.x, mon.y);
        this.set_size(mon.width, 26);
    }

    _updateFocusedApp() {
        try {
            const win = global.display?.focus_window;
            let name = this._mode === 'macos' ? 'Finder' : 'CaramOS';
            if (win) {
                const wmClass = win.get_wm_class?.() || '';
                const title = win.get_title?.() || '';
                if (wmClass) name = wmClass.replace(/^org\.gnome\./, '').replace(/\.desktop$/i, '');
                else if (title) name = title.slice(0, 28);
            }
            this._appLabel.text = name;
        } catch {
            this._appLabel.text = 'CaramOS';
        }
    }

    _updateClock() {
        const now = new Date();
        const days = ['CN', 'Th 2', 'Th 3', 'Th 4', 'Th 5', 'Th 6', 'Th 7'];
        const hh = String(now.getHours()).padStart(2, '0');
        const mm = String(now.getMinutes()).padStart(2, '0');
        if (this._mode === 'macos') {
            this._clockLabel.text = `${days[now.getDay()]} ${now.getDate()} thg ${now.getMonth() + 1}  ${hh}:${mm}`;
        } else {
            this._clockLabel.text = `${hh}:${mm}`;
        }
    }

    destroy() {
        if (this._timerId) {
            GLib.Source.remove(this._timerId);
            this._timerId = 0;
        }
        for (const [obj, id] of this._signals || []) {
            try {
                obj.disconnect(id);
            } catch {
                // Bỏ qua
            }
        }
        this._signals = [];
        super.destroy();
    }
});

// ---------------------------------------------------------------------------
// 2. Đảo Workspace kiểu Hyprland Catppuccin (chấm tròn -> viên thuốc 28px)
// ---------------------------------------------------------------------------
const CaramWorkspacePill = GObject.registerClass(
class CaramWorkspacePill extends St.BoxLayout {
    _init() {
        super._init({
            style_class: 'caramos-ws-island',
            reactive: true,
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._signals = [];
        const wm = global.workspace_manager;
        if (wm) {
            this._connect(wm, 'active-workspace-changed', () => this._rebuild());
            this._connect(wm, 'notify::n-workspaces', () => this._rebuild());
            this._connect(wm, 'workspace-added', () => this._rebuild());
            this._connect(wm, 'workspace-removed', () => this._rebuild());
        }
        this.connect('scroll-event', (_actor, event) => {
            try {
                const dir = event.get_scroll_direction();
                const mgr = global.workspace_manager;
                if (!mgr) return Clutter.EVENT_PROPAGATE;
                const active = mgr.get_active_workspace_index();
                const total = Math.max(1, mgr.n_workspaces);
                if (dir === Clutter.ScrollDirection.UP || dir === Clutter.ScrollDirection.LEFT) {
                    const prev = (active - 1 + total) % total;
                    mgr.get_workspace_by_index(prev)?.activate(global.get_current_time());
                    return Clutter.EVENT_STOP;
                }
                if (dir === Clutter.ScrollDirection.DOWN || dir === Clutter.ScrollDirection.RIGHT) {
                    const next = (active + 1) % total;
                    mgr.get_workspace_by_index(next)?.activate(global.get_current_time());
                    return Clutter.EVENT_STOP;
                }
            } catch {
                // Bỏ qua lỗi cuộn chuột
            }
            return Clutter.EVENT_PROPAGATE;
        });
        this._rebuild();
    }

    _connect(obj, sig, fn) {
        const id = obj.connect(sig, fn);
        this._signals.push([obj, id]);
    }

    setDark(isDark) {
        if (isDark) this.add_style_class_name('caramos-ws-island-dark');
        else this.remove_style_class_name('caramos-ws-island-dark');
    }

    _rebuild() {
        this.destroy_all_children();
        const wm = global.workspace_manager;
        if (!wm) return;
        const count = Math.max(4, Math.min(8, wm.n_workspaces));
        const activeIdx = wm.get_active_workspace_index();
        for (let i = 0; i < count; i += 1) {
            const dot = new St.Widget({
                style_class: i === activeIdx ? 'caramos-ws-dot-active' : 'caramos-ws-dot',
                y_align: Clutter.ActorAlign.CENTER,
            });
            const btn = new St.Button({
                style_class: 'caramos-ws-btn',
                reactive: true,
                can_focus: true,
                child: dot,
                accessible_name: `Không gian làm việc ${i + 1}`,
            });
            const targetIdx = i;
            btn.connect('clicked', () => {
                try {
                    const ws = wm.get_workspace_by_index(targetIdx);
                    if (ws) ws.activate(global.get_current_time());
                } catch {
                    // Bỏ qua nếu workspace ngoài giới hạn
                }
            });
            this.add_child(btn);
        }
    }

    destroy() {
        for (const [obj, id] of this._signals || []) {
            try {
                obj.disconnect(id);
            } catch {
                // Bỏ qua
            }
        }
        this._signals = [];
        super.destroy();
    }
});

// ---------------------------------------------------------------------------
// 3. Widget "Hôm nay" + Âm lịch Việt Nam + Pha mặt trăng Cairo (Windows 11 / CaramOS)
// ---------------------------------------------------------------------------
const CaramTodayWidget = GObject.registerClass(
class CaramTodayWidget extends St.Button {
    _init() {
        super._init({
            style_class: 'caramos-today-btn',
            reactive: true,
            can_focus: true,
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._lunarDay = 1;
        this._shownKey = '';

        const box = new St.BoxLayout({
            style_class: 'caramos-today-box',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._moon = new St.DrawingArea({
            width: 22,
            height: 22,
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._moon.connect('repaint', area => this._drawMoon(area));

        const lines = new St.BoxLayout({
            orientation: Clutter.Orientation.VERTICAL,
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._dayLabel = new St.Label({style_class: 'caramos-today-day'});
        this._lunarLabel = new St.Label({style_class: 'caramos-today-lunar'});
        lines.add_child(this._dayLabel);
        lines.add_child(this._lunarLabel);

        box.add_child(this._moon);
        box.add_child(lines);
        this.set_child(box);

        this.connect('clicked', () => {
            try {
                Main.panel?.statusArea?.dateMenu?.menu?.toggle();
            } catch {
                // Bỏ qua
            }
        });

        this._update();
        this._timerId = GLib.timeout_add_seconds(GLib.PRIORITY_LOW, 60, () => {
            this._update();
            return GLib.SOURCE_CONTINUE;
        });
    }

    setDark(isDark) {
        if (isDark) this.add_style_class_name('caramos-today-btn-dark');
        else this.remove_style_class_name('caramos-today-btn-dark');
    }

    _update() {
        const now = new Date();
        const key = `${now.getFullYear()}-${now.getMonth() + 1}-${now.getDate()}`;
        if (key === this._shownKey) return;
        this._shownKey = key;
        const days = ['Chủ nhật', 'Thứ Hai', 'Thứ Ba', 'Thứ Tư', 'Thứ Năm', 'Thứ Sáu', 'Thứ Bảy'];
        this._dayLabel.text = `${days[now.getDay()]}, ${now.getDate()}/${now.getMonth() + 1}`;
        const lunar = caramosLunar(now.getDate(), now.getMonth() + 1, now.getFullYear());
        if (lunar) {
            this._lunarDay = lunar.day;
            this._lunarLabel.text = formatLunarShort(lunar);
            if (lunar.day === 1 || lunar.day === 15) {
                this._lunarLabel.add_style_class_name('caramos-today-lunar-notable');
            } else {
                this._lunarLabel.remove_style_class_name('caramos-today-lunar-notable');
            }
        } else {
            this._lunarLabel.text = '';
        }
        this._moon.queue_repaint();
    }

    _drawMoon(area) {
        try {
            const cr = area.get_context();
            const [w, h] = area.get_surface_size();
            const r = Math.min(w, h) / 2 - 1.5;
            const cx = w / 2;
            const cy = h / 2;
            const phase = ((this._lunarDay || 1) - 1) / 29.53;
            const lit = [0.98, 0.80, 0.36, 1.0];
            const dark = [0.20, 0.27, 0.42, 0.92];

            cr.arc(cx, cy, r, 0, 2 * Math.PI);
            cr.setSourceRGBA(dark[0], dark[1], dark[2], dark[3]);
            cr.fill();

            if (phase < 0.5) cr.arc(cx, cy, r, -Math.PI / 2, Math.PI / 2);
            else cr.arcNegative(cx, cy, r, -Math.PI / 2, Math.PI / 2);
            cr.closePath();
            cr.setSourceRGBA(lit[0], lit[1], lit[2], lit[3]);
            cr.fill();

            const k = Math.cos(2 * Math.PI * phase);
            const rx = Math.max(0.01, Math.abs(k) * r);
            cr.save();
            cr.translate(cx, cy);
            cr.scale(rx / r, 1);
            cr.arc(0, 0, r, 0, 2 * Math.PI);
            cr.restore();
            const fillColor = k > 0 ? dark : lit;
            cr.setSourceRGBA(fillColor[0], fillColor[1], fillColor[2], fillColor[3]);
            if (k > 0) cr.setOperator(Cairo.Operator.SOURCE);
            cr.fill();
            cr.setOperator(Cairo.Operator.OVER);

            cr.arc(cx, cy, r, 0, 2 * Math.PI);
            cr.setSourceRGBA(0.98, 0.80, 0.36, 0.55);
            cr.setLineWidth(1);
            cr.stroke();
            cr.$dispose();
        } catch {
            // Bỏ qua nếu Cairo surface chưa sẵn sàng
        }
    }

    destroy() {
        if (this._timerId) {
            GLib.Source.remove(this._timerId);
            this._timerId = 0;
        }
        super.destroy();
    }
});

const CaramHelpIndicator = GObject.registerClass(
class CaramHelpIndicator extends PanelMenu.Button {
    _init() {
        super._init(0.5, 'Góp ý & Hỗ trợ CaramOS');
        this.add_style_class_name('caramos-help-btn');

        const icon = new St.Icon({
            icon_name: 'dialog-question-symbolic',
            fallback_icon_name: 'help-about-symbolic',
            style_class: 'system-status-icon caramos-help-icon',
        });
        this.add_child(icon);

        this._rebuildMenu();
        this.menu.connect('open-state-changed', (_menu, isOpen) => {
            if (isOpen) {
                this._rebuildMenu();
            }
        });
    }

    _rebuildMenu() {
        this.menu.removeAll();

        const headItem = new PopupMenu.PopupBaseMenuItem({reactive: false, can_focus: false});
        const headBox = new St.BoxLayout({orientation: Clutter.Orientation.VERTICAL});
        headBox.add_child(new St.Label({
            text: 'Góp ý & hỗ trợ CaramOS',
            style_class: 'caramos-help-header',
        }));
        const now = new Date();
        const lunar = caramosLunar(now.getDate(), now.getMonth() + 1, now.getFullYear());
        const subText = lunar
            ? `Hôm nay: ${formatLunarShort(lunar)}`
            : 'Gửi trực tiếp tới cộng đồng & nhà phát triển';
        headBox.add_child(new St.Label({
            text: subText,
            style_class: 'caramos-help-sub',
        }));
        headItem.add_child(headBox);
        this.menu.addMenuItem(headItem);
        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());

        this._addEntry('Nhờ giúp đỡ', ['/usr/local/bin/caramos-help', '--type', 'os']);
        this._addEntry('Báo lỗi hệ thống', ['/usr/local/bin/caramos-help', '--type', 'bug']);
        this._addEntry('Góp ý cải tiến', ['/usr/local/bin/caramos-help', '--type', 'feedback']);
        this._addEntry('Kiểm tra driver & máy in', ['/usr/local/bin/caramos-driver-check']);

        const recent = readRecentHelpRequests();
        if (recent.length > 0) {
            this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
            this._addEntry(
                `Yêu cầu của bạn (${recent.length} gần nhất)`,
                ['/usr/local/bin/caramos-help', '--requests']
            );
            for (const req of recent) {
                const rawTitle = String(req.title || req.message || 'Báo cáo').slice(0, 38);
                const idLabel = req.id ? `${req.id} · ` : '';
                const badge = req.replied ? ' ✓' : '';
                this._addEntry(`  ${idLabel}${rawTitle}${badge}`, ['/usr/local/bin/caramos-help', '--requests']);
            }
        }

        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        this._addEntry('App Center CaramOS', ['/usr/local/bin/caramos-app-center']);
        this._addEntry('Tìm nhanh tài liệu & ứng dụng (Alt+Space)', ['/usr/local/bin/caramos-app-center', '--quick-search']);
        this._addEntry('CaramOS Looks & Tùy biến', ['/usr/local/bin/caramos-settings', '--page', 'looks']);
        this._addEntry('Phân tích ổ đĩa & Dọn dẹp', ['/usr/local/bin/caramos-settings', '--page', 'storage']);
        this._addEntry('Trình quản lý tác vụ (Ctrl+Shift+Esc)', ['/usr/local/bin/caramos-task-manager']);
        this._addEntry('Trung tâm cập nhật CaramOS', ['/usr/local/bin/caramos-update-center']);
        this._addEntry('Hướng dẫn làm quen CaramOS', ['/usr/local/bin/caramos-help', '--guide']);
        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        this._addEntry('Đổi thanh tác vụ: Giữa ↔ Trái', ['/usr/local/bin/caramos-ui', 'control', 'toggle-panel-layout']);
        this._addEntry('Chọn màu nhấn CaramOS', ['/usr/local/bin/caramos-help', '--accent-picker']);
        this._addEntry('Việt Nam mỗi ngày (Hình nền động)', ['/usr/local/bin/caramos-ui', 'daily-wallpaper', '--enable']);
        this._addEntry('Khôi phục giao diện CaramOS', ['/usr/local/bin/caramos-ui', 'restore-look']);
    }

    _addEntry(label, argv) {
        const item = new PopupMenu.PopupMenuItem(label);
        item.connect('activate', () => spawnCaramCommand(argv));
        this.menu.addMenuItem(item);
    }
});

const DockAlignToggle = GObject.registerClass(
class DockAlignToggle extends QuickSettings.QuickToggle {
    _init() {
        const isLeft = readPanelAlignIsLeft();
        super._init({
            title: 'Thanh tác vụ',
            subtitle: isLeft ? 'Căn trái' : 'Căn giữa',
            iconName: 'view-grid-symbolic',
            toggleMode: true,
            checked: isLeft,
        });
        this.connect('clicked', () => {
            spawnCaramCommand(['/usr/local/bin/caramos-ui', 'control', 'toggle-panel-layout']);
            this.subtitle = this.checked ? 'Căn trái' : 'Căn giữa';
        });
    }

    syncFromDtp(dtpSettings) {
        try {
            if (!dtpSettings || !settingsHasKey(dtpSettings, 'panel-element-positions')) return;
            const raw = dtpSettings.get_string('panel-element-positions');
            if (!raw || !raw.trim().startsWith('{')) return;
            const parsed = JSON.parse(raw);
            const firstArr = Object.values(parsed)[0];
            if (!Array.isArray(firstArr)) return;
            const tb = firstArr.find(e => e && e.element === 'taskbar');
            const isLeft = tb && tb.position === 'stackedTL';
            this.checked = Boolean(isLeft);
            this.subtitle = isLeft ? 'Căn trái' : 'Căn giữa';
        } catch {
            // Bỏ qua nếu JSON panel-element-positions không hợp lệ
        }
    }
});

const CaramQuickSettingsIndicator = GObject.registerClass(
class CaramQuickSettingsIndicator extends QuickSettings.SystemIndicator {
    _init() {
        super._init();
        this._toggle = new DockAlignToggle();
        this.quickSettingsItems.push(this._toggle);
    }

    destroy() {
        this.quickSettingsItems.forEach(item => item.destroy());
        super.destroy();
    }
});

function isIndicatorChildVisible(child) {
    if (!child || !child.visible) return false;
    try {
        const inner = typeof child.get_child === 'function' ? child.get_child() : null;
        if (inner && !inner.visible) return false;
        const target = inner || child;
        const [, natW] = target.get_preferred_width(-1);
        if (natW > 1) return true;
        return Boolean(target.mapped && target.width > 1);
    } catch {
        return true;
    }
}

function hasVisibleContent(box) {
    if (!box || !box.visible) return false;
    return box.get_children().some(isIndicatorChildVisible);
}

export default class CaramOSShellExtension extends Extension {
    _connect(obj, signal, handler) {
        if (!obj) return;
        const id = obj.connect(signal, handler);
        const entry = [obj, id, 0];
        if (signal !== 'destroy' && obj instanceof Clutter.Actor) {
            try {
                entry[2] = obj.connect('destroy', () => {
                    this._signals = (this._signals || []).filter(e => e !== entry);
                });
            } catch {
                // Một số actor không hỗ trợ đăng ký destroy phụ
            }
        }
        this._signals.push(entry);
    }

    _getAllPanels() {
        const panels = [];
        const seen = new Set();
        const add = panel => {
            if (panel && !seen.has(panel)) {
                seen.add(panel);
                panels.push(panel);
            }
        };
        add(Main.panel);
        if (Array.isArray(global.dashToPanel?.panels)) {
            for (const dtpPanel of global.dashToPanel.panels) {
                add(dtpPanel?.panel);
            }
        }
        return panels;
    }

    _getActivePanelSize() {
        let size = 44;
        if (!this._dtpSettings) return size;
        try {
            if (settingsHasKey(this._dtpSettings, 'panel-sizes')) {
                const rawSizes = this._dtpSettings.get_string('panel-sizes');
                if (rawSizes && rawSizes.trim().startsWith('{')) {
                    const parsed = JSON.parse(rawSizes);
                    const firstVal = Object.values(parsed)[0];
                    if (typeof firstVal === 'number' && firstVal >= 28 && firstVal <= 72) {
                        size = Math.round(firstVal);
                    }
                }
            } else if (settingsHasKey(this._dtpSettings, 'panel-size')) {
                const v = this._dtpSettings.get_int('panel-size');
                if (v >= 28 && v <= 72) size = v;
            }
        } catch {
            // Dùng mặc định 44px
        }
        return size;
    }

    _scheduleIslandSync() {
        if (this._idleSyncId) return;
        this._idleSyncId = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._idleSyncId = 0;
            this._watchPanels();
            this._syncDtpMultiMonitorSettings();
            this._syncPanelTheme();
            this._syncPanelLayoutClasses();
            this._syncActiveLookVisuals();
            this._syncLeftIslandClasses();
            this._updateRightIslandClasses();
            return GLib.SOURCE_REMOVE;
        });
    }

    _shouldSpinStartLogo() {
        try {
            if (this._ifaceSettings && settingsHasKey(this._ifaceSettings, 'enable-animations')) {
                if (!this._ifaceSettings.get_boolean('enable-animations')) return false;
            }
            const look = readActiveLookConfig();
            if (look && look.start_logo_style && look.start_logo_style !== 'spin') {
                return false;
            }
            const slug = look?.preset_id || 'caramos';
            return slug === 'caramos' || slug === 'caramos-classic';
        } catch {
            return true;
        }
    }

    _triggerStarfruitSpin(icon) {
        if (!icon || !this._shouldSpinStartLogo()) return;
        try {
            icon.set_pivot_point(0.5, 0.5);
            icon.remove_all_transitions();
            icon.rotation_angle_z = 0;
            icon.scale_x = 1.0;
            icon.scale_y = 1.0;
            icon.ease({
                rotation_angle_z: 72,
                scale_x: 1.08,
                scale_y: 1.08,
                duration: Math.round(SPIN_DURATION_MS / 2),
                mode: Clutter.AnimationMode.EASE_OUT_QUAD,
                onComplete: () => {
                    try {
                        icon.ease({
                            scale_x: 1.0,
                            scale_y: 1.0,
                            duration: Math.round(SPIN_DURATION_MS / 2),
                            mode: Clutter.AnimationMode.EASE_IN_OUT_QUAD,
                            onComplete: () => {
                                icon.rotation_angle_z = 0;
                            },
                        });
                    } catch {
                        // Actor có thể đã bị hủy
                    }
                },
            });
        } catch {
            // Bỏ qua nếu Clutter animation không khả dụng
        }
    }

    _trackLeftPillActor(actor) {
        if (!actor || this._leftPillActors.has(actor)) return;
        this._leftPillActors.add(actor);
        if (!this._leftPillDestroyIds) {
            this._leftPillDestroyIds = new Map();
        }
        if (typeof actor.connect === 'function' && !this._leftPillDestroyIds.has(actor)) {
            try {
                const sigId = actor.connect('destroy', () => {
                    this._leftPillDestroyIds?.delete(actor);
                    this._leftPillActors?.delete(actor);
                    this._spinWiredActors?.delete(actor);
                });
                this._leftPillDestroyIds.set(actor, sigId);
            } catch {
                // Actor không hỗ trợ tín hiệu destroy
            }
        }
        if (this._spinWiredActors && !this._spinWiredActors.has(actor)) {
            this._spinWiredActors.add(actor);
            this._connect(actor, 'enter-event', () => {
                const icon = findFirstIconActor(actor);
                if (icon) this._triggerStarfruitSpin(icon);
                return Clutter.EVENT_PROPAGATE;
            });
            this._connect(actor, 'button-press-event', () => {
                const icon = findFirstIconActor(actor);
                if (icon) this._triggerStarfruitSpin(icon);
                return Clutter.EVENT_PROPAGATE;
            });
        }
    }

    _untrackLeftPillActor(actor, removeClass = true) {
        const sigId = this._leftPillDestroyIds?.get(actor);
        if (sigId !== undefined) {
            this._leftPillDestroyIds.delete(actor);
            try {
                actor.disconnect(sigId);
            } catch {
                // Actor đã bị hủy
            }
        }
        this._leftPillActors?.delete(actor);
        if (removeClass && actor) {
            try {
                actor.remove_style_class_name(LEFT_PILL_CLASS);
                actor.set_style(null);
            } catch {
                // Actor đã bị hủy phía C
            }
        }
    }

    _collectLeftPillButtons() {
        const buttons = new Set();
        for (const panel of this._getAllPanels()) {
            const leftBox = panel?._leftBox;
            if (leftBox) {
                try {
                    for (const child of leftBox.get_children()) {
                        if (child === this._wsPill || child === this._todayWidget) continue;
                        const inner = typeof child.get_child === 'function' ? child.get_child() : child;
                        if (inner && inner !== this._wsPill && inner !== this._todayWidget && inner.visible) {
                            buttons.add(inner);
                        }
                    }
                } catch {
                    // Hộp panel đang thay đổi khi chuyển màn hình
                }
            }
            const statusArea = panel?.statusArea || {};
            for (const [key, actor] of Object.entries(statusArea)) {
                if (/arcmenu/i.test(key) && actor) {
                    try {
                        if (actor.visible) {
                            buttons.add(actor);
                        }
                    } catch {
                        // Actor ArcMenu đã bị hủy
                    }
                }
            }
        }
        return buttons;
    }

    _syncLeftIslandClasses() {
        if (!this._leftPillActors) return;
        const buttons = this._collectLeftPillButtons();
        for (const prev of Array.from(this._leftPillActors)) {
            if (!buttons.has(prev)) {
                this._untrackLeftPillActor(prev, true);
            }
        }

        const panelSize = this._getActivePanelSize();
        const look = readActiveLookConfig();
        const presetSlug = look?.preset_id || 'caramos';
        const hideStart = presetSlug === 'hyprland' || look?.start_logo_style === 'hidden';
        const isCircularPill = presetSlug !== 'windows' && presetSlug !== 'unity';

        for (const btn of buttons) {
            try {
                btn.add_style_class_name(LEFT_PILL_CLASS);
                this._trackLeftPillActor(btn);

                if (hideStart) {
                    btn.opacity = 0;
                    btn.set_style('width: 1px; min-width: 1px; max-width: 1px; padding: 0; margin: 0; border-width: 0; background-color: transparent; box-shadow: none;');
                    continue;
                }
                btn.opacity = 255;

                // Giữ nút Start hình tròn 1:1 chuẩn xác theo panel-size, không bao giờ bị dẹp ngang/dọc
                if (isCircularPill) {
                    const d = Math.max(32, Math.min(60, panelSize));
                    btn.set_style(
                        `width: ${d}px; height: ${d}px; min-width: ${d}px; max-width: ${d}px; ` +
                        `min-height: ${d}px; max-height: ${d}px; padding: 0; border-radius: 999px; ` +
                        `-natural-hpadding: 0; -minimum-hpadding: 0;`
                    );
                } else {
                    btn.set_style(null);
                }

                // Căn giữa tuyệt đối, KHÔNG giãn x_expand/y_expand để logo trái khế luôn tròn đều 1:1
                const child = btn.get_first_child?.();
                if (child) {
                    child.x_align = Clutter.ActorAlign.CENTER;
                    child.y_align = Clutter.ActorAlign.CENTER;
                    child.x_expand = false;
                    child.y_expand = false;
                }
                const icon = findFirstIconActor(btn);
                if (icon) {
                    const iconPx = Math.max(18, Math.min(34, Math.round(panelSize * 0.6)));
                    icon.x_align = Clutter.ActorAlign.CENTER;
                    icon.y_align = Clutter.ActorAlign.CENTER;
                    icon.x_expand = false;
                    icon.y_expand = false;
                    icon.set_pivot_point(0.5, 0.5);
                    if (isCircularPill) {
                        icon.icon_size = iconPx;
                    }
                }
            } catch {
                this._untrackLeftPillActor(btn, false);
            }
        }
    }

    _clearLeftIslandClasses() {
        for (const actor of Array.from(this._leftPillActors || [])) {
            this._untrackLeftPillActor(actor, true);
        }
        if (this._leftPillActors) {
            this._leftPillActors.clear();
        }
        if (this._leftPillDestroyIds) {
            this._leftPillDestroyIds.clear();
        }
    }

    _openArcMenuLauncher() {
        try {
            for (const panel of this._getAllPanels()) {
                const sa = panel?.statusArea || {};
                for (const [key, actor] of Object.entries(sa)) {
                    if (/arcmenu/i.test(key) && actor) {
                        if (typeof actor.toggleMenu === 'function') {
                            actor.toggleMenu();
                            return;
                        }
                        if (actor.menu && typeof actor.menu.toggle === 'function') {
                            actor.menu.toggle();
                            return;
                        }
                    }
                }
            }
            Main.overview.toggle();
        } catch {
            Main.overview.toggle();
        }
    }

    _destroyTopBar() {
        if (this._topBar) {
            try {
                Main.layoutManager.removeChrome(this._topBar);
            } catch {
                // Đã gỡ trước đó
            }
            try {
                this._topBar.destroy();
            } catch {
                // Đã hủy
            }
            this._topBar = null;
        }
    }

    _destroyWsPill() {
        if (this._wsPill) {
            try {
                this._wsPill.get_parent()?.remove_child(this._wsPill);
                this._wsPill.destroy();
            } catch {
                // Đã hủy
            }
            this._wsPill = null;
        }
    }

    _destroyTodayWidget() {
        if (this._todayWidget) {
            try {
                this._todayWidget.get_parent()?.remove_child(this._todayWidget);
                this._todayWidget.destroy();
            } catch {
                // Đã hủy
            }
            this._todayWidget = null;
        }
    }

    _syncActiveLookVisuals() {
        const look = readActiveLookConfig();
        const slug = look?.preset_id || 'caramos';
        const isDark = this._ifaceSettings
            ? this._ifaceSettings.get_string('color-scheme') === 'prefer-dark'
            : Boolean(look?.dark_mode);

        for (const panel of this._getAllPanels()) {
            try {
                for (const cls of LOOK_PANEL_CLASSES) {
                    panel.remove_style_class_name(cls);
                }
                panel.add_style_class_name(`caramos-look-${slug}`);
                if (isDark) panel.add_style_class_name('caramos-look-dark');
            } catch {
                // Bỏ qua nếu panel đã bị hủy
            }
        }

        // 1. Thanh trên cùng cho macOS Tahoe (kính trong suốt) & Unity (thanh tối)
        const needTopBar = slug === 'macos' || slug === 'unity' || Boolean(look?.show_topbar);
        if (needTopBar) {
            if (!this._topBar) {
                this._topBar = new CaramTopBar(() => this._openArcMenuLauncher());
                try {
                    Main.layoutManager.addChrome(this._topBar, {
                        affectsStruts: true,
                        trackFullscreen: true,
                    });
                } catch {
                    // Fallback nếu layoutManager chưa sẵn sàng
                }
            }
            this._topBar.applyStyle(slug === 'unity' ? 'unity' : 'macos', isDark);
            this._topBar.syncGeometry();
        } else {
            this._destroyTopBar();
        }

        // 2. Đảo Workspace tương tác cho Hyprland Catppuccin
        const needWs = slug === 'hyprland';
        if (needWs && Main.panel?._leftBox) {
            if (!this._wsPill) {
                this._wsPill = new CaramWorkspacePill();
                try {
                    Main.panel._leftBox.insert_child_at_index(this._wsPill, 0);
                } catch {
                    this._destroyWsPill();
                }
            }
            if (this._wsPill) this._wsPill.setDark(isDark);
        } else {
            this._destroyWsPill();
        }

        // 3. Widget "Hôm nay" + Âm lịch Việt Nam + Pha trăng cho Windows 11 (hoặc khi người dùng bật)
        const needToday = slug === 'windows' || Boolean(look?.show_today_lunar);
        if (needToday && Main.panel?._leftBox && !needWs) {
            if (!this._todayWidget) {
                this._todayWidget = new CaramTodayWidget();
                try {
                    Main.panel._leftBox.insert_child_at_index(this._todayWidget, 0);
                } catch {
                    this._destroyTodayWidget();
                }
            }
            if (this._todayWidget) this._todayWidget.setDark(isDark);
        } else {
            this._destroyTodayWidget();
        }
    }

    _watchBoxChildren(box) {
        if (!box) return;
        const watchChild = child => {
            if (!child || this._watchedChildren.has(child)) return;
            this._watchedChildren.add(child);
            this._connect(child, 'notify::visible', () => this._scheduleIslandSync());
            this._connect(child, 'notify::width', () => this._scheduleIslandSync());
            const inner = typeof child.get_child === 'function' ? child.get_child() : null;
            if (inner && !this._watchedChildren.has(inner)) {
                this._watchedChildren.add(inner);
                this._connect(inner, 'notify::visible', () => this._scheduleIslandSync());
            }
        };
        box.get_children().forEach(watchChild);
        this._connect(box, 'child-added', (_container, child) => {
            watchChild(child);
            this._scheduleIslandSync();
        });
        this._connect(box, 'child-removed', () => this._scheduleIslandSync());
        this._connect(box, 'notify::visible', () => this._scheduleIslandSync());
    }

    _getRightIslandActors(panel) {
        if (!panel) return [];
        const sa = panel.statusArea || (panel === Main.panel ? Main.panel.statusArea : null);
        // Thứ tự khớp panel-element-positions (stackedBR): Tray/IME → Đồng hồ → QuickSettings → (?)
        return [
            {actor: panel._rightBox, isContainer: true},
            {actor: sa?.dateMenu?.container, isContainer: false},
            {actor: sa?.quickSettings?.container, isContainer: false},
            {actor: panel._centerBox, isContainer: true},
        ];
    }

    _clearRightIslandClasses() {
        for (const panel of this._getAllPanels()) {
            for (const {actor} of this._getRightIslandActors(panel)) {
                if (!actor) continue;
                try {
                    for (const cls of RIGHT_PILL_CLASSES) {
                        actor.remove_style_class_name(cls);
                    }
                } catch {
                    // Actor đã bị hủy
                }
            }
        }
    }

    _updateRightIslandClasses() {
        for (const panel of this._getAllPanels()) {
            const entries = this._getRightIslandActors(panel);
            const active = [];
            for (const {actor, isContainer} of entries) {
                if (!actor) continue;
                try {
                    for (const cls of RIGHT_PILL_CLASSES) {
                        actor.remove_style_class_name(cls);
                    }
                    const isHelpBox = panel === Main.panel && actor === panel._centerBox && Boolean(this._helpIndicator?.visible);
                    const shown = isHelpBox || (isContainer ? hasVisibleContent(actor) : Boolean(actor.visible));
                    if (shown) {
                        active.push(actor);
                    }
                } catch {
                    // Actor có thể đã bị hủy khi rút màn hình phụ
                }
            }
            if (active.length === 0) continue;
            if (active.length === 1) {
                active[0].add_style_class_name('caramos-right-seg');
                active[0].add_style_class_name('caramos-right-only');
                continue;
            }
            active.forEach((actor, idx) => {
                actor.add_style_class_name('caramos-right-seg');
                if (idx === 0) {
                    actor.add_style_class_name('caramos-right-first');
                } else if (idx === active.length - 1) {
                    actor.add_style_class_name('caramos-right-last');
                } else {
                    actor.add_style_class_name('caramos-right-mid');
                }
            });
        }
    }

    _syncExtensionThemes(isDark) {
        const look = readActiveLookConfig();
        const slug = look?.preset_id || 'caramos';

        if (this._dingSettings && settingsHasKey(this._dingSettings, 'dark-text-in-labels')) {
            try {
                if (this._dingSettings.get_boolean('dark-text-in-labels') === isDark) {
                    this._dingSettings.set_boolean('dark-text-in-labels', !isDark);
                }
            } catch {
                // Bỏ qua nếu DING không ghi được khóa
            }
        }
        if (this._dtpSettings) {
            try {
                const hoverBg = slug === 'macos'
                    ? (isDark ? 'rgba(255, 255, 255, 0.14)' : 'rgba(0, 0, 0, 0.08)')
                    : slug === 'hyprland'
                        ? (isDark ? 'rgba(180, 190, 254, 0.18)' : 'rgba(114, 135, 253, 0.16)')
                        : slug === 'windows'
                            ? (isDark ? 'rgba(255, 255, 255, 0.08)' : 'rgba(0, 0, 0, 0.05)')
                            : (isDark ? 'rgba(245, 158, 33, 0.24)' : 'rgba(31, 79, 50, 0.14)');
                const pressBg = slug === 'macos'
                    ? (isDark ? 'rgba(10, 132, 255, 0.28)' : 'rgba(0, 136, 255, 0.18)')
                    : slug === 'hyprland'
                        ? (isDark ? 'rgba(180, 190, 254, 0.30)' : 'rgba(114, 135, 253, 0.26)')
                        : (isDark ? 'rgba(245, 158, 33, 0.36)' : 'rgba(31, 79, 50, 0.24)');
                if (settingsHasKey(this._dtpSettings, 'highlight-appicon-hover-background-color') &&
                    this._dtpSettings.get_string('highlight-appicon-hover-background-color') !== hoverBg) {
                    this._dtpSettings.set_string('highlight-appicon-hover-background-color', hoverBg);
                }
                if (settingsHasKey(this._dtpSettings, 'highlight-appicon-pressed-background-color') &&
                    this._dtpSettings.get_string('highlight-appicon-pressed-background-color') !== pressBg) {
                    this._dtpSettings.set_string('highlight-appicon-pressed-background-color', pressBg);
                }
            } catch {
                // Bỏ qua nếu Dash-to-Panel thay đổi khóa
            }
        }
        if (this._arcSettings) {
            try {
                let target;
                if (slug === 'hyprland') {
                    target = isDark
                        ? {
                            'menu-background-color': 'rgba(30, 30, 46, 0.98)',
                            'menu-foreground-color': 'rgb(205, 214, 244)',
                            'menu-border-color': 'rgb(180, 190, 254)',
                            'menu-separator-color': 'rgba(180, 190, 254, 0.18)',
                            'menu-item-hover-bg-color': 'rgb(40, 40, 59)',
                            'menu-item-hover-fg-color': 'rgb(205, 214, 244)',
                            'menu-item-active-bg-color': 'rgb(180, 190, 254)',
                            'menu-item-active-fg-color': 'rgb(30, 30, 46)',
                        }
                        : {
                            'menu-background-color': 'rgba(239, 241, 245, 0.98)',
                            'menu-foreground-color': 'rgb(76, 79, 105)',
                            'menu-border-color': 'rgb(114, 135, 253)',
                            'menu-separator-color': 'rgba(114, 135, 253, 0.18)',
                            'menu-item-hover-bg-color': 'rgb(230, 233, 239)',
                            'menu-item-hover-fg-color': 'rgb(76, 79, 105)',
                            'menu-item-active-bg-color': 'rgb(114, 135, 253)',
                            'menu-item-active-fg-color': 'rgb(255, 255, 255)',
                        };
                } else if (slug === 'macos') {
                    target = isDark
                        ? {
                            'menu-background-color': 'rgba(36, 37, 42, 0.88)',
                            'menu-foreground-color': 'rgb(245, 245, 247)',
                            'menu-border-color': 'rgba(255, 255, 255, 0.24)',
                            'menu-separator-color': 'rgba(255, 255, 255, 0.12)',
                            'menu-item-hover-bg-color': 'rgba(255, 255, 255, 0.12)',
                            'menu-item-hover-fg-color': 'rgb(255, 255, 255)',
                            'menu-item-active-bg-color': 'rgb(10, 132, 255)',
                            'menu-item-active-fg-color': 'rgb(255, 255, 255)',
                        }
                        : {
                            'menu-background-color': 'rgba(248, 249, 252, 0.88)',
                            'menu-foreground-color': 'rgb(29, 29, 31)',
                            'menu-border-color': 'rgba(255, 255, 255, 0.72)',
                            'menu-separator-color': 'rgba(0, 0, 0, 0.08)',
                            'menu-item-hover-bg-color': 'rgba(0, 0, 0, 0.07)',
                            'menu-item-hover-fg-color': 'rgb(29, 29, 31)',
                            'menu-item-active-bg-color': 'rgb(0, 136, 255)',
                            'menu-item-active-fg-color': 'rgb(255, 255, 255)',
                        };
                } else if (slug === 'windows') {
                    target = isDark
                        ? {
                            'menu-background-color': 'rgb(40, 40, 40)',
                            'menu-foreground-color': 'rgb(255, 255, 255)',
                            'menu-border-color': 'rgba(255, 255, 255, 0.08)',
                            'menu-separator-color': 'rgba(255, 255, 255, 0.08)',
                            'menu-item-hover-bg-color': 'rgba(255, 255, 255, 0.07)',
                            'menu-item-hover-fg-color': 'rgb(255, 255, 255)',
                            'menu-item-active-bg-color': 'rgb(96, 205, 255)',
                            'menu-item-active-fg-color': 'rgb(0, 0, 0)',
                        }
                        : {
                            'menu-background-color': 'rgb(243, 243, 243)',
                            'menu-foreground-color': 'rgb(27, 27, 27)',
                            'menu-border-color': 'rgba(0, 0, 0, 0.10)',
                            'menu-separator-color': 'rgba(0, 0, 0, 0.08)',
                            'menu-item-hover-bg-color': 'rgba(0, 0, 0, 0.05)',
                            'menu-item-hover-fg-color': 'rgb(27, 27, 27)',
                            'menu-item-active-bg-color': 'rgb(0, 95, 184)',
                            'menu-item-active-fg-color': 'rgb(255, 255, 255)',
                        };
                } else {
                    target = isDark
                        ? {
                            'menu-background-color': 'rgba(34, 28, 36, 0.96)',
                            'menu-foreground-color': 'rgb(242, 240, 235)',
                            'menu-border-color': 'rgba(255, 255, 255, 0.12)',
                            'menu-separator-color': 'rgba(255, 255, 255, 0.08)',
                            'menu-item-hover-bg-color': 'rgba(245, 158, 33, 0.18)',
                            'menu-item-hover-fg-color': 'rgb(255, 255, 255)',
                            'menu-item-active-bg-color': 'rgb(245, 158, 33)',
                            'menu-item-active-fg-color': 'rgb(28, 22, 18)',
                        }
                        : {
                            'menu-background-color': 'rgba(248, 245, 238, 0.96)',
                            'menu-foreground-color': 'rgb(31, 38, 30)',
                            'menu-border-color': 'rgba(31, 79, 50, 0.16)',
                            'menu-separator-color': 'rgba(31, 79, 50, 0.10)',
                            'menu-item-hover-bg-color': 'rgba(31, 79, 50, 0.10)',
                            'menu-item-hover-fg-color': 'rgb(21, 55, 35)',
                            'menu-item-active-bg-color': 'rgb(31, 79, 50)',
                            'menu-item-active-fg-color': 'rgb(255, 255, 255)',
                        };
                }
                if (settingsHasKey(this._arcSettings, 'override-menu-theme') &&
                    !this._arcSettings.get_boolean('override-menu-theme')) {
                    this._arcSettings.set_boolean('override-menu-theme', true);
                }
                for (const [key, val] of Object.entries(target)) {
                    if (settingsHasKey(this._arcSettings, key) &&
                        this._arcSettings.get_string(key) !== val) {
                        this._arcSettings.set_string(key, val);
                    }
                }
            } catch {
                // Bỏ qua nếu ArcMenu thay đổi khóa
            }
        }
    }

    _syncDtpMultiMonitorSettings() {
        if (this._syncingDtpMap || !this._dtpSettings) return;
        const mapKeys = ['panel-element-positions', 'panel-positions', 'panel-sizes', 'panel-lengths'];
        const knownIds = new Set(['0']);
        try {
            if (settingsHasKey(this._dtpSettings, 'primary-monitor')) {
                const primaryId = (this._dtpSettings.get_string('primary-monitor') || '').trim();
                if (primaryId) knownIds.add(primaryId);
            }
            const monitorCount = Array.isArray(Main.layoutManager?.monitors)
                ? Main.layoutManager.monitors.length
                : 0;
            for (let i = 0; i < monitorCount; i += 1) {
                knownIds.add(String(i));
            }
            if (Array.isArray(global.dashToPanel?.panels)) {
                for (const dtpPanel of global.dashToPanel.panels) {
                    const idx = dtpPanel?.monitor?.index;
                    if (typeof idx === 'number' && Number.isInteger(idx) && idx >= 0) {
                        knownIds.add(String(idx));
                    }
                }
            }
            const parsedMaps = {};
            for (const key of mapKeys) {
                if (!settingsHasKey(this._dtpSettings, key)) continue;
                const raw = this._dtpSettings.get_string(key);
                if (!raw || !raw.trim().startsWith('{')) continue;
                const parsed = JSON.parse(raw);
                if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
                    parsedMaps[key] = parsed;
                    for (const k of Object.keys(parsed)) {
                        if (k) knownIds.add(k);
                    }
                }
            }
            if (knownIds.size <= 1) return;
            const primaryId = settingsHasKey(this._dtpSettings, 'primary-monitor')
                ? (this._dtpSettings.get_string('primary-monitor') || '').trim()
                : '';
            this._syncingDtpMap = true;
            for (const [key, map] of Object.entries(parsedMaps)) {
                const base = (primaryId && Object.prototype.hasOwnProperty.call(map, primaryId))
                    ? map[primaryId]
                    : (Object.prototype.hasOwnProperty.call(map, '0') ? map['0'] : Object.values(map)[0]);
                if (base === undefined) continue;
                let changed = false;
                for (const id of knownIds) {
                    if (!Object.prototype.hasOwnProperty.call(map, id)) {
                        map[id] = base;
                        changed = true;
                    }
                }
                if (changed) {
                    this._dtpSettings.set_string(key, JSON.stringify(map));
                }
            }
        } catch {
            // Không chặn vòng lặp đồng bộ panel khi JSON Dash-to-Panel đang cập nhật
        } finally {
            this._syncingDtpMap = false;
        }
    }

    _watchPanel(panel) {
        if (!panel || !this._watchedPanels || this._watchedPanels.has(panel)) return;
        this._watchedPanels.add(panel);
        try {
            panel.add_style_class_name('caramos-island-shell');
            this._watchBoxChildren(panel._rightBox);
            this._watchBoxChildren(panel._centerBox);
            this._watchBoxChildren(panel._leftBox);
            const sa = panel.statusArea || (panel === Main.panel ? Main.panel.statusArea : null);
            this._connect(sa?.dateMenu?.container, 'notify::visible', () =>
                this._scheduleIslandSync()
            );
            this._connect(sa?.quickSettings?.container, 'notify::visible', () =>
                this._scheduleIslandSync()
            );
            this._connect(panel, 'child-added', () => this._scheduleIslandSync());
            this._connect(panel, 'child-removed', () => this._scheduleIslandSync());
            this._connect(panel, 'style-changed', () => {
                if (panel === Main.panel) {
                    const nowDtp = panel.has_style_class_name('dashtopanelMainPanel');
                    if (nowDtp !== this._lastDtpActive) {
                        this._lastDtpActive = nowDtp;
                        this._scheduleIslandSync();
                    }
                }
            });
        } catch {
            // Panel phụ có thể vừa bị hủy khi đổi cấu hình màn hình
        }
    }

    _watchPanels() {
        if (!this._dtpSignalConnected && global.dashToPanel && typeof global.dashToPanel.connect === 'function') {
            this._dtpSignalConnected = true;
            this._connect(global.dashToPanel, 'panels-created', () => {
                this._watchPanels();
                this._syncDtpMultiMonitorSettings();
                this._syncPanelTheme();
                this._syncPanelLayoutClasses();
                this._scheduleIslandSync();
            });
        }
        for (const panel of this._getAllPanels()) {
            this._watchPanel(panel);
        }
    }

    _syncPanelTheme() {
        if (!this._ifaceSettings) return;
        const isDark = this._ifaceSettings.get_string('color-scheme') === 'prefer-dark';
        for (const panel of this._getAllPanels()) {
            try {
                panel.add_style_class_name('caramos-island-shell');
                if (isDark) {
                    panel.remove_style_class_name('caramos-island-light');
                } else {
                    panel.add_style_class_name('caramos-island-light');
                }
            } catch {
                // Bỏ qua nếu panel đã bị hủy
            }
        }
        this._syncExtensionThemes(isDark);
    }

    _syncPanelLayoutClasses() {
        if (!this._dtpSettings) return;
        let isVertical = false;
        let isCompact = false;
        let isFullbar = false;
        try {
            let pos = '';
            if (settingsHasKey(this._dtpSettings, 'panel-positions')) {
                const rawMap = this._dtpSettings.get_string('panel-positions');
                if (rawMap && rawMap.trim().startsWith('{')) {
                    const parsed = JSON.parse(rawMap);
                    const firstVal = Object.values(parsed)[0];
                    if (typeof firstVal === 'string') pos = firstVal.toUpperCase();
                }
            }
            if (!pos && settingsHasKey(this._dtpSettings, 'panel-position')) {
                pos = (this._dtpSettings.get_string('panel-position') || '').toUpperCase();
            }
            isVertical = pos === 'LEFT' || pos === 'RIGHT';
        } catch {
            // Bỏ qua nếu JSON panel-positions không hợp lệ
        }
        try {
            const size = this._getActivePanelSize();
            isCompact = size > 0 && size <= 38;
        } catch {
            // Bỏ qua nếu không đọc được panel-sizes/panel-size
        }
        try {
            if (settingsHasKey(this._dtpSettings, 'panel-top-bottom-margins')) {
                isFullbar = this._dtpSettings.get_int('panel-top-bottom-margins') === 0;
            }
        } catch {
            // Bỏ qua nếu không đọc được panel-top-bottom-margins
        }
        for (const panel of this._getAllPanels()) {
            try {
                const toggle = (cls, on) => {
                    if (on) panel.add_style_class_name(cls);
                    else panel.remove_style_class_name(cls);
                };
                toggle('caramos-panel-vertical', isVertical);
                toggle('caramos-panel-compact', isCompact);
                toggle('caramos-panel-fullbar', isFullbar);
            } catch {
                // Bỏ qua nếu panel đã bị hủy
            }
        }
    }

    _bumpShellRestyle() {
        try {
            const group = Main.uiGroup;
            if (!group) return;
            if (this._restyleSerial > 0) {
                group.remove_style_class_name(`caramos-look-rev-${this._restyleSerial - 1}`);
            }
            group.add_style_class_name(`caramos-look-rev-${this._restyleSerial}`);
            this._restyleSerial += 1;
        } catch {
            // Bỏ qua
        }
    }

    _checkPendingLookRevert() {
        try {
            const pendingPath = GLib.build_filenamev([
                GLib.get_home_dir(), '.config', 'caramos', 'look', 'pending.json',
            ]);
            if (!GLib.file_test(pendingPath, GLib.FileTest.EXISTS)) return;
            const [ok, bytes] = GLib.file_get_contents(pendingPath);
            if (!ok || !bytes) return;
            const parsed = JSON.parse(new TextDecoder().decode(bytes));
            const since = Number(parsed?.since_epoch_secs || 0);
            const now = Math.floor(Date.now() / 1000);
            if (since > 0 && now - since >= 20) {
                spawnCaramCommand(['/usr/local/bin/caramos-settings', '--undo-pending']);
            }
        } catch {
            // Không chặn enable() nếu pending.json không hợp lệ
        }
    }

    enable() {
        this._signals = [];
        this._timeouts = [];
        this._watchedChildren = new WeakSet();
        this._watchedPanels = new WeakSet();
        this._spinWiredActors = new WeakSet();
        this._leftPillActors = new Set();
        this._leftPillDestroyIds = new Map();
        this._dtpSignalConnected = false;
        this._syncingDtpMap = false;
        this._lastDtpActive = false;
        this._idleSyncId = 0;
        this._restyleSerial = 0;
        this._topBar = null;
        this._wsPill = null;
        this._todayWidget = null;

        this._helpIndicator = new CaramHelpIndicator();
        Main.panel.addToStatusArea('caramos-help', this._helpIndicator, 0, 'center');

        this._quickIndicator = new CaramQuickSettingsIndicator();
        if (Main.panel.statusArea.quickSettings) {
            Main.panel.statusArea.quickSettings.addExternalIndicator(this._quickIndicator);
        }

        if (Main.panel) {
            this._lastDtpActive = Main.panel.has_style_class_name('dashtopanelMainPanel');
        }
        this._watchPanels();
        if (Main.layoutManager) {
            this._connect(Main.layoutManager, 'monitors-changed', () => {
                this._watchPanels();
                this._syncDtpMultiMonitorSettings();
                this._syncPanelTheme();
                this._syncPanelLayoutClasses();
                this._topBar?.syncGeometry();
                this._scheduleIslandSync();
            });
        }

        this._ifaceSettings = loadOptionalSettings('org.gnome.desktop.interface');
        this._arcSettings = loadOptionalSettings('org.gnome.shell.extensions.arcmenu', ARCMENU_SCHEMA_DIR);
        this._dingSettings = loadOptionalSettings('org.gnome.shell.extensions.ding', DING_SCHEMA_DIR);
        this._dtpSettings = loadOptionalSettings('org.gnome.shell.extensions.dash-to-panel', DTP_SCHEMA_DIR);

        if (this._ifaceSettings) {
            this._connect(this._ifaceSettings, 'changed::color-scheme', () => {
                this._syncPanelTheme();
                this._syncActiveLookVisuals();
            });
            this._syncPanelTheme();
        }
        if (this._dtpSettings && settingsHasKey(this._dtpSettings, 'panel-element-positions')) {
            this._connect(this._dtpSettings, 'changed::panel-element-positions', () => {
                this._quickIndicator?._toggle?.syncFromDtp(this._dtpSettings);
                this._syncDtpMultiMonitorSettings();
                this._scheduleIslandSync();
            });
            this._quickIndicator?._toggle?.syncFromDtp(this._dtpSettings);
        }
        for (const key of ['panel-positions', 'panel-position', 'panel-sizes', 'panel-size', 'panel-lengths', 'panel-top-bottom-margins']) {
            if (this._dtpSettings && settingsHasKey(this._dtpSettings, key)) {
                this._connect(this._dtpSettings, `changed::${key}`, () => {
                    this._syncDtpMultiMonitorSettings();
                    this._syncPanelLayoutClasses();
                    this._scheduleIslandSync();
                });
            }
        }
        this._syncDtpMultiMonitorSettings();
        this._syncPanelLayoutClasses();
        this._initAccentStylesheetWatch();
        this._initLookStylesheetWatch();
        this._checkPendingLookRevert();

        this._scheduleIslandSync();
        for (const delayMs of [400, 1200, 3000, 5500]) {
            const tid = GLib.timeout_add(GLib.PRIORITY_DEFAULT, delayMs, () => {
                this._timeouts = this._timeouts.filter(id => id !== tid);
                this._watchPanels();
                this._syncDtpMultiMonitorSettings();
                this._syncPanelTheme();
                this._syncPanelLayoutClasses();
                this._syncActiveLookVisuals();
                this._syncLeftIslandClasses();
                this._updateRightIslandClasses();
                return GLib.SOURCE_REMOVE;
            });
            this._timeouts.push(tid);
        }
    }

    _initAccentStylesheetWatch() {
        try {
            const path = GLib.build_filenamev([GLib.get_home_dir(), '.config', 'caramos', 'shell-accent.css']);
            this._accentFile = Gio.File.new_for_path(path);
            this._reloadAccentStylesheet();
            this._accentMonitor = this._accentFile.monitor_file(Gio.FileMonitorFlags.NONE, null);
            this._connect(this._accentMonitor, 'changed', () => this._reloadAccentStylesheet());
        } catch {
            this._accentFile = null;
            this._accentMonitor = null;
        }
    }

    _reloadAccentStylesheet() {
        try {
            const theme = St.ThemeContext.get_for_stage(global.stage).get_theme();
            if (!theme || !this._accentFile) return;
            if (this._loadedAccentFile) {
                try {
                    theme.unload_stylesheet(this._loadedAccentFile);
                } catch {
                    // Đã gỡ trước đó
                }
                this._loadedAccentFile = null;
            }
            if (this._accentFile.query_exists(null)) {
                theme.load_stylesheet(this._accentFile);
                this._loadedAccentFile = this._accentFile;
                this._bumpShellRestyle();
            }
        } catch {
            // Không chặn enable() nếu CSS nhấn chưa sẵn sàng
        }
    }

    _initLookStylesheetWatch() {
        try {
            const lookCssPath = GLib.build_filenamev([GLib.get_home_dir(), '.config', 'caramos', 'look', 'shell-look.css']);
            this._lookCssFile = Gio.File.new_for_path(lookCssPath);
            this._reloadLookStylesheet();
            this._lookCssMonitor = this._lookCssFile.monitor_file(Gio.FileMonitorFlags.NONE, null);
            this._connect(this._lookCssMonitor, 'changed', () => {
                this._reloadLookStylesheet();
                this._scheduleIslandSync();
            });

            const activePath = GLib.build_filenamev([GLib.get_home_dir(), '.config', 'caramos', 'active-look.json']);
            this._activeLookFile = Gio.File.new_for_path(activePath);
            this._activeLookMonitor = this._activeLookFile.monitor_file(Gio.FileMonitorFlags.NONE, null);
            this._connect(this._activeLookMonitor, 'changed', () => {
                this._reloadLookStylesheet();
                this._scheduleIslandSync();
            });
        } catch {
            this._lookCssFile = null;
            this._lookCssMonitor = null;
            this._activeLookFile = null;
            this._activeLookMonitor = null;
        }
    }

    _reloadLookStylesheet() {
        try {
            const theme = St.ThemeContext.get_for_stage(global.stage).get_theme();
            if (!theme || !this._lookCssFile) return;
            if (this._loadedLookFile) {
                try {
                    theme.unload_stylesheet(this._loadedLookFile);
                } catch {
                    // Đã gỡ trước đó
                }
                this._loadedLookFile = null;
            }
            if (this._lookCssFile.query_exists(null)) {
                theme.load_stylesheet(this._lookCssFile);
                this._loadedLookFile = this._lookCssFile;
                this._bumpShellRestyle();
            }
        } catch {
            // Không chặn enable() nếu shell-look.css chưa sẵn sàng
        }
    }

    disable() {
        if (this._accentMonitor) {
            this._accentMonitor.cancel();
            this._accentMonitor = null;
        }
        if (this._lookCssMonitor) {
            this._lookCssMonitor.cancel();
            this._lookCssMonitor = null;
        }
        if (this._activeLookMonitor) {
            this._activeLookMonitor.cancel();
            this._activeLookMonitor = null;
        }
        if (this._loadedAccentFile) {
            try {
                const theme = St.ThemeContext.get_for_stage(global.stage).get_theme();
                theme?.unload_stylesheet(this._loadedAccentFile);
            } catch {
                // Bỏ qua khi tắt phiên
            }
            this._loadedAccentFile = null;
        }
        if (this._loadedLookFile) {
            try {
                const theme = St.ThemeContext.get_for_stage(global.stage).get_theme();
                theme?.unload_stylesheet(this._loadedLookFile);
            } catch {
                // Bỏ qua khi tắt phiên
            }
            this._loadedLookFile = null;
        }
        this._accentFile = null;
        this._lookCssFile = null;
        this._activeLookFile = null;

        this._destroyTopBar();
        this._destroyWsPill();
        this._destroyTodayWidget();

        if (this._restyleSerial > 0 && Main.uiGroup) {
            try {
                Main.uiGroup.remove_style_class_name(`caramos-look-rev-${this._restyleSerial - 1}`);
            } catch {
                // Bỏ qua
            }
        }
        this._restyleSerial = 0;

        if (this._idleSyncId) {
            GLib.Source.remove(this._idleSyncId);
            this._idleSyncId = 0;
        }
        for (const tid of this._timeouts || []) {
            GLib.Source.remove(tid);
        }
        this._timeouts = [];

        for (const [obj, id, destroyId] of this._signals || []) {
            try {
                if (destroyId) obj.disconnect(destroyId);
            } catch {
                // Actor có thể đã bị hủy khi tắt phiên
            }
            try {
                obj.disconnect(id);
            } catch {
                // Actor có thể đã bị hủy khi tắt phiên
            }
        }
        this._signals = [];
        this._watchedChildren = null;
        this._watchedPanels = null;
        this._spinWiredActors = null;
        this._dtpSignalConnected = false;
        this._syncingDtpMap = false;

        this._ifaceSettings = null;
        this._arcSettings = null;
        this._dingSettings = null;
        this._dtpSettings = null;

        this._clearLeftIslandClasses();
        this._leftPillActors = null;
        this._leftPillDestroyIds = null;
        this._clearRightIslandClasses();

        for (const panel of this._getAllPanels()) {
            try {
                panel.remove_style_class_name('caramos-island-shell');
                panel.remove_style_class_name('caramos-island-light');
                panel.remove_style_class_name('caramos-panel-vertical');
                panel.remove_style_class_name('caramos-panel-compact');
                panel.remove_style_class_name('caramos-panel-fullbar');
                for (const cls of LOOK_PANEL_CLASSES) {
                    panel.remove_style_class_name(cls);
                }
            } catch {
                // Panel có thể đã bị hủy
            }
        }
        if (this._quickIndicator) {
            this._quickIndicator.destroy();
            this._quickIndicator = null;
        }
        if (this._helpIndicator) {
            this._helpIndicator.destroy();
            this._helpIndicator = null;
        }
    }
}
