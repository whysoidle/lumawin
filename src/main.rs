#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

#[cfg(any(windows, test))]
mod anim;
mod config;
mod engine;
mod i18n;
#[cfg(any(windows, test))]
mod layout;
mod lut;
#[cfg(any(windows, test))]
mod theme;
#[cfg(any(windows, test))]
mod ui_state;

#[cfg(target_os = "windows")]
mod win_display;
#[cfg(target_os = "windows")]
mod win_surface;
#[cfg(target_os = "windows")]
mod win_ui;
#[cfg(target_os = "windows")]
mod win_uia;
#[cfg(target_os = "windows")]
mod win_wallpaper;

use std::env;
use std::path::Path;

use config::PresetKind;
use engine::{DisplayBackend, LumaEngine};
use i18n::{is_russian, tr};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const BUILD: &str = env!("LUMAWIN_BUILD");

#[cfg(target_os = "windows")]
fn attach_parent_console_if_cli() {
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(target_os = "windows"))]
fn attach_parent_console_if_cli() {}

#[cfg(target_os = "windows")]
fn new_engine_for_cli() -> LumaEngine<win_display::WinDisplayBackend> {
    LumaEngine::new(win_display::WinDisplayBackend::default())
}

#[cfg(not(target_os = "windows"))]
fn new_engine_for_cli() -> LumaEngine<engine::MockBackend> {
    LumaEngine::new(engine::MockBackend::default())
}

#[cfg(target_os = "windows")]
fn run_native_app() -> i32 {
    win_ui::run_native_app()
}

#[cfg(not(target_os = "windows"))]
fn run_native_app() -> i32 {
    eprintln!(
        "LumaWin native UI requires Windows 10/11. Use `--status`, `--version`, or build on Windows."
    );
    1
}

fn print_help() {
    if is_russian() {
        println!(
            "LumaWin v{VERSION} (build {BUILD}) — лёгкая служба живых обоев и управления дисплеями для Windows 11\n\
             \n\
             Использование:\n\
               LumaWin                       Запустить иконку в Windows System Tray (по умолчанию)\n\
               LumaWin --status              Показать подключённые дисплеи, DDC/CI, HDR, LUT и обои\n\
               LumaWin --preset <NAME>       Применить пресет: day | evening | gaming\n\
               LumaWin --brightness <-50..100> Установить яркость на всех экранах\n\
               LumaWin --wallpaper <PATH>    Назначить видеофайл живых обоев на все экраны\n\
               LumaWin --version             Показать версию\n\
               LumaWin --help                Показать эту справку"
        );
    } else {
        println!(
            "LumaWin v{VERSION} (build {BUILD}) — lightweight Windows 11 System Tray live wallpaper & display service\n\
             \n\
             Usage:\n\
               LumaWin                       Launch Windows System Tray icon (default)\n\
               LumaWin --status              Print connected displays, DDC/CI, HDR, LUT, and wallpapers\n\
               LumaWin --preset <NAME>       Apply preset: day | evening | gaming\n\
               LumaWin --brightness <-50..100> Set brightness on all connected displays\n\
               LumaWin --wallpaper <PATH>    Set live wallpaper video on all active displays\n\
               LumaWin --version             Show version\n\
               LumaWin --help                Show this help"
        );
    }
}

fn print_status<B: DisplayBackend>(eng: &mut LumaEngine<B>) {
    let snap = eng.snapshot();
    println!(
        "LumaWin v{VERSION} (build {BUILD})  |  {}: {}  |  {}: {}  |  {}: {}",
        tr("Питание", "Power"),
        if snap.is_on_battery {
            tr("Батарея", "Battery")
        } else {
            tr("Сеть (AC)", "AC Power")
        },
        tr("Тема", "Theme"),
        snap.theme.as_str(),
        tr("Конфиг", "Config"),
        config::AppConfig::config_path().display()
    );
    println!(
        "{}: fullscreen={}  {}={}  {}={}  |  OSD={}  {}={}",
        tr("Автопауза обоев", "Wallpaper auto-pause"),
        snap.pause_on_fullscreen,
        tr("батарея", "battery"),
        snap.pause_on_battery,
        tr("блокировка", "lock"),
        snap.pause_on_lock,
        snap.show_osd,
        tr("автозапуск", "autostart"),
        snap.launch_at_login
    );
    println!();

    for d in &snap.displays {
        let phys = &d.physical;
        let prof = &d.profile;
        let kind = if phys.is_builtin {
            tr("Встроенный", "Built-in")
        } else {
            tr("Внешний", "External")
        };
        let ddc = if phys.is_builtin && phys.hardware_brightness.is_some() {
            "LCD Backlight"
        } else if phys.ddc_available && prof.ddc_enabled {
            "DDC/CI OK"
        } else if phys.hdr_enabled {
            tr("LUT отключена в HDR", "LUT disabled in HDR")
        } else {
            "Software LUT"
        };
        let hdr = if phys.hdr_enabled {
            "HDR ON"
        } else if !phys.hdr_supported {
            "SDR"
        } else {
            "HDR ready"
        };
        println!(
            "• {} [{}{}] ({})",
            phys.friendly_name,
            kind,
            if phys.is_primary { ", Main" } else { "" },
            phys.id
        );
        println!(
            "    {}: {}  |  {}: {}  |  {}  |  {}: {}%",
            tr("Режим", "Mode"),
            phys.current_mode.label(),
            tr("Управление", "Control"),
            ddc,
            hdr,
            tr("Яркость", "Brightness"),
            (prof.brightness * 100.0).round() as i32
        );
        if !phys.hdr_enabled && prof.has_lut_adjustments() {
            println!(
                "    Color LUT: contrast={:+.0}%, gain={:+.0}%, gamma={:+.0}%, warmth={:.0}%",
                prof.lut_contrast * 100.0,
                prof.lut_gain * 100.0,
                prof.lut_gamma * 100.0,
                prof.lut_warmth * 100.0
            );
        }
        println!(
            "    {}: {}  |  {}: {}",
            tr("Затемнение при блокировке", "Dim on lock"),
            prof.dim_on_lock,
            tr("Живые обои", "Live wallpaper"),
            prof.wallpaper_path
                .as_deref()
                .unwrap_or(tr("не выбраны", "none"))
        );
    }
    if let Some(err) = eng.last_error.take() {
        eprintln!("Warning: {err}");
    }
}

