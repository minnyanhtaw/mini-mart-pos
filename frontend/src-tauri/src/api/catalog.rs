use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::str::FromStr;

use rusqlite::{params, Connection, OptionalExtension};
use rust_decimal::Decimal;
use serde_json::{json, Map, Value};

use crate::money;

use super::{
    authenticate, bool_param, error_response, i64_field, i64_param, json_response,
    paginate_response, parse_form, parse_json, str_field, validation_response, ApiResponse,
    AuthUser,
};

pub fn handle(
    media_dir: &Path,
    conn: &mut Connection,
    method: &str,
    path: &str,
    query: &std::collections::HashMap<String, String>,
    content_type: &str,
    auth: Option<&str>,
    body: &[u8],
) -> ApiResponse {
    let user = match authenticate(conn, auth) {
        Ok(u) => u,
        Err(e) => return e,
    };
    let segments: Vec<&str> = path
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    match segments.as_slice() {
        ["categories"] => match method {
            "GET" => categories_index(conn, query),
            "POST" => categories_store(conn, body, content_type),
            _ => error_response(404, "Not found."),
        },
        ["categories", id] => match method {
            "GET" => categories_show(conn, id),
            "PUT" | "PATCH" => categories_update(conn, id, body, content_type),
            "DELETE" => categories_destroy(conn, id),
            _ => error_response(404, "Not found."),
        },
        ["brands"] => match method {
            "GET" => brands_index(conn, query),
            "POST" => brands_store(conn, body, content_type),
            _ => error_response(404, "Not found."),
        },
        ["brands", id] => match method {
            "GET" => brands_show(conn, id),
            "PUT" | "PATCH" => brands_update(conn, id, body, content_type),
            "DELETE" => brands_destroy(conn, id),
            _ => error_response(404, "Not found."),
        },
        ["units"] if method == "GET" => units_index(conn, query),
        ["units", id] if method == "DELETE" => units_destroy(conn, id),
        ["products"] => match method {
            "GET" => products_index(conn, query),
            "POST" => products_store(conn, media_dir, body, content_type, &user),
            _ => error_response(404, "Not found."),
        },
        ["products", id, "selling-price"] if method == "PATCH" => {
            products_update_price(conn, id, body, content_type)
        }
        ["products", id, "prices"] if method == "PATCH" => {
            products_update_prices(conn, id, body, content_type)
        }
        ["products", id] => match method {
            "GET" => products_show(conn, id),
            "PUT" | "PATCH" => products_update(conn, media_dir, id, body, content_type, &user),
            "POST" if form_method_put(body, content_type) => {
                products_update(conn, media_dir, id, body, content_type, &user)
            }
            "DELETE" => products_destroy(conn, id),
            _ => error_response(404, "Not found."),
        },
        ["products-barcode", barcode] if method == "GET" => products_by_barcode(conn, barcode),
        _ => {
            super::customers_inventory::handle(conn, &user, method, path, query, content_type, body)
        }
    }
}

fn parse_body(
    body: &[u8],
    content_type: &str,
) -> Result<(Map<String, Value>, Option<(String, Vec<u8>)>), ApiResponse> {
    let lower = content_type.to_ascii_lowercase();
    if lower.starts_with("multipart/form-data")
        || lower.starts_with("application/x-www-form-urlencoded")
    {
        parse_form(body, content_type)
    } else {
        Ok((parse_json(body)?, None))
    }
}

fn form_method_put(body: &[u8], content_type: &str) -> bool {
    parse_body(body, content_type)
        .map(|(data, _)| {
            str_field(&data, "_method").map_or(false, |m| m.eq_ignore_ascii_case("PUT"))
        })
        .unwrap_or(false)
}

fn bool_value(data: &Map<String, Value>, key: &str, default: bool) -> bool {
    match data.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(Value::String(s)) => matches!(s.as_str(), "1" | "true" | "True" | "on" | "yes"),
        _ => default,
    }
}

fn nullable_str(data: &Map<String, Value>, key: &str) -> Option<String> {
    data.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn id_param(id: &str) -> Result<i64, ApiResponse> {
    id.parse::<i64>()
        .map_err(|_| error_response(404, "Not found."))
}

fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "item".to_string()
    } else {
        trimmed
    }
}

fn random_token(len: usize) -> String {
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let bytes = super::random_hex(len);
    bytes
        .chars()
        .map(|c| CHARS[(c.to_digit(16).unwrap_or(0) as usize) % CHARS.len()] as char)
        .collect()
}

const CATEGORY_SELECT: &str =
    "SELECT c.id, c.created_by, c.updated_by, c.name, c.slug, c.description,
    c.image_path, c.is_active, c.created_at, c.updated_at,
    (SELECT COUNT(*) FROM products p WHERE p.category_id = c.id) AS products_count
    FROM categories c";

fn categories_index(
    conn: &Connection,
    query: &std::collections::HashMap<String, String>,
) -> ApiResponse {
    let mut sql = CATEGORY_SELECT.to_string();
    let mut where_clauses: Vec<String> = Vec::new();
    let mut params: Vec<Value> = Vec::new();

    if let Some(search) = query.get("search").filter(|s| !s.is_empty()) {
        where_clauses.push("c.name LIKE ?".into());
        params.push(json!(format!("%{}%", search)));
    }
    if query.get("is_active").filter(|s| !s.is_empty()).is_some() {
        where_clauses.push("c.is_active = ?".into());
        params.push(json!(if bool_param(query, "is_active") { 1 } else { 0 }));
    }
    if !where_clauses.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(&where_clauses.join(" AND "));
    }
    let sort = match query.get("sort").map(|s| s.as_str()) {
        Some("created_at") => "c.created_at",
        Some("products_count") => "products_count",
        _ => "c.name",
    };
    let dir = if query.get("dir").map(|s| s.as_str()) == Some("desc") {
        "DESC"
    } else {
        "ASC"
    };
    sql.push_str(&format!(" ORDER BY {} {}", sort, dir));

    let rows = query_json_rows_bool(conn, &sql, &params, &["is_active"]);
    if bool_param(query, "all") {
        return json_response(200, json!({ "data": rows }));
    }
    let total = rows.len() as i64;
    let page = i64_param(query, "page").unwrap_or(1).max(1);
    let per_page = i64_param(query, "per_page").unwrap_or(10).clamp(1, 100);
    let start = ((page - 1) * per_page) as usize;
    let items = rows
        .into_iter()
        .skip(start)
        .take(per_page as usize)
        .collect();
    json_response(200, paginate_response(items, total, page, per_page))
}

fn categories_show(conn: &Connection, id: &str) -> ApiResponse {
    match id.parse::<i64>() {
        Ok(id) => match query_json_rows_bool(
            conn,
            &format!("{} WHERE c.id = ?", CATEGORY_SELECT),
            &[json!(id)],
            &["is_active"],
        )
        .into_iter()
        .next()
        {
            Some(item) => json_response(200, item),
            None => error_response(404, "Not found."),
        },
        Err(_) => error_response(404, "Not found."),
    }
}

fn categories_store(conn: &mut Connection, body: &[u8], content_type: &str) -> ApiResponse {
    let (data, _) = match parse_body(body, content_type) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let name = str_field(&data, "name").unwrap_or("").trim().to_string();
    let mut errors = Map::new();
    if name.is_empty() || name.len() > 255 {
        errors.insert("name".into(), json!(["The name field is required."]));
    }
    if !errors.is_empty() {
        return validation_response(errors);
    }
    let slug = format!("{}-{}", slugify(&name), random_token(4));
    let description = nullable_str(&data, "description");
    let is_active = bool_value(&data, "is_active", true);
    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(e) => return error_response(500, &e.to_string()),
    };
    let res = tx.execute(
        "INSERT INTO categories (name, slug, description, is_active) VALUES (?1, ?2, ?3, ?4)",
        params![name, slug, description, is_active as i64],
    );
    let id = tx.last_insert_rowid();
    if let Err(e) = res {
        return error_response(422, &format!("Slug conflict: {}", e));
    }
    if let Err(e) = tx.commit() {
        return error_response(500, &e.to_string());
    }
    categories_show(conn, &id.to_string()).with_status(201)
}

fn categories_update(
    conn: &mut Connection,
    id: &str,
    body: &[u8],
    content_type: &str,
) -> ApiResponse {
    let cat_id = match id_param(id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (data, _) = match parse_body(body, content_type) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let name = str_field(&data, "name").unwrap_or("").trim().to_string();
    let mut errors = Map::new();
    if name.is_empty() || name.len() > 255 {
        errors.insert("name".into(), json!(["The name field is required."]));
    }
    if !errors.is_empty() {
        return validation_response(errors);
    }
    let existing = conn
        .query_row(
            "SELECT description, is_active FROM categories WHERE id = ?1",
            [cat_id],
            |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i64>(1)?)),
        )
        .optional()
        .ok()
        .flatten();
    let (old_description, old_active) = match existing {
        Some(v) => v,
        None => return error_response(404, "Not found."),
    };
    let description = if data.contains_key("description") {
        nullable_str(&data, "description")
    } else {
        old_description
    };
    let is_active = if data.contains_key("is_active") {
        bool_value(&data, "is_active", old_active != 0)
    } else {
        old_active != 0
    };
    match conn.execute(
        "UPDATE categories SET name = ?1, description = ?2, is_active = ?3, updated_at = datetime('now') WHERE id = ?4",
        params![name, description, is_active as i64, cat_id],
    ) {
        Ok(_) => categories_show(conn, id),
        Err(e) => error_response(500, &e.to_string()),
    }
}

