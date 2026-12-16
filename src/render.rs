use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER,
    BLENDFUNCTION, CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    DIB_RGB_COLORS, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DeleteDC,
    DeleteObject, DrawTextW, GdiFlush, HBITMAP, HDC, HFONT, HGDIOBJ, OUT_DEFAULT_PRECIS,
    SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};

use crate::config::{Config, FourthMetric, LayoutStyle, ThemePreset};
use crate::metrics::{History, RingSeries, Snapshot};

const DASH_W_GRAPHS: i32 = 696;
const DASH_W_RINGS_ONLY: i32 = 442;
const DASH_H: i32 = 152;
const MINI_W: i32 = 486;
const MINI_H: i32 = 26;
const FRAMELESS_W: i32 = 216;
const FRAMELESS_H: i32 = 122;
const INLINE_W: i32 = 636;
const INLINE_H: i32 = 26;
const TOP_PROCS_W: i32 = 308;
const TOP_PROCS_H: i32 = 116;
const VERT_W: i32 = 266;
const VERT_H: i32 = 192;
const SCRATCH_LOGICAL_H: i32 = 34;

type Rgb = (u8, u8, u8);

#[inline]
const fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    (r, g, b)
}

const TXT_VALUE: Rgb = rgb(230, 237, 243); // #E6EDF3
const TXT_LABEL: Rgb = rgb(139, 148, 158); // #8B949E
const WARN_AMBER: Rgb = rgb(210, 153, 34); // #D29922 (>80%)
const WARN_RED: Rgb = rgb(248, 81, 73); // #F85149 (>=90%)

#[derive(Clone, Copy)]
struct Palette {
    cpu: Rgb,
    gpu: Rgb,
    ram: Rgb,
    fps: Rgb,
    fourth: Rgb,
    disk: Rgb,
    net: Rgb,
    label: Rgb,
    semantic_only: bool,
}

fn palette_for(theme: ThemePreset) -> Palette {
    match theme {
        ThemePreset::Industrial => Palette {
            cpu: rgb(232, 106, 36),   // #E86A24 Rust orange
            gpu: rgb(176, 186, 197),  // muted steel
            ram: rgb(139, 148, 158),  // #8B949E slate
            fps: rgb(232, 106, 36),   // #E86A24 Rust orange
            fourth: rgb(110, 122, 136),
            disk: rgb(139, 148, 158),
            net: rgb(176, 186, 197),
            label: TXT_LABEL,
            semantic_only: true,
        },
        ThemePreset::Neon => Palette {
            cpu: rgb(52, 232, 158),
            gpu: rgb(192, 132, 252),
            ram: rgb(253, 224, 71),
            fps: rgb(220, 231, 247),
            fourth: rgb(220, 231, 247),
            disk: rgb(251, 191, 36),
            net: rgb(220, 231, 247),
            label: rgb(156, 163, 175),
            semantic_only: false,
        },
        ThemePreset::Afterburner => Palette {
            cpu: rgb(56, 189, 248),
            gpu: rgb(251, 146, 60),
            ram: rgb(74, 222, 128),
            fps: rgb(232, 121, 249),
            fourth: rgb(96, 165, 250),
            disk: rgb(251, 191, 36),
            net: rgb(96, 165, 250),
            label: rgb(148, 163, 184),
            semantic_only: false,
        },
        ThemePreset::Arctic => Palette {
            cpu: rgb(45, 212, 191),
            gpu: rgb(125, 211, 252),
            ram: rgb(167, 243, 208),
            fps: rgb(186, 230, 253),
            fourth: rgb(241, 245, 249),
            disk: rgb(148, 163, 184),
            net: rgb(226, 232, 240),
            label: rgb(148, 163, 184),
            semantic_only: false,
        },
    }
}

fn semantic_accent(pct: f32, base: Rgb) -> Rgb {
    if pct >= 90.0 {
        WARN_RED
    } else if pct > 80.0 {
        WARN_AMBER
    } else {
        base
    }
}

fn semantic_value_color(pct: f32) -> Rgb {
    if pct >= 90.0 {
        WARN_RED
    } else if pct > 80.0 {
        WARN_AMBER
    } else {
        TXT_VALUE
    }
}

#[inline]
fn premul(r: u8, g: u8, b: u8, a: u8) -> u32 {
    let a32 = a as u32;
    let pr = (r as u32 * a32 + 127) / 255;
    let pg = (g as u32 * a32 + 127) / 255;
    let pb = (b as u32 * a32 + 127) / 255;
    (a32 << 24) | (pr << 16) | (pg << 8) | pb
}

#[inline]
fn blend_over(dst: u32, src: u32) -> u32 {
    let sa = (src >> 24) & 0xFF;
    if sa == 0 {
        return dst;
    }
    if sa == 255 {
        return src;
    }
    let inv = 255 - sa;
    let da = (dst >> 24) & 0xFF;
    let dr = (dst >> 16) & 0xFF;
    let dg = (dst >> 8) & 0xFF;
    let db = dst & 0xFF;

    let sr = (src >> 16) & 0xFF;
    let sg = (src >> 8) & 0xFF;
    let sb = src & 0xFF;

    let oa = sa + (da * inv + 127) / 255;
    let or = sr + (dr * inv + 127) / 255;
    let og = sg + (dg * inv + 127) / 255;
    let ob = sb + (db * inv + 127) / 255;
    (oa.min(255) << 24) | (or.min(255) << 16) | (og.min(255) << 8) | ob.min(255)
}

struct DibSurface {
    dc: HDC,
    bmp: HBITMAP,
    old_bmp: HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
}

impl DibSurface {
    fn new(w: i32, h: i32) -> Option<Self> {
        let dc = unsafe { CreateCompatibleDC(null_mut()) };
        if dc.is_null() {
            return None;
        }
        let mut bmi: BITMAPINFO = unsafe { std::mem::zeroed() };
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        let mut raw_bits = null_mut();
        let bmp =
            unsafe { CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut raw_bits, null_mut(), 0) };
        if bmp.is_null() || raw_bits.is_null() {
            unsafe { DeleteDC(dc) };
            return None;
        }
        let old_bmp = unsafe { SelectObject(dc, bmp as HGDIOBJ) };
        Some(Self {
            dc,
            bmp,
            old_bmp,
            bits: raw_bits as *mut u32,
            w,
            h,
        })
    }

    fn as_slice_mut(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }
}

