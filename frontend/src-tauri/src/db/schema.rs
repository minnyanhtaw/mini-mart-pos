pub const MIGRATIONS: &[(&str, &str)] = &[
    (
        "20261225000001_initial_auth_and_core",
        "CREATE TABLE IF NOT EXISTS users (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            email TEXT NOT NULL UNIQUE,
            phone TEXT NULL,
            email_verified_at TEXT NULL,
            password TEXT NOT NULL,
            is_active INTEGER NOT NULL DEFAULT 1,
            remember_token TEXT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS password_reset_tokens (
            email TEXT PRIMARY KEY,
            token TEXT NOT NULL,
            created_at TEXT NULL
        );
        CREATE TABLE IF NOT EXISTS sessions (
            id TEXT PRIMARY KEY,
            user_id INTEGER NULL,
            ip_address TEXT NULL,
            user_agent TEXT NULL,
            payload TEXT NOT NULL,
            last_activity INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS sessions_user_id_index ON sessions (user_id);
        CREATE INDEX IF NOT EXISTS sessions_last_activity_index ON sessions (last_activity);
        CREATE TABLE IF NOT EXISTS cache (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL,
            expiration INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS cache_expiration_index ON cache (expiration);
        CREATE TABLE IF NOT EXISTS cache_locks (
            key TEXT PRIMARY KEY,
            owner TEXT NOT NULL,
            expiration INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS cache_locks_expiration_index ON cache_locks (expiration);
        CREATE TABLE IF NOT EXISTS jobs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            queue TEXT NOT NULL,
            payload TEXT NOT NULL,
            attempts INTEGER NOT NULL,
            reserved_at INTEGER NULL,
            available_at INTEGER NOT NULL,
            created_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS jobs_queue_index ON jobs (queue);
        CREATE TABLE IF NOT EXISTS job_batches (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            total_jobs INTEGER NOT NULL,
            pending_jobs INTEGER NOT NULL,
            failed_jobs INTEGER NOT NULL,
            failed_job_ids TEXT NOT NULL,
            options TEXT NULL,
            cancelled_at INTEGER NULL,
            created_at INTEGER NOT NULL,
            finished_at INTEGER NULL
        );
        CREATE TABLE IF NOT EXISTS failed_jobs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            uuid TEXT NOT NULL UNIQUE,
            connection TEXT NOT NULL,
            queue TEXT NOT NULL,
            payload TEXT NOT NULL,
            exception TEXT NOT NULL,
            failed_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE INDEX IF NOT EXISTS failed_jobs_connection_queue_failed_at_index ON failed_jobs (connection, queue, failed_at);
        CREATE TABLE IF NOT EXISTS personal_access_tokens (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tokenable_type TEXT NOT NULL,
            tokenable_id INTEGER NOT NULL,
            name TEXT NOT NULL,
            token TEXT NOT NULL UNIQUE,
            abilities TEXT NULL,
            last_used_at TEXT NULL,
            expires_at TEXT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE INDEX IF NOT EXISTS personal_access_tokens_tokenable_index ON personal_access_tokens (tokenable_type, tokenable_id);
        CREATE INDEX IF NOT EXISTS personal_access_tokens_expires_at_index ON personal_access_tokens (expires_at);
        CREATE TABLE IF NOT EXISTS permissions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            slug TEXT NOT NULL UNIQUE,
            \"group\" TEXT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS permission_user (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            permission_id INTEGER NOT NULL REFERENCES permissions(id) ON DELETE CASCADE,
            user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now')),
            UNIQUE (permission_id, user_id)
        );
        CREATE TABLE IF NOT EXISTS login_histories (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            ip_address TEXT NULL,
            user_agent TEXT NULL,
            logged_in_at TEXT NOT NULL DEFAULT (datetime('now')),
            logged_out_at TEXT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS settings (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            key TEXT NOT NULL UNIQUE,
            value TEXT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );",
    ),
    (
        "20261225000002_catalog_and_inventory",
        "CREATE TABLE IF NOT EXISTS categories (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            updated_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            name TEXT NOT NULL,
            slug TEXT NOT NULL UNIQUE,
            description TEXT NULL,
            image_path TEXT NULL,
            is_active INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS brands (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            updated_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            name TEXT NOT NULL,
            slug TEXT NOT NULL UNIQUE,
            description TEXT NULL,
            logo_path TEXT NULL,
            is_active INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS units (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            updated_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            name TEXT NOT NULL,
            base_unit_id INTEGER NULL REFERENCES units(id) ON DELETE SET NULL,
            base_value INTEGER NOT NULL DEFAULT 1,
            is_active INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS products (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            updated_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            category_id INTEGER NULL REFERENCES categories(id) ON DELETE SET NULL,
            brand_id INTEGER NULL REFERENCES brands(id) ON DELETE SET NULL,
            unit_id INTEGER NOT NULL REFERENCES units(id),
            name TEXT NOT NULL,
            sku TEXT NULL UNIQUE,
            barcode TEXT NULL UNIQUE,
            image_path TEXT NULL,
            purchase_price INTEGER NOT NULL DEFAULT 0,
            selling_price INTEGER NOT NULL DEFAULT 0,
            wholesale_price INTEGER NOT NULL DEFAULT 0,
            stock INTEGER NOT NULL DEFAULT 0,
            min_stock INTEGER NOT NULL DEFAULT 0,
            is_active INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE INDEX IF NOT EXISTS products_name_barcode_sku_index ON products (name, barcode, sku);
        CREATE TABLE IF NOT EXISTS product_units (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            product_id INTEGER NOT NULL REFERENCES products(id) ON DELETE CASCADE,
            unit_id INTEGER NOT NULL REFERENCES units(id) ON DELETE CASCADE,
            conversion_factor INTEGER NOT NULL DEFAULT 1,
            purchase_price INTEGER NULL,
            selling_price INTEGER NULL,
            wholesale_price INTEGER NULL,
            is_purchase_unit INTEGER NOT NULL DEFAULT 0,
            is_sale_unit INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now')),
            UNIQUE (product_id, unit_id)
        );
        CREATE TABLE IF NOT EXISTS product_barcodes (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            product_id INTEGER NOT NULL REFERENCES products(id) ON DELETE CASCADE,
            unit_id INTEGER NULL REFERENCES units(id) ON DELETE SET NULL,
            barcode TEXT NOT NULL,
            label TEXT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now')),
            UNIQUE (product_id, barcode)
        );
        CREATE TABLE IF NOT EXISTS stock_movements (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            product_id INTEGER NOT NULL REFERENCES products(id) ON DELETE CASCADE,
            unit_id INTEGER NULL REFERENCES units(id) ON DELETE SET NULL,
            user_id INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            type TEXT NOT NULL,
            quantity INTEGER NOT NULL,
            unit_cost INTEGER NULL,
            reference_type TEXT NULL,
            reference_id INTEGER NULL,
            note TEXT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE INDEX IF NOT EXISTS stock_movements_product_type_index ON stock_movements (product_id, type);
        CREATE INDEX IF NOT EXISTS stock_movements_reference_index ON stock_movements (reference_type, reference_id);",
    ),
    (
        "20261225000003_sales_customers_and_ledgers",
        "CREATE TABLE IF NOT EXISTS customers (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            updated_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            name TEXT NOT NULL,
            phone TEXT NULL,
            email TEXT NULL,
            address TEXT NULL,
            loyalty_points INTEGER NOT NULL DEFAULT 0,
            discount_percent INTEGER NOT NULL DEFAULT 0,
            credit_limit INTEGER NOT NULL DEFAULT 0,
            outstanding_balance INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS sales (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            updated_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            invoice_no TEXT NOT NULL UNIQUE,
            customer_id INTEGER NULL REFERENCES customers(id) ON DELETE SET NULL,
            user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            status TEXT NOT NULL DEFAULT 'completed',
            subtotal INTEGER NOT NULL DEFAULT 0,
            discount_amount INTEGER NOT NULL DEFAULT 0,
            discount_type TEXT NULL,
            discount_value INTEGER NOT NULL DEFAULT 0,
            tax_amount INTEGER NOT NULL DEFAULT 0,
            grand_total INTEGER NOT NULL DEFAULT 0,
            paid_amount INTEGER NOT NULL DEFAULT 0,
            due_amount INTEGER NOT NULL DEFAULT 0,
            change_amount INTEGER NOT NULL DEFAULT 0,
            payment_status TEXT NOT NULL DEFAULT 'paid',
            note TEXT NULL,
            held_at TEXT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE INDEX IF NOT EXISTS sales_status_created_at_index ON sales (status, created_at);
        CREATE TABLE IF NOT EXISTS sale_items (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            sale_id INTEGER NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
            product_id INTEGER NOT NULL REFERENCES products(id) ON DELETE CASCADE,
            unit_id INTEGER NULL REFERENCES units(id) ON DELETE SET NULL,
            quantity INTEGER NOT NULL,
            unit_price INTEGER NOT NULL,
            cost_price INTEGER NOT NULL DEFAULT 0,
            discount_amount INTEGER NOT NULL DEFAULT 0,
            line_total INTEGER NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS payments (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            updated_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            sale_id INTEGER NULL REFERENCES sales(id) ON DELETE SET NULL,
            customer_id INTEGER NULL REFERENCES customers(id) ON DELETE SET NULL,
            user_id INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            amount INTEGER NOT NULL,
            method TEXT NOT NULL DEFAULT 'cash',
            reference TEXT NULL,
            type TEXT NOT NULL DEFAULT 'sale',
            note TEXT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS customer_credit_ledgers (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            customer_id INTEGER NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
            user_id INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            created_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            updated_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            type TEXT NOT NULL,
            amount INTEGER NOT NULL,
            balance_after INTEGER NOT NULL DEFAULT 0,
            reference_type TEXT NULL,
            reference_id INTEGER NULL,
            note TEXT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE INDEX IF NOT EXISTS customer_credit_ledgers_customer_created_at_index ON customer_credit_ledgers (customer_id, created_at);",
    ),
    (
        "20261229000001_add_sale_type_to_sales",
        "ALTER TABLE sales ADD COLUMN sale_type TEXT NOT NULL DEFAULT 'retail';",
    ),
    (
        "20261229000002_decimal_cost_precision",
        "CREATE TABLE products_new (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            updated_by INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            category_id INTEGER NULL REFERENCES categories(id) ON DELETE SET NULL,
            brand_id INTEGER NULL REFERENCES brands(id) ON DELETE SET NULL,
            unit_id INTEGER NOT NULL REFERENCES units(id),
            name TEXT NOT NULL,
            sku TEXT NULL UNIQUE,
            barcode TEXT NULL UNIQUE,
            image_path TEXT NULL,
            purchase_price TEXT NOT NULL DEFAULT '0',
            selling_price INTEGER NOT NULL DEFAULT 0,
            wholesale_price INTEGER NOT NULL DEFAULT 0,
            stock INTEGER NOT NULL DEFAULT 0,
            min_stock INTEGER NOT NULL DEFAULT 0,
            is_active INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        INSERT INTO products_new (id, created_by, updated_by, category_id, brand_id, unit_id, name, sku, barcode, image_path, purchase_price, selling_price, wholesale_price, stock, min_stock, is_active, created_at, updated_at)
        SELECT id, created_by, updated_by, category_id, brand_id, unit_id, name, sku, barcode, image_path, CAST(purchase_price AS TEXT), selling_price, wholesale_price, stock, min_stock, is_active, created_at, updated_at FROM products;
        DROP TABLE products;
        ALTER TABLE products_new RENAME TO products;
        CREATE INDEX products_name_barcode_sku_index ON products (name, barcode, sku);
        CREATE TABLE product_units_new (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            product_id INTEGER NOT NULL REFERENCES products(id) ON DELETE CASCADE,
            unit_id INTEGER NOT NULL REFERENCES units(id) ON DELETE CASCADE,
            conversion_factor INTEGER NOT NULL DEFAULT 1,
            purchase_price TEXT NULL,
            selling_price INTEGER NULL,
            wholesale_price INTEGER NULL,
            is_purchase_unit INTEGER NOT NULL DEFAULT 0,
            is_sale_unit INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now')),
            UNIQUE (product_id, unit_id)
        );
        INSERT INTO product_units_new (id, product_id, unit_id, conversion_factor, purchase_price, selling_price, wholesale_price, is_purchase_unit, is_sale_unit, created_at, updated_at)
        SELECT id, product_id, unit_id, conversion_factor, CASE WHEN purchase_price IS NULL THEN NULL ELSE CAST(purchase_price AS TEXT) END, selling_price, wholesale_price, is_purchase_unit, is_sale_unit, created_at, updated_at FROM product_units;
        DROP TABLE product_units;
        ALTER TABLE product_units_new RENAME TO product_units;
        CREATE TABLE stock_movements_new (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            product_id INTEGER NOT NULL REFERENCES products(id) ON DELETE CASCADE,
            unit_id INTEGER NULL REFERENCES units(id) ON DELETE SET NULL,
            user_id INTEGER NULL REFERENCES users(id) ON DELETE SET NULL,
            type TEXT NOT NULL,
            quantity INTEGER NOT NULL,
            unit_cost TEXT NULL,
            conversion_factor INTEGER NULL,
            purchase_quantity INTEGER NULL,
            purchase_unit_cost TEXT NULL,
            total_cost TEXT NULL,
            reference_type TEXT NULL,
            reference_id INTEGER NULL,
            note TEXT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        INSERT INTO stock_movements_new (id, product_id, unit_id, user_id, type, quantity, unit_cost, reference_type, reference_id, note, created_at, updated_at)
        SELECT id, product_id, unit_id, user_id, type, quantity, CASE WHEN unit_cost IS NULL THEN NULL ELSE CAST(unit_cost AS TEXT) END, reference_type, reference_id, note, created_at, updated_at FROM stock_movements;
        DROP TABLE stock_movements;
        ALTER TABLE stock_movements_new RENAME TO stock_movements;
        CREATE INDEX stock_movements_product_type_index ON stock_movements (product_id, type);
        CREATE INDEX stock_movements_reference_index ON stock_movements (reference_type, reference_id);
        CREATE TABLE sale_items_new (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            sale_id INTEGER NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
            product_id INTEGER NOT NULL REFERENCES products(id) ON DELETE CASCADE,
            unit_id INTEGER NULL REFERENCES units(id) ON DELETE SET NULL,
            quantity INTEGER NOT NULL,
            unit_price INTEGER NOT NULL,
            cost_price TEXT NOT NULL DEFAULT '0',
            discount_amount INTEGER NOT NULL DEFAULT 0,
            line_total INTEGER NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        INSERT INTO sale_items_new (id, sale_id, product_id, unit_id, quantity, unit_price, cost_price, discount_amount, line_total, created_at, updated_at)
        SELECT id, sale_id, product_id, unit_id, quantity, unit_price, CAST(cost_price AS TEXT), discount_amount, line_total, created_at, updated_at FROM sale_items;
        DROP TABLE sale_items;
        ALTER TABLE sale_items_new RENAME TO sale_items;",
    ),
];

pub const DECIMAL_COST_MIGRATION: &str = "20261229000002_decimal_cost_precision";
