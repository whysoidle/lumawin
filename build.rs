//! Pure-Rust build script: exports `LUMAWIN_BUILD` and embeds Windows `.ico` + `PerMonitorV2`
//! manifest + `VERSIONINFO` resources (zero C/C++ compilation).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=BUILD");
    println!("cargo:rerun-if-changed=assets/lumawin.rc");
    println!("cargo:rerun-if-changed=assets/lumawin.manifest");
    println!("cargo:rerun-if-changed=assets/LumaWin.ico");

    println!("cargo:rerun-if-changed=Cargo.toml");
    let build_num = fs::read_to_string("BUILD")
        .expect("read BUILD")
        .trim()
        .parse::<u16>()
        .expect("BUILD must be a Windows version component");
    let version = env!("CARGO_PKG_VERSION");
    let full = format!("{version}.{build_num}");
    let numeric = full.replace('.', ",");
    let rc = fs::read_to_string("assets/lumawin.rc").expect("read version resource");
    for field in [
        format!("FILEVERSION {numeric}"),
        format!("PRODUCTVERSION {numeric}"),
        format!(r#"VALUE "FileVersion", "{full}""#),
        format!(r#"VALUE "ProductVersion", "{version}""#),
    ] {
        assert!(
            rc.lines().any(|line| line.trim() == field),
            "assets/lumawin.rc must contain {field}"
        );
    }
    let manifest = fs::read_to_string("assets/lumawin.manifest").expect("read manifest");
    assert!(
        manifest
            .lines()
            .any(|line| line.trim() == format!(r#"version="{full}""#)),
        "manifest version must be {full}"
    );
    println!("cargo:rustc-env=LUMAWIN_BUILD={build_num}");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    println!("cargo:rerun-if-env-changed=WINDRES");
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=PATH");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "msvc" {
        embed_rc_msvc(&out_dir);
    } else {
        embed_rc_gnu(&out_dir);
    }
}

fn find_windows_sdk_rc() -> Option<PathBuf> {
    if let Ok(explicit) = env::var("RC")
        && !explicit.is_empty()
    {
        return Some(PathBuf::from(explicit));
    }
    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let cand = dir.join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let pf86 = env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into());
    let kits_bin = PathBuf::from(pf86)
        .join("Windows Kits")
        .join("10")
        .join("bin");
    let mut versions: Vec<PathBuf> = fs::read_dir(&kits_bin)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    versions.reverse();
    for ver in versions {
        for host in ["x64", "arm64", "x86"] {
            let cand = ver.join(host).join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

// Allow check/clippy without a cross SDK, but never silently link an EXE
// without its DPI manifest. Use a distinct path so stale objects cannot pass.
fn resource_status(
    status: std::io::Result<std::process::ExitStatus>,
    tool: &Path,
    explicit: bool,
    output: &Path,
) {
    match status {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg={}", output.display()),
        Err(e) if !cfg!(windows) && !explicit && e.kind() == std::io::ErrorKind::NotFound => {
            println!(
                "cargo:warning={} missing, only check/clippy supported",
                tool.display()
            );
            println!("cargo:rustc-link-arg={}.missing", output.display());
        }
        Ok(s) => panic!("{} failed with status {s}", tool.display()),
        Err(e) => panic!("Failed to invoke {}: {e}", tool.display()),
    }
}

fn embed_rc_msvc(out_dir: &Path) {
    let rc = find_windows_sdk_rc().unwrap_or_else(|| {
        if cfg!(windows) {
            panic!("Windows SDK rc.exe not found; install Windows 10/11 SDK");
        }
        PathBuf::from("llvm-rc")
    });
    let res_path = out_dir.join("lumawin.res");
    let status = Command::new(&rc)
        .args(["/nologo", "/c65001", "/I", "assets", "/fo"])
        .arg(&res_path)
        .arg("assets/lumawin.rc")
        .status();
    resource_status(status, &rc, env::var_os("RC").is_some(), &res_path);
}

fn embed_rc_gnu(out_dir: &Path) {
    let llvm = env::var("CARGO_CFG_TARGET_ABI").as_deref() == Ok("llvm");
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "x86_64".to_string());
    let prefix = if !cfg!(windows) || llvm || arch != env::consts::ARCH {
        format!("{arch}-w64-mingw32-")
    } else {
        String::new()
    };
    let windres = env::var("WINDRES").unwrap_or_else(|_| format!("{prefix}windres"));
    let res_obj = out_dir.join("lumawin_res.o");
    let status = Command::new(&windres)
        .args([
            "-I",
            "assets",
            "-c",
            "65001",
            "assets/lumawin.rc",
            "-O",
            "coff",
            "-o",
        ])
        .arg(&res_obj)
        .status();
    resource_status(
        status,
        Path::new(&windres),
        env::var_os("WINDRES").is_some(),
        &res_obj,
    );
}
