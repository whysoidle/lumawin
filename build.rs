use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=BUILD");
    println!("cargo:rerun-if-changed=assets/lumawin.rc");
    println!("cargo:rerun-if-changed=assets/lumawin.manifest");
    println!("cargo:rerun-if-changed=assets/LumaWin.ico");
    println!("cargo:rerun-if-changed=src/win_native.h");
    println!("cargo:rerun-if-changed=src/win_display.cpp");
    println!("cargo:rerun-if-changed=src/win_wallpaper.cpp");
    println!("cargo:rerun-if-changed=src/win_ui.cpp");

    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".to_string());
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

    for var in ["CXX", "AR", "WINDRES", "VSCMD_ARG_TGT_ARCH"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "x86_64".to_string());
    let is_release = env::var("PROFILE").as_deref() == Ok("release");

    let cpp_sources = [
        ("win_display", "src/win_display.cpp"),
        ("win_wallpaper", "src/win_wallpaper.cpp"),
        ("win_ui", "src/win_ui.cpp"),
    ];

    if target_env == "msvc" {
        compile_msvc(
            &out_dir,
            &cpp_sources,
            &version,
            &build_num,
            &target_arch,
            is_release,
        );
    } else {
        compile_gnu(&out_dir, &cpp_sources, &version, &build_num, is_release);
    }

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=lumawin_native");

    if target_env == "gnu" {
        println!("cargo:rustc-link-arg=-static");
        if env::var("CARGO_CFG_TARGET_ABI").as_deref() == Ok("llvm") {
            println!("cargo:rustc-link-arg=-l:libc++.a");
            println!("cargo:rustc-link-arg=-l:libunwind.a");
        } else {
            println!("cargo:rustc-link-arg=-l:libstdc++.a");
        }
    }

    for lib in [
        "user32", "gdi32", "dwmapi", "dxva2", "shell32", "ole32", "uuid", "advapi32", "shcore",
        "d2d1", "dwrite", "mfplat", "mfplay", "mfuuid", "comdlg32", "wtsapi32", "kernel32",
    ] {
        println!("cargo:rustc-link-lib={lib}");
    }
}

fn find_vcvars_bat(target_arch: &str) -> Option<PathBuf> {
    let pf86 = env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into());
    let vswhere = PathBuf::from(pf86)
        .join("Microsoft Visual Studio")
        .join("Installer")
        .join("vswhere.exe");
    let out = Command::new(&vswhere)
        .args([
            "-latest",
            "-utf8",
            "-products",
            "*",
            "-requires",
            "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
        ])
        .args(if target_arch == "aarch64" {
            &["Microsoft.VisualStudio.Component.VC.Tools.ARM64"][..]
        } else {
            &[]
        })
        .args(["-property", "installationPath"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let install_path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if install_path.is_empty() {
        return None;
    }
    let candidate = PathBuf::from(install_path.trim_start_matches('\u{feff}'))
        .join("VC")
        .join("Auxiliary")
        .join("Build")
        .join("vcvarsall.bat");
    candidate.is_file().then_some(candidate)
}

// Run vcvarsall once. Pass paths, macro quotes and non-ASCII arguments directly
// to the tools instead of double-escaping cl/lib/rc command lines through cmd.
fn msvc_env(arch: &str) -> Vec<(String, String)> {
    let (target, arg) = match arch {
        "aarch64" => ("arm64", "amd64_arm64"),
        "x86_64" => ("x64", "amd64"),
        "x86" => ("x86", "amd64_x86"),
        _ => panic!("Unsupported MSVC architecture: {arch}"),
    };
    if env::var("VSCMD_ARG_TGT_ARCH").as_deref() == Ok(target) {
        return Vec::new();
    }
    let Some(bat) = find_vcvars_bat(arch) else {
        assert!(
            env::var_os("VSCMD_ARG_TGT_ARCH").is_none(),
            "Developer shell targets another architecture and vcvarsall is unavailable"
        );
        return Vec::new();
    };
    let mut cmd = Command::new("cmd.exe");
    cmd.env("LUMAWIN_VCVARS", bat).args(["/d", "/u", "/c"]);
    let line = format!(r#"call "%LUMAWIN_VCVARS%" {arg} >nul && set"#);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.raw_arg(line);
    }
    #[cfg(not(windows))]
    cmd.arg(line);
    let output = cmd.output().expect("Cannot run vcvarsall.bat");
    assert!(
        output.status.success(),
        "vcvarsall {arg} failed. Check C++ and Windows SDK components"
    );
    let words: Vec<_> = output
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&words)
        .lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(k, _)| {
            ["PATH", "INCLUDE", "LIB", "LIBPATH"]
                .iter()
                .any(|key| k.eq_ignore_ascii_case(key))
        })
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn run(cmd: &mut Command) {
    let status = cmd
        .status()
        .unwrap_or_else(|e| panic!("Cannot run {cmd:?}: {e}"));
    assert!(status.success(), "Native build failed: {cmd:?}");
}

