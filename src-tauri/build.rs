fn main() {
    // Re-run when the app icon changes so the embedded Windows resource picks up the new icon.
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build();
}
