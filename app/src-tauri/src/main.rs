//! The desktop entry point. The app itself is the library, in `lib.rs`.

// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    emberline_app::run();
}
