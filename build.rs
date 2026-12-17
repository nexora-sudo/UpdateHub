//! Compiles the Windows application icon resource (`assets/app.rc` -> `icon.ico`)
//! so `updatehub.exe` displays the native UpdateHub icon in File Explorer and Taskbar.

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR not set"));
    let res_file = out_dir.join("updatehub_icon.res");

    let rc_candidates = [
        std::env::var("RC").ok(),
        Some("llvm-rc.exe".to_string()),
        Some("rc.exe".to_string()),
    ];

    for candidate in rc_candidates.into_iter().flatten() {
        let mut cmd = std::process::Command::new(&candidate);
        if candidate.to_ascii_lowercase().contains("llvm-rc") {
            cmd.args(["/FO", res_file.to_str().unwrap(), "assets/app.rc"]);
        } else {
            cmd.args(["/fo", res_file.to_str().unwrap(), "assets/app.rc"]);
        }

        if let Ok(status) = cmd.status()
            && status.success()
            && res_file.exists()
        {
            println!("cargo:rustc-link-arg-bins={}", res_file.display());
            return;
        }
    }

    println!(
        "cargo:warning=Windows resource compiler (rc.exe / llvm-rc.exe) not found; exe icon skipped"
    );
}