impl Drop for DibSurface {
    fn drop(&mut self) {
        unsafe {
            if !self.old_bmp.is_null() {
                SelectObject(self.dc, self.old_bmp);
            }
            if !self.bmp.is_null() {
                DeleteObject(self.bmp as HGDIOBJ);
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
        }
    }
}

pub struct Renderer {
    dpi: u32,
    scale_pct: u16,
    layout: LayoutStyle,
    show_graphs: bool,
    width: i32,
    height: i32,
    main: DibSurface,
    scratch: DibSurface,
    font_big_mono: HFONT,
    font_sub: HFONT,
    font_label: HFONT,
    font_value: HFONT,
    font_header: HFONT,
    font_mini: HFONT,
    utf16_buf: Vec<u16>,
}

impl Renderer {
    pub fn pixel_size(cfg: &Config, dpi: u32) -> (i32, i32) {
        let (lw, lh) = match cfg.layout {
            LayoutStyle::Professional => {
                let w = if cfg.show_graphs {
                    DASH_W_GRAPHS
                } else {
                    DASH_W_RINGS_ONLY
                };
                (w, DASH_H)
            }
            LayoutStyle::Minimalist => (MINI_W, MINI_H),
            LayoutStyle::FramelessOsd => (FRAMELESS_W, FRAMELESS_H),
            LayoutStyle::InlineSparkline => (INLINE_W, INLINE_H),
            LayoutStyle::TopProcesses => (TOP_PROCS_W, TOP_PROCS_H),
            LayoutStyle::Vertical => (VERT_W, VERT_H),
        };
        (
            scale_px(lw, dpi, cfg.scale_pct),
            scale_px(lh, dpi, cfg.scale_pct),
        )
    }

    pub fn new(cfg: &Config, dpi: u32) -> Option<Self> {
        let (width, height) = Self::pixel_size(cfg, dpi);
        let scratch_h = scale_px(SCRATCH_LOGICAL_H, dpi, cfg.scale_pct);
        let main = DibSurface::new(width, height)?;
        let scratch = DibSurface::new(width, scratch_h)?;

        unsafe {
            SetBkMode(scratch.dc, TRANSPARENT as i32);
            SetTextColor(scratch.dc, 0x00FF_FFFF);
        }

        let sc = cfg.scale_pct;
        let font_big_mono = create_font("Consolas", scale_px(19, dpi, sc), 700);
        let font_sub = create_font("Consolas", scale_px(11, dpi, sc), 400);
        let font_label = create_font("Segoe UI", scale_px(11, dpi, sc), 600);
        let font_value = create_font("Consolas", scale_px(12, dpi, sc), 700);
        let font_header = create_font("Segoe UI", scale_px(10, dpi, sc), 700);
        let font_mini = create_font("Consolas", scale_px(11, dpi, sc), 400);

        Some(Self {
            dpi,
            scale_pct: sc,
            layout: cfg.layout,
            show_graphs: cfg.show_graphs,
            width,
            height,
            main,
            scratch,
            font_big_mono,
            font_sub,
            font_label,
            font_value,
            font_header,
            font_mini,
            utf16_buf: Vec::with_capacity(64),
        })
    }

    pub fn ensure_layout(&mut self, cfg: &Config, dpi: u32) {
        if self.dpi == dpi
            && self.scale_pct == cfg.scale_pct
            && self.layout == cfg.layout
            && self.show_graphs == cfg.show_graphs
        {
            return;
        }
        if let Some(new_r) = Self::new(cfg, dpi) {
            *self = new_r;
        }
    }

    pub fn size(&self) -> (i32, i32) {
        (self.width, self.height)
    }

    fn px(&self, logical: i32) -> i32 {
        scale_px(logical, self.dpi, self.scale_pct)
    }

