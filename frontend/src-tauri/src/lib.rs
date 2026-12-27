mod api;
mod db;
mod diagnostics;
mod printing;
mod zoom;

use std::fs;
use std::path::PathBuf;

#[cfg(target_os = "android")]
use serde::Deserialize;
use serde::Serialize;
use tauri::{Manager, State};

struct AppState {
    api_base_url: String,
    data_dir: PathBuf,
    db_path: PathBuf,
    media_dir: PathBuf,
    backup_dir: PathBuf,
    print_jobs: std::sync::Mutex<std::collections::HashSet<String>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopBootstrap {
    api_base_url: String,
    platform: String,
    diagnostics_path: String,
}

fn app_dirs(
    app: &tauri::AppHandle,
) -> Result<(PathBuf, PathBuf, PathBuf, PathBuf, PathBuf), String> {
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    let logs = data.join("logs");
    fs::create_dir_all(&logs).map_err(|e| e.to_string())?;
    let media = data.join("media");
    let backups = data.join("backups");
    fs::create_dir_all(&media).map_err(|e| e.to_string())?;
    fs::create_dir_all(&backups).map_err(|e| e.to_string())?;
    Ok((
        data.clone(),
        logs,
        media,
        backups,
        data.join("mini-mart-pos.sqlite"),
    ))
}

#[tauri::command]
fn desktop_bootstrap(state: State<AppState>) -> DesktopBootstrap {
    DesktopBootstrap {
        api_base_url: format!("{}/api/v1", state.api_base_url),
        platform: std::env::consts::OS.to_string(),
        diagnostics_path: diagnostics::path().unwrap_or_default(),
    }
}

#[tauri::command]
fn log_diagnostic(level: String, message: String, details: Option<String>) {
    let text = match details {
        Some(details) if !details.is_empty() => format!("{} | {}", message, details),
        _ => message,
    };
    diagnostics::log(&level, &text);
}

#[tauri::command]
fn zoom_get(state: State<AppState>) -> f64 {
    zoom::load_zoom(&state.data_dir)
}

#[tauri::command]
fn zoom_set(state: State<AppState>, level: f64) -> Result<f64, String> {
    zoom::save_zoom(&state.data_dir, level)?;
    Ok(zoom::clamp_zoom(level))
}

#[tauri::command]
fn zoom_in(state: State<AppState>) -> f64 {
    let current = zoom::load_zoom(&state.data_dir);
    let next = zoom::zoom_in(current);
    let _ = zoom::save_zoom(&state.data_dir, next);
    next
}

#[tauri::command]
fn zoom_out(state: State<AppState>) -> f64 {
    let current = zoom::load_zoom(&state.data_dir);
    let next = zoom::zoom_out(current);
    let _ = zoom::save_zoom(&state.data_dir, next);
    next
}

#[tauri::command]
fn zoom_reset() -> f64 {
    zoom::ZOOM_DEFAULT
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BackupEntry {
    name: String,
    path: String,
    size_bytes: u64,
    modified_at: String,
}

#[tauri::command]
fn backup_list(state: State<AppState>) -> Result<Vec<BackupEntry>, String> {
    let mut entries = Vec::new();
    for item in fs::read_dir(&state.backup_dir).map_err(|e| e.to_string())? {
        let entry = item.map_err(|e| e.to_string())?;
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("sqlite") {
            continue;
        }
        let meta = entry.metadata().map_err(|e| e.to_string())?;
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs().to_string())
            .unwrap_or_default();
        entries.push(BackupEntry {
            name: entry.file_name().to_string_lossy().to_string(),
            path: path.to_string_lossy().to_string(),
            size_bytes: meta.len(),
            modified_at: modified,
        });
    }
    entries.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(entries)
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

#[tauri::command]
fn printer_get_config(state: State<AppState>) -> printing::PrinterConfig {
    printing::load_config(&state.data_dir)
}

#[tauri::command]
fn printer_save_config(
    state: State<AppState>,
    config: printing::PrinterConfig,
) -> Result<printing::PrinterConfig, String> {
    printing::save_config(&state.data_dir, config)
}

#[tauri::command]
fn printer_discover() -> Vec<printing::discovery::DiscoveredPrinter> {
    printing::discovery::discover_all()
}

#[tauri::command]
fn printer_test_connection(state: State<AppState>) -> printing::PrinterStatus {
    printing::test_connection(&state.data_dir)
}

#[tauri::command]
fn printer_print_job(
    state: State<AppState>,
    job: printing::PrintJob,
) -> Result<printing::PrintResult, String> {
    if let Some(job_id) = job.job_id.clone() {
        let mut seen = state.print_jobs.lock().map_err(|e| e.to_string())?;
        if !seen.insert(job_id.clone()) {
            diagnostics::log(
                "printer",
                &format!("duplicate print job ignored: {}", job_id),
            );
            return Ok(printing::PrintResult {
                ok: true,
                message: "Duplicate print job ignored".into(),
                transport: "duplicate-guard".into(),
                job_id: Some(job_id),
            });
        }
        if seen.len() > 200 {
            // keep bounded
            let keep: std::collections::HashSet<String> = seen.iter().cloned().take(100).collect();
            *seen = keep;
            seen.insert(job_id);
        }
    }
    Ok(printing::print_job(&state.data_dir, job))
}

#[cfg(target_os = "android")]
struct AndroidPrinterPlugin(tauri::plugin::PluginHandle<tauri::Wry>);

#[cfg(target_os = "android")]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AndroidPrintArgs {
    address: String,
    payload_base64: String,
}

#[cfg(target_os = "android")]
fn run_printer_plugin(
    state: &State<AndroidPrinterPlugin>,
    command: &str,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    state
        .0
        .run_mobile_plugin::<serde_json::Value>(command, args)
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "android")]
#[tauri::command]
fn android_printer_request_permissions(
    state: State<AndroidPrinterPlugin>,
) -> Result<serde_json::Value, String> {
    run_printer_plugin(&state, "requestBluetoothPermissions", serde_json::json!({}))
}

