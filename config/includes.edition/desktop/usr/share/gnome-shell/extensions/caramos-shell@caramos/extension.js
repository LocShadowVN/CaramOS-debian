import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Gio from 'gi://Gio';
import St from 'gi://St';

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

const LEFT_PILL_CLASS = 'caramos-left-pill';
const ARCMENU_SCHEMA_DIR = '/usr/share/gnome-shell/extensions/arcmenu@arcmenu.com/schemas';
const DING_SCHEMA_DIR = '/usr/share/gnome-shell/extensions/ding@rastersoft.com/schemas';
const DTP_SCHEMA_DIR = '/usr/share/gnome-shell/extensions/dash-to-panel@jderose9.github.com/schemas';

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
        headBox.add_child(new St.Label({
            text: 'Gửi trực tiếp tới cộng đồng & nhà phát triển',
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
        this._addEntry('Tùy biến & Điều khiển CaramOS', ['/usr/local/bin/caramos-settings']);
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

    _scheduleIslandSync() {
        if (this._idleSyncId) return;
        this._idleSyncId = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._idleSyncId = 0;
            this._watchPanels();
            this._syncDtpMultiMonitorSettings();
            this._syncPanelTheme();
            this._syncPanelLayoutClasses();
            this._syncLeftIslandClasses();
            this._updateRightIslandClasses();
            return GLib.SOURCE_REMOVE;
        });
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
                });
                this._leftPillDestroyIds.set(actor, sigId);
            } catch {
                // Actor không hỗ trợ tín hiệu destroy
            }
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
                        const inner = typeof child.get_child === 'function' ? child.get_child() : child;
                        if (inner && inner.visible) {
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
        for (const btn of buttons) {
            try {
                btn.add_style_class_name(LEFT_PILL_CLASS);
                this._trackLeftPillActor(btn);
                const child = btn.get_first_child?.();
                if (child) {
                    child.x_align = Clutter.ActorAlign.CENTER;
                    child.y_align = Clutter.ActorAlign.CENTER;
                    child.x_expand = true;
                    child.y_expand = true;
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
                const hoverBg = isDark ? 'rgba(245, 158, 33, 0.24)' : 'rgba(31, 79, 50, 0.14)';
                const pressBg = isDark ? 'rgba(245, 158, 33, 0.36)' : 'rgba(31, 79, 50, 0.24)';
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
                const target = isDark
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
            let size = 0;
            if (settingsHasKey(this._dtpSettings, 'panel-sizes')) {
                const rawSizes = this._dtpSettings.get_string('panel-sizes');
                if (rawSizes && rawSizes.trim().startsWith('{')) {
                    const parsed = JSON.parse(rawSizes);
                    const firstVal = Object.values(parsed)[0];
                    if (typeof firstVal === 'number') size = firstVal;
                }
            }
            if (!size && settingsHasKey(this._dtpSettings, 'panel-size')) {
                size = this._dtpSettings.get_int('panel-size');
            }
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

    enable() {
        this._signals = [];
        this._timeouts = [];
        this._watchedChildren = new WeakSet();
        this._watchedPanels = new WeakSet();
        this._leftPillActors = new Set();
        this._leftPillDestroyIds = new Map();
        this._dtpSignalConnected = false;
        this._syncingDtpMap = false;
        this._lastDtpActive = false;
        this._idleSyncId = 0;

        // Đặt nút (?) vào centerBox (được Dash-to-Panel xếp ở ngoài cùng bên phải trong đảo phải, chuẩn CaramOS gốc)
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

        this._scheduleIslandSync();
        for (const delayMs of [400, 1200, 3000, 5500]) {
            const tid = GLib.timeout_add(GLib.PRIORITY_DEFAULT, delayMs, () => {
                this._timeouts = this._timeouts.filter(id => id !== tid);
                this._watchPanels();
                this._syncDtpMultiMonitorSettings();
                this._syncPanelTheme();
                this._syncPanelLayoutClasses();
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
            }
        } catch {
            // Không chặn enable() nếu CSS nhấn chưa sẵn sàng
        }
    }

    disable() {
        if (this._accentMonitor) {
            this._accentMonitor.cancel();
            this._accentMonitor = null;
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
        this._accentFile = null;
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