    pub fn draw_and_present(
        &mut self,
        hwnd: HWND,
        cfg: &Config,
        snap: &Snapshot,
        history: &History,
    ) {
        self.main.as_slice_mut().fill(0);
        let pal = palette_for(cfg.theme);

        // Card container (omitted for FramelessOsd unless unlocked for dragging)
        if cfg.layout != LayoutStyle::FramelessOsd {
            let radius = self.px(6) as f32;
            let border_col = if cfg.locked {
                premul(255, 255, 255, 23) // subtle 1px rgba(255,255,255,0.09)
            } else {
                premul(232, 106, 36, 210) // Rust-orange drag outline
            };
            let bg_col = premul(17, 22, 29, cfg.bg_alpha);
            self.fill_rounded_card(radius, bg_col, border_col);
        } else if !cfg.locked {
            let radius = self.px(6) as f32;
            self.fill_rounded_card(radius, premul(17, 22, 29, 95), premul(232, 106, 36, 210));
        }

        match cfg.layout {
            LayoutStyle::Professional => self.draw_dashboard(cfg, snap, history, pal),
            LayoutStyle::Minimalist => self.draw_minimalist(snap, pal),
            LayoutStyle::FramelessOsd => self.draw_frameless_osd(snap, pal),
            LayoutStyle::InlineSparkline => self.draw_inline_sparkline(snap, history, pal),
            LayoutStyle::TopProcesses => self.draw_top_processes(snap, pal),
            LayoutStyle::Vertical => self.draw_vertical(cfg, snap, pal),
        }

        if !cfg.locked
            && !matches!(
                cfg.layout,
                LayoutStyle::Minimalist | LayoutStyle::InlineSparkline
            )
        {
            let badge_w = self.px(88);
            let badge_h = self.px(14);
            self.draw_text(
                self.font_header,
                "DRAG TO MOVE",
                self.width - badge_w - self.px(8),
                self.px(4),
                badge_w,
                badge_h,
                rgb(232, 106, 36),
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        let pt_dst = POINT { x: cfg.x, y: cfg.y };
        let pt_src = POINT { x: 0, y: 0 };
        let sz = SIZE {
            cx: self.width,
            cy: self.height,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                null_mut(),
                &pt_dst,
                &sz,
                self.main.dc,
                &pt_src,
                0,
                &blend,
                ULW_ALPHA,
            );
        }
    }

    fn draw_minimalist(&mut self, snap: &Snapshot, pal: Palette) {
        let fps_val = if snap.fps > 0.0 {
            format!("{:>3.0}", snap.fps)
        } else {
            " --".to_string()
        };
        let segs: [(&str, String, Rgb); 6] = [
            ("CPU", format!("{:>3.0}%", snap.cpu_pct), semantic_value_color(snap.cpu_pct)),
            ("GPU", format!("{:>3.0}%", snap.gpu_pct), semantic_value_color(snap.gpu_pct)),
            ("RAM", format!("{:>4.1}G", snap.ram_used_gb), semantic_value_color(snap.ram_pct)),
            ("FPS", fps_val, TXT_VALUE),
            (
                "DSK",
                format!("{:>5}", format_mbs(snap.disk_read_mbs + snap.disk_write_mbs)),
                TXT_VALUE,
            ),
            (
                "NET",
                format!("{:>5}", format_rate(snap.net_down_kbs + snap.net_up_kbs)),
                TXT_VALUE,
            ),
        ];

        let pad_x = self.px(8);
        let usable_w = self.width - pad_x * 2;
        let seg_w = usable_w / 6;
        let div_h = self.px(12);
        let div_y = (self.height - div_h) / 2;
        let div_col = premul(255, 255, 255, 26);

        for (i, (lbl, val, val_col)) in segs.iter().enumerate() {
            let sx = pad_x + (i as i32) * seg_w;
            if i > 0 {
                self.fill_rect(sx, div_y, 1, div_h, div_col);
            }
            let lbl_w = self.px(28);
            self.draw_text(
                self.font_header,
                lbl,
                sx + self.px(5),
                0,
                lbl_w,
                self.height,
                pal.label,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            self.draw_text(
                self.font_mini,
                val,
                sx + self.px(28),
                0,
                seg_w - self.px(33),
                self.height,
                *val_col,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    }

    fn draw_frameless_osd(&mut self, snap: &Snapshot, pal: Palette) {
        let pad_x = self.px(8);
        let row_h = self.px(18);
        let mut y = self.px(6);
        let label_w = self.px(38);
        let val_w = self.width - pad_x * 2 - label_w;

        let fps_txt = if snap.fps > 0.0 {
            format!("{:>4.0} {:>5.1}ms", snap.fps, snap.frametime_ms)
        } else {
            "  --     --ms".to_string()
        };
        let cpu_ghz = if snap.cpu_ghz > 0.0 {
            format!("{:>5.1}% {:>4.1}G", snap.cpu_pct, snap.cpu_ghz)
        } else {
            format!("{:>5.1}%   {:>2}T", snap.cpu_pct, snap.cpu_threads)
        };
        let gpu_txt = if snap.vram_ded_mb > 0.0 {
            format!("{:>5.1}% {:>5}", snap.gpu_pct, format_mb(snap.vram_ded_mb))
        } else {
            format!("{:>5.1}%", snap.gpu_pct)
        };
        let ram_txt = format!("{:>4.1}G  {:>3.0}%", snap.ram_used_gb, snap.ram_pct);
        let dsk_txt = format!(
            "R{:>5} W{:>5}",
            format_mbs(snap.disk_read_mbs),
            format_mbs(snap.disk_write_mbs)
        );
        let net_txt = format!(
            "D{:>5} U{:>5}",
            format_rate(snap.net_down_kbs),
            format_rate(snap.net_up_kbs)
        );

        let rows: [(&str, String, Rgb, Rgb); 6] = [
            ("FPS", fps_txt, pal.fps, TXT_VALUE),
            ("CPU", cpu_ghz, pal.cpu, semantic_value_color(snap.cpu_pct)),
            ("GPU", gpu_txt, pal.gpu, semantic_value_color(snap.gpu_pct)),
            ("RAM", ram_txt, pal.ram, semantic_value_color(snap.ram_pct)),
            ("DSK", dsk_txt, pal.disk, TXT_VALUE),
            ("NET", net_txt, pal.net, TXT_VALUE),
        ];

        for (lbl, val, lcol, vcol) in rows {
            self.draw_shadow_text(
                self.font_value,
                lbl,
                pad_x,
                y,
                label_w,
                row_h,
                lcol,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            self.draw_shadow_text(
                self.font_value,
                &val,
                pad_x + label_w,
                y,
                val_w,
                row_h,
                vcol,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            y += row_h;
        }
    }

    fn draw_inline_sparkline(&mut self, snap: &Snapshot, history: &History, pal: Palette) {
        let pad_x = self.px(8);
        let usable_w = self.width - pad_x * 2;
        let seg_w = usable_w / 4;
        let div_h = self.px(12);
        let div_y = (self.height - div_h) / 2;
        let div_col = premul(255, 255, 255, 26);

        let fps_txt = if snap.fps > 0.0 {
            format!("{:>4.0}", snap.fps)
        } else {
            "  --".to_string()
        };
        let items: [(&str, String, &RingSeries, Rgb, Rgb); 4] = [
            (
                "CPU",
                format!("{:>3.0}%", snap.cpu_pct),
                &history.cpu,
                semantic_accent(snap.cpu_pct, pal.cpu),
                semantic_value_color(snap.cpu_pct),
            ),
            (
                "RAM",
                format!("{:>4.1}G", snap.ram_used_gb),
                &history.ram,
                semantic_accent(snap.ram_pct, pal.ram),
                semantic_value_color(snap.ram_pct),
            ),
            ("FPS", fps_txt, &history.fps, pal.fps, TXT_VALUE),
            (
                "NET",
                format!("{:>5}", format_rate(snap.net_down_kbs + snap.net_up_kbs)),
                &history.net,
                pal.net,
                TXT_VALUE,
            ),
        ];

        let spark_h = self.px(16);
        let spark_y = (self.height - spark_h) / 2;
        let spark_w = self.px(44);

        for (i, (lbl, val, series, line_col, val_col)) in items.iter().enumerate() {
            let sx = pad_x + (i as i32) * seg_w;
            if i > 0 {
                self.fill_rect(sx, div_y, 1, div_h, div_col);
            }
            let lbl_x = sx + self.px(7);
            let lbl_w = self.px(28);
            self.draw_text(
                self.font_header,
                lbl,
                lbl_x,
                0,
                lbl_w,
                self.height,
                pal.label,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            let val_x = lbl_x + lbl_w;
            let val_w = seg_w - self.px(14) - lbl_w - spark_w - self.px(6);
            self.draw_text(
                self.font_mini,
                val,
                val_x,
                0,
                val_w,
                self.height,
                *val_col,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            let spark_x = sx + seg_w - spark_w - self.px(8);
            self.draw_sparkline(spark_x, spark_y, spark_w, spark_h, series, *line_col, false);
        }
    }

    fn draw_top_processes(&mut self, snap: &Snapshot, pal: Palette) {
        let pad_x = self.px(12);
        let inner_w = self.width - pad_x * 2;
        let mut y = self.px(9);

        // Compact CPU + FPS + RAM summary header
        let hdr_h = self.px(18);
        let cpu_str = format!("CPU {:>3.0}%", snap.cpu_pct);
        let fps_str = if snap.fps > 0.0 {
            format!("FPS {:>3.0}", snap.fps)
        } else {
            "FPS  --".to_string()
        };
        let ram_str = format!(
            "RAM {:>4.1}/{:.0}G {:>2.0}%",
            snap.ram_used_gb, snap.ram_total_gb, snap.ram_pct
        );
        self.draw_text(
            self.font_value,
            &cpu_str,
            pad_x,
            y,
            self.px(72),
            hdr_h,
            semantic_accent(snap.cpu_pct, pal.cpu),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        self.draw_text(
            self.font_value,
            &fps_str,
            pad_x + self.px(74),
            y,
            self.px(68),
            hdr_h,
            pal.fps,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        self.draw_text(
            self.font_value,
            &ram_str,
            pad_x + self.px(142),
            y,
            inner_w - self.px(142),
            hdr_h,
            semantic_value_color(snap.ram_pct),
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        y += hdr_h + self.px(5);
        self.fill_rect(
            pad_x,
            y,
            inner_w,
            self.px(1).max(1),
            premul(255, 255, 255, 22),
        );
        y += self.px(6);

        let sub_h = self.px(14);
        self.draw_text(
            self.font_header,
            "TOP RAM PROCESSES",
            pad_x,
            y,
            inner_w,
            sub_h,
            pal.label,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        y += sub_h + self.px(4);

        let row_h = self.px(18);
        let dot_sz = self.px(4).max(3);
        let mem_w = self.px(74);

        for (i, proc) in snap.top_procs.iter().enumerate() {
            let ry = y + (i as i32) * (row_h + self.px(2));
            let dot_col = if i == 0 {
                premul(pal.cpu.0, pal.cpu.1, pal.cpu.2, 235)
            } else {
                premul(139, 148, 158, 150)
            };
            self.fill_rect(pad_x, ry + (row_h - dot_sz) / 2, dot_sz, dot_sz, dot_col);

            let pname = if proc.len > 0 { proc.as_str() } else { "—" };
            self.draw_text(
                self.font_sub,
                pname,
                pad_x + dot_sz + self.px(7),
                ry,
                inner_w - dot_sz - self.px(7) - mem_w,
                row_h,
                TXT_VALUE,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );

            let mem_txt = if proc.ram_mb >= 1024.0 {
                format!("{:>5.2} GB", proc.ram_mb / 1024.0)
            } else if proc.ram_mb > 0.0 {
                format!("{:>5.0} MB", proc.ram_mb)
            } else {
                "   —".to_string()
            };
            self.draw_text(
                self.font_value,
                &mem_txt,
                pad_x + inner_w - mem_w,
                ry,
                mem_w,
                row_h,
                if i == 0 { pal.cpu } else { TXT_LABEL },
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    }

    fn draw_dashboard(&mut self, cfg: &Config, snap: &Snapshot, history: &History, pal: Palette) {
        let pad_x = self.px(16);
        let slot_w = self.px(96);
        let slot_gap = self.px(8);
        let ring_cy = self.px(56);
        let ring_r = self.px(35) as f32;
        let ring_thick = (self.px(55) as f32) / 10.0;
        let sub_y = self.px(110);
        let sub_h = self.px(22);

        let (fourth_pct, fourth_main, fourth_lbl, fourth_sub, fourth_series, fourth_graph_lbl) =
            match cfg.fourth_metric {
                FourthMetric::Fps => (
                    snap.fps_pct,
                    if snap.fps > 0.0 {
                        format!("{:>3.0}", snap.fps)
                    } else {
                        "--".to_string()
                    },
                    "FPS",
                    if snap.fps > 0.0 {
                        format!("{:.1} ms", snap.frametime_ms)
                    } else {
                        "Idle".to_string()
                    },
                    &history.fps,
                    "FPS",
                ),
                FourthMetric::Net => (
                    snap.net_pct,
                    format_rate(snap.net_down_kbs + snap.net_up_kbs),
                    "NET",
                    format!(
                        "D:{} U:{}",
                        format_rate(snap.net_down_kbs),
                        format_rate(snap.net_up_kbs)
                    ),
                    &history.net,
                    "NET",
                ),
                FourthMetric::Disk => (
                    snap.disk_pct,
                    format!("{:>3.0}%", snap.disk_pct),
                    "DISK",
                    format!(
                        "R:{} W:{}",
                        format_mbs(snap.disk_read_mbs),
                        format_mbs(snap.disk_write_mbs)
                    ),
                    &history.disk,
                    "DISK",
                ),
                FourthMetric::IoCombined => (
                    snap.disk_pct.max(snap.net_pct),
                    format_rate(snap.net_down_kbs + snap.net_up_kbs),
                    "NET/IO",
                    format!(
                        "D:{} R:{}",
                        format_rate(snap.net_down_kbs),
                        format_mbs(snap.disk_read_mbs)
                    ),
                    &history.io_combined,
                    "I/O",
                ),
            };

        let cpu_sub = if snap.cpu_ghz > 0.0 {
            format!("{:.1} GHz", snap.cpu_ghz)
        } else {
            format!("{} Threads", snap.cpu_threads)
        };
        let gpu_sub = if snap.vram_ded_mb > 0.0 {
            format!("VRAM {}", format_mb(snap.vram_ded_mb))
        } else {
            format!("Shared {}", format_mb(snap.vram_shared_mb))
        };
        let ram_sub = format!("{:.1} / {:.0} GB", snap.ram_used_gb, snap.ram_total_gb);

        let cpu_col = semantic_accent(snap.cpu_pct, pal.cpu);
        let gpu_col = semantic_accent(snap.gpu_pct, pal.gpu);
        let ram_col = semantic_accent(snap.ram_pct, pal.ram);
        let fourth_col = if cfg.fourth_metric == FourthMetric::Fps {
            pal.fps
        } else if pal.semantic_only {
            semantic_accent(fourth_pct, pal.fourth)
        } else {
            pal.fourth
        };

        let rings = [
            (
                snap.cpu_pct,
                format!("{:>3.0}%", snap.cpu_pct),
                "CPU",
                cpu_sub,
                cpu_col,
                semantic_value_color(snap.cpu_pct),
            ),
            (
                snap.gpu_pct,
                format!("{:>3.0}%", snap.gpu_pct),
                "GPU",
                gpu_sub,
                gpu_col,
                semantic_value_color(snap.gpu_pct),
            ),
            (
                snap.ram_pct,
                format!("{:>3.0}%", snap.ram_pct),
                "RAM",
                ram_sub,
                ram_col,
                semantic_value_color(snap.ram_pct),
            ),
            (
                fourth_pct,
                fourth_main,
                fourth_lbl,
                fourth_sub,
                fourth_col,
                TXT_VALUE,
            ),
        ];

        for (i, (pct, main_txt, lbl_txt, sub_txt, ring_col, val_col)) in rings.iter().enumerate() {
            let slot_x = pad_x + (i as i32) * (slot_w + slot_gap);
            let cx = (slot_x + slot_w / 2) as f32;
            let cy = ring_cy as f32;
            self.draw_arc_ring(cx, cy, ring_r, ring_thick, *pct, *ring_col);

            let val_h = self.px(26);
            self.draw_text(
                self.font_big_mono,
                main_txt,
                slot_x,
                ring_cy - self.px(17),
                slot_w,
                val_h,
                *val_col,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );

            let lbl_h = self.px(15);
            self.draw_text(
                self.font_header,
                lbl_txt,
                slot_x,
                ring_cy + self.px(6),
                slot_w,
                lbl_h,
                pal.label,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );

            self.draw_text(
                self.font_sub,
                sub_txt,
                slot_x - self.px(4),
                sub_y,
                slot_w + self.px(8),
                sub_h,
                pal.label,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        if !cfg.show_graphs {
            return;
        }

        let div_x = pad_x + 4 * slot_w + 3 * slot_gap + self.px(12);
        self.fill_rect(
            div_x,
            self.px(16),
            self.px(1).max(1),
            self.height - self.px(32),
            premul(255, 255, 255, 22),
        );

        let graph_area_x = div_x + self.px(14);
        let label_w = self.px(36);
        let spark_x = graph_area_x + label_w;
        let spark_w = (self.width - spark_x - self.px(16)).max(self.px(60));
        let row_h = self.px(25);
        let row_gap = self.px(6);
        let start_y = self.px(17);

        let rows: [(&str, &RingSeries, Rgb); 4] = [
            ("CPU", &history.cpu, cpu_col),
            ("GPU", &history.gpu, gpu_col),
            ("RAM", &history.ram, ram_col),
            (fourth_graph_lbl, fourth_series, fourth_col),
        ];

        for (idx, (lbl, series, col)) in rows.iter().enumerate() {
            let ry = start_y + (idx as i32) * (row_h + row_gap);
            self.draw_text(
                self.font_header,
                lbl,
                graph_area_x,
                ry,
                label_w,
                row_h,
                if pal.semantic_only { pal.label } else { *col },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            self.draw_sparkline(spark_x, ry, spark_w, row_h, series, *col, true);
        }
    }

    fn draw_vertical(&mut self, cfg: &Config, snap: &Snapshot, pal: Palette) {
        let pad_x = self.px(12);
        let inner_w = self.width - pad_x * 2;
        let mut cur_y = self.px(9);

        let header_h = self.px(16);
        self.draw_text(
            self.font_header,
            "FERROMONITOR",
            pad_x,
            cur_y,
            inner_w / 2 + self.px(20),
            header_h,
            pal.label,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        if cfg.locked {
            self.draw_text(
                self.font_header,
                "OSD",
                pad_x + inner_w / 2,
                cur_y,
                inner_w / 2,
                header_h,
                rgb(100, 116, 139),
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        cur_y += header_h + self.px(4);
        self.fill_rect(
            pad_x,
            cur_y,
            inner_w,
            self.px(1).max(1),
            premul(255, 255, 255, 22),
        );
        cur_y += self.px(6);

        let row_h = self.px(16);
        let bar_h = self.px(4).max(2);
        let gap = self.px(7);

        let cpu_txt = if snap.cpu_ghz > 0.0 {
            format!("{:>5.1}%  {:.1}G", snap.cpu_pct, snap.cpu_ghz)
        } else {
            format!("{:>5.1}%", snap.cpu_pct)
        };
        self.draw_bar_row(
            "CPU",
            &cpu_txt,
            snap.cpu_pct,
            pad_x,
            cur_y,
            inner_w,
            row_h,
            bar_h,
            if pal.semantic_only { pal.label } else { pal.cpu },
            semantic_accent(snap.cpu_pct, pal.cpu),
            semantic_value_color(snap.cpu_pct),
        );
        cur_y += row_h + bar_h + gap;

        self.draw_bar_row(
            "RAM",
            &format!(
                "{:>4.1}/{:.0}G {:>2.0}%",
                snap.ram_used_gb, snap.ram_total_gb, snap.ram_pct
            ),
            snap.ram_pct,
            pad_x,
            cur_y,
            inner_w,
            row_h,
            bar_h,
            if pal.semantic_only { pal.label } else { pal.ram },
            semantic_accent(snap.ram_pct, pal.ram),
            semantic_value_color(snap.ram_pct),
        );
        cur_y += row_h + bar_h + gap;

        let gpu_txt = if snap.vram_ded_mb > 0.0 {
            format!("{:>5.1}%  {:>4}", snap.gpu_pct, format_mb(snap.vram_ded_mb))
        } else {
            format!("{:>5.1}%", snap.gpu_pct)
        };
        self.draw_bar_row(
            "GPU",
            &gpu_txt,
            snap.gpu_pct,
            pad_x,
            cur_y,
            inner_w,
            row_h,
            bar_h,
            if pal.semantic_only { pal.label } else { pal.gpu },
            semantic_accent(snap.gpu_pct, pal.gpu),
            semantic_value_color(snap.gpu_pct),
        );
        cur_y += row_h + bar_h + self.px(6);

        let fps_str = if snap.fps > 0.0 {
            format!("{:>4.0}  {:>4.1} ms", snap.fps, snap.frametime_ms)
        } else {
            "  --     -- ms".to_string()
        };
        let io_h = self.px(17);
        self.draw_kv_row(
            "FPS",
            &fps_str,
            pad_x,
            cur_y,
            inner_w,
            io_h,
            if pal.semantic_only { pal.label } else { pal.fps },
        );
        cur_y += io_h + self.px(5);

        self.fill_rect(
            pad_x,
            cur_y,
            inner_w,
            self.px(1).max(1),
            premul(255, 255, 255, 18),
        );
        cur_y += self.px(6);

        self.draw_kv_row(
            "DISK",
            &format!(
                "R {:>5}  W {:>5}",
                format_mbs(snap.disk_read_mbs),
                format_mbs(snap.disk_write_mbs)
            ),
            pad_x,
            cur_y,
            inner_w,
            io_h,
            if pal.semantic_only { pal.label } else { pal.disk },
        );
        cur_y += io_h + self.px(2);

        self.draw_kv_row(
            "NET",
            &format!(
                "D {:>5}  U {:>5}",
                format_rate(snap.net_down_kbs),
                format_rate(snap.net_up_kbs)
            ),
            pad_x,
            cur_y,
            inner_w,
            io_h,
            if pal.semantic_only { pal.label } else { pal.net },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_bar_row(
        &mut self,
        label: &str,
        value: &str,
        pct: f32,
        x: i32,
        y: i32,
        w: i32,
        row_h: i32,
        bar_h: i32,
        lbl_col: Rgb,
        bar_col: Rgb,
        val_col: Rgb,
    ) {
        let label_w = self.px(52);
        self.draw_text(
            self.font_label,
            label,
            x,
            y,
            label_w,
            row_h,
            lbl_col,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        self.draw_text(
            self.font_value,
            value,
            x + label_w,
            y,
            w - label_w,
            row_h,
            val_col,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        let bar_y = y + row_h + self.px(2);
        self.fill_rect(x, bar_y, w, bar_h, premul(255, 255, 255, 24));
        let fill_w = ((w as f32) * (pct.clamp(0.0, 100.0) / 100.0)).round() as i32;
        if fill_w > 0 {
            self.fill_rect(
                x,
                bar_y,
                fill_w.min(w),
                bar_h,
                premul(bar_col.0, bar_col.1, bar_col.2, 235),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_kv_row(
        &mut self,
        label: &str,
        value: &str,
        x: i32,
        y: i32,
        w: i32,
        row_h: i32,
        col: Rgb,
    ) {
        let label_w = self.px(44);
        self.draw_text(
            self.font_label,
            label,
            x,
            y,
            label_w,
            row_h,
            col,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        self.draw_text(
            self.font_value,
            value,
            x + label_w,
            y,
            w - label_w,
            row_h,
            TXT_VALUE,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    fn draw_arc_ring(&mut self, cx: f32, cy: f32, radius: f32, thick: f32, pct: f32, col: Rgb) {
        let half_t = thick * 0.5;
        let pad = (radius + half_t + 3.0).ceil() as i32;
        let x0 = ((cx as i32) - pad).max(0);
        let y0 = ((cy as i32) - pad).max(0);
        let x1 = ((cx as i32) + pad + 1).min(self.width);
        let y1 = ((cy as i32) + pad + 1).min(self.height);

        const START_DEG: f32 = 130.0;
        const TOTAL_SWEEP: f32 = 280.0;
        let start_rad = START_DEG.to_radians();
        let track_end_rad = (START_DEG + TOTAL_SWEEP).to_radians();
        let active_sweep = TOTAL_SWEEP * (pct.clamp(0.0, 100.0) / 100.0);
        let active_end_rad = (START_DEG + active_sweep).to_radians();

        let tsx = cx + radius * start_rad.cos();
        let tsy = cy + radius * start_rad.sin();
        let tex = cx + radius * track_end_rad.cos();
        let tey = cy + radius * track_end_rad.sin();
        let aex = cx + radius * active_end_rad.cos();
        let aey = cy + radius * active_end_rad.sin();

        let track_px = premul(72, 82, 99, 120);
        let active_px = premul(col.0, col.1, col.2, 255);

        let w = self.width;
        let bits = self.main.as_slice_mut();

        for py in y0..y1 {
            let fy = py as f32 + 0.5 - cy;
            let row = (py * w) as usize;
            for px in x0..x1 {
                let fx = px as f32 + 0.5 - cx;
                let r = (fx * fx + fy * fy).sqrt();
                let radial_d = (r - radius).abs() - half_t;
                if radial_d > 1.0 {
                    continue;
                }

                let ang_deg = fy.atan2(fx).to_degrees();
                let u = (ang_deg - START_DEG).rem_euclid(360.0);

                let track_d = if u <= TOTAL_SWEEP {
                    radial_d
                } else {
                    let d1 = ((px as f32 + 0.5 - tsx).powi(2) + (py as f32 + 0.5 - tsy).powi(2))
                        .sqrt()
                        - half_t;
                    let d2 = ((px as f32 + 0.5 - tex).powi(2) + (py as f32 + 0.5 - tey).powi(2))
                        .sqrt()
                        - half_t;
                    d1.min(d2)
                };
                let track_cov = (0.5 - track_d).clamp(0.0, 1.0);
                if track_cov > 0.0 {
                    let idx = row + px as usize;
                    bits[idx] = blend_over(bits[idx], scale_premul(track_px, track_cov));
                }

                if active_sweep > 0.5 {
                    let act_d = if u <= active_sweep {
                        radial_d
                    } else {
                        let d1 = ((px as f32 + 0.5 - tsx).powi(2)
                            + (py as f32 + 0.5 - tsy).powi(2))
                        .sqrt()
                            - half_t;
                        let d2 = ((px as f32 + 0.5 - aex).powi(2)
                            + (py as f32 + 0.5 - aey).powi(2))
                        .sqrt()
                            - half_t;
                        d1.min(d2)
                    };
                    let act_cov = (0.5 - act_d).clamp(0.0, 1.0);
                    if act_cov > 0.0 {
                        let idx = row + px as usize;
                        bits[idx] = blend_over(bits[idx], scale_premul(active_px, act_cov));
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_sparkline(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        series: &RingSeries,
        col: Rgb,
        show_grid: bool,
    ) {
        if w <= 4 || h <= 4 {
            return;
        }
        if show_grid {
            let grid_px = premul(255, 255, 255, 16);
            self.fill_rect(x, y + h / 3, w, 1, grid_px);
            self.fill_rect(x, y + (h * 2) / 3, w, 1, grid_px);
            self.fill_rect(x, y + h - 1, w, 1, premul(255, 255, 255, 22));
            for k in 1..=5 {
                let gx = x + (w * k) / 6;
                self.fill_rect(gx, y, 1, h, grid_px);
            }
        } else {
            self.fill_rect(x, y + h - 1, w, 1, premul(255, 255, 255, 18));
        }

        let n = series.len();
        if n < 2 {
            return;
        }

        let max_pts = crate::metrics::HISTORY_CAP.max(2);
        let pad_top = 2.0f32;
        let pad_bot = 2.0f32;
        let usable_h = (h as f32 - pad_top - pad_bot).max(2.0);
        let stroke_r = ((self.px(15) as f32) / 10.0) * 0.5;
        let stride = self.width;
        let bits = self.main.as_slice_mut();

        let dx_step = w as f32 / (max_pts - 1) as f32;
        let offset_idx = max_pts - n;

        for i in 0..n - 1 {
            let v0 = series.get(i).clamp(0.0, 100.0) / 100.0;
            let v1 = series.get(i + 1).clamp(0.0, 100.0) / 100.0;

            let x0 = x as f32 + (offset_idx + i) as f32 * dx_step;
            let x1 = x as f32 + (offset_idx + i + 1) as f32 * dx_step;
            let y0 = y as f32 + pad_top + (1.0 - v0) * usable_h;
            let y1 = y as f32 + pad_top + (1.0 - v1) * usable_h;

            let bx0 = (x0.floor() as i32 - 2).max(x);
            let bx1 = (x1.ceil() as i32 + 2).min(x + w);
            let seg_dx = x1 - x0;
            let seg_dy = y1 - y0;
            let seg_len2 = seg_dx * seg_dx + seg_dy * seg_dy;

            for px in bx0..bx1 {
                let t = if seg_dx.abs() > 0.001 {
                    ((px as f32 + 0.5 - x0) / seg_dx).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let cy_curve = y0 + t * seg_dy;
                let fy_start = (cy_curve.ceil() as i32).max(y);
                let fy_end = y + h - 1;
                for py in fy_start..fy_end {
                    let frac = 1.0 - ((py - fy_start) as f32 / (h as f32)).clamp(0.0, 1.0);
                    let alpha = (frac * 32.0).round() as u8;
                    if alpha > 0 {
                        let idx = (py * stride + px) as usize;
                        bits[idx] = blend_over(bits[idx], premul(col.0, col.1, col.2, alpha));
                    }
                }
            }

            let by0 = (y0.min(y1).floor() as i32 - 2).max(y);
            let by1 = (y0.max(y1).ceil() as i32 + 2).min(y + h);
            let line_px = premul(col.0, col.1, col.2, 245);
            for py in by0..by1 {
                let fy = py as f32 + 0.5;
                let row = (py * stride) as usize;
                for px in bx0..bx1 {
                    let fx = px as f32 + 0.5;
                    let t = if seg_len2 > 0.0001 {
                        (((fx - x0) * seg_dx + (fy - y0) * seg_dy) / seg_len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let proj_x = x0 + t * seg_dx;
                    let proj_y = y0 + t * seg_dy;
                    let d = ((fx - proj_x).powi(2) + (fy - proj_y).powi(2)).sqrt() - stroke_r;
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        let idx = row + px as usize;
                        bits[idx] = blend_over(bits[idx], scale_premul(line_px, cov));
                    }
                }
            }
        }
    }

    fn fill_rounded_card(&mut self, radius: f32, bg: u32, border: u32) {
        let w = self.width;
        let h = self.height;
        let bits = self.main.as_slice_mut();
        let half_w = w as f32 * 0.5;
        let half_h = h as f32 * 0.5;
        let bx = half_w - radius;
        let by = half_h - radius;

        for py in 0..h {
            let dy = ((py as f32 + 0.5) - half_h).abs() - by;
            let row_off = (py * w) as usize;
            for px in 0..w {
                let dx = ((px as f32 + 0.5) - half_w).abs() - bx;
                let dist = if dx <= 0.0 && dy <= 0.0 {
                    dx.max(dy) - radius
                } else {
                    let ox = dx.max(0.0);
                    let oy = dy.max(0.0);
                    (ox * ox + oy * oy).sqrt() - radius
                };

                if dist > 0.5 {
                    continue;
                }
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                let mut pixel = if cov < 1.0 {
                    scale_premul(bg, cov)
                } else {
                    bg
                };
                if dist >= -1.2 {
                    let b_cov = if dist < -0.2 {
                        (dist + 1.2).clamp(0.0, 1.0)
                    } else {
                        cov
                    };
                    pixel = blend_over(pixel, scale_premul(border, b_cov));
                }
                bits[row_off + px as usize] = pixel;
            }
        }
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.width);
        let y1 = (y + h).min(self.height);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let stride = self.width;
        let bits = self.main.as_slice_mut();
        for py in y0..y1 {
            let row = (py * stride) as usize;
            for px in x0..x1 {
                let idx = row + px as usize;
                bits[idx] = blend_over(bits[idx], color);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_shadow_text(
        &mut self,
        font: HFONT,
        text: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        color: Rgb,
        flags: u32,
    ) {
        let off = self.px(1).max(1);
        self.draw_text(font, text, x + off, y + off, w, h, rgb(0, 0, 0), flags);
        self.draw_text(font, text, x, y, w, h, color, flags);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &mut self,
        font: HFONT,
        text: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        color: Rgb,
        flags: u32,
    ) {
        let sx0 = x.max(0);
        let sy0 = y.max(0);
        let draw_w = (x + w - sx0).min(self.scratch.w).min(self.width - sx0);
        let draw_h = (y + h - sy0).min(self.scratch.h).min(self.height - sy0);
        if draw_w <= 0 || draw_h <= 0 {
            return;
        }

        let scratch_stride = self.scratch.w as usize;
        {
            let sbits = self.scratch.as_slice_mut();
            for sy in 0..draw_h as usize {
                let start = sy * scratch_stride;
                sbits[start..start + draw_w as usize].fill(0);
            }
        }

        self.utf16_buf.clear();
        self.utf16_buf.extend(text.encode_utf16());

        let mut rc = RECT {
            left: 0,
            top: 0,
            right: draw_w,
            bottom: draw_h,
        };
        unsafe {
            let old = SelectObject(self.scratch.dc, font as HGDIOBJ);
            DrawTextW(
                self.scratch.dc,
                self.utf16_buf.as_ptr(),
                self.utf16_buf.len() as i32,
                &mut rc,
                flags,
            );
            SelectObject(self.scratch.dc, old);
            GdiFlush();
        }

        let main_stride = self.main.w as usize;
        let (cr, cg, cb) = color;
        unsafe {
            for sy in 0..draw_h as usize {
                let srow = sy * scratch_stride;
                let drow = (sy0 as usize + sy) * main_stride + sx0 as usize;
                for sx in 0..draw_w as usize {
                    let px = *self.scratch.bits.add(srow + sx);
                    if px == 0 {
                        continue;
                    }
                    let r = (px >> 16) & 0xFF;
                    let g = (px >> 8) & 0xFF;
                    let b = px & 0xFF;
                    let cov = r.max(g).max(b) as u8;
                    if cov > 0 {
                        let dst_ptr = self.main.bits.add(drow + sx);
                        *dst_ptr = blend_over(*dst_ptr, premul(cr, cg, cb, cov));
                    }
                }
            }
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            for f in [
                self.font_big_mono,
                self.font_sub,
                self.font_label,
                self.font_value,
                self.font_header,
                self.font_mini,
            ] {
                if !f.is_null() {
                    DeleteObject(f as HGDIOBJ);
                }
            }
        }
    }
}

#[inline]
fn scale_premul(c: u32, factor: f32) -> u32 {
    let f = factor.clamp(0.0, 1.0);
    let a = (((c >> 24) & 0xFF) as f32 * f).round() as u32;
    let r = (((c >> 16) & 0xFF) as f32 * f).round() as u32;
    let g = (((c >> 8) & 0xFF) as f32 * f).round() as u32;
    let b = ((c & 0xFF) as f32 * f).round() as u32;
    (a << 24) | (r << 16) | (g << 8) | b
}

#[inline]
fn scale_px(px: i32, dpi: u32, scale_pct: u16) -> i32 {
    let scaled = (px as i64 * dpi as i64 * scale_pct as i64 + 4800) / 9600;
    (scaled as i32).max(1)
}

fn create_font(face: &str, height: i32, weight: i32) -> HFONT {
    let mut name: Vec<u16> = face.encode_utf16().collect();
    name.push(0);
    unsafe {
        CreateFontW(
            -height,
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

fn format_mb(mb: f32) -> String {
    if mb >= 1024.0 {
        format!("{:.1}G", mb / 1024.0)
    } else {
        format!("{:.0}M", mb)
    }
}

fn format_mbs(mbs: f32) -> String {
    if mbs >= 100.0 {
        format!("{:.0}M", mbs)
    } else {
        format!("{:.1}M", mbs)
    }
}

fn format_rate(kbs: f32) -> String {
    if kbs >= 1024.0 {
        format!("{:.1}M", kbs / 1024.0)
    } else {
        format!("{:.0}K", kbs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::TopProcess;

    #[test]
    fn renders_all_layouts_and_themes_without_panic() {
        let mut cfg = Config::default();
        let mut snap = Snapshot {
            cpu_pct: 42.5,
            cpu_ghz: 3.4,
            cpu_threads: 8,
            ram_pct: 64.0,
            ram_used_gb: 9.8,
            ram_total_gb: 15.4,
            gpu_pct: 85.0,
            vram_ded_mb: 380.0,
            vram_shared_mb: 120.0,
            disk_pct: 18.0,
            disk_read_mbs: 14.2,
            disk_write_mbs: 3.1,
            net_down_kbs: 840.0,
            net_up_kbs: 120.0,
            net_pct: 32.0,
            fps: 144.0,
            frametime_ms: 6.9,
            fps_pct: 90.0,
            self_ram_mb: 6.2,
            top_procs: [TopProcess::default(); 3],
        };
        snap.top_procs[0].name[..6].copy_from_slice(b"msedge");
        snap.top_procs[0].len = 6;
        snap.top_procs[0].ram_mb = 1240.0;

        let mut hist = History::default();
        for _ in 0..10 {
            hist.push_snapshot(&snap);
        }

        let layouts = [
            LayoutStyle::Professional,
            LayoutStyle::Minimalist,
            LayoutStyle::FramelessOsd,
            LayoutStyle::InlineSparkline,
            LayoutStyle::TopProcesses,
            LayoutStyle::Vertical,
        ];
        let themes = [
            ThemePreset::Industrial,
            ThemePreset::Neon,
            ThemePreset::Afterburner,
            ThemePreset::Arctic,
        ];
        let mut r = Renderer::new(&cfg, 96).expect("renderer");
        for theme in themes {
            cfg.theme = theme;
            for layout in layouts {
                cfg.layout = layout;
                r.ensure_layout(&cfg, 96);
                r.draw_and_present(null_mut(), &cfg, &snap, &hist);
                let (w, h) = r.size();
                assert!(w > 0 && h > 0);
            }
        }
    }
}
