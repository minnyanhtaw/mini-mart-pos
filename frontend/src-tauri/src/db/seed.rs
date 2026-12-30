use rusqlite::{params, Connection};

const PERMISSIONS: &[(&str, &str, &str)] = &[
    ("ပင်မစာမျက်နှာ ကြည့်ရှုရန်", "dashboard.view", "ပင်မစာတွဲ"),
    ("ရောင်းချမှု သုံးရန်", "pos.use", "ရောင်းချမှု"),
    ("ရောင်းအားများ စီမံရန်", "sales.manage", "ရောင်းချမှု"),
    ("ဖောက်သည်များ စီမံရန်", "customers.manage", "ဖောက်သည်"),
    ("လက်ကျန်စာရင်း စီမံရန်", "inventory.manage", "လက်ကျန်စာရင်း"),
    ("အစီရင်ခံစာများ ကြည့်ရှုရန်", "reports.view", "အစီရင်ခံစာ"),
    ("အသုံးပြုသူများ စီမံရန်", "users.manage", "စီမံခန့်ခွဲမှု"),
    ("ဆက်တင်များ စီမံရန်", "settings.manage", "စီမံခန့်ခွဲမှု"),
];

const SETTINGS: &[(&str, &str)] = &[
    ("shop_name", "Mini Mart"),
    ("currency", "MMK"),
    ("phone", "09-123-456-789"),
    ("address", "ရန်ကုန်မြို့၊ မြန်မာနိုင်ငံ"),
    ("allow_negative_stock", "0"),
    ("receipt_footer", "ဝယ်ယူအားပေးမှုအတွက် ကျေးဇူးတင်ပါသည်"),
];

const CATEGORIES: &[(&str, &str)] = &[
    ("beverages", "အချိုရည်"),
    ("snacks", "အဆာပြေ"),
    ("groceries", "စားသောက်ကုန်"),
    ("household", "အိမ်သုံးပစ္စည်း"),
];

const UNITS: &[(&str, &str)] = &[
    ("bottle", "ပုလင်း"),
    ("pack", "အထုပ်"),
    ("carton", "ကတ်"),
    ("sachet", "အိတ်"),
    ("piece", "အလုံး"),
    ("tray", "ဗန်း"),
];

struct ProductDef {
    name: &'static str,
    barcode: &'static str,
    category: &'static str,
    base_unit: &'static str,
    purchase_price: i64,
    selling_price: i64,
    wholesale_price: i64,
    stock: i64,
    min_stock: i64,
    units: &'static [(&'static str, i64, i64, i64, i64)],
}

