use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 1024 * 1024;

struct Diagnostics {
    path: PathBuf,
}

static DIAGNOSTICS: OnceLock<Mutex<Option<Diagnostics>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<Diagnostics>> {
    DIAGNOSTICS.get_or_init(|| Mutex::new(None))
}

fn timestamp() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{}ms", millis)
}

pub fn init(data_dir: &Path) -> Result<PathBuf, String> {
    let logs_dir = data_dir.join("logs");
    fs::create_dir_all(&logs_dir).map_err(|e| e.to_string())?;
    let path = logs_dir.join("app.log");
    *slot().lock().map_err(|e| e.to_string())? = Some(Diagnostics { path: path.clone() });
    log("app", "started");
    Ok(path)
}

pub fn path() -> Option<String> {
    slot()
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|d| d.path.to_string_lossy().to_string()))
}

pub fn log(category: &str, message: &str) {
    let clean: String = message
        .chars()
        .map(|c| {
            if c == '\n' || c == '\r' || c == '\t' {
                ' '
            } else {
                c
            }
        })
        .take(2000)
        .collect();
    let line = format!("{} [{}] {}\n", timestamp(), category, clean);
    if let Ok(guard) = slot().lock() {
        if let Some(diag) = guard.as_ref() {
            if let Ok(meta) = fs::metadata(&diag.path) {
                if meta.len() > MAX_LOG_BYTES {
                    let rotated = diag.path.with_extension("log.old");
                    let _ = fs::rename(&diag.path, rotated);
                }
            }
            if let Ok(mut file) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&diag.path)
            {
                let _ = file.write_all(line.as_bytes());
            }
        }
    }
    eprintln!("[mini-mart-diagnostics] [{}] {}", category, clean);
}

pub fn log_api(method: &str, path: &str, status: u16, elapsed_ms: u128, error: Option<&str>) {
    let message = match error {
        Some(err) => format!(
            "{} {} -> {} ({}ms) error={}",
            method, path, status, elapsed_ms, err
        ),
        None => format!("{} {} -> {} ({}ms)", method, path, status, elapsed_ms),
    };
    log("api", &message);
}

pub fn log_shutdown() {
    log("app", "shutdown");
}

pub fn log_startup(step: &str) {
    log("app", &format!("startup: {}", step));
}

pub fn log_api_startup(ok: bool, detail: Option<&str>) {
    if ok {
        log("api", "initialized");
    } else {
        let detail = detail.unwrap_or("unknown error");
        log("api", &format!("startup failed: {}", detail));
    }
}

pub fn log_sqlite(ok: bool, step: &str, detail: Option<&str>) {
    if ok {
        log("sqlite", &format!("{}: ok", step));
    } else {
        let detail = detail.unwrap_or("unknown error");
        log("sqlite", &format!("{}: failed - {}", step, detail));
    }
}

pub fn log_migration(applied: usize, result: Result<(), String>) {
    match result {
        Ok(()) => log("migration", &format!("applied {} migration(s)", applied)),
        Err(e) => log("migration", &format!("failed: {}", e)),
    }
}

pub fn log_seed(result: Result<bool, String>) {
    match result {
        Ok(seeded) => log(
            "seed",
            if seeded {
                "seeded new database"
            } else {
                "existing data preserved"
            },
        ),
        Err(e) => log("seed", &format!("failed: {}", e)),
    }
}
