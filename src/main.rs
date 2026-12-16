#![windows_subsystem = "windows"]

mod config;
mod fps;
mod metrics;
mod render;
mod settings_win;

use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT,
    RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
    DeleteObject, HBITMAP, HGDIOBJ,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GWL_EXSTYLE,
    GWL_USERDATA, GetCursorPos, GetMessageW, GetWindowLongPtrW, GetWindowRect, HICON, HMENU,
    HTCAPTION, HWND_TOPMOST, ICONINFO, IMAGE_ICON, KillTimer, LR_DEFAULTCOLOR, LoadImageW,
    MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, PostMessageW, PostQuitMessage,
    RegisterClassExW, SPI_GETWORKAREA, SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, SystemParametersInfoW, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TrackPopupMenu, TranslateMessage, WM_APP, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY,
    WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDBLCLK,
    WM_LBUTTONUP, WM_NCHITTEST, WM_NULL, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_TIMER, WNDCLASSEXW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use config::{Anchor, Config, HotkeyBind, LayoutStyle};
use metrics::{Collector, History, Snapshot};
use render::Renderer;
use settings_win::{HotkeyStatus, SettingsWindow, WM_SETTINGS_CHANGED, WM_SETTINGS_QUIT};

const TIMER_SAMPLE: usize = 1;
const WM_TRAY: u32 = WM_APP + 1;
const WM_OPEN_SETTINGS: u32 = WM_APP + 2;

const HOTKEY_TOGGLE_VIS: i32 = 1;
const HOTKEY_TOGGLE_LOCK: i32 = 2;
const HOTKEY_OPEN_SETTINGS: i32 = 3;

const CMD_OPEN_SETTINGS: usize = 1000;
const CMD_TOGGLE_VIS: usize = 1001;
const CMD_TOGGLE_LOCK: usize = 1002;
const CMD_LAYOUT_PRO: usize = 1004;
const CMD_LAYOUT_MINI: usize = 1005;
const CMD_LAYOUT_FRAMELESS: usize = 1006;
const CMD_LAYOUT_INLINE: usize = 1007;
const CMD_LAYOUT_PROCS: usize = 1008;
const CMD_LAYOUT_VERT: usize = 1009;
const CMD_POS_TL: usize = 1010;
const CMD_POS_TC: usize = 1011;
const CMD_POS_TR: usize = 1012;
const CMD_POS_BL: usize = 1013;
const CMD_POS_BC: usize = 1014;
const CMD_POS_BR: usize = 1015;
const CMD_EXIT: usize = 1099;

struct AppState {
    hinstance: HINSTANCE,
    hwnd: HWND,
    cfg: Config,
    collector: Collector,
    history: History,
    renderer: Renderer,
    last_snap: Snapshot,
    dpi: u32,
    tray_icon: HICON,
    dragging: bool,
    hk_status: HotkeyStatus,
    settings_win: SettingsWindow,
}