#[cfg(target_os = "android")]
#[tauri::command]
fn android_printer_enable_bluetooth(
    state: State<AndroidPrinterPlugin>,
) -> Result<serde_json::Value, String> {
    run_printer_plugin(&state, "enableBluetooth", serde_json::json!({}))
}

#[cfg(target_os = "android")]
#[tauri::command]
fn android_printer_list_devices(
    state: State<AndroidPrinterPlugin>,
) -> Result<serde_json::Value, String> {
    run_printer_plugin(&state, "listBluetoothDevices", serde_json::json!({}))
}

#[cfg(target_os = "android")]
#[tauri::command]
fn android_printer_status(state: State<AndroidPrinterPlugin>) -> Result<serde_json::Value, String> {
    run_printer_plugin(&state, "printerConnectionStatus", serde_json::json!({}))
}

#[cfg(target_os = "android")]
#[tauri::command]
fn android_printer_connect(
    state: State<AndroidPrinterPlugin>,
    address: String,
) -> Result<serde_json::Value, String> {
    run_printer_plugin(
        &state,
        "connectPrinter",
        serde_json::json!({ "address": address }),
    )
}

#[cfg(target_os = "android")]
#[tauri::command]
fn android_printer_disconnect(
    state: State<AndroidPrinterPlugin>,
) -> Result<serde_json::Value, String> {
    run_printer_plugin(&state, "disconnectPrinter", serde_json::json!({}))
}

#[cfg(target_os = "android")]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AndroidEncodeEscPosArgs {
    png_base64: String,
    paper_width_mm: u8,
    feed_lines: Option<u8>,
    cut: Option<bool>,
}

#[cfg(target_os = "android")]
#[tauri::command]
fn android_encode_escpos_png(args: AndroidEncodeEscPosArgs) -> Result<String, String> {
    let mut bytes = printing::bytes_from_base64(&printing::escpos_from_png_base64(
        &args.png_base64,
        args.paper_width_mm,
    )?)?;
    if let Some(feed) = args.feed_lines {
        if feed > 0 {
            bytes.extend_from_slice(&[0x1B, 0x64, feed.min(10)]);
        }
    }
    if args.cut.unwrap_or(false) {
        bytes.extend_from_slice(&[0x1D, 0x56, 0x00]);
    }
    Ok(printing::encode_base64(&bytes))
}

#[cfg(target_os = "android")]
#[tauri::command]
fn android_printer_print(
    state: State<AndroidPrinterPlugin>,
    args: AndroidPrintArgs,
) -> Result<serde_json::Value, String> {
    run_printer_plugin(
        &state,
        "printEscPos",
        serde_json::json!({
            "address": args.address,
            "payloadBase64": args.payload_base64
        }),
    )
}

#[cfg(target_os = "android")]
struct AndroidScannerPlugin(tauri::plugin::PluginHandle<tauri::Wry>);

