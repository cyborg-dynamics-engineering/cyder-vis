//! Embed the same company mark as the desktop window in Windows Explorer.
//! Windows SDK lookup follows JacaPlan's build script. See NOTICE.
use image::{
    ExtendedColorType,
    codecs::ico::{IcoEncoder, IcoFrame},
    imageops::FilterType,
};
use std::{env, error::Error, fs, path::PathBuf, process::Command};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=assets/icon.png");
    println!("cargo:rerun-if-changed=assets/cydervis.rc");
    println!("cargo:rustc-check-cfg=cfg(cydervis_embedded_server)");
    println!("cargo:rerun-if-env-changed=CYDERVIS_BUNDLED_CANSERVER");
    if env::var("CARGO_CFG_TARGET_OS")? != "windows" {
        return Ok(());
    }

    if let Some(server) = env::var_os("CYDERVIS_BUNDLED_CANSERVER") {
        let path = fs::canonicalize(server)?;
        println!("cargo:rerun-if-changed={}", path.display());
        println!(
            "cargo:rustc-env=CYDERVIS_BUNDLED_CANSERVER={}",
            path.display()
        );
        println!("cargo:rustc-cfg=cydervis_embedded_server");
    }

    let out = PathBuf::from(env::var("OUT_DIR")?);
    let icon = image::open("assets/icon.png")?.into_rgba8();
    let frames = [16, 24, 32, 48, 64, 128, 256]
        .into_iter()
        .map(|size| {
            let pixels = image::imageops::resize(&icon, size, size, FilterType::Lanczos3);
            IcoFrame::as_png(&pixels, size, size, ExtendedColorType::Rgba8)
        })
        .collect::<Result<Vec<_>, _>>()?;
    IcoEncoder::new(fs::File::create(out.join("cydervis.ico"))?).encode_images(&frames)?;

    let numbers = [
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH"),
        "0",
    ];
    let resource = include_str!("assets/cydervis.rc")
        .replace("@VERSION_NUMBERS@", &numbers.join(","))
        .replace("@VERSION@", env!("CARGO_PKG_VERSION"));
    fs::write(out.join("cydervis.rc"), resource)?;

    let target = env::var("TARGET")?;
    let (mut command, object) = if target.ends_with("-msvc") {
        let sdk = cc::windows_registry::find_tool(&target, "rc.exe")
            .ok_or("Install the Windows SDK to build CyderVis.")?;
        let mut rc = sdk.to_command();
        rc.args(["/nologo", "/fo", "cydervis.res", "cydervis.rc"]);
        (rc, "cydervis.res")
    } else {
        let mut rc = Command::new(if cfg!(windows) {
            "windres".to_owned()
        } else {
            format!("{}-w64-mingw32-windres", env::var("CARGO_CFG_TARGET_ARCH")?)
        });
        rc.args(["-i", "cydervis.rc", "-O", "coff", "-o", "cydervis.o"]);
        (rc, "cydervis.o")
    };
    if !command.current_dir(&out).status()?.success() {
        return Err("Could not compile the Windows icon and version information.".into());
    }
    println!(
        "cargo:rustc-link-arg-bin=cydervis={}",
        out.join(object).display()
    );
    Ok(())
}
