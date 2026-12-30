#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod bridge;
mod config;
mod engine;
mod i18n;
mod lut;

use std::env;

use config::PresetKind;
use engine::{DisplayBackend, LumaEngine};
use i18n::{is_russian, tr};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const BUILD: &str = env!("LUMAWIN_BUILD");

#[cfg(target_os = "windows")]
fn attach_parent_console_if_cli() {
    unsafe extern "system" {
        fn AttachConsole(dw_process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(target_os = "windows"))]
fn attach_parent_console_if_cli() {}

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
            "No brightness control (HDR)"
        } else {
            "Software LUT"
        };
        let hdr = if !phys.hdr_supported {
            "SDR"
        } else if phys.hdr_enabled {
            "HDR ON"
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
        if prof.has_lut_adjustments() {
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
}

fn check_cli<B: DisplayBackend>(eng: &LumaEngine<B>) {
    if let Some(err) = &eng.last_error {
        eprintln!("{err}");
        std::process::exit(1);
    }
    if eng.displays.is_empty() {
        eprintln!("No displays found");
        std::process::exit(1);
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if !args.is_empty() {
        attach_parent_console_if_cli();
    }

    if let Some(command) = args.first() {
        match command.as_str() {
            "--help" | "-h" => {
                print_help();
                return;
            }
            "--version" | "-V" => {
                println!("lumawin {VERSION} (build {BUILD})");
                return;
            }
            "--status" => {
                let mut eng = bridge::new_engine_for_cli();
                if let Some(err) = &eng.last_error {
                    eprintln!("{err}");
                    std::process::exit(1);
                }
                print_status(&mut eng);
                return;
            }
            "--preset" => {
                if let Some(name) = args.get(1)
                    && let Some(preset) = PresetKind::from_str(name)
                {
                    let mut eng = bridge::new_engine_for_cli();
                    check_cli(&eng);
                    eng.apply_preset(preset);
                    check_cli(&eng);
                    println!("Preset applied: {}", preset.as_str());
                    return;
                } else {
                    eprintln!("Usage: LumaWin --preset day|evening|gaming");
                    std::process::exit(1);
                }
            }
            "--brightness" => {
                if let Some(raw) = args.get(1)
                    && let Ok(pct) = raw.parse::<f32>()
                    && (-50.0..=100.0).contains(&pct)
                {
                    let mut eng = bridge::new_engine_for_cli();
                    check_cli(&eng);
                    let ids: Vec<String> = eng.displays.iter().map(|d| d.id.clone()).collect();
                    let v = (pct / 100.0).clamp(-0.5, 1.0);
                    for id in ids {
                        eng.set_brightness(&id, v, false);
                        if eng.config.sync_brightness {
                            break;
                        }
                    }
                    check_cli(&eng);
                    println!("Brightness set to {:.0}%", v * 100.0);
                    return;
                } else {
                    eprintln!("Usage: LumaWin --brightness <-50..100>");
                    std::process::exit(1);
                }
            }
            "--wallpaper" => {
                if let Some(path) = args.get(1) {
                    let Ok(file) = std::path::absolute(path) else {
                        std::process::exit(1)
                    };
                    if !file.is_file() {
                        eprintln!("Video file not found: {path}");
                        std::process::exit(1);
                    }
                    let mut eng = bridge::new_engine_for_cli();
                    check_cli(&eng);
                    // The short-lived CLI has no COM apartment or message loop.
                    for display in &eng.displays {
                        if let Some(profile) = eng.config.displays.get_mut(&display.id) {
                            profile.wallpaper_path = Some(file.to_string_lossy().into_owned());
                        }
                    }
                    eng.persist();
                    check_cli(&eng);
                    println!("Wallpaper saved for next tray startup: {}", file.display());
                    return;
                } else {
                    eprintln!("Usage: LumaWin --wallpaper C:\\path\\to\\video.mp4");
                    std::process::exit(1);
                }
            }
            _ => {
                eprintln!("Unknown option: {command}");
                std::process::exit(1);
            }
        }
    }

    let code = bridge::run_native_app();
    if code != 0 {
        std::process::exit(code);
    }
}
