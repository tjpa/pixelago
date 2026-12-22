//! Puts the icon in the Windows program, as the resource Explorer and the taskbar show. MinGW's `windres` makes it;
//! `WINDRES` names another. Other targets need nothing here.

use std::path::Path;
use std::process::Command;

const ICON: &str = "assets/icons/pixelago.ico";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-env-changed=WINDRES");
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "windows" || var("CARGO_CFG_TARGET_ENV") != "gnu" {
        return;
    }
    let windres = match var("WINDRES") {
        w if !w.is_empty() => w,
        _ if cfg!(windows) => "windres".into(),
        _ => format!("{}-w64-mingw32-windres", var("CARGO_CFG_TARGET_ARCH")),
    };
    let out = var("OUT_DIR");
    let (script, object) = (Path::new(&out).join("icon.rc"), Path::new(&out).join("icon.o"));
    // (1: the first icon in a program is the one shown for it; its path is from the folder windres runs in, this one)
    std::fs::write(&script, format!("1 ICON \"{ICON}\"\n")).expect("the icon's resource script is written");
    match Command::new(&windres)
        .arg(&script)
        .arg("-O")
        .arg("coff")
        .arg(&object)
        .status()
    {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg-bins={}", object.display()),
        Ok(s) => println!("cargo:warning=the program has no icon: {windres} failed ({s})"),
        Err(e) => println!("cargo:warning=the program has no icon: {windres} did not start ({e})"),
    }
}
