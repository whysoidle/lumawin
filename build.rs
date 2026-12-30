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

    let build_num = fs::read_to_string("BUILD")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or_else(|| "1".to_string());
    println!("cargo:rustc-env=LUMAWIN_BUILD={build_num}");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    println!("cargo:rerun-if-env-changed=WINDRES");
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=VSCMD_ARG_TGT_ARCH");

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

fn embed_rc_msvc(out_dir: &Path) {
    let Some(rc) = find_windows_sdk_rc() else {
        // When cross-checking on non-Windows hosts (`cargo check --target x86_64-pc-windows-msvc`),
        // rc.exe is not present and link artifacts are not consumed.
        if cfg!(windows) {
            panic!("Windows SDK rc.exe not found; install Windows 10/11 SDK");
        }
        return;
    };
    let res_path = out_dir.join("lumawin.res");
    let status = Command::new(&rc)
        .args(["/nologo", "/c65001", "/I", "assets", "/fo"])
        .arg(&res_path)
        .arg("assets/lumawin.rc")
        .status()
        .unwrap_or_else(|e| panic!("Failed to invoke {}: {e}", rc.display()));
    assert!(
        status.success(),
        "rc.exe failed compiling assets/lumawin.rc"
    );
    println!("cargo:rustc-link-arg={}", res_path.display());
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
    match status {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg={}", res_obj.display()),
        _ if !cfg!(windows) => {}
        Ok(s) => panic!("{windres} failed with status {s}"),
        Err(e) => panic!("Failed to invoke {windres}: {e}"),
    }
}
