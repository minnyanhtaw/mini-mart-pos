use std::collections::HashMap;
use std::str::FromStr;

use rusqlite::{params, Connection, OptionalExtension};
use rust_decimal::Decimal;
use serde_json::{json, Map, Value};

use crate::money;

use super::catalog::{product_payload, query_json_rows, sql_param};
use super::{
    error_response, i64_field, i64_param, json_response, paginate_response, parse_form, parse_json,
    validation_response, ApiResponse, AuthUser,
};

pub(super) fn handle(
    conn: &mut Connection,
    user: &AuthUser,
    method: &str,
    path: &str,
    query: &HashMap<String, String>,
    content_type: &str,
    body: &[u8],
) -> ApiResponse {
    let segments: Vec<&str> = path
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    match segments.as_slice() {
        ["customers"] => match method {
            "GET" => customers_index(conn, query),
            "POST" => customers_store(conn, user, body, content_type),
            _ => error_response(404, "Not found."),
        },
        ["customers", id] => match method {
            "GET" => customers_show(conn, id),
            "PUT" | "PATCH" => customers_update(conn, user, id, body, content_type),
            "DELETE" => customers_destroy(conn, id),
            _ => error_response(404, "Not found."),
        },
        ["customers", id, "statement"] if method == "GET" => customers_statement(conn, id, query),
        ["customers", id, "payments"] if method == "POST" => {
            customers_repayment(conn, user, id, body, content_type)
        }
        ["inventory"] if method == "GET" => inventory_index(conn, query),
        ["inventory", "adjustments"] if method == "POST" => {
            inventory_adjust(conn, user, body, content_type)
        }
        ["stock-movements"] if method == "GET" => stock_movements_index(conn, query),
        _ => super::sales::handle(conn, user, method, path, query, content_type, body),
    }
}

fn parse_body(body: &[u8], content_type: &str) -> Result<Map<String, Value>, ApiResponse> {
    if content_type
        .to_ascii_lowercase()
        .starts_with("multipart/form-data")
        || content_type
            .to_ascii_lowercase()
            .starts_with("application/x-www-form-urlencoded")
    {
        parse_form(body, content_type).map(|(data, _)| data)
    } else {
        parse_json(body)
    }
}

fn id_param(id: &str) -> Result<i64, ApiResponse> {
    id.parse::<i64>()
        .map_err(|_| error_response(404, "Not found."))
}

fn nullable_str(data: &Map<String, Value>, key: &str) -> Option<String> {
    data.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn validation_error(key: &str, message: impl AsRef<str>) -> ApiResponse {
    let mut errors = Map::new();
    errors.insert(key.into(), json!([message.as_ref()]));
    validation_response(errors)
}

fn customer_payload(conn: &Connection, id: i64) -> Option<Value> {
    query_json_rows(conn, "SELECT * FROM customers WHERE id = ?1", &[json!(id)])
        .into_iter()
        .next()
}

fn customers_index(conn: &Connection, query: &HashMap<String, String>) -> ApiResponse {
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<Value> = Vec::new();
    if let Some(search) = query.get("search").filter(|s| !s.is_empty()) {
        clauses.push("name LIKE ?".into());
        params.push(json!(format!("%{}%", search)));
    }
    match query.get("credit_status").map(|s| s.as_str()) {
        Some("due") => clauses.push("outstanding_balance > 0".into()),
        Some("clear") => clauses.push("outstanding_balance = 0".into()),
        _ => {}
    }
    let sort = match query.get("sort").map(|s| s.as_str()) {
        Some("created_at") => "created_at",
        Some("outstanding_balance") => "outstanding_balance",
        _ => "name",
    };
    let dir = if query.get("dir").map(|s| s.as_str()) == Some("desc") {
        "DESC"
    } else {
        "ASC"
    };
    let sql = format!(
        "SELECT * FROM customers WHERE 1=1 {}{} ORDER BY {} {}",
        if clauses.is_empty() {
            String::new()
        } else {
            format!("AND {}", clauses.join(" AND "))
        },
        "",
        sort,
        dir
    );
    let rows = query_json_rows(conn, &sql, &params);
    if super::bool_param(query, "all") {
        return json_response(200, json!({ "data": rows }));
    }
    let total = rows.len() as i64;
    let page = i64_param(query, "page").unwrap_or(1).max(1);
    let per_page = i64_param(query, "per_page").unwrap_or(10).clamp(1, 100);
    let items: Vec<Value> = rows
        .into_iter()
        .skip(((page - 1) * per_page) as usize)
        .take(per_page as usize)
        .collect();
    json_response(200, paginate_response(items, total, page, per_page))
}

fn customers_show(conn: &Connection, id: &str) -> ApiResponse {
    match id_param(id) {
        Ok(id) => match customer_payload(conn, id) {
            Some(v) => json_response(200, v),
            None => error_response(404, "Not found."),
        },
        Err(e) => e,
    }
}

fn customers_store(
    conn: &mut Connection,
    user: &AuthUser,
    body: &[u8],
    content_type: &str,
) -> ApiResponse {
    let data = match parse_body(body, content_type) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut errors = Map::new();
    let name = str_field(&data, "name").unwrap_or("").trim().to_string();
    if name.is_empty() || name.chars().count() > 255 {
        errors.insert("name".into(), json!(["The name field is required."]));
    }
    if let Some(opening) = i64_field(&data, "opening_balance") {
        if opening < 0 {
            errors.insert(
                "opening_balance".into(),
                json!(["The opening balance field must be at least 0."]),
            );
        }
    }
    if !errors.is_empty() {
        return validation_response(errors);
    }
    let opening_balance = i64_field(&data, "opening_balance").unwrap_or(0).max(0);
    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(e) => return error_response(500, &e.to_string()),
    };
    if let Err(e) = tx.execute(
        "INSERT INTO customers (created_by, updated_by, name, phone, email, address, outstanding_balance)
         VALUES (?1, ?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            user.id,
            name,
            nullable_str(&data, "phone"),
            nullable_str(&data, "email"),
            nullable_str(&data, "address"),
            opening_balance,
        ],
    ) {
        return error_response(422, &e.to_string());
    }
    let id = tx.last_insert_rowid();
    if opening_balance > 0 {
        if let Err(e) = tx.execute(
            "INSERT INTO customer_credit_ledgers (customer_id, user_id, type, amount, balance_after, note)
             VALUES (?1, ?2, 'opening', ?3, ?3, 'စတင်အကြွေးကျန်ငွေ')",
            params![id, user.id, opening_balance],
        ) {
            return error_response(500, &e.to_string());
        }
    }
    if let Err(e) = tx.commit() {
        return error_response(500, &e.to_string());
    }
    json_response(201, customer_payload(conn, id).unwrap_or(json!({})))
}

