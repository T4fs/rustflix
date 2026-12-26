//! Rustflix as a Windows app. One double click starts the server and opens a window of its own. When the window is closed,
//! an icon beside the clock keeps the server running for the other devices.
//!
//! Built with `cargo build --release --features desktop --bin rustflix-desktop`.
#![windows_subsystem = "windows"]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod view;

#[cfg(windows)]
fn main() {
    app::main();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("This program is only for Windows. Start `rustflix` instead.");
}
