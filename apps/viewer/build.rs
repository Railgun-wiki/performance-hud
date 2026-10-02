fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_power_status",
            "get_config",
            "save_config",
            "connect",
            "disconnect",
            "set_fullscreen",
            "exit_app",
            "retry_renderer",
        ]),
    ))
    .expect("Tauri build failed");
}
