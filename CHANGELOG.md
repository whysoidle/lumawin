# Changelog

## [0.3.1] - 2026-12-31 (build 4)
### Fixed & Improved
- **Clean Flyout & OSD Collapse Animation:** Stopped fading DirectComposition foreground opacity separately from the DWM Desktop Acrylic backdrop (which previously made text vanish while the empty Acrylic pane lingered) and replaced the long ~700 ms spring tail on close with a crisp `110 ms` Fluent 2 slide-down exit (`150 ms` layered alpha exit for OSD) with the outer glass rim locked flush to DWM window bounds.
- **Native Windows 11 System Colors (`UISettings` + `ColorPrevalence`):** Switched accent and theme palette generation to Microsoft's official WinRT `Windows::UI::ViewManagement::UISettings` (`Accent`, `AccentLight1/2/3`, `AccentDark1/2`), removed the hardcoded blue atmospheric wash in favor of authentic neutral Windows 11 Fluent 2 surfaces (`#202020` / `#F3F3F3`), added support for Windows 11 `Personalize\ColorPrevalence` (optional Start/Taskbar accent glass tint) and `DWM\ColorPrevalence` (`DWMWA_BORDER_COLOR` + accented window rim), and subscribed to `WM_DWMCOLORIZATIONCOLORCHANGED` for instant live color updates.

## [0.3.0] - 2026-12-30 (build 3)
### Added & Changed
- **Windows 11 Airy Glass Islands & True Desktop Acrylic:** Cleared Direct2D backdrop to pure alpha `0.0` over `DWMSBT_TRANSIENTWINDOW` with a feather-light vertical atmospheric wash and crystalline `1 px` outer rim, letting real Windows 11 Desktop Acrylic shine through cleanly. Upgraded all section cards to floating Airy Glass Islands with vertical glass gradients, soft ambient shadows, `1 px` top specular highlights (`ControlElevationBorder`), `Rise to Meet Pointer` hover lift, and clipped pointer-following radial glass sheen.
- **Fluid 60/120+ Hz Motion Engine (`src/anim.rs`):** Added interruptible springs and smoothing, compositor pacing via `DwmFlush` and blocking `GetMessageW` when the UI settles.
- **Signature Windows 11 + Smooth Micro-Animations:**
  - Interruptible slide and scale with DirectComposition opacity on the Acrylic flyout. The click-through OSD uses `WS_EX_LAYERED` with an opaque base and window-level alpha.
  - Point-of-Contact radial glass glow expanding from exact click coordinates inside buttons and rows, tactile press compression + spring release, and `360°` spin on Refresh + subtle header orb hop.
  - Flowing segmented 3-Tab bar with velocity-stretched `3 px` Windows 11 accent pill, directional horizontal tab slide + fade, and sliding Monitor Selector glass pill.
  - Physical Windows 11 `ToggleSwitch` (spring thumb glide + pointer-down horizontal stretch + track color crossfade) and concentric `Slider` thumb (expanding hover dot, contracting drag dot + accent halo).
  - Smooth inertial scrolling, top/bottom `14 px` scroll edge-fades, and auto-hiding thin-to-capsule Windows 11 overlay scrollbar.
  - Smooth `Inline InfoBar` toast reveal with calm `Ambient Attention Pulse` halo on warnings, smooth OSD progress bar interpolation, and smooth `Light ↔ Dark` palette crossfading.
- **Motion Profiles & Accessibility:** Added configurable `MotionStyle` (`Fluid` / `Calm` / `Off`) in header pill, tray context menu, and `config.json`, automatically honoring Windows `SPI_GETCLIENTAREAANIMATION` ("Animation Effects"), `EnableTransparency = 0`, and `High Contrast`.
- Added regression tests for motion profiles, high-refresh convergence, interrupted transitions, idle wakeups, coordinate mapping and nested Direct2D layers.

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