const PRODUCTS: &[ProductDef] = &[
    ProductDef {
        name: "ရေသောက် ၅၀၀ ml",
        barcode: "885000000001",
        category: "beverages",
        base_unit: "bottle",
        purchase_price: 300,
        selling_price: 500,
        wholesale_price: 450,
        stock: 360,
        min_stock: 24,
        units: &[
            ("pack", 12, 3600, 5500, 5000),
            ("carton", 10, 36000, 52000, 48000),
        ],
    },
    ProductDef {
        name: "ကိုကာကိုလာ ၃၃၀ ml",
        barcode: "885000000002",
        category: "beverages",
        base_unit: "bottle",
        purchase_price: 500,
        selling_price: 800,
        wholesale_price: 700,
        stock: 240,
        min_stock: 24,
        units: &[
            ("pack", 6, 3000, 4500, 4000),
            ("carton", 4, 12000, 17000, 15000),
        ],
    },
    ProductDef {
        name: "ခေါက်ဆွဲခြောက်",
        barcode: "885000000003",
        category: "groceries",
        base_unit: "pack",
        purchase_price: 600,
        selling_price: 1000,
        wholesale_price: 850,
        stock: 120,
        min_stock: 12,
        units: &[("carton", 12, 7200, 11000, 9500)],
    },
    ProductDef {
        name: "အာလူးကြော်",
        barcode: "885000000004",
        category: "snacks",
        base_unit: "sachet",
        purchase_price: 800,
        selling_price: 1200,
        wholesale_price: 1000,
        stock: 60,
        min_stock: 10,
        units: &[("carton", 12, 9600, 13500, 12000)],
    },
    ProductDef {
        name: "မြေပဲဆီ ၁ လီတာ",
        barcode: "885000000005",
        category: "groceries",
        base_unit: "bottle",
        purchase_price: 3200,
        selling_price: 4000,
        wholesale_price: 3700,
        stock: 24,
        min_stock: 6,
        units: &[("carton", 12, 38400, 46000, 43000)],
    },
    ProductDef {
        name: "ပန်းကန်ဆေးဆပ်ပြာ",
        barcode: "885000000006",
        category: "household",
        base_unit: "bottle",
        purchase_price: 1500,
        selling_price: 2200,
        wholesale_price: 1900,
        stock: 48,
        min_stock: 12,
        units: &[("pack", 12, 18000, 25000, 22000)],
    },
    ProductDef {
        name: "ကြက်ဥ",
        barcode: "885000000007",
        category: "groceries",
        base_unit: "piece",
        purchase_price: 180,
        selling_price: 250,
        wholesale_price: 220,
        stock: 100,
        min_stock: 20,
        units: &[("tray", 10, 1800, 2400, 2100)],
    },
    ProductDef {
        name: "ကော်ဖီ ချက်ချင်း",
        barcode: "885000000008",
        category: "beverages",
        base_unit: "sachet",
        purchase_price: 300,
        selling_price: 500,
        wholesale_price: 420,
        stock: 80,
        min_stock: 20,
        units: &[("pack", 10, 3000, 4600, 4000)],
    },
];

const CUSTOMERS: &[(&str, i64)] = &[
    ("မောင်မောင်", 2500),
    ("အေးအေး", 0),
    ("စိုးစိုး", 1200),
    ("ထွန်းထွန်းး", 0),
];

fn sku_from_barcode(barcode: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in barcode.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("MM{:08X}", (hash & 0xffff_ffff) as u32)
}

fn seed_admin_and_permissions(tx: &rusqlite::Transaction) -> Result<i64, String> {
    for (name, slug, group) in PERMISSIONS {
        tx.execute(
            "INSERT OR IGNORE INTO permissions (name, slug, \"group\") VALUES (?1, ?2, ?3)",
            params![name, slug, group],
        )
        .map_err(|e| e.to_string())?;
    }

    let password_hash =
        bcrypt::hash("asdffdsa", bcrypt::DEFAULT_COST).map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT OR IGNORE INTO users (name, email, password, is_active) VALUES (?1, ?2, ?3, 1)",
        params!["Admin", "admin@gmail.com", password_hash],
    )
    .map_err(|e| e.to_string())?;
    let admin_id: i64 = tx
        .query_row(
            "SELECT id FROM users WHERE email = 'admin@gmail.com'",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;

    tx.execute(
        "INSERT OR IGNORE INTO permission_user (permission_id, user_id) SELECT id, ?1 FROM permissions",
        params![admin_id],
    )
    .map_err(|e| e.to_string())?;

    for (slug, name) in CATEGORIES {
        tx.execute(
            "INSERT OR IGNORE INTO categories (name, slug, is_active) VALUES (?1, ?2, 1)",
            params![name, slug],
        )
        .map_err(|e| e.to_string())?;
    }

    for (key, value) in SETTINGS {
        tx.execute(
            "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, value],
        )
        .map_err(|e| e.to_string())?;
    }

    Ok(admin_id)
}

