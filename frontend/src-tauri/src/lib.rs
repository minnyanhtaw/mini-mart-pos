mod api;
mod db;

use std::fs;
use std::path::PathBuf;

use serde::Serialize;
use tauri::{Manager, State};

struct AppState {
    api_base_url: String,
    db_path: PathBuf,
    media_dir: PathBuf,
    backup_dir: PathBuf,
}

#[derive(Serialize)]
struct DesktopBootstrap {
    api_base_url: String,
    platform: String,
}

fn app_dirs(app: &tauri::AppHandle) -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    let media = data.join("media");
    let backups = data.join("backups");
    fs::create_dir_all(&media).map_err(|e| e.to_string())?;
    fs::create_dir_all(&backups).map_err(|e| e.to_string())?;
    Ok((data.join("mini-mart-pos.sqlite"), media, backups))
}

#[tauri::command]
fn desktop_bootstrap(state: State<AppState>) -> DesktopBootstrap {
    DesktopBootstrap {
        api_base_url: format!("{}/api/v1", state.api_base_url),
        platform: std::env::consts::OS.to_string(),
    }
}

#[tauri::command]
fn backup_database(state: State<AppState>) -> Result<String, String> {
    let path = db::backup_db(&state.db_path, &state.backup_dir, "manual")?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
fn restore_database(state: State<AppState>, backup_path: String) -> Result<(), String> {
    api::restore_database(
        &state.db_path,
        state.media_dir.clone(),
        &state.backup_dir,
        PathBuf::from(backup_path).as_path(),
    )
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let (db_path, media_dir, backup_dir) = app_dirs(app.handle())?;
            let _conn = db::initialize(&db_path, &backup_dir)?;
            let api_base_url = api::start(&db_path, media_dir.clone())?;
            app.manage(AppState {
                api_base_url,
                db_path,
                media_dir,
                backup_dir,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop_bootstrap,
            backup_database,
            restore_database
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
