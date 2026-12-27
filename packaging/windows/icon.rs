// Attach the app icon and version to PE files so the Explorer icon is
// available before the first winit window exists. Works with MSVC and MinGW.
fn main() {
    use std::{env, fs, path::PathBuf, process::Command};
    println!("cargo:rerun-if-changed=../../packaging/icons/ekkya-studio.ico");
    println!("cargo:rerun-if-changed=../../packaging/windows/icon.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos")
        && env::var("CARGO_PKG_NAME").as_deref() == Ok("presenter-media")
        && env::var_os("CARGO_FEATURE_GSTREAMER").is_some()
    {
        println!(
            "cargo:rustc-link-arg-bin=presenter-media-worker=-Wl,-rpath,@executable_path/../Resources/Media/lib"
        );
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let archive = out.join("ekkya.rc");
    let pkg = env::var("CARGO_PKG_NAME").unwrap();
    let name = match pkg.as_str() {
        "presenter" => "presenter",
        "ekkya-migrator" => "ekkya-migrator",
        "presenter-runtime" => "presenter-runtime",
        "presenter-media" => "presenter-media-worker",
        _ => return,
    };
    if name == "presenter-media-worker" && env::var_os("CARGO_FEATURE_GSTREAMER").is_none() {
        return;
    }
    let product = if name == "ekkya-migrator" { "Ekkya Migrator" } else { "Ekkya Studio" };
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let numbers = format!(
        "{},{},{},0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    fs::copy(
        "../../packaging/icons/ekkya-studio.ico",
        out.join("logo.ico"),
    )
    .unwrap();
    fs::write(
        &archive,
        format!(
            r#"1 ICON "logo.ico"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
    VALUE "FileDescription", "{product}\0"
    VALUE "FileVersion", "{version}\0"
    VALUE "InternalName", "{name}\0"
    VALUE "OriginalFilename", "{name}.exe\0"
    VALUE "ProductName", "{product}\0"
    VALUE "ProductVersion", "{version}\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
    VALUE "Translation", 0x0409, 1200
 END
END
"#
        ),
    )
    .unwrap();
    let (binary, arg, res) = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let rc = env::var("RC").unwrap_or_else(|_| "rc.exe".into());
        (
            rc,
            vec!["/nologo", "/fo", "ekkya.res", "ekkya.rc"],
            "ekkya.res",
        )
    } else {
        let tool = env::var("WINDRES").unwrap_or_else(|_| {
            if cfg!(windows) {
                "windres".into()
            } else {
                "x86_64-w64-mingw32-windres".into()
            }
        });
        (
            tool,
            vec![
                "--input",
                "ekkya.rc",
                "--output-format",
                "coff",
                "--output",
                "ekkya.o",
            ],
            "ekkya.o",
        )
    };
    let result = Command::new(&binary)
        .current_dir(&out)
        .args(arg)
        .status()
        .unwrap_or_else(|e| panic!("Could not run {binary}: {e}"));
    assert!(result.success(), "Windows resource compiler failed");
    println!(
        "cargo:rustc-link-arg-bin={name}={}",
        out.join(res).display()
    );
}