impl AppState {
    fn apply_anchor(&mut self) {
        let (w, h) = self.renderer.size();
        let mut wa: RECT = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut RECT as *mut _, 0)
        };
        if ok == 0 {
            return;
        }
        let margin = ((14 * self.dpi as i32) + 48) / 96;
        let center_x = wa.left + ((wa.right - wa.left - w) / 2).max(0);
        match self.cfg.anchor {
            Anchor::TopLeft => {
                self.cfg.x = wa.left + margin;
                self.cfg.y = wa.top + margin;
            }
            Anchor::TopCenter => {
                self.cfg.x = center_x;
                self.cfg.y = wa.top + margin;
            }
            Anchor::TopRight => {
                self.cfg.x = (wa.right - w - margin).max(wa.left);
                self.cfg.y = wa.top + margin;
            }
            Anchor::BottomLeft => {
                self.cfg.x = wa.left + margin;
                self.cfg.y = (wa.bottom - h - margin).max(wa.top);
            }
            Anchor::BottomCenter => {
                self.cfg.x = center_x;
                self.cfg.y = (wa.bottom - h - margin).max(wa.top);
            }
            Anchor::BottomRight => {
                self.cfg.x = (wa.right - w - margin).max(wa.left);
                self.cfg.y = (wa.bottom - h - margin).max(wa.top);
            }
            Anchor::Custom => {
                self.cfg.x = self.cfg.x.clamp(wa.left, (wa.right - w).max(wa.left));
                self.cfg.y = self.cfg.y.clamp(wa.top, (wa.bottom - h).max(wa.top));
            }
        }
    }

    fn sync_lock_style(&self) {
        unsafe {
            let mut ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let trans = WS_EX_TRANSPARENT as isize;
            if self.cfg.locked {
                ex |= trans;
            } else {
                ex &= !trans;
            }
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex);
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    fn sync_visibility(&self) {
        unsafe {
            ShowWindow(
                self.hwnd,
                if self.cfg.visible {
                    SW_SHOWNOACTIVATE
                } else {
                    SW_HIDE
                },
            );
        }
    }

    fn register_hotkeys(&mut self) {
        unsafe {
            UnregisterHotKey(self.hwnd, HOTKEY_TOGGLE_VIS);
            UnregisterHotKey(self.hwnd, HOTKEY_TOGGLE_LOCK);
            UnregisterHotKey(self.hwnd, HOTKEY_OPEN_SETTINGS);
        }
        let reg = |id: i32, bind: HotkeyBind| -> bool {
            if bind.vk == 0 {
                return false;
            }
            unsafe { RegisterHotKey(self.hwnd, id, bind.mods | MOD_NOREPEAT, bind.vk) != 0 }
        };
        self.hk_status = HotkeyStatus {
            vis_ok: reg(HOTKEY_TOGGLE_VIS, self.cfg.hk_toggle_vis),
            lock_ok: reg(HOTKEY_TOGGLE_LOCK, self.cfg.hk_toggle_lock),
            settings_ok: reg(HOTKEY_OPEN_SETTINGS, self.cfg.hk_open_settings),
        };
    }

    fn render_now(&mut self) {
        self.renderer.ensure_layout(&self.cfg, self.dpi);
        self.apply_anchor();
        if self.cfg.visible {
            self.renderer
                .draw_and_present(self.hwnd, &self.cfg, &self.last_snap, &self.history);
        }
    }

    fn reset_timer(&self) {
        unsafe {
            KillTimer(self.hwnd, TIMER_SAMPLE);
            SetTimer(self.hwnd, TIMER_SAMPLE, self.cfg.interval_ms, None);
        }
    }

    fn open_settings(&mut self) {
        self.settings_win.open_or_focus(
            self.hinstance,
            self.hwnd,
            &self.cfg,
            self.hk_status,
            self.last_snap.self_ram_mb,
        );
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn load_app_icon(hinstance: HINSTANCE, size: i32) -> HICON {
    let icon = unsafe {
        LoadImageW(
            hinstance,
            1usize as *const u16,
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        ) as HICON
    };
    if !icon.is_null() {
        return icon;
    }
    create_fallback_tray_icon()
}

fn create_fallback_tray_icon() -> HICON {
    let w = 16i32;
    let h = 16i32;
    let mut bmi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    let mut bits = null_mut();
    let color_bmp: HBITMAP =
        unsafe { CreateDIBSection(null_mut(), &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    if color_bmp.is_null() || bits.is_null() {
        return null_mut();
    }

    unsafe {
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let is_border = x == 0 || y == 0 || x == w - 1 || y == h - 1;
                let col = if (x == 0 || x == w - 1) && (y == 0 || y == h - 1) {
                    0x0000_0000
                } else if is_border {
                    0xFF33_4155
                } else {
                    0xFF0E_1117
                };
                pixels[(y * w + x) as usize] = col;
            }
        }
        // Mint, purple, yellow gauge bars matching Neon theme
        for y in 4..=12 {
            for x in 3..=5 {
                if y >= 6 {
                    pixels[(y * w + x) as usize] = 0xFF34_E89E;
                }
            }
            for x in 7..=9 {
                if y >= 4 {
                    pixels[(y * w + x) as usize] = 0xFFC0_84FC;
                }
            }
            for x in 11..=12 {
                if y >= 7 {
                    pixels[(y * w + x) as usize] = 0xFFFD_E047;
                }
            }
        }
    }

    let mask_bmp: HBITMAP = unsafe { CreateBitmap(w, h, 1, 1, null()) };
    let info = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask_bmp,
        hbmColor: color_bmp,
    };
    let icon = unsafe { CreateIconIndirect(&info) };
    unsafe {
        DeleteObject(color_bmp as HGDIOBJ);
        if !mask_bmp.is_null() {
            DeleteObject(mask_bmp as HGDIOBJ);
        }
    }
    icon
}

fn add_tray_icon(hwnd: HWND, icon: HICON) {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = icon;

    let tip: Vec<u16> = "FerroMonitor — Click to Customize".encode_utf16().collect();
    let copy_len = tip.len().min(nid.szTip.len() - 1);
    nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
    unsafe {
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn show_tray_menu(hwnd: HWND, cfg: &Config) {
    unsafe {
        let menu: HMENU = CreatePopupMenu();
        if menu.is_null() {
            return;
        }

        let cust_lbl = wide(&format!("Customize & Hotkeys...\t{}", cfg.hk_open_settings.format()));
        let vis_lbl = wide(&format!("Show Overlay\t{}", cfg.hk_toggle_vis.format()));
        let lock_lbl = wide(&format!("Lock / Click-Through\t{}", cfg.hk_toggle_lock.format()));

        AppendMenuW(menu, MF_STRING, CMD_OPEN_SETTINGS, cust_lbl.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(
            menu,
            MF_STRING | if cfg.visible { MF_CHECKED } else { MF_UNCHECKED },
            CMD_TOGGLE_VIS,
            vis_lbl.as_ptr(),
        );
        AppendMenuW(
            menu,
            MF_STRING | if cfg.locked { MF_CHECKED } else { MF_UNCHECKED },
            CMD_TOGGLE_LOCK,
            lock_lbl.as_ptr(),
        );

        let lay_menu = CreatePopupMenu();
        let lay_lbl = wide("Layout");
        let lay_items = [
            (CMD_LAYOUT_PRO, LayoutStyle::Professional, "Professional (Rings + Graphs)"),
            (CMD_LAYOUT_MINI, LayoutStyle::Minimalist, "Minimalist (Divided Strip)"),
            (CMD_LAYOUT_FRAMELESS, LayoutStyle::FramelessOsd, "Frameless Gaming OSD"),
            (CMD_LAYOUT_INLINE, LayoutStyle::InlineSparkline, "Inline Sparkline Strip"),
            (CMD_LAYOUT_PROCS, LayoutStyle::TopProcesses, "Top Processes (RAM Focus)"),
            (CMD_LAYOUT_VERT, LayoutStyle::Vertical, "Vertical OSD (Compact)"),
        ];
        for (cmd, style, label) in lay_items {
            let w = wide(label);
            AppendMenuW(
                lay_menu,
                MF_STRING
                    | if cfg.layout == style {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                cmd,
                w.as_ptr(),
            );
        }
        AppendMenuW(menu, MF_POPUP, lay_menu as usize, lay_lbl.as_ptr());

        let pos_menu = CreatePopupMenu();
        let pos_lbl = wide("Position");
        let items = [
            (CMD_POS_TL, Anchor::TopLeft, "Top-Left"),
            (CMD_POS_TC, Anchor::TopCenter, "Top-Center"),
            (CMD_POS_TR, Anchor::TopRight, "Top-Right"),
            (CMD_POS_BL, Anchor::BottomLeft, "Bottom-Left"),
            (CMD_POS_BC, Anchor::BottomCenter, "Bottom-Center"),
            (CMD_POS_BR, Anchor::BottomRight, "Bottom-Right"),
        ];
        for (cmd, anc, name) in items {
            let w = wide(name);
            AppendMenuW(
                pos_menu,
                MF_STRING
                    | if cfg.anchor == anc {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                cmd,
                w.as_ptr(),
            );
        }
        AppendMenuW(menu, MF_POPUP, pos_menu as usize, pos_lbl.as_ptr());

        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        let exit_lbl = wide("Exit");
        AppendMenuW(menu, MF_STRING, CMD_EXIT, exit_lbl.as_ptr());

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWL_USERDATA) as *mut AppState };
    if state_ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let state = unsafe { &mut *state_ptr };

    match msg {
        WM_TIMER if wparam == TIMER_SAMPLE => {
            let snap = state
                .collector
                .sample(state.cfg.layout == LayoutStyle::TopProcesses);
            state.history.push_snapshot(&snap);
            state.last_snap = snap;
            if !state.dragging {
                state.render_now();
            }
            state.settings_win.update_ram_badge(snap.self_ram_mb);
            0
        }
        WM_NCHITTEST => {
            if !state.cfg.locked {
                HTCAPTION as LRESULT
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
        WM_ENTERSIZEMOVE => {
            state.dragging = true;
            0
        }
        WM_EXITSIZEMOVE => {
            state.dragging = false;
            if !state.cfg.locked {
                let mut rc: RECT = unsafe { std::mem::zeroed() };
                if unsafe { GetWindowRect(hwnd, &mut rc) } != 0 {
                    state.cfg.x = rc.left;
                    state.cfg.y = rc.top;
                    state.cfg.anchor = Anchor::Custom;
                    state.cfg.save();
                    state.render_now();
                }
            }
            0
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam & 0xFFFF) as u32;
            if new_dpi > 0 {
                state.dpi = new_dpi;
                state.render_now();
            }
            0
        }
        WM_HOTKEY => {
            match wparam as i32 {
                HOTKEY_TOGGLE_VIS => {
                    state.cfg.visible = !state.cfg.visible;
                    state.cfg.save();
                    state.sync_visibility();
                    if state.cfg.visible {
                        state.render_now();
                    }
                    state.settings_win.sync_from_owner(&state.cfg, state.hk_status);
                }
                HOTKEY_TOGGLE_LOCK => {
                    state.cfg.locked = !state.cfg.locked;
                    state.cfg.save();
                    state.sync_lock_style();
                    state.render_now();
                    state.settings_win.sync_from_owner(&state.cfg, state.hk_status);
                }
                HOTKEY_OPEN_SETTINGS => {
                    state.open_settings();
                }
                _ => {}
            }
            0
        }
        WM_OPEN_SETTINGS => {
            state.open_settings();
            0
        }
        WM_SETTINGS_CHANGED => {
            let new_cfg_ptr = wparam as *const Config;
            if !new_cfg_ptr.is_null() {
                let new_cfg = unsafe { *new_cfg_ptr };
                let interval_changed = new_cfg.interval_ms != state.cfg.interval_ms;
                let lock_changed = new_cfg.locked != state.cfg.locked;
                let vis_changed = new_cfg.visible != state.cfg.visible;
                let hk_changed = new_cfg.hk_toggle_vis != state.cfg.hk_toggle_vis
                    || new_cfg.hk_toggle_lock != state.cfg.hk_toggle_lock
                    || new_cfg.hk_open_settings != state.cfg.hk_open_settings;

                let old_x = state.cfg.x;
                let old_y = state.cfg.y;
                let switched_to_procs = new_cfg.layout == LayoutStyle::TopProcesses
                    && state.cfg.layout != LayoutStyle::TopProcesses;
                state.cfg = new_cfg;
                if state.cfg.anchor == Anchor::Custom {
                    state.cfg.x = old_x;
                    state.cfg.y = old_y;
                }
                if switched_to_procs {
                    state.last_snap = state.collector.sample(true);
                }

                if hk_changed {
                    state.register_hotkeys();
                }
                if lock_changed {
                    state.sync_lock_style();
                }
                if vis_changed {
                    state.sync_visibility();
                }
                if interval_changed {
                    state.reset_timer();
                }
                state.render_now();
                state.settings_win.sync_from_owner(&state.cfg, state.hk_status);
            }
            0
        }
        WM_SETTINGS_QUIT => {
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_TRAY => {
            let event = (lparam & 0xFFFF) as u32;
            if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                show_tray_menu(hwnd, &state.cfg);
            } else if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                state.open_settings();
            }
            0
        }
        WM_COMMAND => {
            let cmd = wparam & 0xFFFF;
            match cmd {
                CMD_OPEN_SETTINGS => state.open_settings(),
                CMD_TOGGLE_VIS => {
                    state.cfg.visible = !state.cfg.visible;
                    state.cfg.save();
                    state.sync_visibility();
                    if state.cfg.visible {
                        state.render_now();
                    }
                    state.settings_win.sync_from_owner(&state.cfg, state.hk_status);
                }
                CMD_TOGGLE_LOCK => {
                    state.cfg.locked = !state.cfg.locked;
                    state.cfg.save();
                    state.sync_lock_style();
                    state.render_now();
                    state.settings_win.sync_from_owner(&state.cfg, state.hk_status);
                }
                CMD_LAYOUT_PRO | CMD_LAYOUT_MINI | CMD_LAYOUT_FRAMELESS | CMD_LAYOUT_INLINE
                | CMD_LAYOUT_PROCS | CMD_LAYOUT_VERT => {
                    state.cfg.layout = match cmd {
                        CMD_LAYOUT_MINI => LayoutStyle::Minimalist,
                        CMD_LAYOUT_FRAMELESS => LayoutStyle::FramelessOsd,
                        CMD_LAYOUT_INLINE => LayoutStyle::InlineSparkline,
                        CMD_LAYOUT_PROCS => LayoutStyle::TopProcesses,
                        CMD_LAYOUT_VERT => LayoutStyle::Vertical,
                        _ => LayoutStyle::Professional,
                    };
                    if state.cfg.layout == LayoutStyle::TopProcesses {
                        state.last_snap = state.collector.sample(true);
                    }
                    state.cfg.save();
                    state.render_now();
                    state.settings_win.sync_from_owner(&state.cfg, state.hk_status);
                }
                CMD_POS_TL => {
                    state.cfg.anchor = Anchor::TopLeft;
                    state.cfg.save();
                    state.render_now();
                }
                CMD_POS_TC => {
                    state.cfg.anchor = Anchor::TopCenter;
                    state.cfg.save();
                    state.render_now();
                }
                CMD_POS_TR => {
                    state.cfg.anchor = Anchor::TopRight;
                    state.cfg.save();
                    state.render_now();
                }
                CMD_POS_BL => {
                    state.cfg.anchor = Anchor::BottomLeft;
                    state.cfg.save();
                    state.render_now();
                }
                CMD_POS_BC => {
                    state.cfg.anchor = Anchor::BottomCenter;
                    state.cfg.save();
                    state.render_now();
                }
                CMD_POS_BR => {
                    state.cfg.anchor = Anchor::BottomRight;
                    state.cfg.save();
                    state.render_now();
                }
                CMD_EXIT => unsafe {
                    DestroyWindow(hwnd);
                },
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            unsafe {
                if !state.settings_win.hwnd.is_null() {
                    DestroyWindow(state.settings_win.hwnd);
                    state.settings_win.hwnd = null_mut();
                }
                KillTimer(hwnd, TIMER_SAMPLE);
                UnregisterHotKey(hwnd, HOTKEY_TOGGLE_VIS);
                UnregisterHotKey(hwnd, HOTKEY_TOGGLE_LOCK);
                UnregisterHotKey(hwnd, HOTKEY_OPEN_SETTINGS);
                remove_tray_icon(hwnd);
                if !state.tray_icon.is_null() {
                    DestroyIcon(state.tray_icon);
                }
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let class_name = wide("FerroMonitorOsdClass");
    let mutex_name = wide("Local\\FerroMonitorSingleInstance");
    let mutex = unsafe { CreateMutexW(null(), 1, mutex_name.as_ptr()) };
    if !mutex.is_null() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let existing = FindWindowW(class_name.as_ptr(), null());
            if !existing.is_null() {
                PostMessageW(existing, WM_OPEN_SETTINGS, 0, 0);
            }
            CloseHandle(mutex);
        }
        return;
    }

    let hinstance: HINSTANCE = unsafe { GetModuleHandleW(null()) };
    let title = wide("FerroMonitor OSD");
    let icon_big = load_app_icon(hinstance, 32);
    let icon_sm = load_app_icon(hinstance, 16);

    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: icon_big,
        hCursor: null_mut(),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: icon_sm,
    };

    if unsafe { RegisterClassExW(&wc) } == 0 {
        if !mutex.is_null() {
            unsafe { CloseHandle(mutex) };
        }
        return;
    }

    let cfg = Config::load();
    let mut ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    if cfg.locked {
        ex_style |= WS_EX_TRANSPARENT;
    }

    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            cfg.x,
            cfg.y,
            696,
            152,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        )
    };
    if hwnd.is_null() {
        if !mutex.is_null() {
            unsafe { CloseHandle(mutex) };
        }
        return;
    }

    let dpi = unsafe {
        let d = GetDpiForWindow(hwnd);
        if d == 0 { 96 } else { d }
    };
    let Some(renderer) = Renderer::new(&cfg, dpi) else {
        unsafe { DestroyWindow(hwnd) };
        return;
    };

    let mut collector = Collector::new();
    let last_snap = collector.sample(cfg.layout == LayoutStyle::TopProcesses);
    let mut history = History::default();
    history.push_snapshot(&last_snap);
    let tray_icon = icon_sm;

    let mut state = Box::new(AppState {
        hinstance,
        hwnd,
        cfg,
        collector,
        history,
        renderer,
        last_snap,
        dpi,
        tray_icon,
        dragging: false,
        hk_status: HotkeyStatus::default(),
        settings_win: SettingsWindow { hwnd: null_mut() },
    });

    unsafe {
        SetWindowLongPtrW(hwnd, GWL_USERDATA, &mut *state as *mut AppState as isize);
        add_tray_icon(hwnd, state.tray_icon);
        state.register_hotkeys();
        SetTimer(hwnd, TIMER_SAMPLE, state.cfg.interval_ms, None);
    }

    state.sync_visibility();
    state.render_now();
    // Open the Customize window on launch so the user sees both the app UI and the overlay immediately
    state.open_settings();

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if (msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN)
                && state.settings_win.is_recording()
            {
                state.settings_win.handle_recorded_key(msg.wParam as u32);
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        SetWindowLongPtrW(hwnd, GWL_USERDATA, 0);
        if !mutex.is_null() {
            CloseHandle(mutex);
        }
    }
}
