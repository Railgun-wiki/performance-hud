#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod power;
use hud_client::ClientEvent;
use hud_protocol::{ConnectionStatus, ViewerConfig};
use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager, State};

struct Controller {
    config_path: PathBuf,
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}
#[tauri::command]
fn get_power_status(state: State<'_, power::PowerManager>) -> hud_protocol::KeepAwakeStatus {
    state.status()
}
#[tauri::command]
fn get_config(state: State<'_, Controller>) -> Result<ViewerConfig, String> {
    hud_client::load_config(&state.config_path).map_err(|e| e.to_string())
}
#[tauri::command]
fn save_config(state: State<'_, Controller>, config: ViewerConfig) -> Result<(), String> {
    hud_client::save_config(&state.config_path, &config).map_err(|e| e.to_string())
}
#[tauri::command]
fn connect(
    app: tauri::AppHandle,
    state: State<'_, Controller>,
    config: ViewerConfig,
) -> Result<(), String> {
    hud_client::validate_config(&config, true).map_err(|e| e.to_string())?;
    let mut task = state.task.lock().map_err(|_| "连接状态锁失败")?;
    if let Some(old) = task.take() {
        old.abort();
    }
    *task = Some(tauri::async_runtime::spawn(hud_client::run(
        config,
        move |event| match event {
            ClientEvent::Metrics(sample) => {
                let _ = app.emit_to("main", "hud:metrics", sample);
            }
            ClientEvent::Status(status) => {
                let _ = app.emit_to("main", "hud:status", status);
            }
        },
    )));
    Ok(())
}
#[tauri::command]
fn disconnect(app: tauri::AppHandle, state: State<'_, Controller>) -> Result<(), String> {
    if let Some(task) = state.task.lock().map_err(|_| "连接状态锁失败")?.take() {
        task.abort();
    }
    app.emit_to(
        "main",
        "hud:status",
        ConnectionStatus {
            state: "offline".into(),
            message: "尚未连接".into(),
            retry_in_ms: None,
        },
    )
    .map_err(|e| e.to_string())
}
#[tauri::command]
fn set_fullscreen(window: tauri::WebviewWindow, enabled: bool) -> Result<(), String> {
    window.set_fullscreen(enabled).map_err(|e| e.to_string())
}
#[tauri::command]
fn exit_app(app: tauri::AppHandle) {
    app.exit(0);
}
#[tauri::command]
fn retry_renderer(window: tauri::WebviewWindow) -> Result<(), String> {
    window.reload().map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
fn configure_webkit(window: &tauri::WebviewWindow, software: bool) -> tauri::Result<()> {
    use gtk::prelude::*;
    use webkit2gtk::{SettingsExt, WebViewExt};
    window.with_webview(move |webview| {
        let view = webview.inner();
        if let Some(settings) = WebViewExt::settings(&view) {
            settings.set_enable_webgl(false);
            if software {
                settings.set_hardware_acceleration_policy(
                    webkit2gtk::HardwareAccelerationPolicy::Never,
                );
            }
        }
        let failures = std::cell::RefCell::new(Vec::<Instant>::new());
        view.connect_web_process_terminated(move |view, _reason| {
            let mut failures = failures.borrow_mut();
            let now = Instant::now();
            failures.retain(|t| now.duration_since(*t) < Duration::from_secs(60));
            failures.push(now);
            if failures.len() <= 3 {
                let view = view.clone();
                glib::timeout_add_local_once(Duration::from_secs(1), move || view.reload());
            } else {
                let dialog = gtk::MessageDialog::builder()
                    .message_type(gtk::MessageType::Error)
                    .buttons(gtk::ButtonsType::OkCancel)
                    .text("HUD 显示进程连续退出")
                    .secondary_text(
                        "点击确定重试。若问题持续，请使用软件渲染模式启动。连接设置仍保存在本机。",
                    )
                    .build();
                let view = view.clone();
                dialog.connect_response(move |dialog, response| {
                    if response == gtk::ResponseType::Ok {
                        view.reload();
                    }
                    dialog.close();
                });
                dialog.show_all();
            }
        });
    })
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let software = args.iter().any(|s| s == "--software-rendering");
    let windowed = args.iter().any(|s| s == "--windowed");
    #[cfg(target_os = "linux")]
    {
        std::env::set_var("GDK_BACKEND", "wayland");
        if software {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
            }
        }))
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            connect,
            disconnect,
            set_fullscreen,
            exit_app,
            retry_renderer,
            get_power_status
        ])
        .setup(move |app| {
            app.manage(power::PowerManager::start());
            let config_path = app.path().app_config_dir()?.join("config.json");
            app.manage(Controller {
                config_path,
                task: Mutex::new(None),
            });
            let window = tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .initialization_script(format!("window.__HUD_FULLSCREEN__ = {};", !windowed))
            .title("Performance HUD")
            .inner_size(1280.0, 720.0)
            .min_inner_size(320.0, 240.0)
            .fullscreen(!windowed)
            .decorations(windowed)
            .on_navigation(|url| {
                url.scheme() == "tauri"
                    || url.host_str() == Some("tauri.localhost")
                    || cfg!(debug_assertions)
                        && url.host_str() == Some("localhost")
                        && url.port() == Some(1420)
            })
            .build()?;
            #[cfg(target_os = "linux")]
            configure_webkit(&window, software)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Unable to start Performance HUD")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<power::PowerManager>().shutdown();
            }
        });
}