#[cfg(target_os = "android")]
#[tauri::command]
fn android_decode_barcode(
    state: State<AndroidScannerPlugin>,
    image_base64: String,
) -> Result<serde_json::Value, String> {
    state
        .0
        .run_mobile_plugin::<serde_json::Value>(
            "decodeBarcode",
            serde_json::json!({ "imageBase64": image_base64 }),
        )
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri::plugin::Builder::<tauri::Wry, ()>::new("printer-bluetooth")
                .setup(|app, api| {
                    #[cfg(target_os = "android")]
                    {
                        let handle =
                            api.register_android_plugin("com.minimart.pos", "PrinterPlugin")?;
                        app.manage(AndroidPrinterPlugin(handle));
                    }
                    Ok(())
                })
                .build(),
        )
        .plugin(
            tauri::plugin::Builder::<tauri::Wry, ()>::new("barcode-scanner")
                .setup(|app, api| {
                    #[cfg(target_os = "android")]
                    {
                        let handle =
                            api.register_android_plugin("com.minimart.pos", "ScannerPlugin")?;
                        app.manage(AndroidScannerPlugin(handle));
                    }
                    Ok(())
                })
                .build(),
        )
        .setup(|app| {
            let (data_dir, logs_dir, media_dir, backup_dir, db_path) = app_dirs(app.handle())?;
            diagnostics::init(&logs_dir)?;
            diagnostics::log_startup("directories created");

            let conn_result = db::initialize(&db_path, &backup_dir);
            match &conn_result {
                Ok(_) => {
                    diagnostics::log_sqlite(true, "initialization", None);
                    diagnostics::log_migration(0, Ok(()));
                    diagnostics::log_seed(Ok(false));
                }
                Err(e) => diagnostics::log_sqlite(false, "initialization", Some(&e.to_string())),
            }
            let _conn = conn_result.map_err(|e| e.to_string())?;
            diagnostics::log_startup("database initialized");

            let api_result = api::start(&db_path, media_dir.clone());
            match &api_result {
                Ok(base) => {
                    diagnostics::log_api_startup(true, Some(base));
                    diagnostics::log_startup(format!("local API listening on {}", base).as_str());
                }
                Err(e) => {
                    diagnostics::log_api_startup(false, Some(&e));
                    return Err(e.to_string().into());
                }
            }

            app.manage(AppState {
                api_base_url: api_result.unwrap(),
                data_dir,
                db_path,
                media_dir,
                backup_dir,
                print_jobs: std::sync::Mutex::new(std::collections::HashSet::new()),
            });

            if let Some(window) = app.get_webview_window("main") {
                window.on_window_event(move |event| {
                    if matches!(event, tauri::WindowEvent::Destroyed) {
                        diagnostics::log_shutdown();
                    }
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop_bootstrap,
            backup_list,
            backup_database,
            restore_database,
            log_diagnostic,
            zoom_get,
            zoom_set,
            zoom_in,
            zoom_out,
            zoom_reset,
            printer_get_config,
            printer_save_config,
            printer_discover,
            printer_test_connection,
            printer_print_job,
            #[cfg(target_os = "android")]
            android_printer_request_permissions,
            #[cfg(target_os = "android")]
            android_printer_enable_bluetooth,
            #[cfg(target_os = "android")]
            android_printer_list_devices,
            #[cfg(target_os = "android")]
            android_printer_status,
            #[cfg(target_os = "android")]
            android_printer_connect,
            #[cfg(target_os = "android")]
            android_printer_disconnect,
            #[cfg(target_os = "android")]
            android_encode_escpos_png,
            #[cfg(target_os = "android")]
            android_printer_print,
            #[cfg(target_os = "android")]
            android_decode_barcode
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::DesktopBootstrap;
    use crate::printing;

    #[test]
    fn desktop_bootstrap_serializes_camel_case_for_frontend() {
        let payload = DesktopBootstrap {
            api_base_url: "http://127.0.0.1:12345/api/v1".into(),
            platform: "windows".into(),
            diagnostics_path: "C:\\app\\logs\\app.log".into(),
        };
        let value = serde_json::to_value(payload).unwrap();
        assert_eq!(value["apiBaseUrl"], "http://127.0.0.1:12345/api/v1");
        assert_eq!(value["platform"], "windows");
        assert_eq!(value["diagnosticsPath"], "C:\\app\\logs\\app.log");
        assert!(value.get("api_base_url").is_none());
    }

    #[test]
    fn escpos_png_conversion_produces_gs_v0_raster() {
        let png =
            image::DynamicImage::ImageLuma8(image::GrayImage::from_pixel(8, 2, image::Luma([0u8])));
        let mut cursor = std::io::Cursor::new(Vec::new());
        png.write_to(&mut cursor, image::ImageFormat::Png).unwrap();
        let png_b64 = printing::encode_base64(cursor.get_ref());
        let escpos_b64 = printing::escpos_from_png_base64(&png_b64, 58).unwrap();
        let bytes = printing::bytes_from_base64(&escpos_b64).unwrap();
        assert_eq!(&bytes[0..4], &[0x1D, 0x76, 0x30, 0x00]);
        assert_eq!(bytes[4], 48);
        assert_eq!(bytes[5], 0);
    }
}