fn seed_demo_catalog(tx: &rusqlite::Transaction, admin_id: i64) -> Result<(), String> {
    for (key, value) in SETTINGS {
        tx.execute(
            "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, value],
        )
        .map_err(|e| e.to_string())?;
    }

    tx.execute(
        "INSERT INTO brands (name, slug, is_active) VALUES (?1, ?2, 1)",
        params!["အမည်မသိ", "generic"],
    )
    .map_err(|e| e.to_string())?;
    let brand_id = tx.last_insert_rowid();

    for (slug, name) in CATEGORIES {
        tx.execute(
            "INSERT OR IGNORE INTO categories (name, slug, is_active) VALUES (?1, ?2, 1)",
            params![name, slug],
        )
        .map_err(|e| e.to_string())?;
    }

    let mut unit_ids = std::collections::HashMap::new();
    for (key, name) in UNITS {
        tx.execute(
            "INSERT INTO units (name, base_value, is_active) VALUES (?1, 1, 1)",
            params![name],
        )
        .map_err(|e| e.to_string())?;
        unit_ids.insert(*key, tx.last_insert_rowid());
    }

    for def in PRODUCTS {
        let category_id: i64 = tx
            .query_row(
                "SELECT id FROM categories WHERE slug = ?1",
                params![def.category],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        let base_unit_id = *unit_ids.get(def.base_unit).ok_or("missing base unit")?;

        tx.execute(
            "INSERT INTO products (
                created_by, updated_by, category_id, brand_id, unit_id, name, sku, barcode,
                purchase_price, selling_price, wholesale_price, stock, min_stock, is_active
             ) VALUES (?1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1)",
            params![
                admin_id,
                category_id,
                brand_id,
                base_unit_id,
                def.name,
                sku_from_barcode(def.barcode),
                def.barcode,
                def.purchase_price.to_string(),
                def.selling_price,
                def.wholesale_price,
                def.stock,
                def.min_stock
            ],
        )
        .map_err(|e| e.to_string())?;
        let product_id = tx.last_insert_rowid();

        for (unit_key, conversion_factor, purchase_price, selling_price, wholesale_price) in
            def.units
        {
            let unit_id = *unit_ids.get(unit_key).ok_or("missing product unit")?;
            tx.execute(
                "INSERT INTO product_units (
                    product_id, unit_id, conversion_factor, purchase_price, selling_price,
                    wholesale_price, is_purchase_unit, is_sale_unit
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, 1)",
                params![
                    product_id,
                    unit_id,
                    conversion_factor,
                    purchase_price.to_string(),
                    selling_price,
                    wholesale_price
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        let seed_cost_str = def.purchase_price.to_string();
        let seed_total_cost = crate::money::total_cost(def.stock, &seed_cost_str);
        tx.execute(
            "INSERT INTO stock_movements (product_id, unit_id, user_id, type, quantity, unit_cost, conversion_factor, purchase_quantity, purchase_unit_cost, total_cost, note)
             VALUES (?1, (SELECT unit_id FROM products WHERE id = ?1), ?2, 'opening', ?3, ?4, 1, ?5, ?6, ?7, 'စတင်လက်ကျန်')",
            params![
                product_id,
                admin_id,
                def.stock,
                seed_cost_str,
                def.stock,
                seed_cost_str,
                seed_total_cost
            ],
        )
        .map_err(|e| e.to_string())?;
    }

    for (name, opening_balance) in CUSTOMERS {
        tx.execute(
            "INSERT INTO customers (created_by, updated_by, name, outstanding_balance, credit_limit)
             VALUES (?1, ?1, ?2, ?3, 0)",
            params![admin_id, name, opening_balance],
        )
        .map_err(|e| e.to_string())?;
        let customer_id = tx.last_insert_rowid();

        if *opening_balance > 0 {
            tx.execute(
                "INSERT INTO customer_credit_ledgers (
                    customer_id, user_id, created_by, updated_by, type, amount, balance_after, note
                 ) VALUES (?1, ?2, ?2, ?2, 'opening', ?3, ?3, 'စတင်အကြွေးကျန်ငွေ')",
                params![customer_id, admin_id, opening_balance],
            )
            .map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

pub fn seed_if_empty(conn: &mut Connection) -> Result<bool, String> {
    let user_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM users", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if user_count > 0 {
        return Ok(false);
    }

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let admin_id = seed_admin_and_permissions(&tx)?;

    tx.commit().map_err(|e| e.to_string())?;
    Ok(true)
}

pub fn seed_demo_data(conn: &mut Connection) -> Result<(), String> {
    let admin_id: i64 = conn
        .query_row(
            "SELECT id FROM users WHERE email = 'admin@gmail.com'",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    seed_demo_catalog(&tx, admin_id)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}