fn customers_update(
    conn: &Connection,
    user: &AuthUser,
    id: &str,
    body: &[u8],
    content_type: &str,
) -> ApiResponse {
    let customer_id = match id_param(id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let data = match parse_body(body, content_type) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let name = str_field(&data, "name").unwrap_or("").trim().to_string();
    if name.is_empty() || name.chars().count() > 255 {
        return validation_error("name", "The name field is required.");
    }
    if customer_payload(conn, customer_id).is_none() {
        return error_response(404, "Not found.");
    }
    match conn.execute(
        "UPDATE customers SET name = ?1, updated_by = ?2, updated_at = datetime('now') WHERE id = ?3",
        params![name, user.id, customer_id],
    ) {
        Ok(_) => json_response(200, customer_payload(conn, customer_id).unwrap_or(json!({}))),
        Err(e) => error_response(500, &e.to_string()),
    }
}

fn customers_destroy(conn: &Connection, id: &str) -> ApiResponse {
    let customer_id = match id_param(id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    match conn.execute("DELETE FROM customers WHERE id = ?1", [customer_id]) {
        Ok(0) => error_response(404, "Not found."),
        Ok(_) => json_response(200, json!({ "message": "Deleted" })),
        Err(e) => error_response(500, &e.to_string()),
    }
}

fn customers_statement(
    conn: &Connection,
    id: &str,
    query: &HashMap<String, String>,
) -> ApiResponse {
    let customer_id = match id_param(id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let customer = match customer_payload(conn, customer_id) {
        Some(v) => v,
        None => return error_response(404, "Not found."),
    };
    let due_sales = query_json_rows(
        conn,
        "SELECT id, invoice_no, grand_total, paid_amount, due_amount, payment_status, created_at
         FROM sales WHERE customer_id = ?1 AND payment_status = 'due' AND due_amount > 0
         ORDER BY id DESC LIMIT 50",
        &[json!(customer_id)],
    );
    let due_sales_total: i64 = due_sales
        .iter()
        .filter_map(|s| s["due_amount"].as_i64())
        .sum();
    let total_repaid: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount), 0) FROM payments WHERE customer_id = ?1 AND type = 'repayment'",
            [customer_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let per_page = i64_param(query, "per_page").unwrap_or(50).clamp(1, 100);
    let ledgers: Vec<Value> = query_json_rows(
        conn,
        "SELECT l.*, u.name AS user_name
         FROM customer_credit_ledgers l LEFT JOIN users u ON u.id = l.user_id
         WHERE l.customer_id = ?1 ORDER BY l.created_at DESC, l.id DESC LIMIT ?2",
        &[json!(customer_id), json!(per_page)],
    )
    .into_iter()
    .map(|mut row| {
        if let Some(obj) = row.as_object_mut() {
            let user_name = obj.remove("user_name");
            let user_id = obj.get("user_id").cloned().unwrap_or(Value::Null);
            obj.insert(
                "user".into(),
                user_name
                    .map(|name| json!({"id": user_id, "name": name}))
                    .unwrap_or(Value::Null),
            );
        }
        row
    })
    .collect();
    json_response(
        200,
        json!({
            "customer": customer,
            "summary": {
                "outstanding_balance": customer["outstanding_balance"],
                "credit_limit": customer["credit_limit"],
                "due_sales_total": due_sales_total,
                "total_repaid": total_repaid,
            },
            "ledgers": ledgers,
            "due_sales": due_sales,
        }),
    )
}

fn payment_payload(conn: &Connection, id: i64) -> Option<Value> {
    query_json_rows(conn, "SELECT * FROM payments WHERE id = ?1", &[json!(id)])
        .into_iter()
        .next()
}

fn customers_repayment(
    conn: &mut Connection,
    user: &AuthUser,
    id: &str,
    body: &[u8],
    content_type: &str,
) -> ApiResponse {
    let customer_id = match id_param(id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let data = match parse_body(body, content_type) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut errors = Map::new();
    let amount = i64_field(&data, "amount");
    let method = str_field(&data, "method").unwrap_or("").trim().to_string();
    if amount.is_none() || amount.unwrap() < 1 {
        errors.insert("amount".into(), json!(["The amount field is required."]));
    }
    if !matches!(method.as_str(), "cash" | "card" | "transfer") {
        errors.insert("method".into(), json!(["The selected method is invalid."]));
    }
    if let Some(reference) = str_field(&data, "reference") {
        if reference.chars().count() > 100 {
            errors.insert(
                "reference".into(),
                json!(["The reference field may not be greater than 100 characters."]),
            );
        }
    }
    if let Some(note) = str_field(&data, "note") {
        if note.chars().count() > 1000 {
            errors.insert(
                "note".into(),
                json!(["The note field may not be greater than 1000 characters."]),
            );
        }
    }
    if !errors.is_empty() {
        return validation_response(errors);
    }
    let amount = amount.unwrap();
    let reference = nullable_str(&data, "reference");
    let note = nullable_str(&data, "note");
    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(e) => return error_response(500, &e.to_string()),
    };
    let outstanding: Option<i64> = tx
        .query_row(
            "SELECT outstanding_balance FROM customers WHERE id = ?1",
            [customer_id],
            |r| r.get(0),
        )
        .optional()
        .unwrap_or(None);
    let outstanding = match outstanding {
        Some(v) => v,
        None => return error_response(404, "Not found."),
    };
    if amount > outstanding {
        return validation_error("amount", "ပမာဏ ကြွေးလက်ကျန်ထက် ပိုနေပါသည်");
    }
    let due_sales = query_json_rows(
        &tx,
        "SELECT id, invoice_no, due_amount FROM sales
         WHERE customer_id = ?1 AND payment_status = 'due' AND due_amount > 0 ORDER BY id",
        &[json!(customer_id)],
    );
    let mut remaining = amount;
    let mut payment_ids: Vec<i64> = Vec::new();
    for sale in due_sales {
        if remaining <= 0 {
            break;
        }
        let sale_id = sale["id"].as_i64().unwrap_or(0);
        let due = sale["due_amount"].as_i64().unwrap_or(0);
        let invoice_no = sale["invoice_no"].as_str().unwrap_or("");
        let apply = remaining.min(due);
        let new_due = due - apply;
        if let Err(e) = tx.execute(
            "UPDATE sales SET due_amount = ?1, paid_amount = paid_amount + ?2, payment_status = ?3, updated_at = datetime('now') WHERE id = ?4",
            params![new_due, apply, if new_due <= 0 { "paid" } else { "due" }, sale_id],
        ) {
            return error_response(500, &e.to_string());
        }
        let payment_note = note
            .clone()
            .unwrap_or_else(|| format!("အကြွေးဆပ်ငွေ {}", invoice_no));
        if let Err(e) = tx.execute(
            "INSERT INTO payments (created_by, updated_by, sale_id, customer_id, user_id, amount, method, reference, type, note)
             VALUES (?1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, 'repayment', ?8)",
            params![user.id, sale_id, customer_id, user.id, apply, method, reference, payment_note],
        ) {
            return error_response(500, &e.to_string());
        }
        payment_ids.push(tx.last_insert_rowid());
        remaining -= apply;
    }
    if remaining > 0 {
        let payment_note = note.clone().unwrap_or_else(|| "အကြွေးဆပ်ငွေ".to_string());
        if let Err(e) = tx.execute(
            "INSERT INTO payments (created_by, updated_by, customer_id, user_id, amount, method, reference, type, note)
             VALUES (?1, ?1, ?2, ?3, ?4, ?5, ?6, 'repayment', ?7)",
            params![user.id, customer_id, user.id, remaining, method, reference, payment_note],
        ) {
            return error_response(500, &e.to_string());
        }
        payment_ids.push(tx.last_insert_rowid());
    }
    if let Err(e) = tx.execute(
        "UPDATE customers SET outstanding_balance = outstanding_balance - ?1, updated_at = datetime('now') WHERE id = ?2",
        params![amount, customer_id],
    ) {
        return error_response(500, &e.to_string());
    }
    let balance_after: i64 = tx
        .query_row(
            "SELECT outstanding_balance FROM customers WHERE id = ?1",
            [customer_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if let Err(e) = tx.execute(
        "INSERT INTO customer_credit_ledgers (customer_id, user_id, type, amount, balance_after, reference_type, reference_id, note)
         VALUES (?1, ?2, 'repayment', ?3, ?4, 'App\\Models\\Payment', ?5, ?6)",
        params![customer_id, user.id, -amount, balance_after, payment_ids[0], note.unwrap_or_else(|| "အကြွေးဆပ်ငွေ".to_string())],
    ) {
        return error_response(500, &e.to_string());
    }
    if let Err(e) = tx.commit() {
        return error_response(500, &e.to_string());
    }
    let payments: Vec<Value> = payment_ids
        .iter()
        .filter_map(|id| payment_payload(conn, *id))
        .collect();
    json_response(
        201,
        json!({
            "customer": customer_payload(conn, customer_id).unwrap_or(json!({})),
            "payments": payments,
            "payment": payments.first().cloned().unwrap_or(Value::Null),
        }),
    )
}

fn inventory_index(conn: &Connection, query: &HashMap<String, String>) -> ApiResponse {
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<Value> = Vec::new();
    if let Some(search) = query.get("search").filter(|s| !s.is_empty()) {
        let term = format!("%{}%", search);
        clauses.push("(p.name LIKE ? OR p.sku LIKE ? OR p.barcode LIKE ?)".into());
        for _ in 0..3 {
            params.push(json!(term));
        }
    }
    match query.get("stock_status").map(|s| s.as_str()) {
        Some("low") => clauses.push("p.stock <= p.min_stock AND p.stock > 0".into()),
        Some("out") => clauses.push("p.stock = 0".into()),
        Some("in") => clauses.push("p.stock > p.min_stock".into()),
        _ => {}
    }
    if let Some(cat) = i64_param(query, "category_id") {
        clauses.push("p.category_id = ?".into());
        params.push(json!(cat));
    }
    let sort = match query.get("sort").map(|s| s.as_str()) {
        Some("name") => "p.name",
        Some("stock") => "p.stock",
        Some("selling_price") => "p.selling_price",
        _ => "p.created_at",
    };
    let dir = if query.get("dir").map(|s| s.as_str()) == Some("asc") {
        "ASC"
    } else {
        "DESC"
    };
    let sql = format!(
        "SELECT p.id FROM products p{} ORDER BY {} {}, p.id {}",
        if clauses.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", clauses.join(" AND "))
        },
        sort,
        dir,
        dir
    );
    let owned: Vec<rusqlite::types::Value> = params.iter().map(sql_param).collect();
    let refs: Vec<&dyn rusqlite::ToSql> = owned.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
    let ids: Vec<i64> = match conn.prepare(&sql) {
        Ok(mut stmt) => stmt
            .query_map(refs.as_slice(), |r| r.get::<_, i64>(0))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default(),
        Err(e) => return error_response(500, &e.to_string()),
    };
    let total = ids.len() as i64;
    let page = i64_param(query, "page").unwrap_or(1).max(1);
    let per_page = i64_param(query, "per_page").unwrap_or(10).clamp(1, 100);
    let items: Vec<Value> = ids
        .into_iter()
        .skip(((page - 1) * per_page) as usize)
        .take(per_page as usize)
        .filter_map(|id| product_payload(conn, id, false).ok())
        .collect();
    json_response(200, paginate_response(items, total, page, per_page))
}

fn movement_payload(conn: &Connection, id: i64) -> Option<Value> {
    let rows = query_json_rows(
        conn,
        "SELECT m.*, p.name AS product_name, p.sku AS product_sku, p.stock AS product_stock,
                p.purchase_price AS product_purchase_price, p.unit_id AS product_base_unit_id,
                base_u.name AS product_base_unit_name,
                u.name AS unit_name, us.name AS user_name
         FROM stock_movements m
         LEFT JOIN products p ON p.id = m.product_id
         LEFT JOIN units base_u ON base_u.id = p.unit_id
         LEFT JOIN units u ON u.id = m.unit_id
         LEFT JOIN users us ON us.id = m.user_id
         WHERE m.id = ?1",
        &[json!(id)],
    );
    movement_row_to_payload(conn, rows.into_iter().next()?)
}

fn movement_row_to_payload(conn: &Connection, mut row: Value) -> Option<Value> {
    let obj = row.as_object_mut()?;
    let product_name = obj.remove("product_name");
    let product_sku = obj.remove("product_sku");
    let product_stock = obj.remove("product_stock");
    let product_purchase_price = obj.remove("product_purchase_price");
    let product_base_unit_id = obj.remove("product_base_unit_id");
    let product_base_unit_name = obj.remove("product_base_unit_name");
    let unit_name = obj.remove("unit_name");
    let user_name = obj.remove("user_name");
    let product_id = obj.get("product_id").cloned().unwrap_or(Value::Null);
    let unit_id = obj.get("unit_id").cloned().unwrap_or(Value::Null);
    let user_id = obj.get("user_id").cloned().unwrap_or(Value::Null);
    obj.insert(
        "product".into(),
        product_name
            .map(|name| {
                let base_unit = product_base_unit_name
                    .clone()
                    .map(|n| json!({"id": product_base_unit_id, "name": n}))
                    .unwrap_or(Value::Null);
                json!({
                    "id": product_id,
                    "name": name,
                    "sku": product_sku,
                    "stock": product_stock,
                    "purchase_price": money::cost_json(&product_purchase_price.unwrap_or(Value::Null)),
                    "unit_id": product_base_unit_id,
                    "unit": base_unit,
                })
            })
            .unwrap_or(Value::Null),
    );
    obj.insert(
        "unit".into(),
        unit_name
            .map(|name| json!({"id": unit_id, "name": name}))
            .unwrap_or(Value::Null),
    );
    obj.insert(
        "user".into(),
        user_name
            .map(|name| json!({"id": user_id, "name": name}))
            .unwrap_or(Value::Null),
    );

    let base_unit_id = product_base_unit_id.as_ref().and_then(|v| v.as_i64());
    let is_sale = obj.get("type").and_then(|v| v.as_str()) == Some("sale");
    let stored_conversion = obj.get("conversion_factor").and_then(|v| v.as_i64());
    let mut conversion = stored_conversion.unwrap_or(1).max(1);
    if stored_conversion.is_none() && !is_sale {
        if let (Some(uid), Some(pid)) = (unit_id.as_i64(), product_id.as_i64()) {
            if Some(uid) != base_unit_id {
                conversion = product_conversion_factors(conn, pid)
                    .get(&uid)
                    .copied()
                    .unwrap_or(1)
                    .max(1);
            }
        }
    }
    let entry_conversion = if is_sale { 1 } else { conversion };
    let quantity = obj.get("quantity").and_then(|v| v.as_i64()).unwrap_or(0);
    let has_stored_pq = obj.get("purchase_quantity").is_some_and(|v| !v.is_null());
    let purchase_quantity = if has_stored_pq {
        obj.get("purchase_quantity")
            .and_then(|v| v.as_i64())
            .unwrap_or(0)
    } else if is_sale {
        quantity
    } else {
        money::entry_quantity(quantity, conversion)
    };
    let unit_cost_str = obj
        .get("unit_cost")
        .and_then(money::decimal_from_value)
        .map(money::quant_cost);
    obj.insert(
        "unit_cost".into(),
        unit_cost_str
            .as_ref()
            .map(|s| json!(s))
            .unwrap_or(Value::Null),
    );

    let stored_puc = obj
        .get("purchase_unit_cost")
        .and_then(money::canonical_cost_string);
    let purchase_unit_cost_str = stored_puc.or_else(|| {
        unit_cost_str.as_ref().map(|uc| {
            if is_sale {
                uc.clone()
            } else {
                money::multiply_factor(Decimal::from_str(uc).unwrap_or(Decimal::ZERO), conversion)
            }
        })
    });
    let has_stored_tc = obj.get("total_cost").is_some_and(|v| !v.is_null());
    let total_cost_str = if has_stored_tc {
        obj.get("total_cost")
            .and_then(money::decimal_from_value)
            .map(money::money)
    } else {
        purchase_unit_cost_str
            .as_ref()
            .map(|puc| money::total_cost(purchase_quantity, puc))
    };

    obj.insert("entry_conversion".into(), json!(entry_conversion));
    obj.insert("purchase_quantity".into(), json!(purchase_quantity));
    obj.insert(
        "purchase_unit_cost".into(),
        purchase_unit_cost_str
            .map(|s| json!(s))
            .unwrap_or(Value::Null),
    );
    obj.insert(
        "total_cost".into(),
        total_cost_str.map(|s| json!(s)).unwrap_or(Value::Null),
    );

    Some(row)
}

fn stock_movements_index(conn: &Connection, query: &HashMap<String, String>) -> ApiResponse {
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<Value> = Vec::new();
    if let Some(product_id) = i64_param(query, "product_id") {
        clauses.push("m.product_id = ?".into());
        params.push(json!(product_id));
    }
    if let Some(kind) = query.get("type").filter(|s| !s.is_empty()) {
        clauses.push("m.type = ?".into());
        params.push(json!(kind));
    }
    if let Some(from) = query.get("date_from").filter(|s| !s.is_empty()) {
        clauses.push("date(m.created_at) >= ?".into());
        params.push(json!(from));
    }
    if let Some(to) = query.get("date_to").filter(|s| !s.is_empty()) {
        clauses.push("date(m.created_at) <= ?".into());
        params.push(json!(to));
    }
    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", clauses.join(" AND "))
    };
    let total: i64 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM stock_movements m{}", where_sql),
            rusqlite::params_from_iter(params.iter().map(sql_param).collect::<Vec<_>>()),
            |r| r.get(0),
        )
        .unwrap_or(0);
    let page = i64_param(query, "page").unwrap_or(1).max(1);
    let per_page = i64_param(query, "per_page").unwrap_or(10).clamp(1, 100);
    let offset = (page - 1) * per_page;
    let mut paged_params = params;
    paged_params.push(json!(per_page));
    paged_params.push(json!(offset));
    let sql = format!(
        "SELECT m.*, p.name AS product_name, p.sku AS product_sku, p.stock AS product_stock,
                p.purchase_price AS product_purchase_price, p.unit_id AS product_base_unit_id,
                base_u.name AS product_base_unit_name,
                u.name AS unit_name, us.name AS user_name
         FROM stock_movements m
         LEFT JOIN products p ON p.id = m.product_id
         LEFT JOIN units base_u ON base_u.id = p.unit_id
         LEFT JOIN units u ON u.id = m.unit_id
         LEFT JOIN users us ON us.id = m.user_id
         {} ORDER BY m.created_at DESC, m.id DESC LIMIT ? OFFSET ?",
        where_sql,
    );
    let items = query_json_rows(conn, &sql, &paged_params)
        .into_iter()
        .filter_map(|row| movement_row_to_payload(conn, row))
        .collect::<Vec<Value>>();
    json_response(200, paginate_response(items, total, page, per_page))
}

fn inventory_adjust(
    conn: &mut Connection,
    user: &AuthUser,
    body: &[u8],
    content_type: &str,
) -> ApiResponse {
    let data = match parse_body(body, content_type) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut errors = Map::new();
    let product_id = i64_field(&data, "product_id");
    let kind = str_field(&data, "type").unwrap_or("").trim().to_string();
    let quantity = i64_field(&data, "quantity");
    if product_id.is_none() {
        errors.insert(
            "product_id".into(),
            json!(["The product id field is required."]),
        );
    }
    if !matches!(kind.as_str(), "in" | "out" | "opening") {
        errors.insert("type".into(), json!(["The selected type is invalid."]));
    }
    if quantity.is_none() || quantity.unwrap() < 1 {
        errors.insert(
            "quantity".into(),
            json!(["The quantity field is required."]),
        );
    }
    let unit_cost_input = match data.get("unit_cost").filter(|v| !v.is_null()) {
        Some(v) => match money::parse_cost_value(v) {
            Some(d) => Some(d),
            None => {
                errors.insert(
                    "unit_cost".into(),
                    json!(["The unit cost field must be a number with up to 10 decimal places and at least 0."]),
                );
                None
            }
        },
        None => None,
    };
    if !errors.is_empty() {
        return validation_response(errors);
    }
    let product_id = product_id.unwrap();
    let quantity = quantity.unwrap();
    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(e) => return error_response(500, &e.to_string()),
    };
    let product_row = query_json_rows(
        &tx,
        "SELECT id, unit_id, name, stock, purchase_price FROM products WHERE id = ?1",
        &[json!(product_id)],
    )
    .into_iter()
    .next();
    let product = match product_row {
        Some(v) => v,
        None => return validation_error("product_id", "The selected product id is invalid."),
    };
    let base_unit_id = product["unit_id"].as_i64().unwrap_or(0);
    let unit_id = i64_field(&data, "unit_id").unwrap_or(base_unit_id);
    let factors = product_conversion_factors(&tx, product_id);
    let conversion = if unit_id == base_unit_id {
        1
    } else {
        match factors.get(&unit_id) {
            Some(v) => *v,
            None => {
                return validation_error(
                    "unit_id",
                    format!("ယူနစ် မမှန်ပါ: {}", product["name"].as_str().unwrap_or("")),
                )
            }
        }
    };
    let base_quantity = quantity * conversion;
    let current_base_cost =
        money::decimal_from_value(&product["purchase_price"]).unwrap_or(Decimal::ZERO);
    let base_cost_str = match unit_cost_input {
        Some(v) => money::divide(v, conversion),
        None => money::quant_cost(current_base_cost),
    };
    let base_cost_dec = Decimal::from_str(&base_cost_str).unwrap_or(Decimal::ZERO);
    let purchase_unit_cost_str = match unit_cost_input {
        Some(v) => money::quant_cost(v),
        None => money::multiply_factor(current_base_cost, conversion),
    };
    let purchase_quantity = if kind == "out" { -quantity } else { quantity };
    let total_cost_str = money::total_cost(purchase_quantity, &purchase_unit_cost_str);
    let delta = if kind == "out" {
        -base_quantity
    } else {
        base_quantity
    };
    let current_stock = product["stock"].as_i64().unwrap_or(0);
    if delta < 0 {
        if current_stock < base_quantity {
            return validation_error(
                "quantity",
                format!("လက်ကျန်မလုံလောက်ပါ: {}", product["name"].as_str().unwrap_or("")),
            );
        }
        if let Err(e) = tx.execute(
            "UPDATE products SET stock = stock - ?1, updated_at = datetime('now') WHERE id = ?2",
            params![base_quantity, product_id],
        ) {
            return error_response(500, &e.to_string());
        }
    } else if let Err(e) = tx.execute(
        "UPDATE products SET stock = stock + ?1, updated_at = datetime('now') WHERE id = ?2",
        params![base_quantity, product_id],
    ) {
        return error_response(500, &e.to_string());
    }
    if delta > 0 {
        if let Some(paid_unit_cost) = unit_cost_input {
            if let Err(e) = tx.execute(
                "UPDATE products SET purchase_price = ?1, updated_at = datetime('now') WHERE id = ?2",
                params![base_cost_str, product_id],
            ) {
                return error_response(500, &e.to_string());
            }
            let product_unit_rows = query_json_rows(
                &tx,
                "SELECT id, unit_id FROM product_units WHERE product_id = ?1 ORDER BY id",
                &[json!(product_id)],
            );
            for pu in product_unit_rows {
                let pu_id = pu["id"].as_i64().unwrap_or(0);
                let pu_unit_id = pu["unit_id"].as_i64().unwrap_or(0);
                let factor = factors.get(&pu_unit_id).copied().unwrap_or(1).max(1);
                let pu_price = if pu_unit_id == unit_id {
                    money::quant_cost(paid_unit_cost)
                } else {
                    money::multiply_factor(base_cost_dec, factor)
                };
                if let Err(e) = tx.execute(
                    "UPDATE product_units SET purchase_price = ?1, updated_at = datetime('now') WHERE id = ?2",
                    params![pu_price, pu_id],
                ) {
                    return error_response(500, &e.to_string());
                }
            }
        }
    }
    let note = nullable_str(&data, "note");
    if let Err(e) = tx.execute(
        "INSERT INTO stock_movements (product_id, unit_id, user_id, type, quantity, unit_cost, conversion_factor, purchase_quantity, purchase_unit_cost, total_cost, reference_type, reference_id, note)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'App\\Models\\Product', ?1, ?11)",
        params![
            product_id,
            unit_id,
            user.id,
            kind,
            delta,
            base_cost_str,
            conversion,
            purchase_quantity,
            purchase_unit_cost_str,
            total_cost_str,
            note
        ],
    ) {
        return error_response(500, &e.to_string());
    }
    let movement_id = tx.last_insert_rowid();
    if let Err(e) = tx.commit() {
        return error_response(500, &e.to_string());
    }
    match movement_payload(conn, movement_id) {
        Some(v) => json_response(201, v),
        None => error_response(500, "Failed to load stock movement."),
    }
}