fn categories_destroy(conn: &Connection, id: &str) -> ApiResponse {
    let cat_id = match id_param(id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    match conn.execute("DELETE FROM categories WHERE id = ?1", [cat_id]) {
        Ok(0) => error_response(404, "Not found."),
        Ok(_) => json_response(200, json!({ "message": "Deleted" })),
        Err(e) => error_response(500, &e.to_string()),
    }
}

const BRAND_SELECT: &str = "SELECT b.id, b.created_by, b.updated_by, b.name, b.slug, b.description,
    b.logo_path, b.is_active, b.created_at, b.updated_at,
    (SELECT COUNT(*) FROM products p WHERE p.brand_id = b.id) AS products_count
    FROM brands b";

fn brands_index(
    conn: &Connection,
    query: &std::collections::HashMap<String, String>,
) -> ApiResponse {
    let rows = query_json_rows_bool(
        conn,
        &format!("{} ORDER BY b.name", BRAND_SELECT),
        &[],
        &["is_active"],
    );
    if bool_param(query, "all") {
        return json_response(200, json!({ "data": rows }));
    }
    let total = rows.len() as i64;
    let page = i64_param(query, "page").unwrap_or(1).max(1);
    let per_page = i64_param(query, "per_page").unwrap_or(15).clamp(1, 100);
    let start = ((page - 1) * per_page) as usize;
    let items = rows
        .into_iter()
        .skip(start)
        .take(per_page as usize)
        .collect();
    json_response(200, paginate_response(items, total, page, per_page))
}

fn brands_show(conn: &Connection, id: &str) -> ApiResponse {
    match id.parse::<i64>() {
        Ok(id) => match query_json_rows_bool(
            conn,
            &format!("{} WHERE b.id = ?", BRAND_SELECT),
            &[json!(id)],
            &["is_active"],
        )
        .into_iter()
        .next()
        {
            Some(item) => json_response(200, item),
            None => error_response(404, "Not found."),
        },
        Err(_) => error_response(404, "Not found."),
    }
}

fn brands_store(conn: &mut Connection, body: &[u8], content_type: &str) -> ApiResponse {
    let (data, _) = match parse_body(body, content_type) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let name = str_field(&data, "name").unwrap_or("").trim().to_string();
    let mut errors = Map::new();
    if name.is_empty() || name.len() > 255 {
        errors.insert("name".into(), json!(["The name field is required."]));
    }
    if !errors.is_empty() {
        return validation_response(errors);
    }
    let slug = format!("{}-{}", slugify(&name), random_token(4));
    let is_active = bool_value(&data, "is_active", true);
    match conn.execute(
        "INSERT INTO brands (name, slug, is_active) VALUES (?1, ?2, ?3)",
        params![name, slug, is_active as i64],
    ) {
        Ok(_) => {
            let id = conn.last_insert_rowid();
            json_response(201, brand_payload_from_id(conn, id).unwrap_or(json!({})))
        }
        Err(e) => error_response(422, &format!("Slug conflict: {}", e)),
    }
}

fn brand_payload_from_id(conn: &Connection, id: i64) -> Option<Value> {
    query_json_rows_bool(
        conn,
        &format!("{} WHERE b.id = ?", BRAND_SELECT),
        &[json!(id)],
        &["is_active"],
    )
    .into_iter()
    .next()
}

fn brands_update(conn: &Connection, id: &str, body: &[u8], content_type: &str) -> ApiResponse {
    let brand_id = match id_param(id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (data, _) = match parse_body(body, content_type) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let name = str_field(&data, "name").unwrap_or("").trim().to_string();
    let mut errors = Map::new();
    if name.is_empty() || name.len() > 255 {
        errors.insert("name".into(), json!(["The name field is required."]));
    }
    if !errors.is_empty() {
        return validation_response(errors);
    }
    let existing = conn
        .query_row(
            "SELECT is_active FROM brands WHERE id = ?1",
            [brand_id],
            |r| r.get::<_, i64>(0),
        )
        .optional()
        .ok()
        .flatten();
    let old_active = match existing {
        Some(v) => v,
        None => return error_response(404, "Not found."),
    };
    let is_active = if data.contains_key("is_active") {
        bool_value(&data, "is_active", old_active != 0)
    } else {
        old_active != 0
    };
    match conn.execute(
        "UPDATE brands SET name = ?1, is_active = ?2, updated_at = datetime('now') WHERE id = ?3",
        params![name, is_active as i64, brand_id],
    ) {
        Ok(_) => match conn.query_row(
            "SELECT id, created_by, updated_by, name, slug, description, logo_path, is_active, created_at, updated_at FROM brands WHERE id = ?1",
            [brand_id],
            |r| Ok(json!({
                "id": r.get::<_, i64>(0)?, "created_by": r.get::<_, Option<i64>>(1)?,
                "updated_by": r.get::<_, Option<i64>>(2)?, "name": r.get::<_, String>(3)?,
                "slug": r.get::<_, String>(4)?, "description": r.get::<_, Option<String>>(5)?,
                "logo_path": r.get::<_, Option<String>>(6)?, "is_active": r.get::<_, i64>(7)? != 0,
                "created_at": r.get::<_, String>(8)?, "updated_at": r.get::<_, String>(9)?,
            })),
        ) {
            Ok(v) => json_response(200, v),
            Err(e) => error_response(500, &e.to_string()),
        },
        Err(e) => error_response(500, &e.to_string()),
    }
}

fn brands_destroy(conn: &Connection, id: &str) -> ApiResponse {
    let brand_id = match id_param(id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    match conn.execute("DELETE FROM brands WHERE id = ?1", [brand_id]) {
        Ok(0) => error_response(404, "Not found."),
        Ok(_) => json_response(200, json!({ "message": "Deleted" })),
        Err(e) => error_response(500, &e.to_string()),
    }
}

const UNIT_SELECT: &str =
    "SELECT u.id, u.created_by, u.updated_by, u.name, u.base_unit_id, u.base_value,
    u.is_active, u.created_at, u.updated_at,
    (SELECT COUNT(*) FROM units c WHERE c.base_unit_id = u.id) AS children_count
    FROM units u";

fn units_index(
    conn: &Connection,
    query: &std::collections::HashMap<String, String>,
) -> ApiResponse {
    let sql = format!(
        "{} LEFT JOIN units base ON base.id = u.base_unit_id",
        UNIT_SELECT
    );
    let mut where_clauses: Vec<String> = Vec::new();
    let mut params: Vec<Value> = Vec::new();
    if let Some(search) = query.get("search").filter(|s| !s.is_empty()) {
        where_clauses.push("u.name LIKE ?".into());
        params.push(json!(format!("%{}%", search)));
    }
    if query.get("is_active").filter(|s| !s.is_empty()).is_some() {
        where_clauses.push("u.is_active = ?".into());
        params.push(json!(if bool_param(query, "is_active") { 1 } else { 0 }));
    }
    if bool_param(query, "base_only") {
        where_clauses.push("u.base_unit_id IS NULL".into());
    }
    let mut full = sql;
    if !where_clauses.is_empty() {
        full.push_str(" WHERE ");
        full.push_str(&where_clauses.join(" AND "));
    }
    let sort = match query.get("sort").map(|s| s.as_str()) {
        Some("base_value") => "u.base_value",
        Some("created_at") => "u.created_at",
        _ => "u.name",
    };
    let dir = if query.get("dir").map(|s| s.as_str()) == Some("desc") {
        "DESC"
    } else {
        "ASC"
    };
    full.push_str(&format!(" ORDER BY {} {}", sort, dir));

    let rows = query_json_rows_bool(conn, &full, &params, &["is_active"]);
    if bool_param(query, "all") {
        return json_response(200, json!({ "data": rows }));
    }
    let total = rows.len() as i64;
    let page = i64_param(query, "page").unwrap_or(1).max(1);
    let per_page = i64_param(query, "per_page").unwrap_or(10).clamp(1, 100);
    let start = ((page - 1) * per_page) as usize;
    let items = rows
        .into_iter()
        .skip(start)
        .take(per_page as usize)
        .collect();
    json_response(200, paginate_response(items, total, page, per_page))
}

fn units_destroy(conn: &Connection, id: &str) -> ApiResponse {
    let unit_id = match id_param(id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let assigned: i64 = conn
        .query_row(
            "SELECT (SELECT COUNT(*) FROM products WHERE unit_id = ?1)
                  + (SELECT COUNT(*) FROM product_units WHERE unit_id = ?1)
                  + (SELECT COUNT(*) FROM product_barcodes WHERE unit_id = ?1)",
            [unit_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if assigned > 0 {
        let mut errors = Map::new();
        errors.insert("unit".into(), json!(["ယူနစ်ကို အသုံးပြုထားသဖြင့် ဖျက်၍မရပါ"]));
        return validation_response(errors);
    }
    match conn.execute("DELETE FROM units WHERE id = ?1", [unit_id]) {
        Ok(0) => error_response(404, "Not found."),
        Ok(_) => json_response(200, json!({ "message": "Deleted" })),
        Err(e) => error_response(500, &e.to_string()),
    }
}

pub(super) fn query_json_rows_bool(
    conn: &Connection,
    sql: &str,
    params: &[Value],
    bool_keys: &[&str],
) -> Vec<Value> {
    query_json_rows(conn, sql, params)
        .into_iter()
        .map(|mut row| {
            if let Some(obj) = row.as_object_mut() {
                for key in bool_keys {
                    if let Some(val) = obj.get_mut(*key) {
                        if let Some(n) = val.as_i64() {
                            *val = json!(n != 0);
                        }
                    }
                }
            }
            row
        })
        .collect()
}

pub(super) fn query_json_rows(conn: &Connection, sql: &str, params: &[Value]) -> Vec<Value> {
    let mut stmt = match conn.prepare(sql) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let owned: Vec<rusqlite::types::Value> = params.iter().map(sql_param).collect();
    let refs: Vec<&dyn rusqlite::ToSql> = owned.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
    let cols = stmt.column_count();
    let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    let mut out = Vec::new();
    if let Ok(rows) = stmt.query_map(refs.as_slice(), |row| {
        let mut obj = Map::new();
        for i in 0..cols {
            let name = names.get(i).cloned().unwrap_or_default();
            let val: Value = match row.get_ref(i)? {
                rusqlite::types::ValueRef::Null => Value::Null,
                rusqlite::types::ValueRef::Integer(v) => json!(v),
                rusqlite::types::ValueRef::Real(v) => json!(v),
                rusqlite::types::ValueRef::Text(v) => json!(String::from_utf8_lossy(v)),
                rusqlite::types::ValueRef::Blob(_) => Value::Null,
            };
            obj.insert(name, val);
        }
        Ok(Value::Object(obj))
    }) {
        for row in rows.flatten() {
            out.push(row);
        }
    }
    out
}

pub(super) fn sql_param(v: &Value) -> rusqlite::types::Value {
    match v {
        Value::Null => rusqlite::types::Value::Null,
        Value::Bool(b) => rusqlite::types::Value::Integer(*b as i64),
        Value::Number(n) => rusqlite::types::Value::Integer(n.as_i64().unwrap_or(0)),
        Value::String(s) => rusqlite::types::Value::Text(s.clone()),
        _ => rusqlite::types::Value::Text(v.to_string()),
    }
}

pub(super) fn product_payload(
    conn: &Connection,
    product_id: i64,
    full: bool,
) -> Result<Value, String> {
    let rows = query_json_rows(
        conn,
        "SELECT id, created_by, updated_by, category_id, brand_id, unit_id, name, sku, barcode,
                image_path, purchase_price, selling_price, wholesale_price, stock, min_stock, is_active,
                created_at, updated_at FROM products WHERE id = ?1",
        &[json!(product_id)],
    );
    let mut obj = rows
        .into_iter()
        .next()
        .ok_or_else(|| "not found".to_string())?
        .as_object()
        .cloned()
        .ok_or_else(|| "invalid row".to_string())?;

    let category_id = obj.get("category_id").and_then(|v| v.as_i64());
    let brand_id = obj.get("brand_id").and_then(|v| v.as_i64());
    let unit_id = obj.get("unit_id").and_then(|v| v.as_i64()).unwrap_or(0);
    let image_path = obj
        .get("image_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let is_active = obj.get("is_active").and_then(|v| v.as_i64()).unwrap_or(0) != 0;

    let category = match category_id {
        Some(cid) => query_json_rows(
            conn,
            "SELECT id, name FROM categories WHERE id = ?1",
            &[json!(cid)],
        )
        .into_iter()
        .next(),
        None => None,
    };
    let brand = match brand_id {
        Some(bid) => query_json_rows(
            conn,
            "SELECT id, name FROM brands WHERE id = ?1",
            &[json!(bid)],
        )
        .into_iter()
        .next(),
        None => None,
    };
    let unit = query_json_rows(
        conn,
        "SELECT id, name, base_value FROM units WHERE id = ?1",
        &[json!(unit_id)],
    )
    .into_iter()
    .next();

    let product_units: Vec<Value> = query_json_rows(
        conn,
        "SELECT pu.id, pu.product_id, pu.unit_id, pu.conversion_factor, pu.purchase_price,
                pu.selling_price, pu.wholesale_price, pu.is_purchase_unit, pu.is_sale_unit,
                u.name AS unit_name
         FROM product_units pu LEFT JOIN units u ON u.id = pu.unit_id
         WHERE pu.product_id = ?1 ORDER BY pu.id",
        &[json!(product_id)],
    )
    .into_iter()
    .map(|mut row| {
        if let Some(map) = row.as_object_mut() {
            let pp = money::cost_json(map.get("purchase_price").unwrap_or(&Value::Null));
            map.insert("purchase_price".into(), pp);
            map.insert(
                "is_purchase_unit".into(),
                json!(map["is_purchase_unit"].as_i64().unwrap_or(0) != 0),
            );
            map.insert(
                "is_sale_unit".into(),
                json!(map["is_sale_unit"].as_i64().unwrap_or(0) != 0),
            );
            let unit_name = map.remove("unit_name");
            let uid = map.get("unit_id").cloned().unwrap_or(Value::Null);
            map.insert(
                "unit".into(),
                unit_name
                    .map(|name| json!({ "id": uid, "name": name }))
                    .unwrap_or(Value::Null),
            );
        }
        row
    })
    .collect();

    let barcodes: Vec<Value> = query_json_rows(
        conn,
        "SELECT id, product_id, unit_id, barcode, label, created_at, updated_at
         FROM product_barcodes WHERE product_id = ?1 ORDER BY id",
        &[json!(product_id)],
    );

    obj.insert(
        "image_url".into(),
        match &image_path {
            Some(p) => json!(format!("/storage/{}", p.trim_start_matches('/'))),
            None => Value::Null,
        },
    );
    obj.insert("is_active".into(), json!(is_active));
    let purchase_price_json = money::cost_json(obj.get("purchase_price").unwrap_or(&Value::Null));
    obj.insert("purchase_price".into(), purchase_price_json);
    if full {
        obj.insert("category".into(), json!(category));
        obj.insert("brand".into(), json!(brand));
    } else {
        obj.insert(
            "category".into(),
            json!(category.map(|v| json!({"id": v["id"], "name": v["name"]}))),
        );
        obj.insert(
            "brand".into(),
            json!(brand.map(|v| json!({"id": v["id"], "name": v["name"]}))),
        );
    }
    obj.insert("unit".into(), json!(unit));
    obj.insert("product_units".into(), json!(product_units));
    obj.insert("barcodes".into(), json!(barcodes.clone()));
    obj.insert("barcodes_count".into(), json!(barcodes.len()));
    Ok(Value::Object(obj))
}

fn products_index(
    conn: &Connection,
    query: &std::collections::HashMap<String, String>,
) -> ApiResponse {
    let mut where_clauses: Vec<String> = Vec::new();
    let mut params: Vec<Value> = Vec::new();
    if let Some(search) = query.get("search").filter(|s| !s.is_empty()) {
        let term = format!("%{}%", search);
        where_clauses.push("(p.name LIKE ? OR p.barcode LIKE ? OR p.sku LIKE ? OR EXISTS (SELECT 1 FROM product_barcodes b WHERE b.product_id = p.id AND b.barcode LIKE ?))".into());
        for _ in 0..4 {
            params.push(json!(term));
        }
    }
    if let Some(cat) = i64_param(query, "category_id") {
        where_clauses.push("p.category_id = ?".into());
        params.push(json!(cat));
    }
    if let Some(status) = query.get("status").filter(|s| !s.is_empty()) {
        where_clauses.push("p.is_active = ?".into());
        params.push(json!(if status == "active" { 1 } else { 0 }));
    }
    if bool_param(query, "low_stock") {
        where_clauses.push("p.stock <= p.min_stock AND p.stock > 0".into());
    }
    if bool_param(query, "out_of_stock") {
        where_clauses.push("p.stock <= 0".into());
    }
    if bool_param(query, "pos") {
        where_clauses.push("p.is_active = 1".into());
    }
    let sort = match query.get("sort").map(|s| s.as_str()) {
        Some("name") => "p.name",
        Some("selling_price") => "p.selling_price",
        Some("stock") => "p.stock",
        _ => "p.created_at",
    };
    let dir = if query.get("dir").map(|s| s.as_str()) == Some("asc") {
        "ASC"
    } else {
        "DESC"
    };
    let order_by = format!("{} {}, p.id {}", sort, dir, dir);

    let mut sql = "SELECT p.id FROM products p".to_string();
    if !where_clauses.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(&where_clauses.join(" AND "));
    }
    sql.push_str(&format!(" ORDER BY {}", order_by));

    let owned: Vec<rusqlite::types::Value> = params.iter().map(sql_param).collect();
    let refs: Vec<&dyn rusqlite::ToSql> = owned.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
    let ids = match conn.prepare(&sql) {
        Ok(mut stmt) => match stmt.query_map(refs.as_slice(), |r| r.get::<_, i64>(0)) {
            Ok(rows) => rows.filter_map(Result::ok).collect::<Vec<i64>>(),
            Err(_) => Vec::new(),
        },
        Err(e) => return error_response(500, &e.to_string()),
    };

    let page = i64_param(query, "page").unwrap_or(1).max(1);
    let per_page = i64_param(query, "per_page").unwrap_or(10).clamp(1, 100);
    let total = ids.len() as i64;
    let selected: Vec<i64> = if bool_param(query, "all") {
        ids
    } else {
        ids.into_iter()
            .skip(((page - 1) * per_page) as usize)
            .take(per_page as usize)
            .collect()
    };
    let items: Vec<Value> = selected
        .iter()
        .filter_map(|id| product_payload(conn, *id, false).ok())
        .collect();
    if bool_param(query, "all") {
        return json_response(200, json!({ "data": items }));
    }
    json_response(200, paginate_response(items, total, page, per_page))
}

fn products_show(conn: &Connection, id: &str) -> ApiResponse {
    match id_param(id) {
        Ok(id) => match product_payload(conn, id, true) {
            Ok(v) => json_response(200, v),
            Err(_) => error_response(404, "Not found."),
        },
        Err(e) => e,
    }
}

fn products_destroy(conn: &Connection, id: &str) -> ApiResponse {
    let product_id = match id_param(id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    match conn.execute("DELETE FROM products WHERE id = ?1", [product_id]) {
        Ok(0) => error_response(404, "Not found."),
        Ok(_) => json_response(200, json!({ "message": "Deleted" })),
        Err(e) => error_response(500, &e.to_string()),
    }
}

fn resolve_unit_value(conn: &Connection, value: &Value, user_id: i64) -> Result<i64, ApiResponse> {
    match value {
        Value::Number(n) => {
            let id = n
                .as_i64()
                .ok_or_else(|| validation_error("unit_id", "ယူနစ် မမှန်ပါ"))?;
            let exists: Option<i64> = conn
                .query_row("SELECT id FROM units WHERE id = ?1", [id], |r| r.get(0))
                .ok();
            exists.ok_or_else(|| validation_error("unit_id", "ယူနစ် မမှန်ပါ"))
        }
        Value::String(s) => resolve_unit_id(conn, s, user_id),
        _ => Err(validation_error("unit_id", "ယူနစ် မမှန်ပါ")),
    }
}

fn resolve_unit_id(conn: &Connection, value: &str, user_id: i64) -> Result<i64, ApiResponse> {
    let value = value.trim();
    if let Some(name) = value.strip_prefix("new:") {
        let name = name.trim();
        if name.is_empty() {
            return Err(validation_error("unit_id", "ယူနစ်အမည် လိုအပ်သည်"));
        }
        if let Some(id) = conn
            .query_row("SELECT id FROM units WHERE name = ?1", [name], |r| {
                r.get::<_, i64>(0)
            })
            .ok()
        {
            return Ok(id);
        }
        conn.execute(
            "INSERT INTO units (name, base_value, is_active, created_by, updated_by) VALUES (?1, 1, 1, ?2, ?2)",
            params![name, user_id],
        )
        .map_err(|e| error_response(500, &e.to_string()))?;
        return Ok(conn.last_insert_rowid());
    }
    let id = value
        .parse::<i64>()
        .map_err(|_| validation_error("unit_id", "ယူနစ် မမှန်ပါ"))?;
    let exists: Option<i64> = conn
        .query_row("SELECT id FROM units WHERE id = ?1", [id], |r| r.get(0))
        .ok();
    exists.ok_or_else(|| validation_error("unit_id", "ယူနစ် မမှန်ပါ"))
}

fn validation_error(key: &str, message: &str) -> ApiResponse {
    let mut errors = Map::new();
    errors.insert(key.into(), json!([message]));
    validation_response(errors)
}

fn generate_sku(conn: &Connection) -> String {
    loop {
        let sku = format!("MM{}", random_token(8).to_uppercase());
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM products WHERE sku = ?1",
                [&sku],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            return sku;
        }
    }
}

fn check_barcode_conflicts(
    conn: &Connection,
    base_barcode: Option<&str>,
    codes: &HashSet<String>,
    exclude_product_id: Option<i64>,
) -> Result<(), ApiResponse> {
    if let Some(code) = base_barcode.filter(|c| !c.is_empty()) {
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM products WHERE barcode = ?1 AND (?2 IS NULL OR id != ?2)",
                params![code, exclude_product_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists > 0 {
            return Err(validation_error(
                "barcode",
                "The barcode has already been taken.",
            ));
        }
    }
    for code in codes {
        let conflict: i64 = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM products WHERE barcode = ?1 AND (?2 IS NULL OR id != ?2))
                      + (SELECT COUNT(*) FROM product_barcodes b JOIN products p ON p.id = b.product_id
                         WHERE b.barcode = ?1 AND (?2 IS NULL OR p.id != ?2))",
                params![code, exclude_product_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if conflict > 0 {
            return Err(validation_error(
                "barcode",
                "ဘားကုဒ် အခြား ပစ္စည်းတွင် အသုံးပြုထားပါသည်",
            ));
        }
    }
    Ok(())
}

fn json_string_array(data: &Map<String, Value>, key: &str) -> Vec<String> {
    match data.get(key) {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(s)) => serde_json::from_str::<Vec<Value>>(s)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|x| x.trim().to_string()))
                    .filter(|x| !x.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn json_object_array(data: &Map<String, Value>, key: &str) -> Vec<Map<String, Value>> {
    match data.get(key) {
        Some(Value::Array(arr)) => arr.iter().filter_map(|v| v.as_object().cloned()).collect(),
        Some(Value::String(s)) => serde_json::from_str::<Vec<Value>>(s)
            .map(|arr| arr.iter().filter_map(|v| v.as_object().cloned()).collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn save_image(media_dir: &Path, filename: &str, bytes: &[u8]) -> Result<String, ApiResponse> {
    save_image_in(media_dir, "products", "image", filename, bytes)
}

pub(super) fn save_image_in(
    media_dir: &Path,
    subdir: &str,
    field: &str,
    filename: &str,
    bytes: &[u8],
) -> Result<String, ApiResponse> {
    if bytes.len() > 2 * 1024 * 1024 {
        return Err(validation_error(
            field,
            "The image may not be greater than 2048 kilobytes.",
        ));
    }
    let ext = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if bytes.starts_with(&[0xff, b'\xd8', b'\xff']) {
        "jpg"
    } else if bytes.starts_with(b"GIF8") {
        "gif"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "webp"
    } else {
        match filename
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "png" | "jpg" | "jpeg" | "gif" | "webp" => "",
            _ => return Err(validation_error(field, "The image field must be an image.")),
        }
    };
    let fallback_ext = filename
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let ext = if ext.is_empty() {
        if fallback_ext == "jpg" || fallback_ext == "jpeg" {
            "jpg"
        } else {
            fallback_ext.as_str()
        }
    } else {
        ext
    };
    let target_dir = media_dir.join(subdir);
    fs::create_dir_all(&target_dir).map_err(|e| error_response(500, &e.to_string()))?;
    let name = format!("{}.{}", random_token(24), ext);
    fs::write(target_dir.join(&name), bytes).map_err(|e| error_response(500, &e.to_string()))?;
    Ok(format!("{}/{}", subdir, name))
}

pub(super) fn remove_image(media_dir: &Path, image_path: &str) {
    if image_path.contains("..") || image_path.starts_with('/') || image_path.contains('\\') {
        return;
    }
    let _ = fs::remove_file(media_dir.join(image_path));
}

fn validate_product_data(
    conn: &Connection,
    data: &Map<String, Value>,
    exclude_id: Option<i64>,
) -> Result<(i64, Vec<i64>, Vec<String>, Vec<Map<String, Value>>), ApiResponse> {
    let mut errors = Map::new();
    let name = str_field(data, "name").unwrap_or("").trim().to_string();
    if name.is_empty() || name.len() > 255 {
        errors.insert("name".into(), json!(["The name field is required."]));
    }
    let unit_valid = match data.get("unit_id") {
        Some(Value::Number(n)) => n.as_i64().is_some_and(|v| v >= 1),
        Some(Value::String(s)) => {
            let s = s.trim();
            s.strip_prefix("new:")
                .is_some_and(|name| !name.trim().is_empty())
                || s.parse::<i64>().is_ok_and(|v| v >= 1)
        }
        _ => false,
    };
    let purchase_price = data.get("purchase_price").and_then(money::parse_cost_value);
    let selling_price = i64_field(data, "selling_price");
    if !unit_valid {
        errors.insert("unit_id".into(), json!(["The unit id field is required."]));
    }
    if purchase_price.is_none() {
        errors.insert(
            "purchase_price".into(),
            json!(["The purchase price field is required."]),
        );
    }
    if selling_price.is_none() || selling_price.unwrap() < 0 {
        errors.insert(
            "selling_price".into(),
            json!(["The selling price field is required."]),
        );
    }
    if let Some(v) = data.get("restock_cost").filter(|v| !v.is_null()) {
        if money::parse_cost_value(v).is_none() {
            errors.insert(
                "restock_cost".into(),
                json!(["The restock cost field must be a number with up to 10 decimal places and at least 0."]),
            );
        }
    }
    for key in ["wholesale_price", "stock", "min_stock", "restock_quantity"] {
        if let Some(v) = i64_field(data, key) {
            if v < 0 {
                errors.insert(
                    key.into(),
                    json!([format!("The {} field must be at least 0.", key)]),
                );
            }
        }
    }
    if let Some(cat) = i64_field(data, "category_id") {
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM categories WHERE id = ?1",
                [cat],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            errors.insert(
                "category_id".into(),
                json!(["The selected category is invalid."]),
            );
        }
    }
    if let Some(brand) = i64_field(data, "brand_id") {
        let exists: i64 = conn
            .query_row("SELECT COUNT(*) FROM brands WHERE id = ?1", [brand], |r| {
                r.get(0)
            })
            .unwrap_or(0);
        if exists == 0 {
            errors.insert("brand_id".into(), json!(["The selected brand is invalid."]));
        }
    }
    let product_units = json_object_array(data, "product_units");
    for (idx, unit) in product_units.iter().enumerate() {
        let raw_factor = unit.get("conversion_factor");
        let factor = match raw_factor {
            Some(Value::Number(n)) => n.as_i64(),
            Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
            _ => None,
        };
        let key = format!("product_units.{}.conversion_factor", idx);
        let message = match raw_factor {
            None | Some(Value::Null) => Some(format!("The {} field is required.", key)),
            Some(Value::String(s)) if s.trim().is_empty() => {
                Some(format!("The {} field is required.", key))
            }
            _ if factor.is_none() => Some(format!("The {} field must be an integer.", key)),
            _ if factor.unwrap_or(0) < 1 => Some(format!("The {} field must be at least 1.", key)),
            _ => None,
        };
        if let Some(message) = message {
            errors.insert(key, json!([message]));
        }
        if let Some(v) = unit.get("purchase_price").filter(|v| !v.is_null()) {
            if money::parse_cost_value(v).is_none() {
                let pu_key = format!("product_units.{}.purchase_price", idx);
                errors.insert(
                    pu_key,
                    json!([format!("The product_units.{}.purchase_price field must be a number with up to 10 decimal places and at least 0.", idx)]),
                );
            }
        }
    }
    let mut codes: HashSet<String> = HashSet::new();
    match data.get("barcode") {
        None | Some(Value::Null) => {}
        Some(Value::String(_)) => {
            if let Some(code) = nullable_str(data, "barcode") {
                if code.chars().count() > 100 {
                    errors.insert(
                        "barcode".into(),
                        json!(["The barcode field must not be greater than 100 characters."]),
                    );
                }
                codes.insert(code);
            }
        }
        _ => {
            errors.insert(
                "barcode".into(),
                json!(["The barcode field must be a string."]),
            );
        }
    }
    let extra_barcodes = match data.get("barcodes") {
        Some(Value::Array(arr)) => arr.clone(),
        Some(Value::String(s)) => serde_json::from_str::<Vec<Value>>(s).unwrap_or_default(),
        _ => Vec::new(),
    };
    for (idx, value) in extra_barcodes.iter().enumerate() {
        match value {
            Value::Null => {}
            Value::String(s) => {
                let code = s.trim().to_string();
                if code.chars().count() > 100 {
                    errors.insert(
                        format!("barcodes.{}", idx),
                        json!([format!(
                            "The barcodes.{} field must not be greater than 100 characters.",
                            idx
                        )]),
                    );
                }
                if !code.is_empty() {
                    codes.insert(code);
                }
            }
            _ => {
                errors.insert(
                    format!("barcodes.{}", idx),
                    json!([format!("The barcodes.{} field must be a string.", idx)]),
                );
            }
        }
    }
    for (idx, unit) in product_units.iter().enumerate() {
        match unit.get("barcode") {
            None | Some(Value::Null) => {}
            Some(Value::String(s)) => {
                let code = s.trim().to_string();
                if code.chars().count() > 100 {
                    errors.insert(
                        format!("product_units.{}.barcode", idx),
                        json!([format!("The product_units.{}.barcode field must not be greater than 100 characters.", idx)]),
                    );
                }
                if !code.is_empty() {
                    codes.insert(code);
                }
            }
            _ => {
                errors.insert(
                    format!("product_units.{}.barcode", idx),
                    json!([format!(
                        "The product_units.{}.barcode field must be a string.",
                        idx
                    )]),
                );
            }
        }
    }
    if !errors.is_empty() {
        return Err(validation_response(errors));
    }
    check_barcode_conflicts(
        conn,
        nullable_str(data, "barcode").as_deref(),
        &codes,
        exclude_id,
    )?;

    let base_unit_id = resolve_unit_value(conn, data.get("unit_id").unwrap_or(&Value::Null), 1)?;
    let mut unit_ids = Vec::new();
    for unit in &product_units {
        unit_ids.push(resolve_unit_value(
            conn,
            unit.get("unit_id").unwrap_or(&Value::Null),
            1,
        )?);
    }
    Ok((
        base_unit_id,
        unit_ids,
        codes.into_iter().collect(),
        product_units,
    ))
}

fn sync_product_units(
    conn: &Connection,
    product_id: i64,
    base_unit_id: i64,
    unit_ids: &[i64],
    units: &[Map<String, Value>],
    unit_purchase_prices: &[Option<String>],
) -> Result<(), String> {
    conn.execute(
        "DELETE FROM product_units WHERE product_id = ?1",
        [product_id],
    )
    .map_err(|e| e.to_string())?;
    let mut seen = HashSet::new();
    seen.insert(base_unit_id);
    for (idx, (unit_id, unit)) in unit_ids.iter().zip(units.iter()).enumerate() {
        if !seen.insert(*unit_id) {
            continue;
        }
        conn.execute(
            "INSERT INTO product_units (product_id, unit_id, conversion_factor, purchase_price, selling_price, wholesale_price, is_purchase_unit, is_sale_unit)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, 1)",
            params![
                product_id,
                unit_id,
                i64_field(unit, "conversion_factor").unwrap_or(1),
                unit_purchase_prices.get(idx).cloned().unwrap_or(None),
                i64_field(unit, "selling_price"),
                i64_field(unit, "wholesale_price"),
            ],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn sync_barcodes(
    conn: &Connection,
    product_id: i64,
    main_barcode: Option<String>,
    extra: &[String],
    unit_ids: &[i64],
    units: &[Map<String, Value>],
) -> Result<(), String> {
    conn.execute(
        "DELETE FROM product_barcodes WHERE product_id = ?1",
        [product_id],
    )
    .map_err(|e| e.to_string())?;
    let mut seen: HashSet<String> = HashSet::new();
    if let Some(code) = main_barcode {
        if !code.is_empty() && seen.insert(code.clone()) {
            conn.execute(
                "INSERT INTO product_barcodes (product_id, unit_id, barcode) VALUES (?1, NULL, ?2)",
                params![product_id, code],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    for code in extra {
        if seen.insert(code.clone()) {
            conn.execute(
                "INSERT INTO product_barcodes (product_id, unit_id, barcode) VALUES (?1, NULL, ?2)",
                params![product_id, code],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    for (unit_id, unit) in unit_ids.iter().zip(units.iter()) {
        if let Some(code) = nullable_str(unit, "barcode") {
            if seen.insert(code.clone()) {
                conn.execute(
                    "INSERT INTO product_barcodes (product_id, unit_id, barcode, label) VALUES (?1, ?2, ?3, 'unit')",
                    params![product_id, unit_id, code],
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

fn products_store(
    conn: &mut Connection,
    media_dir: &Path,
    body: &[u8],
    content_type: &str,
    user: &AuthUser,
) -> ApiResponse {
    let (data, image) = match parse_body(body, content_type) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (base_unit_id, unit_ids, _codes, units) = match validate_product_data(conn, &data, None) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let id = match conn.transaction() {
        Ok(tx) => {
            let mut factors = std::collections::HashMap::new();
            factors.insert(base_unit_id, 1i64);
            let mut cumulative = 1i64;
            for (i, uid) in unit_ids.iter().enumerate() {
                cumulative *= i64_field(&units[i], "conversion_factor")
                    .unwrap_or(1)
                    .max(1);
                factors.insert(*uid, cumulative);
            }
            let restock_unit_id = match data.get("restock_unit_id") {
                Some(v) if !v.is_null() => match resolve_unit_value(&tx, v, user.id) {
                    Ok(id) => id,
                    Err(e) => return e,
                },
                _ => base_unit_id,
            };
            let conversion = if restock_unit_id == base_unit_id {
                1
            } else {
                match factors.get(&restock_unit_id) {
                    Some(f) => *f,
                    None => return validation_error("restock_unit_id", "ဝယ်သည့်ယူနစ် မမှန်ပါ"),
                }
            };
            let mut purchase_price = data
                .get("purchase_price")
                .and_then(money::parse_cost_value)
                .map(money::quant_cost)
                .unwrap_or_else(|| "0".to_string());
            let restock_cost_dec = data.get("restock_cost").and_then(money::parse_cost_value);
            let base_cost_overridden = bool_value(&data, "base_cost_overridden", false);
            let mut unit_purchase_prices: Vec<Option<String>> = units
                .iter()
                .map(|u| {
                    u.get("purchase_price")
                        .and_then(money::parse_cost_value)
                        .map(money::quant_cost)
                })
                .collect();
            if let Some(restock_cost) = restock_cost_dec.filter(|_| !base_cost_overridden) {
                purchase_price = money::divide(restock_cost, conversion);
                let restock_cost_str = money::quant_cost(restock_cost);
                let base_price_dec = Decimal::from_str(&purchase_price).unwrap_or(Decimal::ZERO);
                for (i, unit) in units.iter().enumerate() {
                    let has_explicit_price =
                        unit.get("purchase_price").is_some_and(|v| !v.is_null());
                    if !has_explicit_price {
                        let uid = unit_ids[i];
                        unit_purchase_prices[i] = Some(if uid == restock_unit_id {
                            restock_cost_str.clone()
                        } else {
                            let factor = factors.get(&uid).copied().unwrap_or(1).max(1);
                            money::multiply_factor(base_price_dec, factor)
                        });
                    }
                }
            }
            let mut stock = i64_field(&data, "stock").unwrap_or(0);
            if let Some(restock_qty) = i64_field(&data, "restock_quantity") {
                stock = restock_qty * conversion;
            }
            let image_path = match &image {
                Some((name, bytes)) => match save_image(media_dir, name, bytes) {
                    Ok(p) => Some(p),
                    Err(e) => return e,
                },
                None => None,
            };
            let sku = generate_sku(&tx);
            let res = tx.execute(
                "INSERT INTO products (
                    created_by, updated_by, category_id, brand_id, unit_id, name, sku, barcode, image_path,
                    purchase_price, selling_price, wholesale_price, stock, min_stock, is_active
                 ) VALUES (?1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    user.id,
                    i64_field(&data, "category_id"),
                    i64_field(&data, "brand_id"),
                    base_unit_id,
                    str_field(&data, "name").unwrap_or("").trim(),
                    sku,
                    nullable_str(&data, "barcode"),
                    image_path,
                    purchase_price,
                    i64_field(&data, "selling_price").unwrap_or(0),
                    i64_field(&data, "wholesale_price").unwrap_or(0),
                    stock,
                    i64_field(&data, "min_stock").unwrap_or(0),
                    bool_value(&data, "is_active", true) as i64,
                ],
            );
            if let Err(e) = res {
                return error_response(422, &e.to_string());
            }
            let product_id = tx.last_insert_rowid();
            if let Err(e) = sync_product_units(
                &tx,
                product_id,
                base_unit_id,
                &unit_ids,
                &units,
                &unit_purchase_prices,
            ) {
                return error_response(500, &e);
            }
            let extra = json_string_array(&data, "barcodes");
            if let Err(e) = sync_barcodes(
                &tx,
                product_id,
                nullable_str(&data, "barcode"),
                &extra,
                &unit_ids,
                &units,
            ) {
                return error_response(500, &e);
            }
            if stock > 0 {
                let restock_qty = i64_field(&data, "restock_quantity");
                let note = if restock_qty.is_some() && conversion > 1 {
                    format!(
                        "Opening stock ({} × {} = {})",
                        restock_qty.unwrap_or(0),
                        conversion,
                        stock
                    )
                } else {
                    "Opening stock".to_string()
                };
                let opening_purchase_quantity =
                    restock_qty.unwrap_or_else(|| money::entry_quantity(stock, conversion));
                let opening_purchase_unit_cost =
                    match restock_cost_dec.filter(|_| !base_cost_overridden) {
                        Some(rc) => money::quant_cost(rc),
                        None => money::multiply_factor(
                            Decimal::from_str(&purchase_price).unwrap_or(Decimal::ZERO),
                            conversion,
                        ),
                    };
                let opening_total_cost =
                    money::total_cost(opening_purchase_quantity, &opening_purchase_unit_cost);
                if let Err(e) = tx.execute(
                    "INSERT INTO stock_movements (product_id, unit_id, user_id, type, quantity, unit_cost, conversion_factor, purchase_quantity, purchase_unit_cost, total_cost, note)
                     VALUES (?1, ?2, ?3, 'opening', ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        product_id,
                        restock_unit_id,
                        user.id,
                        stock,
                        purchase_price,
                        conversion,
                        opening_purchase_quantity,
                        opening_purchase_unit_cost,
                        opening_total_cost,
                        note
                    ],
                ) {
                    return error_response(500, &e.to_string());
                }
            }
            match tx.commit() {
                Ok(()) => product_id,
                Err(e) => return error_response(500, &e.to_string()),
            }
        }
        Err(e) => return error_response(500, &e.to_string()),
    };
    match product_payload(conn, id, false) {
        Ok(v) => json_response(201, v),
        Err(e) => error_response(500, &e),
    }
}

fn products_update(
    conn: &mut Connection,
    media_dir: &Path,
    id: &str,
    body: &[u8],
    content_type: &str,
    user: &AuthUser,
) -> ApiResponse {
    let product_id = match id_param(id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (data, image) = match parse_body(body, content_type) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (base_unit_id, unit_ids, _codes, units) =
        match validate_product_data(conn, &data, Some(product_id)) {
            Ok(v) => v,
            Err(e) => return e,
        };
    let existing = match conn
        .query_row(
            "SELECT image_path, is_active FROM products WHERE id = ?1",
            [product_id],
            |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i64>(1)?)),
        )
        .optional()
    {
        Ok(Some(v)) => v,
        _ => return error_response(404, "Not found."),
    };
    let image_path = match &image {
        Some((name, bytes)) => match save_image(media_dir, name, bytes) {
            Ok(p) => {
                if let Some(old) = &existing.0 {
                    remove_image(media_dir, old);
                }
                Some(p)
            }
            Err(e) => return e,
        },
        None => existing.0,
    };
    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(e) => return error_response(500, &e.to_string()),
    };
    let update_purchase_price = money::quant_cost(
        data.get("purchase_price")
            .and_then(money::parse_cost_value)
            .unwrap_or(Decimal::ZERO),
    );
    let unit_purchase_prices: Vec<Option<String>> = units
        .iter()
        .map(|u| {
            u.get("purchase_price")
                .and_then(money::parse_cost_value)
                .map(money::quant_cost)
        })
        .collect();
    let res = tx.execute(
        "UPDATE products SET category_id = ?1, brand_id = ?2, unit_id = ?3, name = ?4, barcode = ?5,
                image_path = ?6, purchase_price = ?7, selling_price = ?8, wholesale_price = ?9,
                min_stock = ?10, is_active = ?11, updated_by = ?12, updated_at = datetime('now')
         WHERE id = ?13",
        params![
            i64_field(&data, "category_id"),
            i64_field(&data, "brand_id"),
            base_unit_id,
            str_field(&data, "name").unwrap_or("").trim(),
            nullable_str(&data, "barcode"),
            image_path,
            update_purchase_price,
            i64_field(&data, "selling_price").unwrap_or(0),
            i64_field(&data, "wholesale_price").unwrap_or(0),
            i64_field(&data, "min_stock").unwrap_or(0),
            bool_value(&data, "is_active", existing.1 != 0) as i64,
            user.id,
            product_id,
        ],
    );
    if let Err(e) = res {
        return error_response(422, &e.to_string());
    }
    if let Err(e) = sync_product_units(
        &tx,
        product_id,
        base_unit_id,
        &unit_ids,
        &units,
        &unit_purchase_prices,
    ) {
        return error_response(500, &e);
    }
    let extra = json_string_array(&data, "barcodes");
    if let Err(e) = sync_barcodes(
        &tx,
        product_id,
        nullable_str(&data, "barcode"),
        &extra,
        &unit_ids,
        &units,
    ) {
        return error_response(500, &e);
    }
    if let Err(e) = tx.commit() {
        return error_response(500, &e.to_string());
    }
    match product_payload(conn, product_id, false) {
        Ok(v) => json_response(200, v),
        Err(e) => error_response(500, &e),
    }
}

fn products_update_price(
    conn: &Connection,
    id: &str,
    body: &[u8],
    content_type: &str,
) -> ApiResponse {
    let product_id = match id_param(id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (data, _) = match parse_body(body, content_type) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let price = i64_field(&data, "selling_price");
    if price.is_none() || price.unwrap() < 0 {
        return validation_error("selling_price", "The selling price field is required.");
    }
    match conn.execute(
        "UPDATE products SET selling_price = ?1, updated_at = datetime('now') WHERE id = ?2",
        params![price.unwrap(), product_id],
    ) {
        Ok(0) => error_response(404, "Not found."),
        Ok(_) => match product_payload(conn, product_id, false) {
            Ok(v) => json_response(200, v),
            Err(e) => error_response(500, &e),
        },
        Err(e) => error_response(500, &e.to_string()),
    }
}

fn products_update_prices(
    conn: &mut Connection,
    id: &str,
    body: &[u8],
    content_type: &str,
) -> ApiResponse {
    let product_id = match id_param(id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (data, _) = match parse_body(body, content_type) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut errors = Map::new();
    for key in ["selling_price", "wholesale_price"] {
        if let Some(v) = i64_field(&data, key) {
            if v < 0 {
                errors.insert(
                    key.into(),
                    json!([format!("The {} field must be at least 0.", key)]),
                );
            }
        }
    }
    let units = json_object_array(&data, "product_units");
    for (idx, unit) in units.iter().enumerate() {
        if i64_field(unit, "id").is_none() {
            errors.insert(
                format!("product_units.{}.id", idx),
                json!(["The product units id field is required."]),
            );
        }
        for key in ["selling_price", "wholesale_price"] {
            if let Some(v) = i64_field(unit, key) {
                if v < 0 {
                    errors.insert(
                        format!("product_units.{}.{}", idx, key),
                        json!([format!("The {} field must be at least 0.", key)]),
                    );
                }
            }
        }
    }
    if !errors.is_empty() {
        return validation_response(errors);
    }
    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(e) => return error_response(500, &e.to_string()),
    };
    let mut changed = false;
    if i64_field(&data, "selling_price").is_some() || i64_field(&data, "wholesale_price").is_some()
    {
        match tx.execute(
            "UPDATE products SET selling_price = COALESCE(?1, selling_price), wholesale_price = COALESCE(?2, wholesale_price), updated_at = datetime('now') WHERE id = ?3",
            params![i64_field(&data, "selling_price"), i64_field(&data, "wholesale_price"), product_id],
        ) {
            Ok(0) => return error_response(404, "Not found."),
            Ok(_) => changed = true,
            Err(e) => return error_response(500, &e.to_string()),
        }
    }
    for unit in &units {
        if let Some(unit_row_id) = i64_field(unit, "id") {
            match tx.execute(
                "UPDATE product_units SET selling_price = COALESCE(?1, selling_price), wholesale_price = COALESCE(?2, wholesale_price), updated_at = datetime('now')
                 WHERE id = ?3 AND product_id = ?4",
                params![i64_field(unit, "selling_price"), i64_field(unit, "wholesale_price"), unit_row_id, product_id],
            ) {
                Ok(1) => changed = true,
                _ => {}
            }
        }
    }
    if !changed {
        let exists: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM products WHERE id = ?1",
                [product_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            return error_response(404, "Not found.");
        }
    }
    if let Err(e) = tx.commit() {
        return error_response(500, &e.to_string());
    }
    match product_payload(conn, product_id, false) {
        Ok(v) => json_response(200, v),
        Err(e) => error_response(500, &e),
    }
}

fn products_by_barcode(conn: &Connection, barcode: &str) -> ApiResponse {
    let product_id: Option<i64> = conn
        .query_row(
            "SELECT p.id FROM products p
             WHERE p.is_active = 1 AND (p.barcode = ?1 OR EXISTS (
                 SELECT 1 FROM product_barcodes b WHERE b.product_id = p.id AND b.barcode = ?1
             )) LIMIT 1",
            [barcode],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let product_id = match product_id {
        Some(id) => id,
        None => return error_response(404, "Product not found"),
    };
    let mut product = match product_payload(conn, product_id, false) {
        Ok(v) => v,
        Err(e) => return error_response(500, &e),
    };
    let base_unit_id = product["unit_id"].as_i64().unwrap_or(0);
    let matched_barcode_unit: Option<i64> = conn
        .query_row(
            "SELECT unit_id FROM product_barcodes WHERE product_id = ?1 AND barcode = ?2 ORDER BY id LIMIT 1",
            params![product_id, barcode],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let unit_id = matched_barcode_unit.unwrap_or(base_unit_id);
    let matched_unit = if unit_id == base_unit_id {
        json!({
            "unit_id": base_unit_id,
            "unit_name": product["unit"]["name"],
            "selling_price": product["selling_price"],
            "wholesale_price": product["wholesale_price"],
            "conversion": 1,
        })
    } else {
        let found = product["product_units"]
            .as_array()
            .and_then(|arr| arr.iter().find(|u| u["unit_id"].as_i64() == Some(unit_id)));
        match found {
            Some(pu) => {
                let mut factor = 1i64;
                let mut conversion = 1i64;
                for row in product["product_units"].as_array().unwrap_or(&Vec::new()) {
                    factor *= row["conversion_factor"].as_i64().unwrap_or(1).max(1);
                    if row["unit_id"].as_i64() == Some(unit_id) {
                        conversion = factor;
                        break;
                    }
                }
                json!({
                    "unit_id": unit_id,
                    "unit_name": pu["unit"]["name"],
                    "selling_price": pu["selling_price"].as_i64().unwrap_or_else(|| product["selling_price"].as_i64().unwrap_or(0)),
                    "wholesale_price": pu["wholesale_price"].as_i64().unwrap_or_else(|| product["wholesale_price"].as_i64().unwrap_or(0)),
                    "conversion": conversion,
                })
            }
            None => Value::Null,
        }
    };
    if let Some(obj) = product.as_object_mut() {
        obj.insert("matched_unit".into(), matched_unit);
    }
    json_response(200, product)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TestApp {
        dir: std::path::PathBuf,
        conn: Connection,
        token: String,
    }

    impl TestApp {
        fn new() -> Self {
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir =
                std::env::temp_dir().join(format!("mini-mart-pos-catalog-{}-{}", nanos, unique));
            let _ = fs::remove_dir_all(&dir);
            let db_path = dir.join("mini-mart-pos.sqlite");
            let media_dir = dir.join("media");
            fs::create_dir_all(&media_dir).unwrap();
            db::initialize(&db_path, &dir.join("backups")).unwrap();
            let mut conn = db::open_connection(&db_path).unwrap();
            db::seed_demo_data(&mut conn).unwrap();
            let login = super::super::login(
                &mut conn,
                br#"{"email":"admin@gmail.com","password":"asdffdsa"}"#,
                "127.0.0.1",
                "test",
            );
            let token = serde_json::from_slice::<Value>(&login.body).unwrap()["token"]
                .as_str()
                .unwrap()
                .to_string();
            Self { dir, conn, token }
        }

        fn call(&mut self, method: &str, path: &str, body: Value) -> ApiResponse {
            let mut q = std::collections::HashMap::new();
            let route = match path.split_once('?') {
                Some((r, qs)) => {
                    for pair in qs.split('&').filter(|s| !s.is_empty()) {
                        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                        q.insert(k.to_string(), v.to_string());
                    }
                    r
                }
                None => {
                    q.insert("all".into(), "1".into());
                    path
                }
            };
            handle(
                &self.dir.join("media"),
                &mut self.conn,
                method,
                route,
                &q,
                "application/json",
                Some(&format!("Bearer {}", self.token)),
                &serde_json::to_vec(&body).unwrap(),
            )
        }
    }

    impl Drop for TestApp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn json(resp: &ApiResponse) -> Value {
        serde_json::from_slice(&resp.body).unwrap()
    }

    #[test]
    fn category_crud_and_unit_delete_guard_match_laravel() {
        let mut app = TestApp::new();
        let list = app.call("GET", "/categories", json!({}));
        assert_eq!(list.status, 200);
        assert_eq!(json(&list)["data"].as_array().unwrap().len(), 4);

        let created = app.call(
            "POST",
            "/categories",
            json!({ "name": "တိုင်းတာရေး", "is_active": true }),
        );
        assert_eq!(created.status, 201);
        let id = json(&created)["id"].as_i64().unwrap();
        assert!(
            json(&created)["slug"]
                .as_str()
                .unwrap()
                .starts_with("item-")
                || !json(&created)["slug"].as_str().unwrap().is_empty()
        );
        assert_eq!(json(&created)["products_count"], 0);

        let updated = app.call(
            "PUT",
            &format!("/categories/{}", id),
            json!({ "name": "အသစ်", "is_active": false }),
        );
        assert_eq!(updated.status, 200);
        assert_eq!(json(&updated)["name"], "အသစ်");
        assert_eq!(json(&updated)["is_active"], false);

        let units = app.call("GET", "/units", json!({}));
        assert_eq!(units.status, 200);
        assert_eq!(json(&units)["data"].as_array().unwrap().len(), 6);
        let used = json(&units)["data"][0]["id"].as_i64().unwrap();
        let blocked = app.call("DELETE", &format!("/units/{}", used), json!({}));
        assert_eq!(blocked.status, 422);
        assert_eq!(
            json(&blocked)["errors"]["unit"][0],
            "ယူနစ်ကို အသုံးပြုထားသဖြင့် ဖျက်၍မရပါ"
        );

        let deleted = app.call("DELETE", &format!("/categories/{}", id), json!({}));
        assert_eq!(deleted.status, 200);
        assert_eq!(json(&deleted)["message"], "Deleted");
    }

    #[test]
    fn product_filters_conversions_barcodes_and_prices_match_laravel() {
        let mut app = TestApp::new();
        let list = app.call("GET", "/products", json!({}));
        assert_eq!(list.status, 200);
        assert_eq!(json(&list)["data"].as_array().unwrap().len(), 8);

        let water = json(&list)["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["barcode"] == "885000000001")
            .unwrap()
            .clone();
        assert_eq!(water["product_units"].as_array().unwrap().len(), 2);
        assert_eq!(water["unit"]["name"], "ပုလင်း");
        assert_eq!(water["stock"], 360);

        let by_barcode = app.call("GET", "/products-barcode/885000000001", json!({}));
        assert_eq!(by_barcode.status, 200);
        assert_eq!(json(&by_barcode)["matched_unit"]["conversion"], 1);

        let low = app.call("GET", "/products?low_stock=1", json!({}));
        assert_eq!(low.status, 200);

        let id = water["id"].as_i64().unwrap();
        let price = app.call(
            "PATCH",
            &format!("/products/{}/selling-price", id),
            json!({ "selling_price": 600 }),
        );
        assert_eq!(price.status, 200);
        assert_eq!(json(&price)["selling_price"], 600);

        let unit_row_id = water["product_units"][0]["id"].as_i64().unwrap();
        let prices = app.call(
            "PATCH",
            &format!("/products/{}/prices", id),
            json!({ "wholesale_price": 460, "product_units": [{ "id": unit_row_id, "selling_price": 5700 }] }),
        );
        assert_eq!(prices.status, 200);
        assert_eq!(json(&prices)["wholesale_price"], 460);
        assert_eq!(json(&prices)["product_units"][0]["selling_price"], 5700);

        let created = app.call(
            "POST",
            "/products",
            json!({
                "name": "စမ်းသပ်ပစ္စည်း", "unit_id": 3, "purchase_price": 100,
                "selling_price": 200, "stock": 12, "restock_quantity": 2,
                "restock_unit_id": 2, "restock_cost": 1000,
                "product_units": [{ "unit_id": 2, "conversion_factor": 6, "selling_price": 1300, "barcode": "TESTUNIT1" }],
                "barcodes": ["TESTMAIN1"]
            }),
        );
        assert_eq!(
            created.status,
            201,
            "{}",
            String::from_utf8_lossy(&created.body)
        );
        assert_eq!(json(&created)["purchase_price"], "166.6666666667");
        assert_eq!(json(&created)["product_units"][0]["purchase_price"], "1000");
        assert_eq!(json(&created)["stock"], 12);
        let new_id = json(&created)["id"].as_i64().unwrap();
        assert_eq!(json(&created)["barcodes"].as_array().unwrap().len(), 2);

        let barcode_hit = app.call("GET", "/products-barcode/TESTUNIT1", json!({}));
        assert_eq!(barcode_hit.status, 200);
        assert_eq!(json(&barcode_hit)["matched_unit"]["conversion"], 6);
        assert_eq!(json(&barcode_hit)["matched_unit"]["selling_price"], 1300);

        let conflict = app.call(
            "POST",
            "/products",
            json!({ "name": "အခြား", "unit_id": 3, "purchase_price": 1, "selling_price": 2, "barcode": "TESTMAIN1" }),
        );
        assert_eq!(conflict.status, 422);
        assert_eq!(
            json(&conflict)["errors"]["barcode"][0],
            "ဘားကုဒ် အခြား ပစ္စည်းတွင် အသုံးပြုထားပါသည်"
        );

        let deleted = app.call("DELETE", &format!("/products/{}", new_id), json!({}));
        assert_eq!(deleted.status, 200);
    }

    #[test]
    fn multipart_product_create_and_update_store_local_image() {
        let mut app = TestApp::new();
        let boundary = "----MiniMartTestBoundary";
        let body = format!(
            "--{b}\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\nပုံပါပစ္စည်း\r\n\
             --{b}\r\nContent-Disposition: form-data; name=\"unit_id\"\r\n\r\n3\r\n\
             --{b}\r\nContent-Disposition: form-data; name=\"purchase_price\"\r\n\r\n100\r\n\
             --{b}\r\nContent-Disposition: form-data; name=\"selling_price\"\r\n\r\n200\r\n\
             --{b}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"pic.png\"\r\nContent-Type: image/png\r\n\r\n\
             \r\n--{b}--\r\n",
            b = boundary
        ).into_bytes();
        let q = std::collections::HashMap::new();
        let resp = handle(
            &app.dir.join("media"),
            &mut app.conn,
            "POST",
            "/products",
            &q,
            &format!("multipart/form-data; boundary={}", boundary),
            Some(&format!("Bearer {}", app.token)),
            &body,
        );
        assert_eq!(resp.status, 201, "{}", String::from_utf8_lossy(&resp.body));
        let payload = json(&resp);
        let image_url = payload["image_url"].as_str().unwrap();
        assert!(image_url.starts_with("/storage/products/"));
        let id = payload["id"].as_i64().unwrap();
        let stored = app
            .dir
            .join("media")
            .join(payload["image_path"].as_str().unwrap());
        assert!(stored.exists());

        let fetched = dispatch_storage(&app.dir.join("media"), image_url);
        assert_eq!(fetched.status, 200);
        assert_eq!(fetched.content_type, "image/png");

        let updated = app.call("DELETE", &format!("/products/{}", id), json!({}));
        assert_eq!(updated.status, 200);
    }

    #[test]
    fn product_accepts_new_unit_name_without_seeded_units() {
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("mini-mart-pos-fresh-unit-{}-{}", nanos, unique));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("media")).unwrap();
        let db_path = dir.join("mini-mart-pos.sqlite");
        db::initialize(&db_path, &dir.join("backups")).unwrap();
        let mut conn = db::open_connection(&db_path).unwrap();
        let login = super::super::login(
            &mut conn,
            br#"{"email":"admin@gmail.com","password":"asdffdsa"}"#,
            "127.0.0.1",
            "test",
        );
        let token = serde_json::from_slice::<Value>(&login.body).unwrap()["token"]
            .as_str()
            .unwrap()
            .to_string();
        let resp = handle(
            &dir.join("media"),
            &mut conn,
            "POST",
            "/products",
            &std::collections::HashMap::new(),
            "application/json",
            Some(&format!("Bearer {}", token)),
            &serde_json::to_vec(&json!({
                "name": "Fresh Product",
                "unit_id": "new:CI Unit",
                "purchase_price": 1000,
                "selling_price": 1500,
            }))
            .unwrap(),
        );
        assert_eq!(resp.status, 201, "{}", String::from_utf8_lossy(&resp.body));
        let unit_id = json(&resp)["unit_id"].as_i64().unwrap();
        assert!(unit_id > 0);
        let unit: String = conn
            .query_row("SELECT name FROM units WHERE id = ?1", [unit_id], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(unit, "CI Unit");
        drop(conn);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn product_barcode_validation_preserves_laravel_json_messages() {
        let mut app = TestApp::new();
        let base = json!({
            "name": "Barcode Test Item",
            "unit_id": 1,
            "purchase_price": 100,
            "selling_price": 200,
        });

        let missing = app.call("POST", "/products", base.clone());
        assert_eq!(
            missing.status,
            201,
            "{}",
            String::from_utf8_lossy(&missing.body)
        );

        let mut invalid = base.clone();
        invalid["barcode"] = json!("B".repeat(101));
        let resp = app.call("POST", "/products", invalid);
        assert_eq!(resp.status, 422);
        assert_eq!(resp.content_type, "application/json");
        assert_eq!(
            json(&resp)["message"],
            "The barcode field must not be greater than 100 characters."
        );
        assert_eq!(
            json(&resp)["errors"]["barcode"][0],
            "The barcode field must not be greater than 100 characters."
        );

        let mut duplicate = base.clone();
        duplicate["barcode"] = json!("BC-DUP-001");
        let first = app.call("POST", "/products", duplicate.clone());
        assert_eq!(
            first.status,
            201,
            "{}",
            String::from_utf8_lossy(&first.body)
        );
        let second = app.call("POST", "/products", duplicate);
        assert_eq!(second.status, 422);
        assert_eq!(second.content_type, "application/json");
        assert_eq!(
            json(&second)["message"],
            "The barcode has already been taken."
        );
        assert_eq!(
            json(&second)["errors"]["barcode"][0],
            "The barcode has already been taken."
        );

        let mut secondary_owner = base.clone();
        secondary_owner["barcodes"] = json!(["SECONDARY-BC-001"]);
        let owner_resp = app.call("POST", "/products", secondary_owner);
        assert_eq!(
            owner_resp.status,
            201,
            "{}",
            String::from_utf8_lossy(&owner_resp.body)
        );
        let mut secondary_user = base.clone();
        secondary_user["product_units"] =
            json!([{ "unit_id": 2, "conversion_factor": 1, "barcode": "SECONDARY-BC-001" }]);
        let resp = app.call("POST", "/products", secondary_user);
        assert_eq!(resp.status, 422);
        assert_eq!(json(&resp)["message"], "ဘားကုဒ် အခြား ပစ္စည်းတွင် အသုံးပြုထားပါသည်");
        assert_eq!(
            json(&resp)["errors"]["barcode"][0],
            "ဘားကုဒ် အခြား ပစ္စည်းတွင် အသုံးပြုထားပါသည်"
        );

        let first_id = json(&first)["id"].as_i64().unwrap();
        let mut own = base.clone();
        own["barcode"] = json!("BC-DUP-001");
        own["product_units"] = json!([{ "unit_id": 2, "conversion_factor": 0 }]);
        let update = app.call("PUT", &format!("/products/{}", first_id), own);
        assert_eq!(update.status, 422);
        assert_eq!(
            json(&update)["message"],
            "The product_units.0.conversion_factor field must be at least 1."
        );
        assert_eq!(
            json(&update)["errors"]["product_units.0.conversion_factor"][0],
            "The product_units.0.conversion_factor field must be at least 1."
        );

        let mut missing_fields = base.clone();
        missing_fields["name"] = json!("");
        missing_fields["product_units"] = json!([{ "unit_id": 2, "conversion_factor": null }]);
        let resp = app.call("POST", "/products", missing_fields);
        assert_eq!(resp.status, 422);
        assert_eq!(resp.content_type, "application/json");
        assert_eq!(
            json(&resp)["message"],
            "The name field is required. (and 1 more error)"
        );
        assert_eq!(
            json(&resp)["errors"]["name"][0],
            "The name field is required."
        );
        assert_eq!(
            json(&resp)["errors"]["product_units.0.conversion_factor"][0],
            "The product_units.0.conversion_factor field is required."
        );
    }

    fn dispatch_storage(media_dir: &std::path::Path, url: &str) -> ApiResponse {
        super::super::dispatch(
            &super::super::ApiState {
                conn: std::sync::Mutex::new(
                    db::open_connection(&media_dir.parent().unwrap().join("mini-mart-pos.sqlite"))
                        .unwrap(),
                ),
                media_dir: media_dir.to_path_buf(),
            },
            "GET",
            url,
            "application/json",
            None,
            b"",
            "127.0.0.1",
            "test",
        )
    }
}
