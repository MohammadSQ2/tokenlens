#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ledger;
mod options;
mod view;

use serde_json::{json, Value};
use std::time::Instant;

const APP_ID: &str = "tokenlens";
const VERSION: &str = "1.3.1";

// The same icon compiled into the executable, used for the desktop shortcut so the
// shortcut and the app window/taskbar always show the exact same brand mark.
#[cfg(windows)]
const APP_ICON: &[u8] = include_bytes!("../icons/icon.ico");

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
fn write_shortcut_icon() -> Result<String, String> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("TokenLens");
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create icon folder: {e}"))?;
    // Versioned filename: a fresh path invalidates Explorer's icon cache after an update,
    // which is what made the shortcut keep the old icon next to the new app icon.
    let path = dir.join(format!("TokenLens-v{}.ico", VERSION));
    std::fs::write(&path, APP_ICON).map_err(|e| format!("cannot write shortcut icon: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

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
    let icon = write_shortcut_icon()?;
    let icon_str = icon.replace('\'', "''");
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
         $sc.IconLocation='{icon},0'; \
         $sc.Description='TokenLens - OpenCode token usage viewer'; \
         $sc.Save(); \
         try {{ Add-Type -Namespace TLShell -Name Native -MemberDefinition 'using System; using System.Runtime.InteropServices; public class Native {{ [DllImport(\"shell32.dll\")] public static extern void SHChangeNotify(int e, uint f, IntPtr a, IntPtr b); }}'; [TLShell.Native]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero) }} catch {{}}; \
         Write-Output $lnk",
        exe = exe_str,
        wd = workdir,
        icon = icon_str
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
        let main_visible = app
            .get_webview_window("main")
            .map(|w| w.is_visible().unwrap_or(false))
            .unwrap_or(false);
        let _ = app.emit("widget-visible", visible);
        // Hiding the widget while the app window is closed leaves nothing on screen;
        // exit instead of lingering as an invisible background process.
        if !main_visible {
            app.exit(0);
        }
        return Ok(visible);
    }
    let _ = app.emit("widget-visible", visible);
    Ok(visible)
}

// Serialises the "create main window if missing" path so a double click on the widget's
// open button cannot try to register the same window label twice.
static MAIN_WINDOW_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

// Shows the main window: un-minimizes an existing hidden/minimized window, or rebuilds it
// from tauri.conf.json if it was destroyed, then focuses it.
// MUST be called off the main thread (async command or spawned thread): building a window
// blocks on the main event loop, so calling it from the main thread deadlocks the app.
fn show_main_window(app: &tauri::AppHandle) -> Result<(), String> {
    use tauri::{Emitter, Manager};
    let _guard = MAIN_WINDOW_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        win.show().map_err(|e| e.to_string())?;
        let _ = win.set_focus();
        let _ = app.emit("main-window-shown", ());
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
    let win = tauri::WebviewWindowBuilder::from_config(app, &cfg)
        .map_err(|e| e.to_string())?
        .build()
        .map_err(|e| e.to_string())?;
    let _ = win.unminimize();
    let _ = win.show();
    let _ = win.set_focus();
    let _ = app.emit("main-window-shown", ());
    Ok(())
}

// Brings the main window back on screen from the widget's open button or a second launch.
// Async so it runs off the main thread; a synchronous command that rebuilds the main window
// deadlocks the event loop and freezes every window (the reported widget crash).
#[tauri::command]
async fn main_show(app: tauri::AppHandle) -> Result<(), String> {
    show_main_window(&app)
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
        // Registered first so a second launch exits before creating any window/process.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let app = app.clone();
            // The callback runs on the main thread; rebuild/show from a worker thread so
            // creating a window cannot deadlock the event loop.
            std::thread::spawn(move || {
                let _ = show_main_window(&app);
            });
        }))
        .plugin(tauri_plugin_notification::init())
        .on_window_event(|window, event| {
            use tauri::Manager;
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    let app = window.app_handle();
                    let widget_visible = app
                        .get_webview_window("widget")
                        .map(|w| w.is_visible().unwrap_or(false))
                        .unwrap_or(false);
                    if widget_visible {
                        // Keep the process alive for the widget; the open button brings
                        // this same window back without rebuilding anything.
                        api.prevent_close();
                        let _ = window.hide();
                    } else {
                        // No widget to keep alive: really quit instead of leaving the
                        // hidden widget window alive as a ghost process.
                        api.prevent_close();
                        app.exit(0);
                    }
                }
            }
        })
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
