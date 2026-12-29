use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

use crate::{api, db, printing};

pub const FORMAT_ID: &str = "mini-mart-pos-backup";
pub const FORMAT_VERSION: u32 = 1;
pub const DB_ENTRY: &str = "database/mini-mart-pos.sqlite";
pub const MANIFEST_ENTRY: &str = "manifest.json";
const CONFIG_FILES: &[&str] = &["printer-settings.json", "zoom.json"];
const MAX_ZIP_ENTRIES: usize = 50_000;
const MAX_UNCOMPRESSED_BYTES: u64 = 3 * 1024 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct BackupPaths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub media_dir: PathBuf,
    pub backup_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifest {
    pub format: String,
    pub format_version: u32,
    pub app_version: String,
    pub schema_version: u32,
    pub created_at: String,
    pub source_platform: String,
    pub database_file: String,
    pub database_sha256: String,
    pub table_counts: BTreeMap<String, u64>,
    pub media_files: BTreeMap<String, String>,
    pub config_files: Vec<String>,
    pub config_hashes: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummary {
    pub path: String,
    pub size_bytes: u64,
    pub created_at: String,
    pub source_platform: String,
    pub schema_version: u32,
    pub media_files: usize,
    pub table_counts: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSummary {
    pub created_at: String,
    pub source_platform: String,
    pub media_restored: usize,
    pub safety_backup: String,
    pub table_counts: BTreeMap<String, u64>,
}

pub fn current_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn sha256_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let read = file.read(&mut buf).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn zip_options() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
}

fn write_entry<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    name: &str,
    bytes: &[u8],
) -> Result<(), String> {
    zip.start_file(name, zip_options())
        .map_err(|e| e.to_string())?;
    zip.write_all(bytes).map_err(|e| e.to_string())?;
    Ok(())
}

fn write_file_entry<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    name: String,
    path: &Path,
) -> Result<String, String> {
    let hash = sha256_file(path)?;
    zip.start_file(name, zip_options())
        .map_err(|e| e.to_string())?;
    let mut src = File::open(path).map_err(|e| e.to_string())?;
    let mut buf = [0u8; 65536];
    loop {
        let read = src.read(&mut buf).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        zip.write_all(&buf[..read]).map_err(|e| e.to_string())?;
    }
    Ok(hash)
}

