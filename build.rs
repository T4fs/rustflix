//! Gives the program a copy of the finished interface to carry along. The copy is refreshed whenever the Rust code is
//! built. A change to the interface alone does not start that long build, because the program reads web/dist first.

use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-env=RUSTFLIX_VERSION={}", spoken(&env::var("CARGO_PKG_VERSION").expect("Cargo sets the version")));
    let to = env::var("OUT_DIR").expect("Cargo sets OUT_DIR");
    for file in ["index.html", "app.css", "app.js", "icon.png", "hls.min.js"] {
        let from = Path::new("web/dist").join(file);
        fs::copy(&from, Path::new(&to).join(file)).unwrap_or_else(|e| panic!("{}: {e}. Run `node web/build.js` first.", from.display()));
    }
    #[cfg(feature = "desktop")]
    describe_app(Path::new(&to));
}

/// "1.1.0-beta" as people read it: "1.1 (beta)".
fn spoken(version: &str) -> String {
    let (numbers, stage) = version.split_once('-').unwrap_or((version, ""));
    let short = numbers.strip_suffix(".0").unwrap_or(numbers);
    if stage.is_empty() { short.to_string() } else { format!("{short} ({stage})") }
}

/// Icon, version and requirements of the Windows app, as Windows shows them for the file.
#[cfg(feature = "desktop")]
fn describe_app(to: &Path) {
    if env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let version = env::var("CARGO_PKG_VERSION").expect("Cargo sets the version");
    let numbers = format!("{},0", version.split('-').next().unwrap_or_default().replace('.', ","));
    let version = spoken(&version);
    let assets = fs::canonicalize("assets").expect("assets").to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/");
    let text = format!(
        r#"1 ICON "{assets}/app.ico"
1 24 "{assets}/app.manifest"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "Rustflix"
      VALUE "ProductName", "Rustflix"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "OriginalFilename", "Rustflix.exe"
      VALUE "LegalCopyright", "MIT License"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    println!("cargo:rerun-if-changed=assets");
    let file = to.join("app.rc");
    fs::write(&file, text).expect("write app.rc");
    embed_resource::compile_for(&file, ["rustflix-desktop"], embed_resource::NONE).manifest_required().expect("app.rc");
}
