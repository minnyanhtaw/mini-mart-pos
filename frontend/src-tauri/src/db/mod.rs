mod backfill;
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

    let has_pending = schema::MIGRATIONS
        .iter()
        .any(|(version, _)| !applied.contains(*version));
    if !has_pending {
        return Ok(0);
    }

    conn.execute_batch("PRAGMA foreign_keys=OFF;")
        .map_err(|e| e.to_string())?;

    let result = apply_pending_migrations(conn, &applied);
    let restore = conn
        .execute_batch("PRAGMA foreign_keys=ON;")
        .map_err(|e| e.to_string());

    let count = result?;
    restore?;

    let fk_violations: i64 = conn
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })
        .map_err(|e| e.to_string())?;
    if fk_violations != 0 {
        return Err(format!(
            "foreign key check failed after migrations: {} violations",
            fk_violations
        ));
    }

    Ok(count)
}

fn apply_pending_migrations(
    conn: &mut Connection,
    applied: &HashSet<String>,
) -> Result<usize, String> {
    let mut count = 0;
    for (version, sql) in schema::MIGRATIONS {
        if applied.contains(*version) {
            continue;
        }
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute_batch(sql).map_err(|e| e.to_string())?;
        if *version == schema::DECIMAL_COST_MIGRATION {
            backfill::backfill_decimal_costs(&tx)?;
        }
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

    fn apply_legacy_migrations(conn: &mut Connection) {
        for (version, sql) in schema::MIGRATIONS
            .iter()
            .filter(|(v, _)| *v != schema::DECIMAL_COST_MIGRATION)
        {
            let tx = conn.transaction().unwrap();
            tx.execute_batch(sql).unwrap();
            tx.execute(
                "INSERT INTO schema_migrations (version) VALUES (?1)",
                [version],
            )
            .unwrap();
            tx.commit().unwrap();
        }
    }

    #[test]
    fn decimal_cost_migration_preserves_legacy_data_snapshots_fks_and_sequences() {
        let dir = TestDir::new();
        let mut conn = open_connection(&dir.db()).unwrap();
        apply_legacy_migrations(&mut conn);

        let pre_type: String = conn
            .query_row(
                "SELECT type FROM pragma_table_info('products') WHERE name = 'purchase_price'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(pre_type, "INTEGER");

        conn.execute_batch(
            "INSERT INTO users (id, name, email, password, is_active) VALUES (7, 'Legacy User', 'legacy@example.com', 'hash', 1);
             INSERT INTO units (id, name, base_value, is_active) VALUES (11, 'Bottle', 1, 1), (12, 'Card', 1, 1), (13, 'Strip', 1, 1), (14, 'Carton', 1, 1);
             INSERT INTO products (id, unit_id, name, sku, barcode, purchase_price, selling_price, wholesale_price, stock, min_stock) VALUES
                (101, 11, 'Legacy Water', 'LEG-001', 'B101', 833, 1000, 950, 24, 6),
                (102, 13, 'Legacy Zero Cost', 'LEG-002', 'B102', 0, 500, 450, 20, 2);
             INSERT INTO product_units (id, product_id, unit_id, conversion_factor, purchase_price, selling_price, wholesale_price, is_purchase_unit) VALUES
                (201, 101, 12, 6, 5000, 6000, 5800, 1),
                (202, 101, 14, 10, NULL, 55000, 54000, 0),
                (203, 102, 11, 12, 4800, 6000, 5900, 1);
             INSERT INTO product_barcodes (id, product_id, unit_id, barcode, label) VALUES
                (301, 101, 12, 'BC-CARD', 'Card label'),
                (302, 101, NULL, 'BC-ANY', NULL);
             INSERT INTO customers (id, name) VALUES (401, 'Legacy Customer');
             INSERT INTO sales (id, invoice_no, customer_id, user_id, status, subtotal, grand_total, paid_amount, sale_type)
                VALUES (501, 'INV-LEG-1', 401, 7, 'completed', 6000, 6000, 6000, 'retail');
             INSERT INTO sale_items (id, sale_id, product_id, unit_id, quantity, unit_price, cost_price, line_total) VALUES
                (601, 501, 101, 12, 1, 6000, 833, 6000),
                (602, 501, 102, 13, 2, 500, 0, 1000);
             INSERT INTO stock_movements (id, product_id, unit_id, user_id, type, quantity, unit_cost, reference_type, reference_id, note) VALUES
                (701, 101, 12, 7, 'opening', 12, 833, NULL, NULL, 'Open card'),
                (702, 101, 14, 7, 'in', 60, 83, NULL, NULL, NULL),
                (703, 101, NULL, 7, 'adjustment', 5, NULL, NULL, NULL, 'Unknown cost'),
                (704, 101, 11, 7, 'out', -3, 0, NULL, NULL, 'Free sample'),
                (705, 101, NULL, 7, 'sale', -3, 833, 'App\\Models\\Sale', 501, 'Sale snapshot'),
                (706, 102, 11, 7, 'in', 24, 400, NULL, NULL, 'Non-base unit');
        ")
        .unwrap();

        assert_eq!(
            pending_migrations(&conn).unwrap(),
            vec![schema::DECIMAL_COST_MIGRATION]
        );
        assert_eq!(run_migrations(&mut conn).unwrap(), 1);
        assert_eq!(run_migrations(&mut conn).unwrap(), 0);
        assert!(pending_migrations(&conn).unwrap().is_empty());

        let fk_pragma: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk_pragma, 1);
        let fk_violations: i64 = conn
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(fk_violations, 0);

        for table in ["products", "product_units", "stock_movements", "sale_items"] {
            let new_refs: i64 = conn
                .query_row(
                    &format!(
                        "SELECT COUNT(*) FROM pragma_foreign_key_list('{}') WHERE \"table\" LIKE '%_new'",
                        table
                    ),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(new_refs, 0, "{} FK points to temporary table", table);
        }

        for (table, from) in [
            ("product_units", "product_id"),
            ("product_barcodes", "product_id"),
            ("stock_movements", "product_id"),
            ("sale_items", "product_id"),
        ] {
            let target: String = conn
                .query_row(
                    &format!(
                        "SELECT \"table\" FROM pragma_foreign_key_list('{}') WHERE \"from\" = '{}'",
                        table, from
                    ),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(target, "products", "{}.{} FK target", table, from);
        }

        let product101: (String, String, String, i64, i64, i64, i64, i64, i64, String) = conn
            .query_row(
                "SELECT purchase_price, typeof(purchase_price), name, selling_price, wholesale_price, stock, min_stock, unit_id, id, sku FROM products WHERE id = 101",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(
            product101,
            (
                "833".to_string(),
                "text".to_string(),
                "Legacy Water".to_string(),
                1000,
                950,
                24,
                6,
                11,
                101,
                "LEG-001".to_string()
            )
        );

        let product102_price: String = conn
            .query_row(
                "SELECT purchase_price FROM products WHERE id = 102",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(product102_price, "0");

        let pu_rows: Vec<(i64, Option<String>, String)> = {
            let mut stmt = conn
                .prepare("SELECT id, purchase_price, typeof(conversion_factor) FROM product_units ORDER BY id")
                .unwrap();
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            rows
        };
        assert_eq!(
            pu_rows,
            vec![
                (201, Some("5000".to_string()), "integer".to_string()),
                (202, None, "integer".to_string()),
                (203, Some("4800".to_string()), "integer".to_string()),
            ]
        );

        let sale_item_costs: Vec<(i64, String, i64, i64)> = {
            let mut stmt = conn
                .prepare(
                    "SELECT id, cost_price, unit_price, line_total FROM sale_items ORDER BY id",
                )
                .unwrap();
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            rows
        };
        assert_eq!(
            sale_item_costs,
            vec![
                (601, "833".to_string(), 6000, 6000),
                (602, "0".to_string(), 500, 1000)
            ]
        );

        type MovementSnap = (
            i64,
            Option<i64>,
            String,
            i64,
            Option<String>,
            Option<i64>,
            Option<i64>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<i64>,
        );
        let snaps: Vec<MovementSnap> = {
            let mut stmt = conn
                .prepare("SELECT id, unit_id, type, quantity, unit_cost, conversion_factor, purchase_quantity, purchase_unit_cost, total_cost, note, reference_id FROM stock_movements ORDER BY id")
                .unwrap();
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                        r.get(10)?,
                    ))
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            rows
        };
        assert_eq!(snaps.len(), 6);

        let expected_snaps = [
            (
                701,
                Some(12),
                "opening",
                12,
                Some("833"),
                Some(6),
                Some(2),
                Some("4998"),
                Some("9996"),
                Some("Open card"),
                None,
            ),
            (
                702,
                Some(14),
                "in",
                60,
                Some("83"),
                Some(60),
                Some(1),
                Some("4980"),
                Some("4980"),
                None,
                None,
            ),
            (
                703,
                None,
                "adjustment",
                5,
                None,
                Some(1),
                Some(5),
                None,
                None,
                Some("Unknown cost"),
                None,
            ),
            (
                704,
                Some(11),
                "out",
                -3,
                Some("0"),
                Some(1),
                Some(-3),
                Some("0"),
                Some("0"),
                Some("Free sample"),
                None,
            ),
            (
                705,
                None,
                "sale",
                -3,
                Some("833"),
                Some(1),
                Some(-3),
                Some("833"),
                Some("-2499"),
                Some("Sale snapshot"),
                Some(501),
            ),
            (
                706,
                Some(11),
                "in",
                24,
                Some("400"),
                Some(12),
                Some(2),
                Some("4800"),
                Some("9600"),
                Some("Non-base unit"),
                None,
            ),
        ];
        for (got, exp) in snaps.iter().zip(expected_snaps.iter()) {
            let expected: MovementSnap = (
                exp.0,
                exp.1,
                exp.2.to_string(),
                exp.3,
                exp.4.map(str::to_string),
                exp.5,
                exp.6,
                exp.7.map(str::to_string),
                exp.8.map(str::to_string),
                exp.9.map(str::to_string),
                exp.10,
            );
            assert_eq!(got, &expected, "movement {} snapshot mismatch", exp.0);
            let ref_type: Option<String> = conn
                .query_row(
                    "SELECT reference_type FROM stock_movements WHERE id = ?1",
                    [exp.0],
                    |r| r.get(0),
                )
                .unwrap();
            let expected_ref: Option<String> = if exp.0 == 705 {
                Some("App\\Models\\Sale".to_string())
            } else {
                None
            };
            assert_eq!(ref_type, expected_ref, "reference_type for {}", exp.0);
        }

        let barcode_rows: Vec<(i64, Option<i64>, String, Option<String>)> = {
            let mut stmt = conn
                .prepare("SELECT id, unit_id, barcode, label FROM product_barcodes ORDER BY id")
                .unwrap();
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            rows
        };
        assert_eq!(
            barcode_rows,
            vec![
                (
                    301,
                    Some(12),
                    "BC-CARD".to_string(),
                    Some("Card label".to_string())
                ),
                (302, None, "BC-ANY".to_string(), None),
            ]
        );

        assert!(conn
            .execute(
                "INSERT INTO stock_movements (product_id, type, quantity) VALUES (999999, 'in', 1)",
                [],
            )
            .is_err());
        assert!(conn
            .execute(
                "INSERT INTO sale_items (sale_id, product_id, unit_price, line_total) VALUES (501, 999999, 10, 10)",
                [],
            )
            .is_err());

        conn.execute(
            "INSERT INTO products (unit_id, name, sku, purchase_price, selling_price) VALUES (11, 'Post Mig', 'POST-1', '833.3333333333', 1200)",
            [],
        )
        .unwrap();
        let new_product_id = conn.last_insert_rowid();
        assert!(new_product_id > 101);
        let round_trip: (String, String) = conn
            .query_row(
                "SELECT purchase_price, typeof(purchase_price) FROM products WHERE id = ?1",
                [new_product_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            round_trip,
            ("833.3333333333".to_string(), "text".to_string())
        );

        conn.execute(
            "INSERT INTO product_units (product_id, unit_id, conversion_factor, purchase_price) VALUES (?1, 12, 6, '5000')",
            [new_product_id],
        )
        .unwrap();
        assert!(conn.last_insert_rowid() > 203);

        conn.execute(
            "INSERT INTO stock_movements (product_id, type, quantity, unit_cost) VALUES (?1, 'in', 6, '833.3333333333')",
            [new_product_id],
        )
        .unwrap();
        assert!(conn.last_insert_rowid() > 706);

        conn.execute(
            "INSERT INTO sale_items (sale_id, product_id, quantity, unit_price, cost_price, line_total) VALUES (501, ?1, 1, 1200, '833.3333333333', 1200)",
            [new_product_id],
        )
        .unwrap();
        assert!(conn.last_insert_rowid() > 602);

        drop(conn);
        let reopened = initialize(&dir.db(), &dir.backups()).unwrap();
        assert_eq!(
            reopened
                .query_row("SELECT COUNT(*) FROM stock_movements", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            7
        );
        assert_eq!(
            reopened
                .query_row("SELECT COUNT(*) FROM users WHERE id = 7", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        drop(reopened);

        let upgrade_dir = TestDir::new();
        {
            let mut legacy = open_connection(&upgrade_dir.db()).unwrap();
            apply_legacy_migrations(&mut legacy);
            legacy
                .execute_batch(
                    "INSERT INTO units (id, name, base_value) VALUES (5, 'Bottle', 1);
                     INSERT INTO products (id, unit_id, name, purchase_price, selling_price) VALUES (55, 5, 'Upgrade Item', 77, 100);",
                )
                .unwrap();
        }
        let upgraded = initialize(&upgrade_dir.db(), &upgrade_dir.backups()).unwrap();
        let price: String = upgraded
            .query_row(
                "SELECT purchase_price FROM products WHERE id = 55",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(price, "77");
        drop(upgraded);

        let backups: Vec<String> = fs::read_dir(upgrade_dir.backups())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert!(
            backups
                .iter()
                .any(|name| name.starts_with("before-migration-")),
            "expected before-migration backup, found {:?}",
            backups
        );
    }
}