fn check_cli_error<B: DisplayBackend>(eng: &mut LumaEngine<B>) {
    if let Some(err) = eng.last_error.take() {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}

fn check_cli_targets<B: DisplayBackend>(eng: &mut LumaEngine<B>) {
    check_cli_error(eng);
    if eng.displays.is_empty() {
        eprintln!("{}", tr("Нет активных экранов", "No active displays"));
        std::process::exit(1);
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if !args.is_empty() {
        attach_parent_console_if_cli();
    }

    match args.first().map(String::as_str) {
        None => {}
        Some("--help" | "-h") if args.len() == 1 => {
            print_help();
            return;
        }
        Some("--version" | "-V") if args.len() == 1 => {
            println!("lumawin {VERSION} (build {BUILD})");
            return;
        }
        Some("--status") if args.len() == 1 => {
            let mut eng = new_engine_for_cli();
            print_status(&mut eng);
            return;
        }
        Some("--preset") if args.len() == 2 => {
            let Some(preset) = PresetKind::from_str(&args[1]) else {
                eprintln!("Usage: LumaWin --preset day|evening|gaming");
                std::process::exit(1);
            };
            let mut eng = new_engine_for_cli();
            check_cli_targets(&mut eng);
            eng.apply_preset(preset);
            check_cli_error(&mut eng);
            println!("Preset applied: {}", preset.as_str());
            return;
        }
        Some("--brightness") if args.len() == 2 => {
            let Ok(pct) = args[1].parse::<f32>() else {
                eprintln!("Usage: LumaWin --brightness <-50..100>");
                std::process::exit(1);
            };
            if !pct.is_finite() || !(-50.0..=100.0).contains(&pct) {
                eprintln!("Brightness must be between -50 and 100");
                std::process::exit(1);
            }
            let mut eng = new_engine_for_cli();
            check_cli_targets(&mut eng);
            let ids: Vec<String> = eng.displays.iter().map(|d| d.id.clone()).collect();
            let v = pct / 100.0;
            for id in ids {
                eng.set_brightness(&id, v, false);
                if eng.config.sync_brightness {
                    break;
                }
            }
            check_cli_error(&mut eng);
            println!("Brightness set to {:.0}%", v * 100.0);
            return;
        }
        Some("--wallpaper") if args.len() == 2 => {
            let path = Path::new(&args[1]);
            if !path.is_file() {
                eprintln!("Wallpaper file not found: {}", path.display());
                std::process::exit(1);
            }
            let Ok(abs) = std::path::absolute(path) else {
                eprintln!("Cannot resolve {}", path.display());
                std::process::exit(1);
            };
            let saved = abs.to_string_lossy().into_owned();
            let mut eng = new_engine_for_cli();
            check_cli_targets(&mut eng);
            // The one-shot CLI owns neither an STA nor a playback message loop.
            for display in &eng.displays {
                if let Some(profile) = eng.config.displays.get_mut(&display.id) {
                    profile.wallpaper_path = Some(saved.clone());
                }
            }
            eng.persist();
            check_cli_error(&mut eng);
            println!(
                "{} {saved}",
                tr(
                    "Обои сохранены для следующего запуска из трея:",
                    "Wallpaper saved for next tray startup:"
                )
            );
            return;
        }
        _ => {
            eprintln!("Unknown or malformed arguments. Run `LumaWin --help`.");
            std::process::exit(1);
        }
    }

    let code = run_native_app();
    if code != 0 {
        std::process::exit(code);
    }
}