fn compile_msvc(
    out_dir: &Path,
    sources: &[(&str, &str)],
    version: &str,
    build_num: &str,
    target_arch: &str,
    is_release: bool,
) {
    let vars = msvc_env(target_arch);
    let tool = |name: &str| {
        let path = vars
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("PATH"))
            .and_then(|(_, v)| {
                env::split_paths(v)
                    .map(|p| p.join(name))
                    .find(|p| p.is_file())
            })
            .unwrap_or_else(|| PathBuf::from(name));
        let mut cmd = Command::new(path);
        cmd.envs(vars.iter().map(|(k, v)| (k, v)));
        cmd
    };
    let crt_static = env::var("CARGO_CFG_TARGET_FEATURE")
        .unwrap_or_default()
        .split(',')
        .any(|f| f == "crt-static");
    let mut objs = Vec::new();
    for (name, src) in sources {
        let obj = out_dir.join(format!("{name}.obj"));
        run(tool("cl.exe")
            .args([
                "/nologo",
                "/c",
                "/std:c++17",
                "/EHsc",
                "/W3",
                "/utf-8",
                "/DUNICODE",
                "/D_UNICODE",
                "/D_WIN32_WINNT=0x0A00",
                "/DWINVER=0x0A00",
                "/Isrc",
                if crt_static { "/MT" } else { "/MD" },
                if is_release { "/O1" } else { "/Od" },
            ])
            .arg(format!("/DLUMAWIN_VERSION=\"{version}\""))
            .arg(format!("/DLUMAWIN_BUILD=\"{build_num}\""))
            .arg(format!("/Fo{}", obj.display()))
            .arg(src));
        objs.push(obj);
    }
    let lib_path = out_dir.join("lumawin_native.lib");
    run(tool("lib.exe")
        .arg("/nologo")
        .arg(format!("/OUT:{}", lib_path.display()))
        .args(objs));
    let res_path = out_dir.join("lumawin.res");
    run(tool("rc.exe")
        .args(["/nologo", "/c65001", "/I", "assets", "/fo"])
        .arg(&res_path)
        .arg("assets/lumawin.rc"));
    println!("cargo:rustc-link-arg={}", res_path.display());
}

fn compile_gnu(
    out_dir: &Path,
    sources: &[(&str, &str)],
    version: &str,
    build_num: &str,
    is_release: bool,
) {
    let llvm = env::var("CARGO_CFG_TARGET_ABI").as_deref() == Ok("llvm");
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    let prefix = if !cfg!(windows) || llvm || arch != env::consts::ARCH {
        format!("{arch}-w64-mingw32-")
    } else {
        String::new()
    };
    let cxx = env::var("CXX").unwrap_or_else(|_| format!("{prefix}g++"));
    let opt = if is_release { "-Os" } else { "-O0" };
    let def_ver = format!("-DLUMAWIN_VERSION=\"{version}\"");
    let def_build = format!("-DLUMAWIN_BUILD=\"{build_num}\"");

    let mut objs = Vec::new();
    for (name, src) in sources {
        let obj = out_dir.join(format!("{name}.o"));
        let status = Command::new(&cxx)
            .args([
                "-std=c++17",
                opt,
                "-Wall",
                "-Wextra",
                "-Wno-unused-parameter",
                "-D_WIN32_WINNT=0x0A00",
                "-DWINVER=0x0A00",
                "-DUNICODE",
                "-D_UNICODE",
                &def_ver,
                &def_build,
                "-Isrc",
                "-c",
                src,
                "-o",
            ])
            .arg(&obj)
            .status()
            .expect("Failed to invoke g++ for Windows native bridge");
        assert!(status.success(), "g++ failed compiling {src}");
        objs.push(obj);
    }

    let lib_path = out_dir.join("liblumawin_native.a");
    let mut ar = Command::new(env::var("AR").unwrap_or_else(|_| format!("{prefix}ar")));
    ar.arg("rcs").arg(&lib_path);
    for o in &objs {
        ar.arg(o);
    }
    assert!(ar.status().expect("Failed to invoke ar").success());

    let res_obj = out_dir.join("lumawin_res.o");
    let windres = env::var("WINDRES").unwrap_or_else(|_| format!("{prefix}windres"));
    run(Command::new(windres)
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
        .arg(&res_obj));
    println!("cargo:rustc-link-arg={}", res_obj.display());
}
