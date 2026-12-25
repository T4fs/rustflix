//! Gives the program a copy of the finished interface to carry along. The copy is refreshed whenever the Rust code is
//! built. A change to the interface alone does not start that long build, because the program reads web/dist first.

use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=build.rs");
    let to = env::var("OUT_DIR").expect("Cargo sets OUT_DIR");
    for file in ["index.html", "app.css", "app.js", "icon.png", "hls.min.js"] {
        let from = Path::new("web/dist").join(file);
        fs::copy(&from, Path::new(&to).join(file)).unwrap_or_else(|e| panic!("{}: {e}. Run `node web/build.js` first.", from.display()));
    }
}
