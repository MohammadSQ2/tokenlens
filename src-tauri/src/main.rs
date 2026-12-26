#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ledger;
mod options;
mod view;

use serde_json::{json, Value};
use std::time::Instant;

const APP_ID: &str = "tokenlens";
const VERSION: &str = "1.3.0";

fn err_value(e: &options::AppError) -> Value {
    json!({
        "error": e.message,
        "status": if e.usage { 400 } else { 500 },
    })
}

fn run_report(query: &str) -> Result<Value, Value> {
    let started = Instant::now();
    let now = options::now_ms();
    let opts = match options::options_from_query(query, now) {
        Ok(o) => o,
        Err(e) => return Err(err_value(&e)),
    };
    let ledger = match ledger::load_ledger(opts.db_path.as_deref()) {
        Ok(l) => l,
        Err(e) => return Err(err_value(&e)),
    };
    let mut view = view::build_view(&ledger, &opts);
    if let Value::Object(ref mut map) = view {
        map.insert(
            "ui".to_string(),
            json!({
                "app": APP_ID,
                "version": VERSION,
                "elapsedMs": started.elapsed().as_millis() as i64,
            }),
        );
    }
    Ok(view)
}

#[tauri::command]
async fn report(query: String) -> Result<Value, Value> {
    run_report(&query)
}

#[tauri::command]
fn ping() -> Value {
    json!({ "ok": true, "t": options::now_ms() })
}

// Creates "TokenLens.lnk" on the current user's Desktop pointing at this executable.
// Uses WScript.Shell through a hidden PowerShell process so the real Desktop folder is
// resolved by Windows (this also covers OneDrive-redirected desktop folders).
#[cfg(windows)]
fn create_desktop_shortcut_impl() -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let exe = std::env::current_exe().map_err(|e| format!("cannot resolve executable path: {e}"))?;
    let exe_str = exe.to_string_lossy().replace('\'', "''");
    let workdir = exe
        .parent()
        .map(|p| p.to_string_lossy().replace('\'', "''"))
        .unwrap_or_default();
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         [Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); \
         $ws=New-Object -ComObject WScript.Shell; \
         $desk=[Environment]::GetFolderPath('Desktop'); \
         if (-not (Test-Path -LiteralPath $desk)) {{ throw 'Desktop folder not found' }}; \
         $lnk=Join-Path $desk 'TokenLens.lnk'; \
         $sc=$ws.CreateShortcut($lnk); \
         $sc.TargetPath='{exe}'; \
         $sc.WorkingDirectory='{wd}'; \
         $sc.IconLocation='{exe},0'; \
         $sc.Description='TokenLens - OpenCode token usage viewer'; \
         $sc.Save(); \
         Write-Output $lnk",
        exe = exe_str,
        wd = workdir
    );
    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("cannot start PowerShell: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "PowerShell failed to create the shortcut".to_string()
        } else {
            err
        });
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path.is_empty() {
        return Err("shortcut path was not returned".to_string());
    }
    Ok(path)
}

#[cfg(not(windows))]
fn create_desktop_shortcut_impl() -> Result<String, String> {
    Err("desktop shortcuts are supported on Windows only".to_string())
}

#[tauri::command]
fn create_desktop_shortcut() -> Result<String, String> {
    create_desktop_shortcut_impl()
}

// Shows or hides the small always-on-top desktop widget window.
// The window itself is declared in tauri.conf.json (label "widget", url widget.html).
#[tauri::command]
fn widget_set_visible(app: tauri::AppHandle, visible: bool) -> Result<bool, String> {
    use tauri::{Emitter, Manager};
    let win = app
        .get_webview_window("widget")
        .ok_or_else(|| "widget window not found".to_string())?;
    if visible {
        win.show().map_err(|e| e.to_string())?;
        let _ = win.set_focus();
    } else {
        win.hide().map_err(|e| e.to_string())?;
    }
    let _ = app.emit("widget-visible", visible);
    Ok(visible)
}

// Brings the main window back on screen from the widget's open button: un-minimizes or
// shows the existing window, or rebuilds it from tauri.conf.json if it was closed while
// the widget stayed alive, then focuses it.
#[tauri::command]
fn main_show(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::Manager;
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        win.show().map_err(|e| e.to_string())?;
        let _ = win.set_focus();
        return Ok(());
    }
    let cfg = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
        .cloned()
        .ok_or_else(|| "main window config not found".to_string())?;
    let win = tauri::WebviewWindowBuilder::from_config(&app, &cfg)
        .map_err(|e| e.to_string())?
        .build()
        .map_err(|e| e.to_string())?;
    let _ = win.set_focus();
    Ok(())
}

fn main() {
    // Headless mode for diagnostics and CI parity checks:
    //   TokenLens.exe --report-json "range=7d&session=ses_..."  -> JSON on stdout
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--report-json" {
        let out = match run_report(&args[2]) {
            Ok(v) => v,
            Err(e) => e,
        };
        println!("{}", serde_json::to_string(&out).unwrap_or_else(|_| "{}".to_string()));
        return;
    }
    if args.len() >= 2 && args[1] == "--version" {
        println!("TokenLens {}", VERSION);
        return;
    }
    if args.len() >= 2 && args[1] == "--create-shortcut" {
        match create_desktop_shortcut_impl() {
            Ok(path) => println!("{}", path),
            Err(e) => {
                eprintln!("{}", e);
                std::process::exit(1);
            }
        }
        return;
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            report,
            ping,
            widget_set_visible,
            main_show,
            create_desktop_shortcut
        ])
        .run(tauri::generate_context!())
        .expect("error while running TokenLens");
}
