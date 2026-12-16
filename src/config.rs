use std::env;
use std::fs;
use std::path::PathBuf;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_SHIFT};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
    Custom,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LayoutStyle {
    Professional,
    Minimalist,
    FramelessOsd,
    InlineSparkline,
    TopProcesses,
    Vertical,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FourthMetric {
    Fps,
    IoCombined,
    Net,
    Disk,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ThemePreset {
    Industrial,
    Neon,
    Afterburner,
    Arctic,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HotkeyBind {
    pub mods: u32, // bitmask of MOD_CONTROL | MOD_ALT | MOD_SHIFT
    pub vk: u32,   // Win32 virtual-key code (0 = disabled)
}

impl HotkeyBind {
    pub const fn new(mods: u32, vk: u32) -> Self {
        Self { mods, vk }
    }

    pub fn format(self) -> String {
        if self.vk == 0 {
            return "None".to_string();
        }
        let mut parts: Vec<&str> = Vec::with_capacity(4);
        if (self.mods & MOD_CONTROL) != 0 {
            parts.push("Ctrl");
        }
        if (self.mods & MOD_ALT) != 0 {
            parts.push("Alt");
        }
        if (self.mods & MOD_SHIFT) != 0 {
            parts.push("Shift");
        }
        let key_name = vk_name(self.vk);
        if parts.is_empty() {
            key_name
        } else {
            format!("{} + {}", parts.join(" + "), key_name)
        }
    }

    fn encode(self) -> String {
        format!("{}:{}", self.mods, self.vk)
    }

    fn decode(s: &str) -> Option<Self> {
        let (m, v) = s.split_once(':')?;
        let mods = m.trim().parse::<u32>().ok()?;
        let vk = v.trim().parse::<u32>().ok()?;
        Some(Self {
            mods: mods & (MOD_CONTROL | MOD_ALT | MOD_SHIFT),
            vk,
        })
    }
}

pub fn vk_name(vk: u32) -> String {
    match vk {
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x70..=0x7B => format!("F{}", vk - 0x70 + 1),
        0x20 => "Space".to_string(),
        0x09 => "Tab".to_string(),
        0x0D => "Enter".to_string(),
        0x2D => "Insert".to_string(),
        0x2E => "Delete".to_string(),
        0x24 => "Home".to_string(),
        0x23 => "End".to_string(),
        0x21 => "PgUp".to_string(),
        0x22 => "PgDn".to_string(),
        0xC0 => "`".to_string(),
        0xBD => "-".to_string(),
        0xBB => "=".to_string(),
        0xDB => "[".to_string(),
        0xDD => "]".to_string(),
        _ => format!("VK_{vk:02X}"),
    }
}

#[derive(Clone, Copy)]
pub struct Config {
    pub layout: LayoutStyle,
    pub show_graphs: bool,
    pub fourth_metric: FourthMetric,
    pub theme: ThemePreset,
    pub anchor: Anchor,
    pub x: i32,
    pub y: i32,
    pub locked: bool,
    pub visible: bool,
    pub interval_ms: u32,
    pub bg_alpha: u8,
    pub scale_pct: u16,
    pub hk_toggle_vis: HotkeyBind,
    pub hk_toggle_lock: HotkeyBind,
    pub hk_open_settings: HotkeyBind,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            layout: LayoutStyle::Professional,
            show_graphs: true,
            fourth_metric: FourthMetric::Fps,
            theme: ThemePreset::Industrial,
            anchor: Anchor::TopCenter,
            x: 20,
            y: 16,
            locked: true,
            visible: true,
            interval_ms: 500,
            bg_alpha: 230,
            scale_pct: 100,
            hk_toggle_vis: HotkeyBind::new(MOD_CONTROL | MOD_ALT, b'O' as u32),
            hk_toggle_lock: HotkeyBind::new(MOD_CONTROL | MOD_ALT, b'L' as u32),
            hk_open_settings: HotkeyBind::new(MOD_CONTROL | MOD_ALT, b'S' as u32),
        }
    }
}

fn config_path() -> Option<PathBuf> {
    let appdata = env::var_os("APPDATA")?;
    Some(PathBuf::from(appdata).join("FerroMonitor").join("config.ini"))
}

fn legacy_config_path() -> Option<PathBuf> {
    let appdata = env::var_os("APPDATA")?;
    Some(PathBuf::from(appdata).join("pc-monitor").join("config.ini"))
}

impl Config {
    pub fn load() -> Self {
        let mut cfg = Self::default();
        let Some(path) = config_path() else {
            return cfg;
        };
        let contents = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(_) => {
                let Some(legacy) = legacy_config_path() else {
                    return cfg;
                };
                let Ok(s) = fs::read_to_string(legacy) else {
                    return cfg;
                };
                s
            }
        };

        for line in contents.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim();
            match key {
                "layout" => {
                    cfg.layout = match val {
                        "minimalist" => LayoutStyle::Minimalist,
                        "frameless_osd" => LayoutStyle::FramelessOsd,
                        "inline_sparkline" => LayoutStyle::InlineSparkline,
                        "top_processes" => LayoutStyle::TopProcesses,
                        "vertical" => LayoutStyle::Vertical,
                        _ => LayoutStyle::Professional,
                    };
                }
                "show_graphs" => cfg.show_graphs = val != "false" && val != "0",
                "fourth_metric" => {
                    cfg.fourth_metric = match val {
                        "net" => FourthMetric::Net,
                        "disk" => FourthMetric::Disk,
                        "io_combined" => FourthMetric::IoCombined,
                        _ => FourthMetric::Fps,
                    };
                }
                "theme" => {
                    cfg.theme = match val {
                        "neon" => ThemePreset::Neon,
                        "afterburner" => ThemePreset::Afterburner,
                        "arctic" => ThemePreset::Arctic,
                        _ => ThemePreset::Industrial,
                    };
                }
                "anchor" => {
                    cfg.anchor = match val {
                        "top_left" => Anchor::TopLeft,
                        "top_center" => Anchor::TopCenter,
                        "top_right" => Anchor::TopRight,
                        "bottom_left" => Anchor::BottomLeft,
                        "bottom_center" => Anchor::BottomCenter,
                        "bottom_right" => Anchor::BottomRight,
                        "custom" => Anchor::Custom,
                        _ => Anchor::TopCenter,
                    };
                }
                "x" => {
                    if let Ok(n) = val.parse::<i32>() {
                        cfg.x = n;
                    }
                }
                "y" => {
                    if let Ok(n) = val.parse::<i32>() {
                        cfg.y = n;
                    }
                }
                "locked" => cfg.locked = val != "false" && val != "0",
                "visible" => cfg.visible = val != "false" && val != "0",
                "interval_ms" => {
                    if let Ok(n) = val.parse::<u32>() {
                        cfg.interval_ms = n.clamp(250, 5000);
                    }
                }
                "bg_alpha" => {
                    if let Ok(n) = val.parse::<u8>() {
                        cfg.bg_alpha = n.clamp(120, 250);
                    }
                }
                "scale_pct" => {
                    if let Ok(n) = val.parse::<u16>() {
                        cfg.scale_pct = n.clamp(75, 150);
                    }
                }
                "hk_toggle_vis" => {
                    if let Some(hk) = HotkeyBind::decode(val) {
                        cfg.hk_toggle_vis = hk;
                    }
                }
                "hk_toggle_lock" => {
                    if let Some(hk) = HotkeyBind::decode(val) {
                        cfg.hk_toggle_lock = hk;
                    }
                }
                "hk_open_settings" => {
                    if let Some(hk) = HotkeyBind::decode(val) {
                        cfg.hk_open_settings = hk;
                    }
                }
                _ => {}
            }
        }
        cfg
    }

    pub fn save(&self) {
        let Some(path) = config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let layout_str = match self.layout {
            LayoutStyle::Professional => "professional",
            LayoutStyle::Minimalist => "minimalist",
            LayoutStyle::FramelessOsd => "frameless_osd",
            LayoutStyle::InlineSparkline => "inline_sparkline",
            LayoutStyle::TopProcesses => "top_processes",
            LayoutStyle::Vertical => "vertical",
        };
        let fourth_str = match self.fourth_metric {
            FourthMetric::Fps => "fps",
            FourthMetric::Net => "net",
            FourthMetric::Disk => "disk",
            FourthMetric::IoCombined => "io_combined",
        };
        let theme_str = match self.theme {
            ThemePreset::Industrial => "industrial",
            ThemePreset::Neon => "neon",
            ThemePreset::Afterburner => "afterburner",
            ThemePreset::Arctic => "arctic",
        };
        let anchor_str = match self.anchor {
            Anchor::TopLeft => "top_left",
            Anchor::TopCenter => "top_center",
            Anchor::TopRight => "top_right",
            Anchor::BottomLeft => "bottom_left",
            Anchor::BottomCenter => "bottom_center",
            Anchor::BottomRight => "bottom_right",
            Anchor::Custom => "custom",
        };
        let body = format!(
            "layout={layout_str}\nshow_graphs={}\nfourth_metric={fourth_str}\ntheme={theme_str}\nanchor={anchor_str}\nx={}\ny={}\nlocked={}\nvisible={}\ninterval_ms={}\nbg_alpha={}\nscale_pct={}\nhk_toggle_vis={}\nhk_toggle_lock={}\nhk_open_settings={}\n",
            self.show_graphs,
            self.x,
            self.y,
            self.locked,
            self.visible,
            self.interval_ms,
            self.bg_alpha,
            self.scale_pct,
            self.hk_toggle_vis.encode(),
            self.hk_toggle_lock.encode(),
            self.hk_open_settings.encode(),
        );
        let _ = fs::write(path, body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_roundtrip_and_format() {
        let hk = HotkeyBind::new(MOD_CONTROL | MOD_ALT, b'O' as u32);
        assert_eq!(hk.format(), "Ctrl + Alt + O");
        let encoded = hk.encode();
        assert_eq!(HotkeyBind::decode(&encoded), Some(hk));
    }
}