fn collect_media_files(media_dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut files = Vec::new();
    if !media_dir.exists() {
        return Ok(files);
    }
    let mut stack = vec![media_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let meta = entry.metadata().map_err(|e| e.to_string())?;
            if meta.is_symlink() {
                continue;
            }
            if meta.is_dir() {
                stack.push(path);
            } else if meta.is_file() {
                let rel = path
                    .strip_prefix(media_dir)
                    .map_err(|e| e.to_string())?
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join("/");
                files.push((rel, path));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

fn table_counts(db_path: &Path) -> Result<BTreeMap<String, u64>, String> {
    let conn =
        rusqlite::Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
    let names: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .map_err(|e| e.to_string())?
        .query_map([], |row| row.get(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let mut counts = BTreeMap::new();
    for name in names {
        let quoted = name.replace('"', "\"\"");
        let count: u64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM \"{}\"", quoted), [], |row| {
                row.get(0)
            })
            .map_err(|e| format!("unable to count table {}: {}", name, e))?;
        counts.insert(name, count);
    }
    Ok(counts)
}

pub fn create_zip(
    paths: &BackupPaths,
    dest: &Path,
    source_platform: &str,
) -> Result<BackupSummary, String> {
    if dest.exists() {
        return Err("backup file already exists; choose a different filename".into());
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let stamp = current_unix_secs();
    let snapshot =
        paths
            .backup_dir
            .join(format!(".snapshot-{}-{}.sqlite", stamp, std::process::id()));
    db::export_snapshot(&paths.db_path, &snapshot)?;
    let result = (|| -> Result<BackupSummary, String> {
        let db_sha256 = sha256_file(&snapshot)?;
        let counts = table_counts(&snapshot)?;
        let schema_version = db::current_schema_version();
        let media = collect_media_files(&paths.media_dir)?;
        let mut media_hashes = BTreeMap::new();
        let mut config_hashes = BTreeMap::new();
        let mut config_files = Vec::new();
        let mut zip = ZipWriter::new(BufWriter::new(
            File::create(dest).map_err(|e| e.to_string())?,
        ));

        zip.start_file(DB_ENTRY, zip_options())
            .map_err(|e| e.to_string())?;
        let mut src = File::open(&snapshot).map_err(|e| e.to_string())?;
        let mut buf = [0u8; 65536];
        loop {
            let read = src.read(&mut buf).map_err(|e| e.to_string())?;
            if read == 0 {
                break;
            }
            zip.write_all(&buf[..read]).map_err(|e| e.to_string())?;
        }

        for (rel, path) in &media {
            let entry = format!("media/{}", rel);
            let hash = write_file_entry(&mut zip, entry, path)?;
            media_hashes.insert(rel.clone(), hash);
        }

        for name in CONFIG_FILES {
            let path = paths.data_dir.join(name);
            if path.is_file() {
                let entry = format!("config/{}", name);
                let hash = write_file_entry(&mut zip, entry.clone(), &path)?;
                config_files.push(entry);
                config_hashes.insert((*name).to_string(), hash);
            }
        }

        let created_at = printing::utc_now_rfc3339();
        let manifest = BackupManifest {
            format: FORMAT_ID.to_string(),
            format_version: FORMAT_VERSION,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            schema_version,
            created_at: created_at.clone(),
            source_platform: source_platform.to_string(),
            database_file: DB_ENTRY.to_string(),
            database_sha256: db_sha256,
            table_counts: counts.clone(),
            media_files: media_hashes,
            config_files,
            config_hashes,
        };
        let manifest_json = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
        write_entry(&mut zip, MANIFEST_ENTRY, &manifest_json)?;
        zip.finish().map_err(|e| e.to_string())?;
        let meta = fs::metadata(dest).map_err(|e| e.to_string())?;
        Ok(BackupSummary {
            path: dest.to_string_lossy().to_string(),
            size_bytes: meta.len(),
            created_at,
            source_platform: source_platform.to_string(),
            schema_version,
            media_files: manifest.media_files.len(),
            table_counts: counts,
        })
    })();
    let _ = fs::remove_file(&snapshot);
    if result.is_err() {
        let _ = fs::remove_file(dest);
    }
    result
}

pub fn normalize_entry_path(raw: &str) -> Result<String, String> {
    if raw.is_empty()
        || raw.starts_with('/')
        || raw.contains('\\')
        || raw.contains(':')
        || raw.ends_with('/')
    {
        return Err(format!("unsafe backup entry path: {}", raw));
    }
    let path = Path::new(raw);
    for component in path.components() {
        match component {
            Component::Normal(_) => {}
            _ => return Err(format!("unsafe backup entry path: {}", raw)),
        }
    }
    Ok(path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/"))
}

fn validate_manifest(manifest: &BackupManifest) -> Result<(), String> {
    if manifest.format != FORMAT_ID {
        return Err("unrecognized backup format (not a Mini Mart POS backup)".into());
    }
    if manifest.format_version == 0 || manifest.format_version > FORMAT_VERSION {
        return Err(format!(
            "unsupported backup format version {} (this app supports up to {})",
            manifest.format_version, FORMAT_VERSION
        ));
    }
    if manifest.schema_version > db::current_schema_version() {
        return Err(format!(
            "backup database schema version {} is newer than this app version {}; update the app before restoring",
            manifest.schema_version,
            db::current_schema_version()
        ));
    }
    if manifest.database_file != DB_ENTRY {
        return Err("backup manifest references an unexpected database path".into());
    }
    if manifest.created_at.is_empty() || manifest.source_platform.is_empty() {
        return Err("backup manifest is missing required metadata".into());
    }
    Ok(())
}

pub fn validate_and_extract(
    zip_path: &Path,
    staging: &Path,
) -> Result<(BackupManifest, usize), String> {
    if !zip_path.is_file() {
        return Err("backup file not found".into());
    }
    if staging.exists() {
        fs::remove_dir_all(staging).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(staging).map_err(|e| e.to_string())?;

    let mut archive = ZipArchive::new(BufReader::new(
        File::open(zip_path).map_err(|e| e.to_string())?,
    ))
    .map_err(|e| format!("invalid or corrupted ZIP backup: {}", e))?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err("backup contains too many files".into());
    }

    let manifest: BackupManifest = {
        let mut entry = archive.by_name(MANIFEST_ENTRY).map_err(|_| {
            "backup is missing manifest.json; not a Mini Mart POS backup".to_string()
        })?;
        let mut text = String::new();
        entry
            .read_to_string(&mut text)
            .map_err(|e| format!("corrupted backup manifest: {}", e))?;
        serde_json::from_str(&text).map_err(|e| format!("invalid backup manifest: {}", e))?
    };
    validate_manifest(&manifest)?;

    let mut seen_db = false;
    let mut seen_media = 0usize;
    let mut total_bytes = 0u64;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| format!("corrupted ZIP entry at index {}: {}", index, e))?;
        if (entry.unix_mode().unwrap_or(0) & 0o170000) == 0o120000 {
            return Err("backup contains a symbolic link, which is not allowed".into());
        }
        let name = if entry.name() == MANIFEST_ENTRY || entry.name() == DB_ENTRY {
            entry.name().to_string()
        } else {
            normalize_entry_path(entry.name())?
        };
        let mut bytes = Vec::with_capacity(entry.size() as usize);
        let read = entry
            .read_to_end(&mut bytes)
            .map_err(|e| format!("corrupted ZIP entry {}: {}", name, e))?;
        total_bytes = total_bytes
            .checked_add(read as u64)
            .ok_or_else(|| "backup exceeds maximum size".to_string())?;
        if total_bytes > MAX_UNCOMPRESSED_BYTES {
            return Err("backup exceeds maximum size".into());
        }
        let hash = sha256_bytes(&bytes);
        let expected = if name == DB_ENTRY {
            Some(manifest.database_sha256.as_str())
        } else if let Some(rel) = name.strip_prefix("media/") {
            manifest.media_files.get(rel).map(|s| s.as_str())
        } else if let Some(rel) = name.strip_prefix("config/") {
            manifest.config_hashes.get(rel).map(|s| s.as_str())
        } else {
            None
        };
        if let Some(expected) = expected {
            if expected != hash {
                return Err(format!("backup file {} failed checksum validation", name));
            }
        }
        let out = staging.join(&name);
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&out, &bytes).map_err(|e| e.to_string())?;
        if name == DB_ENTRY {
            seen_db = true;
        } else if name.starts_with("media/") {
            seen_media += 1;
        }
    }

    if !seen_db {
        return Err("backup is missing the SQLite database".into());
    }
    if seen_media != manifest.media_files.len() {
        return Err("backup is missing product images listed in its manifest".into());
    }
    let db_file = staging.join(DB_ENTRY);
    db::integrity_check(&db_file)?;
    Ok((manifest, seen_media))
}

fn merge_printer_config(
    paths: &BackupPaths,
    staged: &Path,
    source_platform: &str,
    current_platform: &str,
    current: &printing::PrinterConfig,
) -> Result<(), String> {
    let staged_config: printing::PrinterConfig = match fs::read_to_string(staged) {
        Ok(text) => serde_json::from_str::<printing::PrinterConfig>(&text)
            .unwrap_or_default()
            .sanitized(),
        Err(_) => return Ok(()),
    };
    let has_hardware = !current.default_printer_name.is_empty()
        || !current.printer_identifier.is_empty()
        || !current.bluetooth_address.is_empty()
        || !current.com_port.is_empty();
    let mut merged = if source_platform == current_platform && !has_hardware {
        staged_config
    } else {
        printing::PrinterConfig {
            paper_width_mm: staged_config.paper_width_mm,
            print_density: staged_config.print_density,
            code_page: staged_config.code_page,
            copies: staged_config.copies,
            print_logo: staged_config.print_logo,
            logo_width_percent: staged_config.logo_width_percent,
            show_store_info: staged_config.show_store_info,
            show_cashier: staged_config.show_cashier,
            show_customer: staged_config.show_customer,
            show_barcode: staged_config.show_barcode,
            show_qr: staged_config.show_qr,
            receipt_footer: staged_config.receipt_footer,
            auto_print_after_sale: staged_config.auto_print_after_sale,
            encoding_strategy: staged_config.encoding_strategy,
            ..current.clone()
        }
    };
    merged.last_error.clear();
    printing::save_config(&paths.data_dir, merged)?;
    Ok(())
}

fn copy_dir_contents(src: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let target = dest.join(entry.file_name());
        let meta = entry.metadata().map_err(|e| e.to_string())?;
        if meta.is_dir() {
            copy_dir_contents(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn restore_zip(
    paths: &BackupPaths,
    zip_path: &Path,
    current_platform: &str,
) -> Result<RestoreSummary, String> {
    fs::create_dir_all(&paths.backup_dir).map_err(|e| e.to_string())?;
    let stamp = current_unix_secs();
    let staging = paths
        .backup_dir
        .join(format!(".restore-stage-{}-{}", stamp, std::process::id()));
    let validated = validate_and_extract(zip_path, &staging);
    if validated.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    let (manifest, media_restored) = validated?;

    let safety_zip = paths
        .backup_dir
        .join(format!("before-restore-{}.zip", stamp));
    let safety_summary = create_zip(paths, &safety_zip, current_platform)?;
    let safety_sqlite = db::backup_db(&paths.db_path, &paths.backup_dir, "before-restore-zip")?;

    let old_media = paths
        .data_dir
        .join(format!("media.before-restore-{}", stamp));
    let local_printer_config = printing::load_config(&paths.data_dir);
    let mut moved_configs: Vec<(PathBuf, PathBuf)> = Vec::new();
    for name in CONFIG_FILES {
        let src = paths.data_dir.join(name);
        if src.exists() {
            let dest = paths
                .data_dir
                .join(format!("{}.before-restore-{}", name, stamp));
            fs::rename(&src, &dest).map_err(|e| e.to_string())?;
            moved_configs.push((dest, src));
        }
    }

    api::suspend()?;
    let swap = (|| -> Result<(), String> {
        if paths.media_dir.exists() {
            fs::rename(&paths.media_dir, &old_media).map_err(|e| e.to_string())?;
        }
        let staged_media = staging.join("media");
        if staged_media.exists() {
            copy_dir_contents(&staged_media, &paths.media_dir)?;
        } else {
            fs::create_dir_all(&paths.media_dir).map_err(|e| e.to_string())?;
        }

        let incoming = paths.backup_dir.join(format!(
            "restore-incoming-{}-{}.sqlite",
            stamp,
            std::process::id()
        ));
        fs::copy(staging.join(DB_ENTRY), &incoming).map_err(|e| e.to_string())?;
        let db_result = db::restore_db(&incoming, &paths.db_path, &paths.backup_dir);
        let _ = fs::remove_file(&incoming);
        db_result?;

        for name in CONFIG_FILES {
            let staged_config = staging.join("config").join(name);
            if !staged_config.is_file() {
                continue;
            }
            if *name == "printer-settings.json" {
                merge_printer_config(
                    paths,
                    &staged_config,
                    &manifest.source_platform,
                    current_platform,
                    &local_printer_config,
                )?;
            } else {
                fs::copy(&staged_config, paths.data_dir.join(name)).map_err(|e| e.to_string())?;
            }
        }

        let conn = db::initialize(&paths.db_path, &paths.backup_dir)?;
        api::resume(conn, paths.media_dir.clone())
    })();

    if let Err(err) = swap {
        let _ = db::restore_db(&safety_sqlite, &paths.db_path, &paths.backup_dir);
        if paths.media_dir.exists() {
            let _ = fs::remove_dir_all(&paths.media_dir);
        }
        if old_media.exists() {
            let _ = fs::rename(&old_media, &paths.media_dir);
        }
        for (backup, dest) in &moved_configs {
            let _ = fs::copy(backup, dest);
        }
        if let Ok(conn) = db::open_connection(&paths.db_path) {
            let _ = api::resume(conn, paths.media_dir.clone());
        }
        let _ = fs::remove_dir_all(&staging);
        return Err(format!(
            "Restore failed ({}) and previous data was restored automatically",
            err
        ));
    }

    let _ = fs::remove_dir_all(&staging);
    let _ = fs::remove_dir_all(&old_media);
    for (backup, _) in &moved_configs {
        let _ = fs::remove_file(backup);
    }
    Ok(RestoreSummary {
        created_at: manifest.created_at,
        source_platform: manifest.source_platform,
        media_restored,
        safety_backup: safety_summary.path,
        table_counts: manifest.table_counts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TestPaths(PathBuf);

    impl TestPaths {
        fn new() -> Self {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "mini-mart-backup-test-{}-{}",
                std::process::id(),
                n
            ));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            let data_dir = root.join("data");
            let media_dir = data_dir.join("media").join("products");
            let backup_dir = data_dir.join("backups");
            fs::create_dir_all(&media_dir).unwrap();
            fs::create_dir_all(&backup_dir).unwrap();
            let db_path = data_dir.join("mini-mart-pos.sqlite");
            let _conn = db::initialize(&db_path, &backup_dir).unwrap();
            Self(root)
        }

        fn paths(&self) -> BackupPaths {
            BackupPaths {
                data_dir: self.0.join("data"),
                db_path: self.0.join("data").join("mini-mart-pos.sqlite"),
                media_dir: self.0.join("data").join("media"),
                backup_dir: self.0.join("data").join("backups"),
            }
        }
    }

    impl Drop for TestPaths {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn insert_product_and_image(paths: &BackupPaths, name: &str, image: &[u8]) {
        let conn = rusqlite::Connection::open(&paths.db_path).unwrap();
        conn.execute(
            "INSERT INTO categories (id, name, slug, is_active, created_at, updated_at) VALUES (1, 'Drinks', 'drinks', 1, '2026-01-01', '2026-01-01')",
            [],
        )
        .ok();
        conn.execute(
            "INSERT INTO units (id, name, is_active, created_at, updated_at) VALUES (1, 'Piece', 1, '2026-01-01', '2026-01-01')",
            [],
        )
        .ok();
        conn.execute(
            "INSERT INTO products (category_id, unit_id, name, sku, barcode, image_path, selling_price, purchase_price, stock, is_active, created_at, updated_at) VALUES (1, 1, ?1, ?2, ?3, ?4, 1200, 800, 5, 1, '2026-01-01', '2026-01-01')",
            rusqlite::params![name, format!("SKU-{}", name), format!("BAR-{}", name), format!("products/{}", name)],
        )
        .unwrap();
        let img_dir = paths.media_dir.join("products");
        fs::create_dir_all(&img_dir).unwrap();
        fs::write(img_dir.join(name), image).unwrap();
    }

    fn product_count(paths: &BackupPaths) -> u64 {
        let conn = rusqlite::Connection::open(&paths.db_path).unwrap();
        conn.query_row("SELECT COUNT(*) FROM products", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn zip_round_trip_preserves_records_images_and_metadata() {
        let env = TestPaths::new();
        let paths = env.paths();
        let image = b"\x89PNG\r\n\x1a\nFAKE-PRODUCT-IMAGE";
        insert_product_and_image(&paths, "coffee.png", image);
        printing::save_config(
            &paths.data_dir,
            printing::PrinterConfig {
                paper_width_mm: 58,
                receipt_footer: "Thank you".into(),
                ..printing::load_config(&paths.data_dir)
            },
        )
        .unwrap();
        let before = table_counts(&paths.db_path).unwrap();
        let zip_path = paths.backup_dir.join("export-test.zip");
        let summary = create_zip(&paths, &zip_path, "windows").unwrap();
        assert_eq!(summary.source_platform, "windows");
        assert_eq!(summary.schema_version, db::current_schema_version());
        assert_eq!(summary.media_files, 1);
        assert!(!summary.created_at.is_empty());

        fs::remove_dir_all(&paths.media_dir).unwrap();
        fs::create_dir_all(&paths.media_dir).unwrap();
        let conn = rusqlite::Connection::open(&paths.db_path).unwrap();
        conn.execute("DELETE FROM products", []).unwrap();
        drop(conn);

        let result = restore_zip(&paths, &zip_path, "android").unwrap();
        assert_eq!(result.source_platform, "windows");
        assert_eq!(result.media_restored, 1);
        assert_eq!(table_counts(&paths.db_path).unwrap(), before);
        assert_eq!(product_count(&paths), *before.get("products").unwrap());
        assert_eq!(
            fs::read(paths.media_dir.join("products").join("coffee.png")).unwrap(),
            image
        );
        let config = printing::load_config(&paths.data_dir);
        assert_eq!(config.paper_width_mm, 58);
        assert_eq!(config.receipt_footer, "Thank you");
        assert!(fs::read_dir(&paths.backup_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e
                .file_name()
                .to_string_lossy()
                .starts_with("before-restore-")));
    }

    #[test]
    fn corrupted_zip_and_wrong_manifest_are_rejected_without_deleting_data() {
        let env = TestPaths::new();
        let paths = env.paths();
        insert_product_and_image(&paths, "tea.png", b"TEA-IMAGE");
        let count_before = product_count(&paths);
        let corrupt = paths.backup_dir.join("corrupt.zip");
        fs::write(&corrupt, b"not a zip file at all").unwrap();
        assert!(restore_zip(&paths, &corrupt, "windows").is_err());
        assert_eq!(product_count(&paths), count_before);

        let valid = paths.backup_dir.join("valid.zip");
        create_zip(&paths, &valid, "windows").unwrap();
        let mut flipped = fs::read(&valid).unwrap();
        let pos = flipped.len() / 2;
        flipped[pos] ^= 0xFF;
        let tampered = paths.backup_dir.join("tampered.zip");
        fs::write(&tampered, flipped).unwrap();
        assert!(restore_zip(&paths, &tampered, "android").is_err());
        assert_eq!(product_count(&paths), count_before);
        assert!(fs::read(paths.media_dir.join("products").join("tea.png")).is_ok());
    }

    #[test]
    fn hardware_printer_config_is_not_blindly_overwritten_across_platforms() {
        let env = TestPaths::new();
        let paths = env.paths();
        printing::save_config(
            &paths.data_dir,
            printing::PrinterConfig {
                default_printer_name: "Local Printer".into(),
                printer_identifier: "LOCAL-MAC".into(),
                bluetooth_address: "AA:BB:CC:DD:EE:FF".into(),
                paper_width_mm: 80,
                ..printing::load_config(&paths.data_dir)
            },
        )
        .unwrap();
        let source_env = TestPaths::new();
        let source = source_env.paths();
        printing::save_config(
            &source.data_dir,
            printing::PrinterConfig {
                default_printer_name: "Remote COM".into(),
                connection_type: printing::ConnectionType::Usb,
                printer_identifier: "COM9".into(),
                com_port: "COM9".into(),
                paper_width_mm: 58,
                show_qr: true,
                ..printing::load_config(&source.data_dir)
            },
        )
        .unwrap();
        let zip_path = paths.backup_dir.join("windows-export.zip");
        create_zip(&source, &zip_path, "windows").unwrap();
        restore_zip(&paths, &zip_path, "android").unwrap();
        let merged = printing::load_config(&paths.data_dir);
        assert_eq!(merged.printer_identifier, "LOCAL-MAC");
        assert_eq!(merged.bluetooth_address, "AA:BB:CC:DD:EE:FF");
        assert_eq!(merged.paper_width_mm, 58);
        assert!(merged.show_qr);
    }

    #[test]
    fn refuses_existing_export_destination() {
        let env = TestPaths::new();
        let paths = env.paths();
        let dest = paths.backup_dir.join("existing.zip");
        fs::write(&dest, b"keep me").unwrap();
        let err = create_zip(&paths, &dest, "windows").unwrap_err();
        assert!(err.contains("already exists"));
        assert_eq!(fs::read(&dest).unwrap(), b"keep me");
    }
}
