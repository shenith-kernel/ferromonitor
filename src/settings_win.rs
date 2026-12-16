use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};
use windows_sys::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BeginPaint, CLIP_DEFAULT_PRECIS, CreateFontW, CreatePen, CreateSolidBrush,
    DeleteObject, DrawTextW, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, EndPaint,
    FillRect, HBRUSH, HDC, HFONT, HGDIOBJ, HPEN, InvalidateRect, LineTo, MoveToEx,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, RoundRect, SelectObject, SetBkColor, SetBkMode,
    SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, MOD_ALT, MOD_CONTROL, MOD_SHIFT, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    GetClientRect, GetDlgCtrlID, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, GWLP_USERDATA,
    GWLP_WNDPROC, HICON, HMENU, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, RegisterClassExW,
    SW_HIDE, SW_SHOW, SWP_NOMOVE, SWP_NOZORDER, SendMessageW, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, WM_ACTIVATE, WM_APP, WM_CLOSE,
    WM_COMMAND, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETFONT, WM_SETICON, WNDCLASSEXW, WNDPROC,
    WS_CAPTION, WS_CHILD, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_POPUP, WS_SYSMENU, WS_TABSTOP,
    WS_VISIBLE,
};

use crate::config::{Anchor, Config, FourthMetric, HotkeyBind, LayoutStyle, ThemePreset};

const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_USE_IMMERSIVE_DARK_MODE_OLD: u32 = 19;

const BS_OWNERDRAW: u32 = 0x0000_000B;
const BN_CLICKED: u32 = 0;
const SS_LEFT: u32 = 0x0000;
const SS_RIGHT: u32 = 0x0002;
const SS_NOPREFIX: u32 = 0x0080;
const ODS_SELECTED: u32 = 0x0001;
const ODS_FOCUS: u32 = 0x0010;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WA_INACTIVE: usize = 0;

pub const WM_SETTINGS_CHANGED: u32 = WM_APP + 10;
pub const WM_SETTINGS_QUIT: u32 = WM_APP + 11;
const WM_POPUP_PICK: u32 = WM_APP + 12;

const ID_CHK_VISIBLE: usize = 2001;
const ID_CHK_LOCKED: usize = 2002;
const ID_CHK_GRAPHS: usize = 2003;
const ID_SEL_LAYOUT: usize = 2010;
const ID_SEL_FOURTH: usize = 2011;
const ID_SEL_THEME: usize = 2012;
const ID_SEL_RATE: usize = 2013;
const ID_SEL_SCALE: usize = 2014;
const ID_SEL_OPACITY: usize = 2015;
const ID_POS_TL: usize = 2020;
const ID_POS_TC: usize = 2021;
const ID_POS_TR: usize = 2022;
const ID_POS_BL: usize = 2023;
const ID_POS_BC: usize = 2024;
const ID_POS_BR: usize = 2025;
const ID_HK_VIS: usize = 2030;
const ID_HK_LOCK: usize = 2031;
const ID_HK_SET: usize = 2032;
const ID_BTN_RESET: usize = 2040;
const ID_BTN_HIDE: usize = 2041;
const ID_BTN_QUIT: usize = 2042;
const ID_SUBTITLE: usize = 9998;
const ID_RAM_BADGE: usize = 9999;

// Dark palette (COLORREF = 0x00BBGGRR)
const BG_COLOR: COLORREF = 0x001D_1611; // #11161D
const CTRL_FILL: COLORREF = 0x0031_261E; // #1E2631
const CTRL_HOVER: COLORREF = 0x003E_3026; // #26303E
const CTRL_BORDER: COLORREF = 0x004A_3B30; // #303B4A
const CTRL_BORDER_HI: COLORREF = 0x006B_5647; // #47566B
const DIVIDER_COLOR: COLORREF = 0x0032_2821; // #212832

const ACCENT_FILL: COLORREF = 0x0024_6AE8; // #E86A24 (FerroMonitor Orange)
const ACCENT_HOVER: COLORREF = 0x0035_7BF2; // #F27B35
const ACCENT_BORDER: COLORREF = 0x005B_93F5; // #F5935B

const CRIMSON_FILL: COLORREF = 0x0026_1D3B; // #3B1D26
const CRIMSON_HOVER: COLORREF = 0x0030_244E; // #4E2430
const CRIMSON_BORDER: COLORREF = 0x0041_316E; // #6E3141
const CRIMSON_TEXT: COLORREF = 0x00C0_B8F5; // #F5B8C0

const TEXT_PRIMARY: COLORREF = 0x00F3_EDE6; // #E6EDF3
const TEXT_MUTED: COLORREF = 0x009E_948B; // #8B949E
const OK_COLOR: COLORREF = 0x009E_E834; // #34E89E
const ERR_COLOR: COLORREF = 0x0049_51F8; // #F85149

const LAYOUT_ITEMS: [&str; 6] = [
    "Professional (Rings + Graphs)",
    "Minimalist (Divided Strip)",
    "Frameless Gaming OSD",
    "Inline Sparkline Strip",
    "Top Processes (RAM Focus)",
    "Vertical OSD (Compact)",
];
const FOURTH_ITEMS: [&str; 4] = [
    "FPS (Frametime ms)",
    "Net + Disk I/O",
    "Network Speed",
    "Disk Activity",
];
const THEME_ITEMS: [&str; 4] = [
    "Industrial Slate & Rust",
    "Neon (Mint / Purple / Yellow)",
    "Afterburner (Cyan / Orange / Green)",
    "Arctic (Teal / Ice / Slate)",
];
const RATE_ITEMS: [&str; 4] = ["250 ms", "500 ms", "1000 ms", "2000 ms"];
const SCALE_ITEMS: [&str; 4] = ["85%", "100%", "115%", "130%"];
const OPACITY_ITEMS: [&str; 4] = ["70%", "80%", "90%", "95%"];

static ORIG_BTN_PROC: AtomicIsize = AtomicIsize::new(0);

#[repr(C)]
struct DrawItemStruct {
    ctl_type: u32,
    ctl_id: u32,
    item_id: u32,
    item_action: u32,
    item_state: u32,
    hwnd_item: HWND,
    hdc: HDC,
    rc_item: RECT,
    item_data: usize,
}

#[derive(Clone, Copy, Default)]
pub struct HotkeyStatus {
    pub vis_ok: bool,
    pub lock_ok: bool,
    pub settings_ok: bool,
}

struct SettingsState {
    hinstance: HINSTANCE,
    owner_hwnd: HWND,
    hwnd: HWND,
    dpi: u32,
    cfg: Config,
    hk_status: HotkeyStatus,
    recording_slot: Option<usize>,
    self_ram_mb: f32,
    open_selector_id: usize,
    popup_hwnd: HWND,
    bg_brush: HBRUSH,
    font_title: HFONT,
    font_ui: HFONT,
    font_bold: HFONT,
    lbl_ram_badge: HWND,
    chk_vis: HWND,
    chk_lock: HWND,
    chk_graphs: HWND,
    sel_layout: HWND,
    sel_fourth: HWND,
    sel_theme: HWND,
    sel_rate: HWND,
    sel_scale: HWND,
    sel_opacity: HWND,
    btn_hk_vis: HWND,
    btn_hk_lock: HWND,
    btn_hk_set: HWND,
    lbl_hk_vis: HWND,
    lbl_hk_lock: HWND,
    lbl_hk_set: HWND,
    pos_btns: [HWND; 6],
    dividers_y: [i32; 5],
}

