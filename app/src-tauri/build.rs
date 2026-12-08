//! Build script: lets Tauri generate what the app needs at compile time (the
//! capability schemas, the Windows resource with the icon).

fn main() {
    tauri_build::build();
}
