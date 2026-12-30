//! Embute `assets/brand/app.ico` nos binários Windows via `rc.exe` (sem dependências extras).

use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(env_rc) = std::env::var("RC") {
        let p = PathBuf::from(env_rc);
        if p.is_file() {
            return Some(p);
        }
    }
    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let entries = std::fs::read_dir(kits_bin).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path().join("x64").join("rc.exe"))
        .filter(|p| p.is_file())
        .collect();
    candidates.sort();
    candidates.pop()
}

fn main() {
    println!("cargo:rerun-if-changed=../../assets/brand/app.rc");
    println!("cargo:rerun-if-changed=../../assets/brand/app.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = match std::env::var("CARGO_MANIFEST_DIR") {
        Ok(v) => PathBuf::from(v),
        Err(_) => return,
    };
    let brand_dir = manifest_dir
        .join("..")
        .join("..")
        .join("assets")
        .join("brand");
    let rc_file = brand_dir.join("app.rc");
    if !rc_file.is_file() {
        println!(
            "cargo:warning=app.rc nao encontrado em {}",
            rc_file.display()
        );
        return;
    }

    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo:warning=rc.exe nao encontrado; icone Windows nao sera embutido.");
        return;
    };

    let out_dir = match std::env::var("OUT_DIR") {
        Ok(v) => PathBuf::from(v),
        Err(_) => return,
    };
    let res_path = out_dir.join("app.res");

    let status = Command::new(&rc_exe)
        .current_dir(&brand_dir)
        .args(["/nologo", "/fo"])
        .arg(&res_path)
        .arg(&rc_file)
        .status();

    match status {
        Ok(s) if s.success() && res_path.is_file() => {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
        Ok(s) => {
            println!("cargo:warning=rc.exe falhou com status {s}");
        }
        Err(e) => {
            println!("cargo:warning=falha ao executar rc.exe: {e}");
        }
    }
}