impl Drop for SettingsState {
    fn drop(&mut self) {
        unsafe {
            if !self.popup_hwnd.is_null() {
                DestroyWindow(self.popup_hwnd);
            }
            if !self.bg_brush.is_null() {
                DeleteObject(self.bg_brush as HGDIOBJ);
            }
            for f in [self.font_title, self.font_ui, self.font_bold] {
                if !f.is_null() {
                    DeleteObject(f as HGDIOBJ);
                }
            }
        }
    }
}

struct PopupState {
    parent_hwnd: HWND,
    selector_id: usize,
    items: &'static [&'static str],
    selected_idx: usize,
    hover_idx: Option<usize>,
    item_h: i32,
    dpi: u32,
    font: HFONT,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[inline]
fn s_dpi(v: i32, dpi: u32) -> i32 {
    (v * dpi as i32 + 48) / 96
}

fn create_ui_font(face: &str, size: i32, weight: i32) -> HFONT {
    let name = wide(face);
    unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            0,
            name.as_ptr(),
        )
    }
}

pub struct SettingsWindow {
    pub hwnd: HWND,
}

impl SettingsWindow {
    pub fn open_or_focus(
        &mut self,
        hinstance: HINSTANCE,
        owner_hwnd: HWND,
        cfg: &Config,
        hk_status: HotkeyStatus,
        self_ram_mb: f32,
    ) {
        if !self.hwnd.is_null() {
            unsafe {
                let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut SettingsState;
                if !ptr.is_null() {
                    let st = &mut *ptr;
                    st.cfg = *cfg;
                    st.hk_status = hk_status;
                    st.self_ram_mb = self_ram_mb;
                    sync_controls(st);
                }
                ShowWindow(self.hwnd, SW_SHOW);
                SetForegroundWindow(self.hwnd);
            }
            return;
        }

        let class_name = wide("FerroMonitorSettingsClass");
        let icon_big = unsafe {
            LoadImageW(hinstance, 1usize as *const u16, IMAGE_ICON, 32, 32, LR_DEFAULTCOLOR)
                as HICON
        };
        let icon_sm = unsafe {
            LoadImageW(hinstance, 1usize as *const u16, IMAGE_ICON, 16, 16, LR_DEFAULTCOLOR)
                as HICON
        };
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(settings_wnd_proc),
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
        unsafe { RegisterClassExW(&wc) };

        let title = wide("FerroMonitor — Customize");
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                style,
                120,
                60,
                468,
                640,
                null_mut(),
                null_mut(),
                hinstance,
                null(),
            )
        };
        if hwnd.is_null() {
            return;
        }

        let dpi = unsafe {
            let d = GetDpiForWindow(hwnd);
            if d == 0 { 96 } else { d }
        };

        let mut rc = RECT {
            left: 0,
            top: 0,
            right: s_dpi(468, dpi),
            bottom: s_dpi(636, dpi),
        };
        unsafe {
            if !icon_big.is_null() {
                SendMessageW(hwnd, WM_SETICON, 1, icon_big as isize);
            }
            if !icon_sm.is_null() {
                SendMessageW(hwnd, WM_SETICON, 0, icon_sm as isize);
            }
            let dark: i32 = 1;
            let hr = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );
            if hr != 0 {
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE_OLD,
                    &dark as *const i32 as *const _,
                    std::mem::size_of::<i32>() as u32,
                );
            }
            AdjustWindowRectEx(&mut rc, style, 0, 0);
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                rc.right - rc.left,
                rc.bottom - rc.top,
                SWP_NOMOVE | SWP_NOZORDER,
            );
        }

        let bg_brush = unsafe { CreateSolidBrush(BG_COLOR) };
        let font_title = create_ui_font("Segoe UI", s_dpi(18, dpi), 700);
        let font_ui = create_ui_font("Segoe UI", s_dpi(13, dpi), 400);
        let font_bold = create_ui_font("Segoe UI", s_dpi(13, dpi), 600);

        let mut st = Box::new(SettingsState {
            hinstance,
            owner_hwnd,
            hwnd,
            dpi,
            cfg: *cfg,
            hk_status,
            recording_slot: None,
            self_ram_mb,
            open_selector_id: 0,
            popup_hwnd: null_mut(),
            bg_brush,
            font_title,
            font_ui,
            font_bold,
            lbl_ram_badge: null_mut(),
            chk_vis: null_mut(),
            chk_lock: null_mut(),
            chk_graphs: null_mut(),
            sel_layout: null_mut(),
            sel_fourth: null_mut(),
            sel_theme: null_mut(),
            sel_rate: null_mut(),
            sel_scale: null_mut(),
            sel_opacity: null_mut(),
            btn_hk_vis: null_mut(),
            btn_hk_lock: null_mut(),
            btn_hk_set: null_mut(),
            lbl_hk_vis: null_mut(),
            lbl_hk_lock: null_mut(),
            lbl_hk_set: null_mut(),
            pos_btns: [null_mut(); 6],
            dividers_y: [
                s_dpi(66, dpi),
                s_dpi(132, dpi),
                s_dpi(350, dpi),
                s_dpi(430, dpi),
                s_dpi(570, dpi),
            ],
        });

        build_controls(hwnd, hinstance, dpi, &mut st);
        sync_controls(&st);

        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
        self.hwnd = hwnd;
    }

    pub fn sync_from_owner(&self, cfg: &Config, hk_status: HotkeyStatus) {
        if self.hwnd.is_null() {
            return;
        }
        unsafe {
            let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut SettingsState;
            if !ptr.is_null() {
                let st = &mut *ptr;
                st.cfg = *cfg;
                st.hk_status = hk_status;
                sync_controls(st);
            }
        }
    }

    pub fn update_ram_badge(&self, self_ram_mb: f32) {
        if self.hwnd.is_null() || self_ram_mb <= 0.0 {
            return;
        }
        unsafe {
            let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut SettingsState;
            if !ptr.is_null() {
                let st = &mut *ptr;
                st.self_ram_mb = self_ram_mb;
                let txt = wide(&format!("App RAM: {:.1} MB", self_ram_mb));
                SetWindowTextW(st.lbl_ram_badge, txt.as_ptr());
            }
        }
    }

    pub fn is_recording(&self) -> bool {
        if self.hwnd.is_null() {
            return false;
        }
        unsafe {
            let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut SettingsState;
            if ptr.is_null() {
                false
            } else {
                (*ptr).recording_slot.is_some()
            }
        }
    }

    pub fn handle_recorded_key(&self, vk: u32) -> bool {
        if self.hwnd.is_null() {
            return false;
        }
        let ptr = unsafe { GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut SettingsState };
        if ptr.is_null() {
            return false;
        }
        let st = unsafe { &mut *ptr };
        let Some(slot) = st.recording_slot else {
            return false;
        };

        if matches!(vk, 0x10 | 0x11 | 0x12 | 0xA0..=0xA5 | 0x5B | 0x5C) {
            return true;
        }

        if vk == 0x1B {
            st.recording_slot = None;
            sync_controls(st);
            return true;
        }

        let mut mods = 0u32;
        unsafe {
            if (GetKeyState(0x11) as u16 & 0x8000) != 0 {
                mods |= MOD_CONTROL;
            }
            if (GetKeyState(0x12) as u16 & 0x8000) != 0 {
                mods |= MOD_ALT;
            }
            if (GetKeyState(0x10) as u16 & 0x8000) != 0 {
                mods |= MOD_SHIFT;
            }
        }

        let new_bind = HotkeyBind::new(mods, vk);
        match slot {
            0 => st.cfg.hk_toggle_vis = new_bind,
            1 => st.cfg.hk_toggle_lock = new_bind,
            2 => st.cfg.hk_open_settings = new_bind,
            _ => {}
        }
        st.recording_slot = None;
        push_config_to_owner(st);
        true
    }
}

