mod schema;
mod seed;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::diagnostics;
use rusqlite::Connection;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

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

pub fn backup_db(db_path: &Path, backup_dir: &Path, label: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(backup_dir).map_err(|e| e.to_string())?;
    let dest = backup_dir.join(format!("{}-{}.sqlite", label, now_secs()));
    let src = Connection::open(db_path).map_err(|e| e.to_string())?;
    let escaped = dest.to_string_lossy().replace('\'', "''");
    src.execute_batch(&format!("VACUUM INTO '{}';", escaped))
        .map_err(|e| e.to_string())?;
    Ok(dest)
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
        let _ = backup_db(db_path, backup_dir, "before-restore");
    }

    let temp = db_path.with_extension("sqlite.restore-tmp");
    fs::copy(&backup, &temp).map_err(|e| e.to_string())?;
    fs::rename(&temp, db_path).map_err(|e| e.to_string())?;

    let wal = db_path.with_file_name(format!("{}-wal", db_path.file_name().unwrap().to_string_lossy()));
    let shm = db_path.with_file_name(format!("{}-shm", db_path.file_name().unwrap().to_string_lossy()));
    let _ = fs::remove_file(wal);
    let _ = fs::remove_file(shm);
    Ok(())
}

pub fn initialize(db_path: &Path, backup_dir: &Path) -> Result<Connection, String> {
    let mut conn = open_connection(db_path)?;
    let pending = pending_migrations(&conn)?;
    if !pending.is_empty() {
        let _ = backup_db(db_path, backup_dir, "before-migration")?;
    }
    let migration_result = run_migrations(&mut conn);
    match &migration_result {
        Ok(applied) => diagnostics::log_migration(*applied, Ok(())),
        Err(e) => diagnostics::log_migration(0, Err(e.clone())),
    }
    migration_result?;
    let seed_result = seed::seed_if_empty(&mut conn);
    diagnostics::log_seed(seed_result.clone());
    seed_result?;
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
            .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| row.get(0))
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

        for dropped in ["roles", "role_user", "permission_role", "expenses", "expense_categories", "activity_logs"] {
            assert!(!table_exists(&conn, dropped), "unexpected table {}", dropped);
        }

        assert!(run_migrations(&mut conn).unwrap() == 0);
        assert!(seed::seed_if_empty(&mut conn).unwrap() == false);
    }

    #[test]
    fn seed_creates_admin_permissions_settings_and_catalog() {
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

        let shop_name: String = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'shop_name'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(shop_name, "Mini Mart");

        let products: i64 = conn
            .query_row("SELECT COUNT(*) FROM products", [], |row| row.get(0))
            .unwrap();
        let product_units: i64 = conn
            .query_row("SELECT COUNT(*) FROM product_units", [], |row| row.get(0))
            .unwrap();
        let openings: i64 = conn
            .query_row("SELECT COUNT(*) FROM stock_movements WHERE type = 'opening'", [], |row| row.get(0))
            .unwrap();
        let customers: i64 = conn
            .query_row("SELECT COUNT(*) FROM customers", [], |row| row.get(0))
            .unwrap();
        let ledgers: i64 = conn
            .query_row("SELECT COUNT(*) FROM customer_credit_ledgers WHERE type = 'opening'", [], |row| row.get(0))
            .unwrap();
        assert_eq!(products, 8);
        assert_eq!(product_units, 10);
        assert_eq!(openings, 8);
        assert_eq!(customers, 4);
        assert_eq!(ledgers, 2);
    }

    #[test]
    fn seed_does_not_overwrite_existing_data() {
        let dir = TestDir::new();
        let conn = initialize(&dir.db(), &dir.backups()).unwrap();
        conn.execute(
            "UPDATE settings SET value = 'My Shop' WHERE key = 'shop_name'",
            [],
        )
        .unwrap();
        drop(conn);

        let conn = initialize(&dir.db(), &dir.backups()).unwrap();
        let shop_name: String = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'shop_name'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(shop_name, "My Shop");
    }

    #[test]
    fn backup_and_restore_preserve_data_without_deleting_database() {
        let dir = TestDir::new();
        let conn = initialize(&dir.db(), &dir.backups()).unwrap();
        conn.execute("UPDATE settings SET value = 'Backup Copy' WHERE key = 'shop_name'", [])
            .unwrap();
        drop(conn);

        let backup = backup_db(&dir.db(), &dir.backups(), "manual").unwrap();
        assert!(backup.exists());

        let conn = open_connection(&dir.db()).unwrap();
        conn.execute("UPDATE settings SET value = 'Changed Later' WHERE key = 'shop_name'", [])
            .unwrap();
        drop(conn);

        restore_db(&backup, &dir.db(), &dir.backups()).unwrap();
        assert!(dir.db().exists());
        let conn = open_connection(&dir.db()).unwrap();
        let shop_name: String = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'shop_name'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(shop_name, "Backup Copy");
    }

    #[test]
    fn fresh_install_restart_upgrade_and_restore_preserve_data() {
        let dir = TestDir::new();
        {
            let conn = initialize(&dir.db(), &dir.backups()).unwrap();
            conn.execute("INSERT INTO categories (name, slug) VALUES ('Fresh Category', 'fresh-category')", [])
                .unwrap();
        }

        {
            let conn = initialize(&dir.db(), &dir.backups()).unwrap();
            assert!(pending_migrations(&conn).unwrap().is_empty());
            let count: i64 = conn
                .query_row("SELECT COUNT(*) FROM categories WHERE name = 'Fresh Category'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(count, 1);
            conn.execute("INSERT INTO categories (name, slug) VALUES ('After Restart', 'after-restart')", [])
                .unwrap();
        }

        let backup = backup_db(&dir.db(), &dir.backups(), "upgrade").unwrap();
        {
            let conn = open_connection(&dir.db()).unwrap();
            conn.execute("UPDATE settings SET value = 'Changed After Upgrade' WHERE key = 'shop_name'", [])
                .unwrap();
            conn.execute("DELETE FROM categories WHERE name = 'After Restart'", [])
                .unwrap();
        }

        restore_db(&backup, &dir.db(), &dir.backups()).unwrap();
        let conn = initialize(&dir.db(), &dir.backups()).unwrap();
        let shop: String = conn
            .query_row("SELECT value FROM settings WHERE key = 'shop_name'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(shop, "Mini Mart");
        let after_restart: i64 = conn
            .query_row("SELECT COUNT(*) FROM categories WHERE name = 'After Restart'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(after_restart, 1);
        assert!(fs::read_dir(&dir.backups())
            .unwrap()
            .any(|e| e.unwrap().file_name().to_string_lossy().starts_with("before-migration")));
        assert!(fs::read_dir(&dir.backups())
            .unwrap()
            .any(|e| e.unwrap().file_name().to_string_lossy().starts_with("before-restore")));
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
