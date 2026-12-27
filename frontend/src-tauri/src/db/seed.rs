use rusqlite::{params, Connection};

const PERMISSIONS: &[(&str, &str, &str)] = &[
    ("ပင်မစာမျက်နှာ ကြည့်ရှုရန်", "dashboard.view", "ပင်မစာတွဲ"),
    ("ရောင်းချမှု သုံးရန်", "pos.use", "ရောင်းချမှု"),
    ("ရောင်းအားများ စီမံရန်", "sales.manage", "ရောင်းချမှု"),
    ("ဖောက်သည်များ စီမံရန်", "customers.manage", "ဖောက်သည်"),
    ("လက်ကျန်စာရင်း စီမံရန်", "inventory.manage", "လက်ုန်စာရင်း"),
    ("အစီရင်ခံစာများ ကြည့်ရှုရန်", "reports.view", "အစီရင်ခံစာ"),
    ("အသုံးပြုသူများ စီမံရန်", "users.manage", "စီမံခန့်ခွဲမှု"),
    ("ဆက်တင်များ စီမံရန်", "settings.manage", "စီမံခန့်ခွဲမှု"),
];

const CATEGORIES: &[(&str, &str)] = &[
    ("foods", "စားသောက်ကုန်"),
    ("beverages", "အချိုရည်"),
];

fn seed_admin_and_permissions(tx: &rusqlite::Transaction) -> Result<i64, String> {
    for (name, slug, group) in PERMISSIONS {
        tx.execute(
            "INSERT INTO permissions (name, slug, \"group\") VALUES (?1, ?2, ?3)",
            params![name, slug, group],
        )
        .map_err(|e| e.to_string())?;
    }

    let password_hash =
        bcrypt::hash("asdffdsa", bcrypt::DEFAULT_COST).map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO users (name, email, password, is_active) VALUES (?1, ?2, ?3, 1)",
        params!["Admin", "admin@gmail.com", password_hash],
    )
    .map_err(|e| e.to_string())?;
    let admin_id = tx.last_insert_rowid();

    tx.execute(
        "INSERT INTO permission_user (permission_id, user_id) SELECT id, ?1 FROM permissions",
        params![admin_id],
    )
    .map_err(|e| e.to_string())?;

    Ok(admin_id)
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

    for (slug, name) in CATEGORIES {
        tx.execute(
            "INSERT INTO categories (name, slug, is_active) VALUES (?1, ?2, 1)",
            params![name, slug],
        )
        .map_err(|e| e.to_string())?;
    }

    tx.commit().map_err(|e| e.to_string())?;
    Ok(true)
}