fn build_controls(parent: HWND, hi: HINSTANCE, dpi: u32, st: &mut SettingsState) {
    let f_title = st.font_title;
    let f_ui = st.font_ui;
    let f_bold = st.font_bold;
    let sc = |v: i32| s_dpi(v, dpi);

    // Header
    make_label(parent, hi, "FerroMonitor Customize", sc(20), sc(14), sc(245), sc(24), f_title, 0, false);
    st.lbl_ram_badge = make_label(
        parent,
        hi,
        "App RAM: -- MB",
        sc(280),
        sc(17),
        sc(168),
        sc(20),
        f_bold,
        ID_RAM_BADGE,
        true,
    );
    make_label(
        parent,
        hi,
        "Live System Telemetry & Overlay",
        sc(20),
        sc(40),
        sc(428),
        sc(18),
        f_ui,
        ID_SUBTITLE,
        false,
    );

    // Checkboxes (all owner-drawn dark)
    st.chk_vis = make_owner_btn(parent, hi, "Show Overlay", sc(20), sc(76), sc(136), sc(22), ID_CHK_VISIBLE, f_ui);
    st.chk_lock = make_owner_btn(
        parent,
        hi,
        "Lock Position (Click-Through)",
        sc(172),
        sc(76),
        sc(250),
        sc(22),
        ID_CHK_LOCKED,
        f_ui,
    );
    st.chk_graphs = make_owner_btn(
        parent,
        hi,
        "Show Live Graphs (Professional Layout)",
        sc(20),
        sc(103),
        sc(310),
        sc(22),
        ID_CHK_GRAPHS,
        f_ui,
    );

    // Uniform aligned selector rows (labels x=20..156, controls x=172..448, 34px pitch)
    let mut y = 142;
    make_label(parent, hi, "Layout Style", sc(20), sc(y + 4), sc(142), sc(20), f_bold, 0, false);
    st.sel_layout = make_owner_btn(parent, hi, "", sc(172), sc(y), sc(276), sc(28), ID_SEL_LAYOUT, f_ui);

    y += 34;
    make_label(parent, hi, "4th Ring / Graph", sc(20), sc(y + 4), sc(142), sc(20), f_bold, 0, false);
    st.sel_fourth = make_owner_btn(parent, hi, "", sc(172), sc(y), sc(276), sc(28), ID_SEL_FOURTH, f_ui);

    y += 34;
    make_label(parent, hi, "Color Theme", sc(20), sc(y + 4), sc(142), sc(20), f_bold, 0, false);
    st.sel_theme = make_owner_btn(parent, hi, "", sc(172), sc(y), sc(276), sc(28), ID_SEL_THEME, f_ui);

    y += 34;
    make_label(parent, hi, "Refresh Rate", sc(20), sc(y + 4), sc(142), sc(20), f_bold, 0, false);
    st.sel_rate = make_owner_btn(parent, hi, "", sc(172), sc(y), sc(276), sc(28), ID_SEL_RATE, f_ui);

    y += 34;
    make_label(parent, hi, "Overlay Scale", sc(20), sc(y + 4), sc(142), sc(20), f_bold, 0, false);
    st.sel_scale = make_owner_btn(parent, hi, "", sc(172), sc(y), sc(276), sc(28), ID_SEL_SCALE, f_ui);

    y += 34;
    make_label(parent, hi, "Background Opacity", sc(20), sc(y + 4), sc(142), sc(20), f_bold, 0, false);
    st.sel_opacity = make_owner_btn(parent, hi, "", sc(172), sc(y), sc(276), sc(28), ID_SEL_OPACITY, f_ui);

    // Snap Position 2x3 grid aligned to x=172..448
    y = 360;
    make_label(parent, hi, "Snap Position", sc(20), sc(y + 4), sc(142), sc(20), f_bold, 0, false);
    let bw = 88;
    let bh = 26;
    st.pos_btns[0] = make_owner_btn(parent, hi, "Top-Left", sc(172), sc(y), sc(bw), sc(bh), ID_POS_TL, f_ui);
    st.pos_btns[1] = make_owner_btn(parent, hi, "Top-Center", sc(266), sc(y), sc(bw), sc(bh), ID_POS_TC, f_ui);
    st.pos_btns[2] = make_owner_btn(parent, hi, "Top-Right", sc(360), sc(y), sc(bw), sc(bh), ID_POS_TR, f_ui);
    y += 32;
    st.pos_btns[3] = make_owner_btn(parent, hi, "Bot-Left", sc(172), sc(y), sc(bw), sc(bh), ID_POS_BL, f_ui);
    st.pos_btns[4] = make_owner_btn(parent, hi, "Bot-Center", sc(266), sc(y), sc(bw), sc(bh), ID_POS_BC, f_ui);
    st.pos_btns[5] = make_owner_btn(parent, hi, "Bot-Right", sc(360), sc(y), sc(bw), sc(bh), ID_POS_BR, f_ui);

    // Global Hotkeys section
    y = 440;
    make_label(
        parent,
        hi,
        "Global Hotkeys",
        sc(20),
        sc(y),
        sc(428),
        sc(18),
        f_bold,
        0,
        false,
    );

    y += 26;
    make_label(parent, hi, "Toggle Overlay", sc(20), sc(y + 4), sc(142), sc(20), f_ui, 0, false);
    st.btn_hk_vis = make_owner_btn(parent, hi, "", sc(172), sc(y), sc(186), sc(26), ID_HK_VIS, f_ui);
    st.lbl_hk_vis = make_label(parent, hi, "", sc(368), sc(y + 4), sc(80), sc(20), f_bold, ID_HK_VIS + 100, true);

    y += 32;
    make_label(parent, hi, "Lock / Unlock Drag", sc(20), sc(y + 4), sc(142), sc(20), f_ui, 0, false);
    st.btn_hk_lock = make_owner_btn(parent, hi, "", sc(172), sc(y), sc(186), sc(26), ID_HK_LOCK, f_ui);
    st.lbl_hk_lock = make_label(parent, hi, "", sc(368), sc(y + 4), sc(80), sc(20), f_bold, ID_HK_LOCK + 100, true);

    y += 32;
    make_label(parent, hi, "Open Customize", sc(20), sc(y + 4), sc(142), sc(20), f_ui, 0, false);
    st.btn_hk_set = make_owner_btn(parent, hi, "", sc(172), sc(y), sc(186), sc(26), ID_HK_SET, f_ui);
    st.lbl_hk_set = make_label(parent, hi, "", sc(368), sc(y + 4), sc(80), sc(20), f_bold, ID_HK_SET + 100, true);

    // Bottom action hierarchy: Neutral Reset | Primary Orange Minimize to Tray | Muted Crimson Quit
    y = 584;
    make_owner_btn(parent, hi, "Reset Defaults", sc(20), sc(y), sc(122), sc(32), ID_BTN_RESET, f_ui);
    make_owner_btn(parent, hi, "Minimize to Tray", sc(198), sc(y), sc(152), sc(32), ID_BTN_HIDE, f_bold);
    make_owner_btn(parent, hi, "Quit App", sc(360), sc(y), sc(88), sc(32), ID_BTN_QUIT, f_bold);
}

