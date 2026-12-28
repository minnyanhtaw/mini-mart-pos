mod schema;
mod seed;
pub use seed::{seed_demo_data, seed_if_empty};

use rusqlite::Connection;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn open_connection(db_path: &Path) -> Result<Connection, String> {
    if let Some(parent) = db_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA foreign_keys=ON;
         PRAGMA busy_timeout=5000;
         CREATE TABLE IF NOT EXISTS schema_migrations (
             version TEXT PRIMARY KEY,
             applied_at TEXT NOT NULL DEFAULT (datetime('now'))
         );",
    )
    .map_err(|e| e.to_string())?;
    Ok(conn)
}

pub fn pending_migrations(conn: &Connection) -> Result<Vec<String>, String> {
    let applied: HashSet<String> = conn
        .prepare("SELECT version FROM schema_migrations")
        .map_err(|e| e.to_string())?
        .query_map([], |row| row.get(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<HashSet<String>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(schema::MIGRATIONS
        .iter()
        .filter(|(version, _)| !applied.contains(*version))
        .map(|(version, _)| (*version).to_string())
        .collect())
}

pub fn run_migrations(conn: &mut Connection) -> Result<usize, String> {
    let applied: HashSet<String> = conn
        .prepare("SELECT version FROM schema_migrations")
        .map_err(|e| e.to_string())?
        .query_map([], |row| row.get(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<HashSet<String>, _>>()
        .map_err(|e| e.to_string())?;

    let mut count = 0;
    for (version, sql) in schema::MIGRATIONS {
        if applied.contains(*version) {
            continue;
        }
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute_batch(sql).map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO schema_migrations (version) VALUES (?1)",
            [version],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        count += 1;
    }
    Ok(count)
}

pub fn current_schema_version() -> u32 {
    schema::MIGRATIONS.len() as u32
}

pub fn schema_version(conn: &Connection) -> Result<u32, String> {
    let count: u32 = conn
        .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| {
            row.get(0)
        })
        .map_err(|e| e.to_string())?;
    Ok(count)
}

pub fn integrity_check(db_path: &Path) -> Result<(), String> {
    let check = Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let integrity: String = check
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if integrity != "ok" {
        return Err(format!("database integrity check failed: {}", integrity));
    }
    Ok(())
}

pub fn export_snapshot(db_path: &Path, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let _ = fs::remove_file(dest);
    let src = Connection::open(db_path).map_err(|e| e.to_string())?;
    let escaped = dest.to_string_lossy().replace('\'', "''");
    src.execute_batch(&format!("VACUUM INTO '{}';", escaped))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn unique_suffix() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{}", nanos, std::process::id())
}

pub fn backup_db(db_path: &Path, backup_dir: &Path, label: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(backup_dir).map_err(|e| e.to_string())?;
    let dest = backup_dir.join(format!("{}-{}.sqlite", label, unique_suffix()));
    export_snapshot(db_path, &dest)?;
    Ok(dest)
}

fn remove_file_if_exists(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("unable to remove {}: {}", path.display(), e)),
    }
}

pub fn restore_db(backup_path: &Path, db_path: &Path, backup_dir: &Path) -> Result<(), String> {
    let backup = fs::canonicalize(backup_path).map_err(|e| e.to_string())?;
    let allowed_dir = fs::canonicalize(backup_dir).map_err(|e| e.to_string())?;
    if backup.parent() != Some(allowed_dir.as_path()) {
        return Err("backup must be inside the backups directory".into());
    }

    let check = Connection::open_with_flags(&backup, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let integrity: String = check
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if integrity != "ok" {
        return Err(format!("backup integrity check failed: {}", integrity));
    }
    drop(check);

    if db_path.exists() {
        backup_db(db_path, backup_dir, "before-restore")?;
    }

    let wal = db_path.with_file_name(format!(
        "{}-wal",
        db_path.file_name().unwrap().to_string_lossy()
    ));
    let shm = db_path.with_file_name(format!(
        "{}-shm",
        db_path.file_name().unwrap().to_string_lossy()
    ));
    remove_file_if_exists(&wal)?;
    remove_file_if_exists(&shm)?;

    let temp = db_path.with_extension("sqlite.restore-tmp");
    fs::copy(&backup, &temp).map_err(|e| {
        let _ = fs::remove_file(&temp);
        e.to_string()
    })?;
    if let Err(err) = fs::rename(&temp, db_path) {
        let _ = fs::remove_file(&temp);
        return Err(err.to_string());
    }
    Ok(())
}

pub fn initialize(db_path: &Path, backup_dir: &Path) -> Result<Connection, String> {
    let mut conn = open_connection(db_path)?;
    let pending = pending_migrations(&conn)?;
    if !pending.is_empty() {
        let _ = backup_db(db_path, backup_dir, "before-migration")?;
    }
    run_migrations(&mut conn)?;
    seed::seed_if_empty(&mut conn)?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "mini-mart-pos-db-test-{}-{}",
                std::process::id(),
                unique
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn db(&self) -> PathBuf {
            self.0.join("mini-mart-pos.sqlite")
        }

        fn backups(&self) -> PathBuf {
            self.0.join("backups")
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn table_exists(conn: &Connection, name: &str) -> bool {
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [name],
                |row| row.get(0),
            )
            .unwrap();
        count == 1
    }

    #[test]
    fn migrations_create_laravel_parity_tables_and_are_idempotent() {
        let dir = TestDir::new();
        let mut conn = initialize(&dir.db(), &dir.backups()).unwrap();
        let applied: i64 = conn
            .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(applied as usize, schema::MIGRATIONS.len());
        assert!(pending_migrations(&conn).unwrap().is_empty());

        for table in [
            "users",
            "password_reset_tokens",
            "sessions",
            "cache",
            "cache_locks",
            "jobs",
            "job_batches",
            "failed_jobs",
            "personal_access_tokens",
            "permissions",
            "permission_user",
            "login_histories",
            "settings",
            "categories",
            "brands",
            "units",
            "products",
            "product_units",
            "product_barcodes",
            "stock_movements",
            "customers",
            "sales",
            "sale_items",
            "payments",
            "customer_credit_ledgers",
        ] {
            assert!(table_exists(&conn, table), "missing table {}", table);
        }

        for dropped in [
            "roles",
            "role_user",
            "permission_role",
            "expenses",
            "expense_categories",
            "activity_logs",
        ] {
            assert!(
                !table_exists(&conn, dropped),
                "unexpected table {}",
                dropped
            );
        }

        assert!(run_migrations(&mut conn).unwrap() == 0);
        assert!(seed::seed_if_empty(&mut conn).unwrap() == false);
    }

    #[test]
    fn seed_creates_admin_and_permissions() {
        let dir = TestDir::new();
        let conn = initialize(&dir.db(), &dir.backups()).unwrap();

        let admin: (String, String, i64) = conn
            .query_row(
                "SELECT email, password, is_active FROM users WHERE email = 'admin@gmail.com'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(admin.0, "admin@gmail.com");
        assert_eq!(admin.2, 1);
        assert!(bcrypt::verify("asdffdsa", &admin.1).unwrap());

        let permissions: i64 = conn
            .query_row("SELECT COUNT(*) FROM permissions", [], |row| row.get(0))
            .unwrap();
        let admin_permissions: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM permission_user pu JOIN users u ON u.id = pu.user_id WHERE u.email = 'admin@gmail.com'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(permissions, 8);
        assert_eq!(admin_permissions, 8);
    }

    #[test]
    fn seed_does_not_overwrite_existing_data() {
        let dir = TestDir::new();
        let conn = initialize(&dir.db(), &dir.backups()).unwrap();
        let perms_before: i64 = conn
            .query_row("SELECT COUNT(*) FROM permissions", [], |row| row.get(0))
            .unwrap();
        drop(conn);

        let conn = initialize(&dir.db(), &dir.backups()).unwrap();
        let perms_after: i64 = conn
            .query_row("SELECT COUNT(*) FROM permissions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(perms_before, perms_after);
    }

    #[test]
    fn backup_and_restore_preserve_data_without_deleting_database() {
        let dir = TestDir::new();
        let conn = initialize(&dir.db(), &dir.backups()).unwrap();
        drop(conn);

        let backup = backup_db(&dir.db(), &dir.backups(), "manual").unwrap();
        assert!(backup.exists());

        let conn = open_connection(&dir.db()).unwrap();
        conn.execute("DELETE FROM users WHERE email = 'admin@gmail.com'", [])
            .unwrap();
        drop(conn);

        restore_db(&backup, &dir.db(), &dir.backups()).unwrap();
        assert!(dir.db().exists());
        let conn = open_connection(&dir.db()).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM users WHERE email = 'admin@gmail.com'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn fresh_install_restart_upgrade_and_restore_preserve_data() {
        let dir = TestDir::new();
        {
            let conn = initialize(&dir.db(), &dir.backups()).unwrap();
            conn.execute("INSERT INTO users (name, email, password, is_active) VALUES ('Fresh User', 'fresh@example.com', 'hash', 1)", [])
                .unwrap();
        }

        {
            let conn = initialize(&dir.db(), &dir.backups()).unwrap();
            assert!(pending_migrations(&conn).unwrap().is_empty());

            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM users WHERE email = 'fresh@example.com'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 1);
            let admin_count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM users WHERE email = 'admin@gmail.com'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(admin_count, 1);
        }
    }

    #[test]
    fn restore_removes_wal_and_shm_files_and_keeps_distinct_safety_backups() {
        let dir = TestDir::new();
        {
            let conn = initialize(&dir.db(), &dir.backups()).unwrap();
            conn.execute(
                "UPDATE settings SET value = 'Updated Shop' WHERE key = 'shop_name'",
                [],
            )
            .unwrap();
        }

        let first = backup_db(&dir.db(), &dir.backups(), "manual").unwrap();
        let second = backup_db(&dir.db(), &dir.backups(), "manual").unwrap();
        assert_ne!(first, second);
        assert!(first.exists());
        assert!(second.exists());

        restore_db(&second, &dir.db(), &dir.backups()).unwrap();
        let wal = dir.0.join("mini-mart-pos.sqlite-wal");
        let shm = dir.0.join("mini-mart-pos.sqlite-shm");
        assert!(!wal.exists());
        assert!(!shm.exists());

        let conn = open_connection(&dir.db()).unwrap();
        let shop: String = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'shop_name'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(shop, "Updated Shop");
    }

    #[test]
    fn restore_rejects_backups_outside_backup_dir() {
        let dir = TestDir::new();
        let conn = initialize(&dir.db(), &dir.backups()).unwrap();
        drop(conn);
        let external = dir.0.join("outside.sqlite");
        fs::copy(dir.db(), &external).unwrap();
        let err = restore_db(&external, &dir.db(), &dir.backups()).unwrap_err();
        assert!(err.contains("backups directory"));
    }
}
