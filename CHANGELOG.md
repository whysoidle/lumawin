# Changelog

## [0.2.0] - 2026-12-30 (build 2)
### Changed
- **100% Pure Rust Rewrite:** Replaced all C++ native modules (`win_display.cpp`, `win_wallpaper.cpp`, `win_ui.cpp`, `win_native.h`) and the C FFI bridge (`bridge.rs`) with pure Rust implementations (`src/win_display.rs`, `src/win_wallpaper.rs`, `src/win_ui.rs`) using Microsoft's official `windows` crate (`0.61`).
- **Zero C++ build toolchain required:** Simplified `build.rs` to resource embedding only (`LumaWin.ico`, `PerMonitorV2` manifest, `VERSIONINFO`) — no `cl.exe`, `g++`, `lib.exe`, or `libstdc++` linking needed.
- Preserved full feature parity and every Windows 11 hardening fix from the v0.1.0 audit (Win11 24H2 HDR v2/WCG separation, VCP `max_v` range scaling, LCD nearest brightness step, `CDS_TEST` + primary layout rollback, Win11 24H2 raised desktop `WorkerW` + `MFPlay` STA COM callback, `TaskbarCreated` recovery, full keyboard navigation, `EnableTransparency=0` & `High Contrast` fallbacks, and all 17 unit tests).

## [0.1.0] - 2026-12-30 (build 1)
### Added
- Initial native Windows 11 release of **LumaWin** (Rust + Win32/DWM/Direct2D/DirectWrite/DXVA2/Media Foundation).
- **Windows 11 Fluent 2 & Airy Glass UI**: DWM Acrylic System Tray Flyout & Floating OSD HUD, luminous translucent cards with 1px top specular highlight, `SystemUsesLightTheme`-aware monochrome tray icon, `System / Light / Dark` theme switcher, `EnableTransparency` & `High Contrast` fallbacks, `Per-Monitor DPI v2`, and automatic RU/EN localization.
- **Display Control**: `-50%..100%` brightness (DDC/CI + laptop LCD backlight + sub-zero 16-bit Gamma LUT dimming), Sync All Displays, Windows HDR per-display toggle, quick refresh rate chips, orientation (`0°/90°/180°/270°`), Make Main display, Dim on Lock, Day/Evening/Gaming presets.
- **DDC/CI Hardware Controls**: Contrast (`0x12`), Volume (`0x62`), Input Source (`DP1/DP2/HDMI1/HDMI2/USB-C`), Hardware RGB Gain (`0x16/0x18/0x1A`), and Standby (`0xD6`).
- **Color LUT**: 16-bit Gamma Ramp adjustments for Contrast, Gain, Gamma, and Warmth (Night Light).
- **Hardware Live Wallpapers**: Per-monitor `WorkerW` + Media Foundation `MFPlay` seamless video loops (`.mp4/.mov/.m4v/.wmv/.mkv`) with Fill/Fit, `0.5x..1.5x` speed, audio mute/volume, and smart auto-pause (fullscreen apps/games, battery, session lock).
- **Global Hotkeys, Autostart & CLI**: `Ctrl+Alt+Up/Down`, `Ctrl+Alt+1/2/3`, `Ctrl+Alt+L`, Windows Registry `Run` autostart, and CLI flags (`--status`, `--preset`, `--brightness`, `--wallpaper`, `--version`).
- Multi-size Airy Translucent Fluent Glass `LumaWin.ico` (`16..256 px`), `PerMonitorV2` manifest, `scripts/build.ps1`, and GitHub Actions Windows x64/arm64 release workflow.