fn layout_idx(cfg: &Config) -> usize {
    match cfg.layout {
        LayoutStyle::Professional => 0,
        LayoutStyle::Minimalist => 1,
        LayoutStyle::FramelessOsd => 2,
        LayoutStyle::InlineSparkline => 3,
        LayoutStyle::TopProcesses => 4,
        LayoutStyle::Vertical => 5,
    }
}

fn fourth_idx(cfg: &Config) -> usize {
    match cfg.fourth_metric {
        FourthMetric::Fps => 0,
        FourthMetric::IoCombined => 1,
        FourthMetric::Net => 2,
        FourthMetric::Disk => 3,
    }
}

fn theme_idx(cfg: &Config) -> usize {
    match cfg.theme {
        ThemePreset::Industrial => 0,
        ThemePreset::Neon => 1,
        ThemePreset::Afterburner => 2,
        ThemePreset::Arctic => 3,
    }
}

fn rate_idx(cfg: &Config) -> usize {
    match cfg.interval_ms {
        0..=375 => 0,
        376..=750 => 1,
        751..=1500 => 2,
        _ => 3,
    }
}

fn scale_idx(cfg: &Config) -> usize {
    match cfg.scale_pct {
        0..=92 => 0,
        93..=107 => 1,
        108..=122 => 2,
        _ => 3,
    }
}

fn opacity_idx(cfg: &Config) -> usize {
    match cfg.bg_alpha {
        0..=191 => 0,
        192..=217 => 1,
        218..=236 => 2,
        _ => 3,
    }
}

fn sync_controls(st: &SettingsState) {
    unsafe {
        if st.self_ram_mb > 0.0 {
            let ram_txt = wide(&format!("App RAM: {:.1} MB", st.self_ram_mb));
            SetWindowTextW(st.lbl_ram_badge, ram_txt.as_ptr());
        }

        for chk in [st.chk_vis, st.chk_lock, st.chk_graphs] {
            InvalidateRect(chk, null(), 0);
        }

        let set_sel = |btn: HWND, text: &str| {
            let t = wide(text);
            SetWindowTextW(btn, t.as_ptr());
            InvalidateRect(btn, null(), 0);
        };
        set_sel(st.sel_layout, LAYOUT_ITEMS[layout_idx(&st.cfg)]);
        set_sel(st.sel_fourth, FOURTH_ITEMS[fourth_idx(&st.cfg)]);
        set_sel(st.sel_theme, THEME_ITEMS[theme_idx(&st.cfg)]);
        set_sel(st.sel_rate, RATE_ITEMS[rate_idx(&st.cfg)]);
        set_sel(st.sel_scale, SCALE_ITEMS[scale_idx(&st.cfg)]);
        set_sel(st.sel_opacity, OPACITY_ITEMS[opacity_idx(&st.cfg)]);

        let set_hk_btn = |btn: HWND, slot: usize, hk: HotkeyBind| {
            let txt = if st.recording_slot == Some(slot) {
                wide("Press keys... (Esc)")
            } else {
                wide(&hk.format())
            };
            SetWindowTextW(btn, txt.as_ptr());
            InvalidateRect(btn, null(), 0);
        };
        set_hk_btn(st.btn_hk_vis, 0, st.cfg.hk_toggle_vis);
        set_hk_btn(st.btn_hk_lock, 1, st.cfg.hk_toggle_lock);
        set_hk_btn(st.btn_hk_set, 2, st.cfg.hk_open_settings);

        for b in st.pos_btns {
            if !b.is_null() {
                InvalidateRect(b, null(), 0);
            }
        }

        let set_status = |lbl: HWND, ok: bool, hk: HotkeyBind| {
            let s = if hk.vk == 0 {
                wide("Disabled")
            } else if ok {
                wide("Active")
            } else {
                wide("Conflict!")
            };
            SetWindowTextW(lbl, s.as_ptr());
        };
        set_status(st.lbl_hk_vis, st.hk_status.vis_ok, st.cfg.hk_toggle_vis);
        set_status(st.lbl_hk_lock, st.hk_status.lock_ok, st.cfg.hk_toggle_lock);
        set_status(st.lbl_hk_set, st.hk_status.settings_ok, st.cfg.hk_open_settings);
    }
}

fn push_config_to_owner(st: &mut SettingsState) {
    st.cfg.save();
    unsafe {
        SendMessageW(
            st.owner_hwnd,
            WM_SETTINGS_CHANGED,
            &st.cfg as *const Config as usize,
            0,
        );
    }
}

