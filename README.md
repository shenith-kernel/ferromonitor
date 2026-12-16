# FerroMonitor

![FerroMonitor Icon](assets/ferromonitor.png)

**FerroMonitor** is an ultra-lightweight native Windows hardware telemetry overlay written in Rust. Built directly on Win32 layered GDI windows (`windows-sys`), Windows Performance Data Helper (PDH), real-time ETW (`Microsoft-Windows-DXGI` & `Microsoft-Windows-D3D9` for FPS/frametime), IP Helper (`GetIfTable2`), and ToolHelp32—with no WebView, Electron, or heavy GPU UI framework—it runs with a **~6–7 MB private memory footprint**, compiles to a **~485 KB standalone executable**, and requires **zero external runtime dependencies**.

## Key Features

- **Real-Time FPS & Frametime (`ms`)**: Zero-injection ETW frame present tracking across DX10/11/12, D3D9, and borderless games/apps (gracefully shows `--` when idle).
- **6 Overlay Layouts**
  - **Professional (Rings + Graphs)**: Circular arc gauges (`CPU`, `GPU`, `RAM`, and configurable 4th metric: `FPS`, `Net + Disk I/O`, `Net`, or `Disk`) with live CPU clock (`GHz`), GPU VRAM, frametime (`ms`), and 60-sample gridded sparkline history.
  - **Minimalist (Divided Strip)**: Single-line compact strip with subtle `1px` dividers (`CPU | GPU | RAM | FPS | DSK | NET`) and strict tabular monospace alignment.
  - **Frameless Gaming OSD**: Transparent background with drop-shadowed monospace text (RivaTuner-style) for zero screen obstruction.
  - **Inline Sparkline Strip**: Ultra-slim `26px` horizontal bar combining numeric values with tiny inline history sparklines for `CPU`, `RAM`, `FPS`, and `NET`.
  - **Top Processes (RAM Focus)**: Compact `CPU` / `RAM` header paired with the live top 3 processes sorted by memory consumption.
  - **Vertical OSD (Compact)**: Vertical Afterburner-style telemetry card with load bars, FPS/frametime, and Disk/Network I/O readouts.
- **4 Color Themes**
  - **Industrial Slate & Rust** *(default)*: Crisp `#E6EDF3` values, `#8B949E` labels, `#E86A24` Rust-orange accents, and semantic warning colors (`#D29922` amber `>80%`, `#F85149` red `>=90%`).
  - **Neon**, **Afterburner**, and **Arctic** secondary presets.
- **Native Dark-Mode Customize Window & System Tray**
  - Live `App RAM` readout, owner-drawn dark controls (`#11161D` / `#1E2631`), per-monitor DPI awareness (`PerMonitorV2`), and configuration persisted to `%APPDATA%\FerroMonitor\config.ini`.
  - Click-through lock mode (`WS_EX_TRANSPARENT`), free drag positioning when unlocked, 6 snap anchors, configurable refresh rates (`250 ms`, `500 ms`, `1000 ms`, `2000 ms`), overlay scale (`85%`–`130%`), and opacity.
- **Customizable Global Hotkeys** *(with live conflict detection)*
  - `Ctrl + Alt + O` — Toggle overlay visibility
  - `Ctrl + Alt + L` — Toggle click-through lock / drag mode
  - `Ctrl + Alt + S` — Open Customize window

## Screenshots

### Customize Panel
![Customize UI](assets/costomize.png.png)

### Overlay Modes
![Inline Sparkline Strip](assets/overlay-sparkline.png.png)
![Frameless Gaming OSD](assets/overlay-gaming.png.png)
![Ring & Sparkline Dashboard](assets/overlay-dashboard.png.png)

## Installation

### Download Prebuilt Binary
1. Download `FerroMonitor.exe` (or `ferromonitor.exe`) from the [GitHub Releases](https://github.com/shenith-kernel/ferromonitor/releases) page.
2. Place it in a dedicated folder (for example `%LocalAppData%\Programs\FerroMonitor\`) and run it directly—no installer or runtime packages required.

### Build from Source (Windows)

Requirements: [Rust toolchain](https://rustup.rs/) (`x86_64-pc-windows-gnu` or `x86_64-pc-windows-msvc`).

```powershell
git clone https://github.com/shenith-kernel/ferromonitor.git
cd ferromonitor
cargo build --release
```

The standalone GUI executable will be generated at:
```text
target\release\ferromonitor.exe
```

Run unit tests:
```powershell
cargo test
```

> **Note on Fullscreen Games:** FerroMonitor uses a standard Win32 topmost layered window (`WS_EX_TOPMOST | WS_EX_LAYERED`) without DLL injection, so it overlays desktop apps and **Borderless Windowed / Windowed Fullscreen** games cleanly without triggering anti-cheat. Games running in legacy **Exclusive Fullscreen** mode may draw over it.

## License

Licensed under the [MIT License](LICENSE). Copyright (c) 2026 shenith-kernel
