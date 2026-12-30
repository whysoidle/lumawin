# LumaWin

Лёгкая нативная утилита для **Windows 11 System Tray** на **100% чистом Rust** (официальный крейт Microsoft `windows`: Win32 / DWM / Direct2D / DirectWrite / DXVA2 / Media Foundation), объединяющая аппаратные живые обои и полноценное управление мониторами (родной брат **LumaBar** и ультралёгкая замена Twinkle Tray + Wallpaper Engine + Monitorian).

- **Стек:** **100% Rust (`edition = 2024`, 0 строк C/C++)** — один портативный `LumaWin.exe` без Electron, WebView2 и сторонних рантаймов
- **Дизайн:** **Windows 11 Fluent 2 & Airy Glass** — настоящий DWM `Acrylic`, воздушные полупрозрачные карточки с тонкой `1 px` световой кромкой, авто-адаптация иконки в трее к `SystemUsesLightTheme`, поддержка `Light / Dark / System`, `Per-Monitor DPI v2`, `EnableTransparency = 0` и `High Contrast`
- **Язык интерфейса:** автоматическое переключение **Русский / English** по языку Windows

## Возможности

### 1. Вкладка `Дисплей` / `Display`
- **Яркость от `-50%` до `100%`**: `0..100%` — аппаратная яркость (внешние мониторы через **DDC/CI `VCP 0x10`**, встроенные матрицы ноутбуков через `IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS`), ниже `0%` — ночное затемнение ниже аппаратного минимума через 16-битный Gamma LUT.
- **Синхронизация яркости (`Sync all displays`)**: одновременное управление всеми мониторами.
- **Быстрые пресеты**: `☀ День`, `☾ Вечер` (35% + мягкая теплота), `⚡ Игры` (100% + автопереключение на максимальную герцовку).
- **Windows HDR**: включение/выключение HDR для каждого монитора через официальный Win32 CCD API (включая раздельный HDR/WCG на Windows 11 24H2+).
- **Частота обновления и ориентация**: до 12 доступных герцовок (`60 / 120 / 144 / 165 / 240 Hz`), поворот (`0° / 90° / 180° / 270°`), назначение основного монитора (`Make Main`) с откатом при ошибке, затемнение при блокировке (`Dim on Lock`).
- **DDC/CI (внешние мониторы)**: аппаратный контраст (`0x12`), громкость динамиков монитора (`0x62`), переключение видеовходов (`DP1 / DP2 / HDMI1 / HDMI2 / USB-C` — `0x60`), перевод в `Standby` (`0xD6`).

### 2. Вкладка `Цвет и LUT` / `Color & LUT`
- **16-битный Color LUT (`SetDeviceGammaRamp`)**: `Contrast`, `Gain`, `Gamma` и `Warmth` (плавный ночной свет 6500K → 2700K) + сброс в один клик (автоматически пропускается при активном HDR).
- **Аппаратный RGB Gain (DDC/CI `0x16/0x18/0x1A`)**: точная настройка каналов Red / Green / Blue на матрице внешнего монитора.

### 3. Вкладка `Живые обои` / `Wallpapers`
- Аппаратное зацикливание видео (`.mp4`, `.mov`, `.m4v`, `.wmv`, `.mkv`) на слое `WorkerW` / `Progman` (включая Windows 11 24H2+ raised desktop) за иконками рабочего стола через **Media Foundation MFPlay**.
- Индивидуальные обои для каждого монитора, режимы `Fill` (с обрезкой под пропорции монитора) / `Fit`, скорость (`0.5×–1.5×`), звук/Mute.
- **Умная автопауза**: при полноэкранных играх/приложениях (`D3D` и borderless fullscreen), при работе от батареи и при блокировке экрана (`WTSRegisterSessionNotification`).

### Глобальные горячие клавиши и OSD
- `Ctrl+Alt+↑` / `Ctrl+Alt+↓` — яркость `±5%` на мониторе под курсором (или на всех при включённой синхронизации) с воздушным **Acrylic OSD HUD**.
- `Ctrl+Alt+1` / `2` / `3` — пресеты `День` / `Вечер` / `Игры`.
- `Ctrl+Alt+L` — открыть/скрыть панель LumaWin.

## Сборка на Windows 10/11

Для MSVC установите Rust stable с нужной целью, Visual Studio Build Tools с линкером и Windows 10/11 SDK с `rc.exe`. Для MinGW нужны линкер и `windres` соответствующей архитектуры. Код приложения целиком на Rust. Пути к компиляторам ресурсов можно задать переменными `RC` и `WINDRES`.

```powershell
.\scripts\build.ps1
# Результат: dist\LumaWin.exe и dist\LumaWin-0.2.0-windows-x64.zip
```

Или напрямую через Cargo:

```powershell
cargo build --release
```

### CLI

```powershell
LumaWin --status
LumaWin --preset evening
LumaWin --brightness 70
LumaWin --wallpaper C:\Videos\loop.mp4
LumaWin --version
```

Конфигурация сохраняется в `%APPDATA%\LumaWin\config.json`.
