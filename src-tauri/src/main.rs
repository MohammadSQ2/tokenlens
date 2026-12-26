#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ledger;
mod options;
mod view;

use serde_json::{json, Value};
use std::time::Instant;

const APP_ID: &str = "tokenlens";
const VERSION: &str = "1.0.0";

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

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![report, ping])
        .run(tauri::generate_context!())
        .expect("error while running TokenLens");
}