pub(super) fn product_conversion_factors(conn: &Connection, product_id: i64) -> HashMap<i64, i64> {
    let mut factors = HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT unit_id FROM products WHERE id = ?1") {
        if let Ok(unit_id) = stmt.query_row([product_id], |r| r.get::<_, i64>(0)) {
            factors.insert(unit_id, 1);
        }
    }
    let rows = query_json_rows(
        conn,
        "SELECT unit_id, conversion_factor FROM product_units WHERE product_id = ?1 ORDER BY id",
        &[json!(product_id)],
    );
    let mut cumulative = 1i64;
    for row in rows {
        cumulative *= row["conversion_factor"].as_i64().unwrap_or(1).max(1);
        if let Some(unit_id) = row["unit_id"].as_i64() {
            factors.insert(unit_id, cumulative);
        }
    }
    factors
}

fn str_field<'a>(data: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    data.get(key).and_then(|v| v.as_str())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    use serde_json::{json, Value};

    use super::super::{dispatch, ApiState};
    use crate::db;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TestApp {
        dir: std::path::PathBuf,
        state: ApiState,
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
                std::env::temp_dir().join(format!("mini-mart-pos-cust-inv-{}-{}", nanos, unique));
            let _ = fs::remove_dir_all(&dir);
            let db_path = dir.join("mini-mart-pos.sqlite");
            let media_dir = dir.join("media");
            fs::create_dir_all(&media_dir).unwrap();
            db::initialize(&db_path, &dir.join("backups")).unwrap();
            let mut conn = db::open_connection(&db_path).unwrap();
            db::seed_demo_data(&mut conn).unwrap();
            let conn = Mutex::new(db::open_connection(&db_path).unwrap());
            let state = ApiState {
                conn,
                media_dir: media_dir.clone(),
            };
            let login = dispatch(
                &state,
                "POST",
                "/api/v1/login",
                "application/json",
                None,
                br#"{"email":"admin@gmail.com","password":"asdffdsa"}"#,
                "127.0.0.1",
                "test",
            );
            let token = serde_json::from_slice::<Value>(&login.body).unwrap()["token"]
                .as_str()
                .unwrap()
                .to_string();
            Self { dir, state, token }
        }

        fn call(&self, method: &str, path: &str, body: Value) -> Value {
            let resp = dispatch(
                &self.state,
                method,
                &format!("/api/v1{}", path),
                "application/json",
                Some(&format!("Bearer {}", self.token)),
                &serde_json::to_vec(&body).unwrap(),
                "127.0.0.1",
                "test",
            );
            assert!(
                resp.status < 500,
                "{} {}",
                resp.status,
                String::from_utf8_lossy(&resp.body)
            );
            serde_json::from_slice(&resp.body).unwrap()
        }

        fn status(&self, method: &str, path: &str, body: Value) -> u16 {
            dispatch(
                &self.state,
                method,
                &format!("/api/v1{}", path),
                "application/json",
                Some(&format!("Bearer {}", self.token)),
                &serde_json::to_vec(&body).unwrap(),
                "127.0.0.1",
                "test",
            )
            .status
        }
    }

    impl Drop for TestApp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn insert_unit(app: &TestApp, name: &str, base_value: i64) -> i64 {
        let conn = app.state.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO units (name, base_value) VALUES (?1, ?2)",
            rusqlite::params![name, base_value],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn unit_purchase_price(product: &Value, unit_id: i64) -> Value {
        product["product_units"]
            .as_array()
            .unwrap()
            .iter()
            .find(|u| u["unit_id"].as_i64() == Some(unit_id))
            .unwrap()["purchase_price"]
            .clone()
    }

    fn report_totals(app: &TestApp) -> (i64, rust_decimal::Decimal) {
        use std::str::FromStr;
        let summary = app.call("GET", "/reports/summary", json!({}));
        let sales_total = summary["sales_total"].as_i64().unwrap();
        let cogs = rust_decimal::Decimal::from_str(summary["cogs"].as_str().unwrap()).unwrap();
        let gross =
            rust_decimal::Decimal::from_str(summary["gross_profit"].as_str().unwrap()).unwrap();
        assert_eq!(gross, rust_decimal::Decimal::from(sales_total) - cogs);
        (sales_total, cogs)
    }

    #[test]
    fn restock_in_card_updates_current_cost_and_preserves_prior_purchase_and_sale_records() {
        let app = TestApp::new();
        let bottle = insert_unit(&app, "ပုလင်း", 1);
        let card = insert_unit(&app, "ကတ်", 5);
        let (sales_before, cogs_before) = report_totals(&app);

        let created = app.call(
            "POST",
            "/products",
            json!({
                "unit_id": bottle, "name": "ပြန်လည် ဝယ်ယူရေသန့်ချိုက်", "purchase_price": 5000,
                "selling_price": 1500, "restock_unit_id": card, "restock_quantity": 2,
                "restock_cost": 5000, "is_active": true,
                "product_units": [{ "unit_id": card, "conversion_factor": 5, "selling_price": 7000 }]
            }),
        );
        assert_eq!(created["purchase_price"], "1000");
        assert_eq!(created["stock"], 10);
        let pid = created["id"].as_i64().unwrap();

        let (opening_id, opening_cost, opening_qty) = {
            let conn = app.state.conn.lock().unwrap();
            conn.query_row(
                "SELECT id, unit_cost, quantity FROM stock_movements WHERE product_id = ?1 AND type = 'opening'",
                [pid],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)),
            )
            .unwrap()
        };
        assert_eq!((opening_cost.as_str(), opening_qty), ("1000", 10));

        let movements_before_restock = app.call(
            "GET",
            &format!("/stock-movements?product_id={}", pid),
            json!({}),
        );
        let opening_row = movements_before_restock["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"].as_i64() == Some(opening_id))
            .unwrap();
        assert_eq!(opening_row["purchase_unit_cost"], "5000");
        assert_eq!(opening_row["purchase_quantity"], 2);
        assert_eq!(opening_row["entry_conversion"], 5);

        let sale1 = app.call(
            "POST",
            "/sales",
            json!({
                "payment_method": "cash", "paid_amount": 3000, "sale_type": "retail",
                "items": [{ "product_id": pid, "unit_id": bottle, "quantity": 2, "unit_price": 1500 }]
            }),
        );
        assert_eq!(sale1["grand_total"], 3000);
        {
            let conn = app.state.conn.lock().unwrap();
            let cost: String = conn
                .query_row(
                    "SELECT cost_price FROM sale_items WHERE sale_id = ?1",
                    [sale1["id"].as_i64().unwrap()],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(cost, "1000");
        }

        let restock = app.call(
            "POST",
            "/inventory/adjustments",
            json!({ "product_id": pid, "unit_id": card, "type": "in", "quantity": 3, "unit_cost": 6000 }),
        );
        assert_eq!(restock["quantity"], 15);
        assert_eq!(restock["unit_cost"], "1200");
        assert_eq!(restock["purchase_unit_cost"], "6000");
        assert_eq!(restock["total_cost"], "18000");
        assert_eq!(restock["purchase_quantity"], 3);
        assert_eq!(restock["entry_conversion"], 5);
        assert_eq!(restock["product"]["stock"], 23);
        assert_eq!(restock["product"]["purchase_price"], "1200");

        let fresh_product = app.call("GET", &format!("/products/{}", pid), json!({}));
        assert_eq!(fresh_product["purchase_price"], "1200");
        assert_eq!(unit_purchase_price(&fresh_product, card), json!("6000"));

        let after_restock_movements = app.call(
            "GET",
            &format!("/stock-movements?product_id={}", pid),
            json!({}),
        );
        let opening_after = after_restock_movements["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"].as_i64() == Some(opening_id))
            .unwrap();
        assert_eq!(opening_after["unit_cost"], "1000");
        assert_eq!(opening_after["quantity"], 10);
        assert_eq!(opening_after["purchase_unit_cost"], "5000");
        {
            let conn = app.state.conn.lock().unwrap();
            let (db_cost, db_qty): (String, i64) = conn
                .query_row(
                    "SELECT unit_cost, quantity FROM stock_movements WHERE id = ?1",
                    [opening_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!((db_cost.as_str(), db_qty), ("1000", 10));
        }

        app.call(
            "PATCH",
            &format!("/products/{}/prices", pid),
            json!({ "selling_price": 1600 }),
        );
        let after_price_update = app.call("GET", &format!("/products/{}", pid), json!({}));
        assert_eq!(after_price_update["purchase_price"], "1200");
        assert_eq!(
            unit_purchase_price(&after_price_update, card),
            json!("6000")
        );

        app.call(
            "POST",
            "/sales",
            json!({
                "payment_method": "cash", "paid_amount": 1600, "sale_type": "retail",
                "items": [{ "product_id": pid, "unit_id": bottle, "quantity": 1, "unit_price": 1600 }]
            }),
        );
        app.call(
            "POST",
            "/sales",
            json!({
                "payment_method": "cash", "paid_amount": 7500, "sale_type": "retail",
                "items": [{ "product_id": pid, "unit_id": card, "quantity": 1, "unit_price": 7500 }]
            }),
        );

        {
            let conn = app.state.conn.lock().unwrap();
            let mut stmt = conn
                .prepare(
                    "SELECT quantity, cost_price FROM sale_items WHERE product_id = ?1 ORDER BY id",
                )
                .unwrap();
            let rows: Vec<(i64, String)> = stmt
                .query_map([pid], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            assert_eq!(
                rows,
                vec![
                    (2, "1000".to_string()),
                    (1, "1200".to_string()),
                    (1, "6000".to_string())
                ]
            );
            let stock: i64 = conn
                .query_row("SELECT stock FROM products WHERE id = ?1", [pid], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(stock, 17);
        }

        let (sales_after, cogs_after) = report_totals(&app);
        assert_eq!(
            cogs_after - cogs_before,
            rust_decimal::Decimal::from(2 * 1000 + 1200 + 6000)
        );
        assert_eq!(sales_after - sales_before, 3000 + 1600 + 7500);
    }

    #[test]
    fn chained_units_default_cost_and_product_edit_keep_costs_consistent() {
        let app = TestApp::new();
        let bottle = insert_unit(&app, "ပုလင်း", 1);
        let sleeve = insert_unit(&app, "ဖာကတ်", 5);
        let card = insert_unit(&app, "ကတ်", 20);

        let created = app.call(
            "POST",
            "/products",
            json!({
                "unit_id": bottle, "name": "မန်ကျည်းဖျော်ရည်", "purchase_price": 500, "selling_price": 600,
                "restock_unit_id": card, "restock_quantity": 1, "restock_cost": 10000, "is_active": true,
                "product_units": [
                    { "unit_id": sleeve, "conversion_factor": 5, "selling_price": 3000 },
                    { "unit_id": card, "conversion_factor": 4, "selling_price": 12000 }
                ]
            }),
        );
        assert_eq!(created["purchase_price"], "500");
        assert_eq!(created["stock"], 20);
        let pid = created["id"].as_i64().unwrap();

        app.call(
            "POST",
            "/inventory/adjustments",
            json!({ "product_id": pid, "unit_id": card, "type": "in", "quantity": 2, "unit_cost": 25000 }),
        );
        let synced = app.call("GET", &format!("/products/{}", pid), json!({}));
        assert_eq!(synced["purchase_price"], "1250");
        assert_eq!(unit_purchase_price(&synced, sleeve), json!("6250"));
        assert_eq!(unit_purchase_price(&synced, card), json!("25000"));

        app.call(
            "POST",
            "/sales",
            json!({
                "payment_method": "cash", "paid_amount": 3000, "sale_type": "retail",
                "items": [{ "product_id": pid, "unit_id": sleeve, "quantity": 1, "unit_price": 3000 }]
            }),
        );
        {
            let conn = app.state.conn.lock().unwrap();
            let cost: String = conn
                .query_row(
                    "SELECT cost_price FROM sale_items WHERE product_id = ?1 ORDER BY id DESC LIMIT 1",
                    [pid],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(cost, "6250");
            let latest_movement_cost: String = conn
                .query_row(
                    "SELECT unit_cost FROM stock_movements WHERE product_id = ?1 ORDER BY id DESC LIMIT 1",
                    [pid],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(latest_movement_cost, "6250");
        }

        let default_in = app.call(
            "POST",
            "/inventory/adjustments",
            json!({ "product_id": pid, "type": "in", "quantity": 2 }),
        );
        assert_eq!(default_in["unit_cost"], "1250");
        assert_eq!(default_in["quantity"], 2);

        let default_card_in = app.call(
            "POST",
            "/inventory/adjustments",
            json!({ "product_id": pid, "unit_id": card, "type": "in", "quantity": 1 }),
        );
        assert_eq!(default_card_in["unit_cost"], "1250");
        assert_eq!(default_card_in["purchase_unit_cost"], "25000");

        let movements_before_edit: i64 = {
            let conn = app.state.conn.lock().unwrap();
            conn.query_row(
                "SELECT COUNT(*) FROM stock_movements WHERE product_id = ?1",
                [pid],
                |r| r.get(0),
            )
            .unwrap()
        };
        let edited = app.call(
            "PUT",
            &format!("/products/{}", pid),
            json!({
                "unit_id": bottle, "name": "မန်ကျည်းဖျော်ရည် အသစ်", "purchase_price": 1250, "selling_price": 650,
                "stock": 999, "is_active": true,
                "product_units": [
                    { "unit_id": sleeve, "conversion_factor": 5, "selling_price": 3200 },
                    { "unit_id": card, "conversion_factor": 4, "selling_price": 13000 }
                ]
            }),
        );
        assert_eq!(edited["purchase_price"], "1250");
        assert_eq!(edited["stock"], 77);

        app.call(
            "POST",
            "/sales",
            json!({
                "payment_method": "cash", "paid_amount": 3200, "sale_type": "retail",
                "items": [{ "product_id": pid, "unit_id": sleeve, "quantity": 1, "unit_price": 3200 }]
            }),
        );
        {
            let conn = app.state.conn.lock().unwrap();
            let cost: String = conn
                .query_row(
                    "SELECT cost_price FROM sale_items WHERE product_id = ?1 ORDER BY id DESC LIMIT 1",
                    [pid],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(cost, "6250");
            let movements_after_edit: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM stock_movements WHERE product_id = ?1",
                    [pid],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(movements_after_edit, movements_before_edit + 1);
        }
    }

    #[test]
    fn rounding_out_and_invalid_adjustments_preserve_cost_and_stock_rules() {
        let app = TestApp::new();
        let bottle = insert_unit(&app, "ပုလင်း", 1);
        let pack = insert_unit(&app, "အထုပ်", 3);
        let foreign_unit = insert_unit(&app, "ဗီး", 1);

        let created = app.call(
            "POST",
            "/products",
            json!({
                "unit_id": bottle, "name": "ဘီးစက္ဌတ်", "purchase_price": 100, "selling_price": 200,
                "stock": 30, "is_active": true,
                "product_units": [{ "unit_id": pack, "conversion_factor": 3, "purchase_price": 300, "selling_price": 600 }]
            }),
        );
        assert_eq!(created["product_units"][0]["purchase_price"], "300");
        let pid = created["id"].as_i64().unwrap();

        let r1 = app.call(
            "POST",
            "/inventory/adjustments",
            json!({ "product_id": pid, "unit_id": pack, "type": "in", "quantity": 1, "unit_cost": 1000 }),
        );
        assert_eq!(r1["unit_cost"], "333.3333333333");
        assert_eq!(r1["purchase_unit_cost"], "1000");
        assert_eq!(r1["product"]["purchase_price"], "333.3333333333");
        assert_eq!(
            unit_purchase_price(
                &app.call("GET", &format!("/products/{}", pid), json!({})),
                pack
            ),
            json!("1000")
        );

        let r2 = app.call(
            "POST",
            "/inventory/adjustments",
            json!({ "product_id": pid, "unit_id": pack, "type": "in", "quantity": 1, "unit_cost": 1001 }),
        );
        assert_eq!(r2["unit_cost"], "333.6666666667");
        assert_eq!(
            unit_purchase_price(
                &app.call("GET", &format!("/products/{}", pid), json!({})),
                pack
            ),
            json!("1001")
        );

        let out_movement = app.call(
            "POST",
            "/inventory/adjustments",
            json!({ "product_id": pid, "unit_id": pack, "type": "out", "quantity": 2, "unit_cost": 99999 }),
        );
        assert_eq!(out_movement["unit_cost"], "33333");
        assert_eq!(out_movement["purchase_unit_cost"], "99999");
        assert_eq!(out_movement["purchase_quantity"], -2);
        assert_eq!(out_movement["total_cost"], "-199998");
        assert_eq!(out_movement["product"]["purchase_price"], "333.6666666667");
        assert_eq!(
            unit_purchase_price(&out_movement_product(&app, pid), pack),
            json!("1001")
        );

        let opening_adj = app.call(
            "POST",
            "/inventory/adjustments",
            json!({ "product_id": pid, "type": "opening", "quantity": 1, "unit_cost": 601 }),
        );
        assert_eq!(opening_adj["unit_cost"], "601");
        assert_eq!(opening_adj["product"]["purchase_price"], "601");

        let state_before = product_cost_stock_and_movements(&app, pid);
        for bad_cost in [
            json!(-5),
            json!(-0.5),
            json!("1.12345678901"),
            json!("abc"),
            json!("1e-3"),
            json!(true),
        ] {
            assert_eq!(
                app.status(
                    "POST",
                    "/inventory/adjustments",
                    json!({ "product_id": pid, "type": "in", "quantity": 1, "unit_cost": bad_cost }),
                ),
                422
            );
        }
        assert_eq!(
            app.status(
                "POST",
                "/inventory/adjustments",
                json!({ "product_id": pid, "unit_id": foreign_unit, "type": "in", "quantity": 1, "unit_cost": 500 }),
            ),
            422
        );
        assert_eq!(
            app.status(
                "POST",
                "/inventory/adjustments",
                json!({ "product_id": pid, "unit_id": pack, "type": "out", "quantity": 999, "unit_cost": 500 }),
            ),
            422
        );

        let resp = dispatch(
            &app.state,
            "POST",
            "/api/v1/inventory/adjustments",
            "application/json",
            None,
            br#"{"product_id":1,"type":"in","quantity":1,"unit_cost":500}"#,
            "127.0.0.1",
            "test",
        );
        assert_eq!(resp.status, 401);

        assert_eq!(product_cost_stock_and_movements(&app, pid), state_before);

        for valid_cost in [json!(100.5), json!("100.5")] {
            assert_eq!(
                app.status(
                    "POST",
                    "/inventory/adjustments",
                    json!({ "product_id": pid, "type": "in", "quantity": 1, "unit_cost": valid_cost }),
                ),
                201
            );
        }
        let after_decimals = app.call("GET", &format!("/products/{}", pid), json!({}));
        assert_eq!(after_decimals["purchase_price"], "100.5");
    }

    fn out_movement_product(app: &TestApp, pid: i64) -> Value {
        app.call("GET", &format!("/products/{}", pid), json!({}))
    }

    fn product_cost_stock_and_movements(app: &TestApp, pid: i64) -> (String, i64, i64) {
        let conn = app.state.conn.lock().unwrap();
        let (cost, stock): (String, i64) = conn
            .query_row(
                "SELECT purchase_price, stock FROM products WHERE id = ?1",
                [pid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stock_movements WHERE product_id = ?1",
                [pid],
                |r| r.get(0),
            )
            .unwrap();
        (cost, stock, count)
    }

    #[test]
    fn customers_crud_opening_balance_and_filters_match_laravel() {
        let app = TestApp::new();
        assert_eq!(app.status("GET", "/customers", json!({})), 200);
        assert_eq!(
            app.call("GET", "/customers?all=1", json!({}))["data"]
                .as_array()
                .unwrap()
                .len(),
            4
        );

        let created = app.call(
            "POST",
            "/customers",
            json!({ "name": "ဦးမောင်", "phone": "0912345678", "opening_balance": 5000 }),
        );
        let id = created["id"].as_i64().unwrap();
        assert_eq!(created["outstanding_balance"], 5000);

        let due = app.call("GET", "/customers?credit_status=due", json!({}));
        assert!(due["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == id));
        let clear = app.call("GET", "/customers?credit_status=clear", json!({}));
        assert!(clear["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["id"] != id));

        let statement = app.call("GET", &format!("/customers/{}/statement", id), json!({}));
        assert_eq!(statement["summary"]["outstanding_balance"], 5000);
        assert_eq!(statement["ledgers"].as_array().unwrap().len(), 1);
        assert_eq!(statement["ledgers"][0]["type"], "opening");

        let updated = app.call(
            "PUT",
            &format!("/customers/{}", id),
            json!({ "name": "ဦးမောင်မောင်" }),
        );
        assert_eq!(updated["name"], "ဦးမောင်မောင်");
        assert_eq!(updated["outstanding_balance"], 5000);

        assert_eq!(
            app.status("DELETE", &format!("/customers/{}", id), json!({})),
            200
        );
    }

    #[test]
    fn customer_repayment_allocates_due_sales_and_updates_balance() {
        let app = TestApp::new();
        let cust = app.call("POST", "/customers", json!({ "name": "အကြွေးဦး" }));
        let cid = cust["id"].as_i64().unwrap();
        let uid = app.call("GET", "/me", json!({}))["user"]["id"]
            .as_i64()
            .unwrap();
        {
            let conn = app.state.conn.lock().unwrap();
            for (invoice, total, paid, due) in [("INV-1", 1000, 200, 800), ("INV-2", 2000, 0, 2000)]
            {
                conn.execute(
                    "INSERT INTO sales (invoice_no, customer_id, user_id, subtotal, grand_total, paid_amount, due_amount, payment_status)
                     VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, 'due')",
                    rusqlite::params![invoice, cid, uid, total, paid, due],
                )
                .unwrap();
            }
            conn.execute(
                "UPDATE customers SET outstanding_balance = 2800 WHERE id = ?1",
                [cid],
            )
            .unwrap();
        }

        let too_much = app.call(
            "POST",
            &format!("/customers/{}/payments", cid),
            json!({ "amount": 999999, "method": "cash" }),
        );
        assert!(too_much["errors"]["amount"].as_array().unwrap()[0]
            .as_str()
            .unwrap()
            .contains("ကြွေးလက်ကျန်"));

        let repaid = app.call(
            "POST",
            &format!("/customers/{}/payments", cid),
            json!({ "amount": 1500, "method": "transfer", "reference": "TXN1" }),
        );
        assert_eq!(repaid["customer"]["outstanding_balance"], 1300);
        assert_eq!(repaid["payments"].as_array().unwrap().len(), 2);
        assert_eq!(repaid["payment"]["reference"], "TXN1");
        assert_eq!(repaid["payment"]["amount"], 800);

        let statement = app.call("GET", &format!("/customers/{}/statement", cid), json!({}));
        assert_eq!(statement["summary"]["due_sales_total"], 1300);
        assert_eq!(statement["summary"]["total_repaid"], 1500);
        assert_eq!(statement["due_sales"].as_array().unwrap().len(), 1);
        assert_eq!(statement["ledgers"].as_array().unwrap().len(), 1);
        assert_eq!(statement["ledgers"][0]["amount"], -1500);
    }

    #[test]
    fn inventory_filters_movements_and_unit_conversion_adjustments_match_laravel() {
        let app = TestApp::new();
        assert_eq!(
            app.call("GET", "/inventory", json!({}))["data"]
                .as_array()
                .unwrap()
                .len(),
            8
        );
        let low = app.call("GET", "/inventory?stock_status=low", json!({}));
        assert!(low["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["stock"].as_i64().unwrap() <= p["min_stock"].as_i64().unwrap()));

        let product = app.call("GET", "/products?all=1", json!({}))["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["barcode"] == "885000000001")
            .unwrap()
            .clone();
        let pid = product["id"].as_i64().unwrap();
        let carton_unit_id = product["product_units"][1]["unit_id"].as_i64().unwrap();
        let conversion = product["product_units"][0]["conversion_factor"]
            .as_i64()
            .unwrap()
            * product["product_units"][1]["conversion_factor"]
                .as_i64()
                .unwrap();
        let start_stock = product["stock"].as_i64().unwrap();

        let movement = app.call(
            "POST",
            "/inventory/adjustments",
            json!({
                "product_id": pid, "type": "in", "quantity": 2,
                "unit_id": carton_unit_id, "unit_cost": conversion * 100, "note": "Restock"
            }),
        );
        assert_eq!(movement["quantity"], 2 * conversion);
        assert_eq!(movement["unit_cost"], "100");
        assert_eq!(movement["product"]["stock"], start_stock + 2 * conversion);

        let insufficient = app.call(
            "POST",
            "/inventory/adjustments",
            json!({
                "product_id": pid, "type": "out", "quantity": 999999
            }),
        );
        assert_eq!(
            insufficient["errors"]["quantity"][0],
            format!("လက်ကျန်မလုံလောက်ပါ: {}", product["name"].as_str().unwrap())
        );

        let movements = app.call(
            "GET",
            &format!("/stock-movements?product_id={}", pid),
            json!({}),
        );
        assert!(movements["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == movement["id"]));
        assert_eq!(
            movements["data"][0]["unit"]["name"].as_str().unwrap(),
            product["product_units"][1]["unit"]["name"]
                .as_str()
                .unwrap()
        );
    }

    #[test]
    fn product_and_inventory_lists_default_to_created_at_desc_id_desc() {
        let app = TestApp::new();
        let inserted: Vec<i64>;
        {
            let conn = app.state.conn.lock().unwrap();
            let unit_id: i64 = conn
                .query_row("SELECT id FROM units LIMIT 1", [], |r| r.get(0))
                .unwrap();
            let rows = [
                ("Alpha", "SORT1", "990000000001", "+1 day"),
                ("Beta", "SORT2", "990000000002", "+2 days"),
                ("Gamma", "SORT3", "990000000003", "+3 days"),
                ("TieOne", "SORT4", "990000000004", "+3 days"),
                ("TieTwo", "SORT5", "990000000005", "+3 days"),
            ];
            let mut ids = Vec::new();
            for (name, sku, barcode, offset) in rows {
                conn.execute(
                    "INSERT INTO products (unit_id, name, sku, barcode, selling_price, stock, is_active, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, 100, 10, 1, datetime('now', ?5), datetime('now', ?5))",
                    rusqlite::params![unit_id, name, sku, barcode, offset],
                )
                .unwrap();
                ids.push(conn.last_insert_rowid());
            }
            inserted = ids;
        }
        let expected = vec![
            inserted[4],
            inserted[3],
            inserted[2],
            inserted[1],
            inserted[0],
        ];

        for path in ["/products?per_page=100", "/inventory?per_page=100"] {
            let list = app.call("GET", path, json!({}));
            let ids: Vec<i64> = list["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p["id"].as_i64().unwrap())
                .filter(|id| inserted.contains(id))
                .collect();
            assert_eq!(ids, expected, "default order mismatch for {path}");
        }

        let page1 = app.call(
            "GET",
            "/products?page=1&per_page=2&sort=created_at&dir=desc",
            json!({}),
        );
        let page1_ids: Vec<i64> = page1["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_i64().unwrap())
            .collect();
        assert_eq!(page1_ids, expected[..2]);

        let page2 = app.call(
            "GET",
            "/products?page=2&per_page=2&sort=created_at&dir=desc",
            json!({}),
        );
        let page2_ids: Vec<i64> = page2["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_i64().unwrap())
            .collect();
        assert_eq!(page2_ids, expected[2..4]);

        let name_asc = app.call("GET", "/products?sort=name&dir=asc&all=1", json!({}));
        let names: Vec<&str> = name_asc["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| inserted.contains(&p["id"].as_i64().unwrap()))
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["Alpha", "Beta", "Gamma", "TieOne", "TieTwo"]);

        let inventory_name_asc = app.call(
            "GET",
            "/inventory?sort=name&dir=asc&per_page=100",
            json!({}),
        );
        let inv_names: Vec<&str> = inventory_name_asc["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| inserted.contains(&p["id"].as_i64().unwrap()))
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            inv_names,
            vec!["Alpha", "Beta", "Gamma", "TieOne", "TieTwo"]
        );
    }
}