fn open_dark_popup(
    st: &mut SettingsState,
    selector_id: usize,
    anchor_btn: HWND,
    items: &'static [&'static str],
    selected_idx: usize,
) {
    if !st.popup_hwnd.is_null() {
        let was_same = st.open_selector_id == selector_id;
        unsafe { DestroyWindow(st.popup_hwnd) };
        st.popup_hwnd = null_mut();
        st.open_selector_id = 0;
        unsafe { InvalidateRect(anchor_btn, null(), 0) };
        if was_same {
            return;
        }
    }

    let cls = wide("FerroMonitorDarkPopup");
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(popup_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: st.hinstance,
        hIcon: null_mut(),
        hCursor: null_mut(),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: cls.as_ptr(),
        hIconSm: null_mut(),
    };
    unsafe { RegisterClassExW(&wc) };

    let mut btn_rc: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(anchor_btn, &mut btn_rc) };
    let w = (btn_rc.right - btn_rc.left).max(s_dpi(120, st.dpi));
    let item_h = s_dpi(28, st.dpi);
    let h = (items.len() as i32) * item_h + s_dpi(4, st.dpi);

    let popup = unsafe {
        CreateWindowExW(
            windows_sys::Win32::UI::WindowsAndMessaging::WS_EX_TOPMOST
                | windows_sys::Win32::UI::WindowsAndMessaging::WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            null(),
            WS_POPUP,
            btn_rc.left,
            btn_rc.bottom + s_dpi(2, st.dpi),
            w,
            h,
            st.hwnd,
            null_mut(),
            st.hinstance,
            null(),
        )
    };
    if popup.is_null() {
        return;
    }

    let pstate = Box::new(PopupState {
        parent_hwnd: st.hwnd,
        selector_id,
        items,
        selected_idx,
        hover_idx: None,
        item_h,
        dpi: st.dpi,
        font: st.font_ui,
    });
    st.popup_hwnd = popup;
    st.open_selector_id = selector_id;
    unsafe {
        SetWindowLongPtrW(popup, GWLP_USERDATA, Box::into_raw(pstate) as isize);
        InvalidateRect(anchor_btn, null(), 0);
        ShowWindow(popup, SW_SHOW);
        SetForegroundWindow(popup);
    }
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PopupState };

    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            if !ptr.is_null() {
                let ps_state = unsafe { &*ptr };
                let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
                let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
                let mut rc: RECT = unsafe { std::mem::zeroed() };
                unsafe { GetClientRect(hwnd, &mut rc) };

                unsafe {
                    let bg = CreateSolidBrush(CTRL_FILL);
                    let border = CreatePen(PS_SOLID as i32, 1, CTRL_BORDER_HI);
                    let old_p = SelectObject(hdc, border as HGDIOBJ);
                    let old_b = SelectObject(hdc, bg as HGDIOBJ);
                    windows_sys::Win32::Graphics::Gdi::Rectangle(hdc, rc.left, rc.top, rc.right, rc.bottom);
                    SelectObject(hdc, old_p);
                    SelectObject(hdc, old_b);
                    DeleteObject(border as HGDIOBJ);
                    DeleteObject(bg as HGDIOBJ);

                    let old_font = SelectObject(hdc, ps_state.font as HGDIOBJ);
                    SetBkMode(hdc, TRANSPARENT as i32);

                    let pad_top = s_dpi(2, ps_state.dpi);
                    let pad_x = s_dpi(12, ps_state.dpi);
                    for (i, label) in ps_state.items.iter().enumerate() {
                        let iy = pad_top + (i as i32) * ps_state.item_h;
                        let item_rc = RECT {
                            left: rc.left + 2,
                            top: iy,
                            right: rc.right - 2,
                            bottom: iy + ps_state.item_h,
                        };
                        if ps_state.hover_idx == Some(i) {
                            let hbr = CreateSolidBrush(CTRL_HOVER);
                            FillRect(hdc, &item_rc, hbr);
                            DeleteObject(hbr as HGDIOBJ);
                        }
                        if ps_state.selected_idx == i {
                            let dot_rc = RECT {
                                left: rc.left + s_dpi(5, ps_state.dpi),
                                top: iy + s_dpi(8, ps_state.dpi),
                                right: rc.left + s_dpi(8, ps_state.dpi),
                                bottom: iy + ps_state.item_h - s_dpi(8, ps_state.dpi),
                            };
                            let abr = CreateSolidBrush(ACCENT_FILL);
                            FillRect(hdc, &dot_rc, abr);
                            DeleteObject(abr as HGDIOBJ);
                        }

                        SetTextColor(
                            hdc,
                            if ps_state.selected_idx == i {
                                TEXT_PRIMARY
                            } else {
                                TEXT_PRIMARY
                            },
                        );
                        let mut text_rc = RECT {
                            left: rc.left + pad_x,
                            top: iy,
                            right: rc.right - s_dpi(8, ps_state.dpi),
                            bottom: iy + ps_state.item_h,
                        };
                        let wtxt: Vec<u16> = label.encode_utf16().collect();
                        DrawTextW(
                            hdc,
                            wtxt.as_ptr(),
                            wtxt.len() as i32,
                            &mut text_rc,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        );
                    }
                    SelectObject(hdc, old_font);
                    EndPaint(hwnd, &ps);
                }
                return 0;
            }
        }
        WM_MOUSEMOVE => {
            if !ptr.is_null() {
                let st = unsafe { &mut *ptr };
                let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                let pad_top = s_dpi(2, st.dpi);
                let idx = if y >= pad_top {
                    let i = ((y - pad_top) / st.item_h) as usize;
                    if i < st.items.len() { Some(i) } else { None }
                } else {
                    None
                };
                if st.hover_idx != idx {
                    st.hover_idx = idx;
                    unsafe { InvalidateRect(hwnd, null(), 0) };
                }
            }
            return 0;
        }
        WM_LBUTTONUP => {
            if !ptr.is_null() {
                let st = unsafe { &*ptr };
                let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                let pad_top = s_dpi(2, st.dpi);
                if y >= pad_top {
                    let idx = ((y - pad_top) / st.item_h) as usize;
                    if idx < st.items.len() {
                        unsafe {
                            SendMessageW(st.parent_hwnd, WM_POPUP_PICK, st.selector_id, idx as isize);
                        }
                    }
                }
                unsafe { DestroyWindow(hwnd) };
            }
            return 0;
        }
        WM_KEYDOWN => {
            if wparam == 0x1B {
                unsafe { DestroyWindow(hwnd) };
                return 0;
            }
        }
        WM_ACTIVATE => {
            if (wparam & 0xFFFF) == WA_INACTIVE {
                unsafe { DestroyWindow(hwnd) };
                return 0;
            }
        }
        WM_DESTROY => {
            if !ptr.is_null() {
                unsafe {
                    let st = Box::from_raw(ptr);
                    let parent_ptr =
                        GetWindowLongPtrW(st.parent_hwnd, GWLP_USERDATA) as *mut SettingsState;
                    if !parent_ptr.is_null() {
                        let pst = &mut *parent_ptr;
                        if pst.popup_hwnd == hwnd {
                            pst.popup_hwnd = null_mut();
                            pst.open_selector_id = 0;
                            InvalidateRect(pst.parent_selector_hwnd(st.selector_id), null(), 0);
                        }
                    }
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                }
            }
            return 0;
        }
        _ => {}
    }

    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

impl SettingsState {
    fn parent_selector_hwnd(&self, id: usize) -> HWND {
        match id {
            ID_SEL_LAYOUT => self.sel_layout,
            ID_SEL_FOURTH => self.sel_fourth,
            ID_SEL_THEME => self.sel_theme,
            ID_SEL_RATE => self.sel_rate,
            ID_SEL_SCALE => self.sel_scale,
            ID_SEL_OPACITY => self.sel_opacity,
            _ => null_mut(),
        }
    }
}

