# LumaWin

Лёгкая нативная утилита для **Windows 11 System Tray** на **Rust (0 внешних крейтов) + Win32 / DWM / Direct2D / DirectWrite / DXVA2 / Media Foundation**, объединяющая аппаратные живые обои и полноценное управление мониторами (родной брат **LumaBar** и ультралёгкая замена Twinkle Tray + Wallpaper Engine + Monitorian).

- **Стек:** Rust (`edition = 2024`, 0 крейтов) + тонкий нативный Win32/Direct2D/MFPlay мост — один портативный `LumaWin.exe` без Electron, WebView2 и сторонних рантаймов
- **Дизайн:** **Windows 11 Fluent 2 & Airy Glass** — настоящий DWM `Acrylic`, воздушные полупрозрачные карточки с тонкой `1 px` световой кромкой, авто-адаптация иконки в трее к `SystemUsesLightTheme`, поддержка `Light / Dark / System`, `Per-Monitor DPI v2`, `EnableTransparency = 0` и `High Contrast`
- **Язык интерфейса:** автоматическое переключение **Русский / English** по языку Windows

## Возможности

### 1. Вкладка `Дисплей` / `Display`
- **Яркость от `-50%` до `100%`**: `0..100%` — аппаратная яркость (внешние мониторы через **DDC/CI `VCP 0x10`**, встроенные матрицы ноутбуков через `IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS`), ниже `0%` — ночное затемнение ниже аппаратного минимума через 16-битный Gamma LUT.
- **Синхронизация яркости (`Sync all displays`)**: одновременное управление всеми мониторами.
- **Быстрые пресеты**: `☀ День`, `☾ Вечер` (35% + мягкая теплота), `⚡ Игры` (100% + автопереключение на максимальную герцовку).
- **Windows HDR**: включение/выключение HDR для каждого монитора через официальный Win32 CCD API (`DisplayConfigSetDeviceInfo`).
- **Частота обновления и ориентация**: кнопки до 12 частот для текущего разрешения (`60 / 120 / 144 / 165 / 240 Hz`), поворот (`0° / 90° / 180° / 270°`), назначение основного монитора (`Make Main`), затемнение при блокировке (`Dim on Lock`).
- **DDC/CI (внешние мониторы)**: аппаратный контраст (`0x12`), громкость динамиков монитора (`0x62`), переключение видеовходов (`DP1 / DP2 / HDMI1 / HDMI2 / USB-C` — `0x60`), перевод в `Standby` (`0xD6`).

### 2. Вкладка `Цвет и LUT` / `Color & LUT`
- **16-битный Color LUT (`SetDeviceGammaRamp`)**: `Contrast`, `Gain`, `Gamma` и `Warmth` (плавный ночной свет 6500K → 2700K) + сброс в один клик.
- **Аппаратный RGB Gain (DDC/CI `0x16/0x18/0x1A`)**: точная настройка каналов Red / Green / Blue на матрице внешнего монитора.

### 3. Вкладка `Живые обои` / `Wallpapers`
- Аппаратное зацикливание видео (`.mp4`, `.mov`, `.m4v`, `.wmv`, `.mkv`) на слое `WorkerW` за иконками рабочего стола через **Media Foundation MFPlay** (DXVA2/D3D11 декодирование, нагрузка зависит от кодека и GPU).
- Индивидуальные обои для каждого монитора, режимы `Fill` / `Fit`, скорость (`0.5×–1.5×`), звук/Mute.
- **Умная автопауза**: при полноэкранных играх/приложениях (`D3D` и borderless fullscreen), при работе от батареи и при блокировке экрана (`WTSRegisterSessionNotification`).

### Глобальные горячие клавиши и OSD
- `Ctrl+Alt+↑` / `Ctrl+Alt+↓` — яркость `±5%` на мониторе под курсором (или на всех при включённой синхронизации) с воздушным **Acrylic OSD HUD**.
- `Ctrl+Alt+1` / `2` / `3` — пресеты `День` / `Вечер` / `Игры`.
- `Ctrl+Alt+L` — открыть/скрыть панель LumaWin.

## Сборка на Windows 10/11

Требуется Rust (`stable-x86_64-pc-windows-msvc` или `aarch64-pc-windows-msvc`) и Visual Studio Build Tools (C++ workload + Windows 11 SDK). Для ARM64 нужны компонент C++ ARM64 и цель Rust `aarch64-pc-windows-msvc`. Скрипт проверяет проект через Clippy (`rustup component add clippy`).

```powershell
.\scripts\build.ps1
# Результат: dist\LumaWin.exe и dist\LumaWin-0.1.0-windows-x64.zip
```

Или через обычный Cargo (MSVC автоматически находится через `vswhere.exe`):

```powershell
cargo build --release
```

Для MinGW-w64 с GCC используйте цель `x86_64-pc-windows-gnu`. Для LLVM-MinGW с Clang доступны цели `x86_64-pc-windows-gnullvm` и `aarch64-pc-windows-gnullvm`. Установите нужную цель через `rustup target add`, добавьте `bin` соответствующего компилятора в `PATH` и выполните `cargo build --locked --release --target <цель>`. При необходимости задайте `CXX`, `AR` и `WINDRES` для целевой архитектуры.

### CLI

```powershell
LumaWin --status
LumaWin --preset evening
LumaWin --brightness 70
LumaWin --wallpaper C:\Videos\loop.mp4
LumaWin --version
```

Конфигурация сохраняется в `%APPDATA%\LumaWin\config.json`.

Команда `--wallpaper` сохраняет путь к существующему файлу для следующего запуска. Закройте приложение в трее перед изменением настроек через CLI, чтобы работающий экземпляр не перезаписал их.

### Ограничения Windows

- В режиме HDR приложение пропускает GDI Gamma LUT. В SDR драйвер может отклонить нестандартную кривую даже при успешном ответе API.
- Аппаратная регулировка зависит от поддержки DDC/CI монитором. Устаревший интерфейс LCD IOCTL доступен только на части ноутбуков. При отказе используется программное затемнение в SDR.
- Для видео требуется Media Foundation и установленный декодер. Размещение за значками зависит от внутреннего устройства Explorer. При неизвестной структуре рабочего стола приложение оставляет системный фон.