fn draw_owner_checkbox(st: &SettingsState, dis: &DrawItemStruct, checked: bool) {
    let is_hovered = unsafe { GetWindowLongPtrW(dis.hwnd_item, GWLP_USERDATA) != 0 };
    let is_focused = (dis.item_state & ODS_FOCUS) != 0;

    unsafe {
        FillRect(dis.hdc, &dis.rc_item, st.bg_brush);

        let box_sz = s_dpi(16, st.dpi);
        let box_y = dis.rc_item.top + ((dis.rc_item.bottom - dis.rc_item.top - box_sz) / 2);
        let box_x = dis.rc_item.left;

        let fill = if checked {
            if is_hovered { ACCENT_HOVER } else { ACCENT_FILL }
        } else if is_hovered || is_focused {
            CTRL_HOVER
        } else {
            CTRL_FILL
        };
        let border = if checked {
            ACCENT_BORDER
        } else if is_hovered || is_focused {
            CTRL_BORDER_HI
        } else {
            CTRL_BORDER
        };

        let pen = CreatePen(PS_SOLID as i32, 1, border);
        let brush = CreateSolidBrush(fill);
        let old_p = SelectObject(dis.hdc, pen as HGDIOBJ);
        let old_b = SelectObject(dis.hdc, brush as HGDIOBJ);
        let r = s_dpi(4, st.dpi);
        RoundRect(dis.hdc, box_x, box_y, box_x + box_sz, box_y + box_sz, r, r);
        SelectObject(dis.hdc, old_p);
        SelectObject(dis.hdc, old_b);
        DeleteObject(pen as HGDIOBJ);
        DeleteObject(brush as HGDIOBJ);

        if checked {
            let chk_pen = CreatePen(PS_SOLID as i32, s_dpi(2, st.dpi).max(2), 0x00FF_FFFF);
            let op = SelectObject(dis.hdc, chk_pen as HGDIOBJ);
            let mut pt = POINT { x: 0, y: 0 };
            MoveToEx(
                dis.hdc,
                box_x + s_dpi(3, st.dpi),
                box_y + s_dpi(8, st.dpi),
                &mut pt,
            );
            LineTo(dis.hdc, box_x + s_dpi(7, st.dpi), box_y + s_dpi(12, st.dpi));
            LineTo(dis.hdc, box_x + s_dpi(13, st.dpi), box_y + s_dpi(4, st.dpi));
            SelectObject(dis.hdc, op);
            DeleteObject(chk_pen as HGDIOBJ);
        }

        let mut buf = [0u16; 96];
        let len = GetWindowTextW(dis.hwnd_item, buf.as_mut_ptr(), buf.len() as i32);
        if len > 0 {
            SetBkMode(dis.hdc, TRANSPARENT as i32);
            SetTextColor(dis.hdc, TEXT_PRIMARY);
            let mut trc = RECT {
                left: box_x + box_sz + s_dpi(8, st.dpi),
                top: dis.rc_item.top,
                right: dis.rc_item.right,
                bottom: dis.rc_item.bottom,
            };
            DrawTextW(
                dis.hdc,
                buf.as_ptr(),
                len,
                &mut trc,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    }
}

fn draw_owner_selector(st: &SettingsState, dis: &DrawItemStruct, id: usize) {
    let is_hovered = unsafe { GetWindowLongPtrW(dis.hwnd_item, GWLP_USERDATA) != 0 };
    let is_focused = (dis.item_state & ODS_FOCUS) != 0;
    let is_open = st.open_selector_id == id;

    let fill = if is_open || is_hovered || is_focused {
        CTRL_HOVER
    } else {
        CTRL_FILL
    };
    let border = if is_open {
        ACCENT_FILL
    } else if is_hovered || is_focused {
        CTRL_BORDER_HI
    } else {
        CTRL_BORDER
    };

    unsafe {
        FillRect(dis.hdc, &dis.rc_item, st.bg_brush);

        let pen = CreatePen(PS_SOLID as i32, 1, border);
        let brush = CreateSolidBrush(fill);
        let old_p = SelectObject(dis.hdc, pen as HGDIOBJ);
        let old_b = SelectObject(dis.hdc, brush as HGDIOBJ);
        let r = s_dpi(7, st.dpi);
        RoundRect(
            dis.hdc,
            dis.rc_item.left,
            dis.rc_item.top,
            dis.rc_item.right,
            dis.rc_item.bottom,
            r,
            r,
        );
        SelectObject(dis.hdc, old_p);
        SelectObject(dis.hdc, old_b);
        DeleteObject(pen as HGDIOBJ);
        DeleteObject(brush as HGDIOBJ);

        // Text
        let mut buf = [0u16; 96];
        let len = GetWindowTextW(dis.hwnd_item, buf.as_mut_ptr(), buf.len() as i32);
        if len > 0 {
            SetBkMode(dis.hdc, TRANSPARENT as i32);
            SetTextColor(dis.hdc, TEXT_PRIMARY);
            let mut trc = RECT {
                left: dis.rc_item.left + s_dpi(11, st.dpi),
                top: dis.rc_item.top,
                right: dis.rc_item.right - s_dpi(26, st.dpi),
                bottom: dis.rc_item.bottom,
            };
            DrawTextW(
                dis.hdc,
                buf.as_ptr(),
                len,
                &mut trc,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        // Crisp chevron down
        let chev_x = dis.rc_item.right - s_dpi(16, st.dpi);
        let chev_y = (dis.rc_item.top + dis.rc_item.bottom) / 2 - s_dpi(2, st.dpi);
        let chev_pen = CreatePen(
            PS_SOLID as i32,
            s_dpi(2, st.dpi).max(1),
            if is_open { ACCENT_BORDER } else { TEXT_MUTED },
        );
        let op = SelectObject(dis.hdc, chev_pen as HGDIOBJ);
        let mut pt = POINT { x: 0, y: 0 };
        MoveToEx(dis.hdc, chev_x - s_dpi(4, st.dpi), chev_y, &mut pt);
        LineTo(dis.hdc, chev_x, chev_y + s_dpi(4, st.dpi));
        LineTo(dis.hdc, chev_x + s_dpi(4, st.dpi), chev_y);
        SelectObject(dis.hdc, op);
        DeleteObject(chev_pen as HGDIOBJ);
    }
}

fn draw_owner_button(st: &SettingsState, dis: &DrawItemStruct) {
    let id = dis.ctl_id as usize;
    if matches!(id, ID_CHK_VISIBLE | ID_CHK_LOCKED | ID_CHK_GRAPHS) {
        let checked = match id {
            ID_CHK_VISIBLE => st.cfg.visible,
            ID_CHK_LOCKED => st.cfg.locked,
            _ => st.cfg.show_graphs,
        };
        draw_owner_checkbox(st, dis, checked);
        return;
    }
    if matches!(
        id,
        ID_SEL_LAYOUT | ID_SEL_FOURTH | ID_SEL_THEME | ID_SEL_RATE | ID_SEL_SCALE | ID_SEL_OPACITY
    ) {
        draw_owner_selector(st, dis, id);
        return;
    }

    let is_pressed = (dis.item_state & ODS_SELECTED) != 0;
    let is_hovered = unsafe { GetWindowLongPtrW(dis.hwnd_item, GWLP_USERDATA) != 0 };
    let is_focused = (dis.item_state & ODS_FOCUS) != 0;

    let is_active_pos = matches!(
        (id, st.cfg.anchor),
        (ID_POS_TL, Anchor::TopLeft)
            | (ID_POS_TC, Anchor::TopCenter)
            | (ID_POS_TR, Anchor::TopRight)
            | (ID_POS_BL, Anchor::BottomLeft)
            | (ID_POS_BC, Anchor::BottomCenter)
            | (ID_POS_BR, Anchor::BottomRight)
    );
    let is_recording = matches!(
        (id, st.recording_slot),
        (ID_HK_VIS, Some(0)) | (ID_HK_LOCK, Some(1)) | (ID_HK_SET, Some(2))
    );

    let (fill_col, border_col, txt_col) = if id == ID_BTN_HIDE {
        // Primary action: FerroMonitor Brand Orange
        (
            if is_pressed || is_hovered {
                ACCENT_HOVER
            } else {
                ACCENT_FILL
            },
            ACCENT_BORDER,
            0x00FF_FFFF,
        )
    } else if id == ID_BTN_QUIT {
        // Muted Crimson quit button
        (
            if is_pressed || is_hovered {
                CRIMSON_HOVER
            } else {
                CRIMSON_FILL
            },
            CRIMSON_BORDER,
            CRIMSON_TEXT,
        )
    } else if is_recording || is_active_pos {
        (
            0x002B_3A4F,
            ACCENT_FILL,
            TEXT_PRIMARY,
        )
    } else if is_pressed || is_hovered || is_focused {
        (CTRL_HOVER, CTRL_BORDER_HI, TEXT_PRIMARY)
    } else {
        (CTRL_FILL, CTRL_BORDER, TEXT_PRIMARY)
    };

    unsafe {
        FillRect(dis.hdc, &dis.rc_item, st.bg_brush);

        let pen: HPEN = CreatePen(PS_SOLID as i32, 1, border_col);
        let brush: HBRUSH = CreateSolidBrush(fill_col);
        let old_pen = SelectObject(dis.hdc, pen as HGDIOBJ);
        let old_brush = SelectObject(dis.hdc, brush as HGDIOBJ);
        let r = s_dpi(7, st.dpi);
        RoundRect(
            dis.hdc,
            dis.rc_item.left,
            dis.rc_item.top,
            dis.rc_item.right,
            dis.rc_item.bottom,
            r,
            r,
        );
        SelectObject(dis.hdc, old_pen);
        SelectObject(dis.hdc, old_brush);
        DeleteObject(pen as HGDIOBJ);
        DeleteObject(brush as HGDIOBJ);

        let mut buf = [0u16; 64];
        let len = GetWindowTextW(dis.hwnd_item, buf.as_mut_ptr(), buf.len() as i32);
        if len > 0 {
            SetBkMode(dis.hdc, TRANSPARENT as i32);
            SetTextColor(dis.hdc, txt_col);
            let mut rc = dis.rc_item;
            DrawTextW(
                dis.hdc,
                buf.as_ptr(),
                len,
                &mut rc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    }
}

unsafe extern "system" fn hover_btn_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => unsafe {
            if GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 0 {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 1);
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
                InvalidateRect(hwnd, null(), 0);
            }
        },
        WM_MOUSELEAVE => unsafe {
            if GetWindowLongPtrW(hwnd, GWLP_USERDATA) != 0 {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                InvalidateRect(hwnd, null(), 0);
            }
        },
        _ => {}
    }

    let orig = ORIG_BTN_PROC.load(Ordering::Relaxed);
    let proc_fn: WNDPROC = unsafe { std::mem::transmute(orig) };
    unsafe { CallWindowProcW(proc_fn, hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState };

    match msg {
        WM_ERASEBKGND => {
            if !ptr.is_null() {
                let st = unsafe { &*ptr };
                let hdc = wparam as HDC;
                let mut rc: RECT = unsafe { std::mem::zeroed() };
                unsafe {
                    GetClientRect(hwnd, &mut rc);
                    FillRect(hdc, &rc, st.bg_brush);
                    let div_b = CreateSolidBrush(DIVIDER_COLOR);
                    let pad = s_dpi(20, st.dpi);
                    for y in st.dividers_y {
                        let drc = RECT {
                            left: pad,
                            top: y,
                            right: rc.right - pad,
                            bottom: y + 1,
                        };
                        FillRect(hdc, &drc, div_b);
                    }
                    DeleteObject(div_b as HGDIOBJ);
                }
                return 1;
            }
        }
        WM_DRAWITEM => {
            if !ptr.is_null() && lparam != 0 {
                let st = unsafe { &*ptr };
                let dis = unsafe { &*(lparam as *const DrawItemStruct) };
                draw_owner_button(st, dis);
                return 1;
            }
        }
        WM_CTLCOLORSTATIC => {
            if !ptr.is_null() {
                let st = unsafe { &*ptr };
                let hdc = wparam as HDC;
                let ctrl = lparam as HWND;
                unsafe {
                    SetBkMode(hdc, TRANSPARENT as i32);
                    SetBkColor(hdc, BG_COLOR);
                    let col = if ctrl == st.lbl_ram_badge {
                        OK_COLOR
                    } else if ctrl == st.lbl_hk_vis {
                        if st.hk_status.vis_ok { OK_COLOR } else { ERR_COLOR }
                    } else if ctrl == st.lbl_hk_lock {
                        if st.hk_status.lock_ok { OK_COLOR } else { ERR_COLOR }
                    } else if ctrl == st.lbl_hk_set {
                        if st.hk_status.settings_ok { OK_COLOR } else { ERR_COLOR }
                    } else if GetDlgCtrlID(ctrl) == ID_SUBTITLE as i32 {
                        TEXT_MUTED
                    } else {
                        TEXT_PRIMARY
                    };
                    SetTextColor(hdc, col);
                    return st.bg_brush as isize;
                }
            }
        }
        WM_POPUP_PICK => {
            if !ptr.is_null() {
                let st = unsafe { &mut *ptr };
                let sel_id = wparam;
                let idx = lparam as usize;
                match sel_id {
                    ID_SEL_LAYOUT => {
                        st.cfg.layout = match idx {
                            1 => LayoutStyle::Minimalist,
                            2 => LayoutStyle::FramelessOsd,
                            3 => LayoutStyle::InlineSparkline,
                            4 => LayoutStyle::TopProcesses,
                            5 => LayoutStyle::Vertical,
                            _ => LayoutStyle::Professional,
                        };
                    }
                    ID_SEL_FOURTH => {
                        st.cfg.fourth_metric = match idx {
                            1 => FourthMetric::IoCombined,
                            2 => FourthMetric::Net,
                            3 => FourthMetric::Disk,
                            _ => FourthMetric::Fps,
                        };
                    }
                    ID_SEL_THEME => {
                        st.cfg.theme = match idx {
                            1 => ThemePreset::Neon,
                            2 => ThemePreset::Afterburner,
                            3 => ThemePreset::Arctic,
                            _ => ThemePreset::Industrial,
                        };
                    }
                    ID_SEL_RATE => {
                        st.cfg.interval_ms = match idx {
                            0 => 250,
                            1 => 500,
                            2 => 1000,
                            _ => 2000,
                        };
                    }
                    ID_SEL_SCALE => {
                        st.cfg.scale_pct = match idx {
                            0 => 85,
                            1 => 100,
                            2 => 115,
                            _ => 130,
                        };
                    }
                    ID_SEL_OPACITY => {
                        st.cfg.bg_alpha = match idx {
                            0 => 178,
                            1 => 204,
                            2 => 230,
                            _ => 244,
                        };
                    }
                    _ => return 0,
                }
                push_config_to_owner(st);
                sync_controls(st);
                return 0;
            }
        }
        WM_COMMAND => {
            if !ptr.is_null() {
                let st = unsafe { &mut *ptr };
                let id = wparam & 0xFFFF;
                let code = ((wparam >> 16) & 0xFFFF) as u32;

                if code == BN_CLICKED {
                    match id {
                        ID_CHK_VISIBLE => {
                            st.cfg.visible = !st.cfg.visible;
                            push_config_to_owner(st);
                            sync_controls(st);
                        }
                        ID_CHK_LOCKED => {
                            st.cfg.locked = !st.cfg.locked;
                            push_config_to_owner(st);
                            sync_controls(st);
                        }
                        ID_CHK_GRAPHS => {
                            st.cfg.show_graphs = !st.cfg.show_graphs;
                            push_config_to_owner(st);
                            sync_controls(st);
                        }
                        ID_SEL_LAYOUT => open_dark_popup(
                            st,
                            ID_SEL_LAYOUT,
                            st.sel_layout,
                            &LAYOUT_ITEMS,
                            layout_idx(&st.cfg),
                        ),
                        ID_SEL_FOURTH => open_dark_popup(
                            st,
                            ID_SEL_FOURTH,
                            st.sel_fourth,
                            &FOURTH_ITEMS,
                            fourth_idx(&st.cfg),
                        ),
                        ID_SEL_THEME => open_dark_popup(
                            st,
                            ID_SEL_THEME,
                            st.sel_theme,
                            &THEME_ITEMS,
                            theme_idx(&st.cfg),
                        ),
                        ID_SEL_RATE => open_dark_popup(
                            st,
                            ID_SEL_RATE,
                            st.sel_rate,
                            &RATE_ITEMS,
                            rate_idx(&st.cfg),
                        ),
                        ID_SEL_SCALE => open_dark_popup(
                            st,
                            ID_SEL_SCALE,
                            st.sel_scale,
                            &SCALE_ITEMS,
                            scale_idx(&st.cfg),
                        ),
                        ID_SEL_OPACITY => open_dark_popup(
                            st,
                            ID_SEL_OPACITY,
                            st.sel_opacity,
                            &OPACITY_ITEMS,
                            opacity_idx(&st.cfg),
                        ),
                        ID_POS_TL => {
                            st.cfg.anchor = Anchor::TopLeft;
                            push_config_to_owner(st);
                        }
                        ID_POS_TC => {
                            st.cfg.anchor = Anchor::TopCenter;
                            push_config_to_owner(st);
                        }
                        ID_POS_TR => {
                            st.cfg.anchor = Anchor::TopRight;
                            push_config_to_owner(st);
                        }
                        ID_POS_BL => {
                            st.cfg.anchor = Anchor::BottomLeft;
                            push_config_to_owner(st);
                        }
                        ID_POS_BC => {
                            st.cfg.anchor = Anchor::BottomCenter;
                            push_config_to_owner(st);
                        }
                        ID_POS_BR => {
                            st.cfg.anchor = Anchor::BottomRight;
                            push_config_to_owner(st);
                        }
                        ID_HK_VIS => {
                            st.recording_slot = Some(0);
                            sync_controls(st);
                        }
                        ID_HK_LOCK => {
                            st.recording_slot = Some(1);
                            sync_controls(st);
                        }
                        ID_HK_SET => {
                            st.recording_slot = Some(2);
                            sync_controls(st);
                        }
                        ID_BTN_RESET => {
                            st.cfg = Config::default();
                            st.recording_slot = None;
                            push_config_to_owner(st);
                        }
                        ID_BTN_HIDE => unsafe {
                            ShowWindow(hwnd, SW_HIDE);
                        },
                        ID_BTN_QUIT => unsafe {
                            SendMessageW(st.owner_hwnd, WM_SETTINGS_QUIT, 0, 0);
                        },
                        _ => {}
                    }
                }
                return 0;
            }
        }
        WM_CLOSE => unsafe {
            if !ptr.is_null() {
                let st = &mut *ptr;
                st.recording_slot = None;
                if !st.popup_hwnd.is_null() {
                    DestroyWindow(st.popup_hwnd);
                }
            }
            ShowWindow(hwnd, SW_HIDE);
            return 0;
        },
        WM_DESTROY => {
            if !ptr.is_null() {
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    drop(Box::from_raw(ptr));
                }
            }
            return 0;
        }
        _ => {}
    }

    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[allow(clippy::too_many_arguments)]
fn make_label(
    parent: HWND,
    hi: HINSTANCE,
    text: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    font: HFONT,
    id: usize,
    align_right: bool,
) -> HWND {
    let cls = wide("STATIC");
    let txt = wide(text);
    let align = if align_right { SS_RIGHT } else { SS_LEFT };
    unsafe {
        let ctrl = CreateWindowExW(
            0,
            cls.as_ptr(),
            txt.as_ptr(),
            WS_CHILD | WS_VISIBLE | SS_NOPREFIX | align,
            x,
            y,
            w,
            h,
            parent,
            id as HMENU,
            hi,
            null(),
        );
        SendMessageW(ctrl, WM_SETFONT, font as usize, 1);
        ctrl
    }
}

#[allow(clippy::too_many_arguments)]
fn make_owner_btn(
    parent: HWND,
    hi: HINSTANCE,
    text: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    id: usize,
    font: HFONT,
) -> HWND {
    let cls = wide("BUTTON");
    let txt = wide(text);
    unsafe {
        let ctrl = CreateWindowExW(
            0,
            cls.as_ptr(),
            txt.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
            x,
            y,
            w,
            h,
            parent,
            id as HMENU,
            hi,
            null(),
        );
        if ORIG_BTN_PROC.load(Ordering::Relaxed) == 0 {
            let orig = GetWindowLongPtrW(ctrl, GWLP_WNDPROC);
            let _ = ORIG_BTN_PROC.compare_exchange(0, orig, Ordering::Relaxed, Ordering::Relaxed);
        }
        SetWindowLongPtrW(ctrl, GWLP_WNDPROC, hover_btn_proc as *const () as isize);
        SendMessageW(ctrl, WM_SETFONT, font as usize, 1);
        ctrl
    }
}
