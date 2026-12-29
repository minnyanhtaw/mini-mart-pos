use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension};
use rust_decimal::Decimal;
use serde_json::{json, Map, Value};

use crate::money;

use super::catalog::{query_json_rows, sql_param};
use super::customers_inventory::product_conversion_factors;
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
        ["sales"] => match method {
            "GET" => sales_index(conn, query),
            "POST" => sales_store(conn, user, body, content_type),
            _ => error_response(404, "Not found."),
        },
        ["sales", id] => match method {
            "GET" => sales_show(conn, id),
            "DELETE" => sales_destroy(conn, id),
            _ => error_response(404, "Not found."),
        },
        _ => super::dashboard_reports_users_settings::handle(
            conn,
            user,
            method,
            path,
            query,
            content_type,
            body,
        ),
    }
}

fn parse_body(body: &[u8], content_type: &str) -> Result<Map<String, Value>, ApiResponse> {
    let lower = content_type.to_ascii_lowercase();
    if lower.starts_with("multipart/form-data")
        || lower.starts_with("application/x-www-form-urlencoded")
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

fn validation_error(key: &str, message: impl AsRef<str>) -> ApiResponse {
    let mut errors = Map::new();
    errors.insert(key.into(), json!([message.as_ref()]));
    validation_response(errors)
}

fn nullable_str(data: &Map<String, Value>, key: &str) -> Option<String> {
    data.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn str_field<'a>(data: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    data.get(key).and_then(|v| v.as_str())
}

fn json_i64(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
}

fn sale_summary_row_to_payload(mut row: Value) -> Value {
    if let Some(obj) = row.as_object_mut() {
        let customer_name = obj.remove("customer_name");
        let customer_phone = obj.remove("customer_phone");
        let user_name = obj.remove("user_name");
        let customer_id = obj.get("customer_id").cloned().unwrap_or(Value::Null);
        let user_id = obj.get("user_id").cloned().unwrap_or(Value::Null);
        obj.insert(
            "customer".into(),
            customer_name
                .map(|name| json!({"id": customer_id, "name": name, "phone": customer_phone}))
                .unwrap_or(Value::Null),
        );
        obj.insert(
            "user".into(),
            user_name
                .map(|name| json!({"id": user_id, "name": name}))
                .unwrap_or(Value::Null),
        );
    }
    row
}

fn sales_index(conn: &Connection, query: &HashMap<String, String>) -> ApiResponse {
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<Value> = Vec::new();
    if let Some(search) = query.get("search").filter(|s| !s.is_empty()) {
        let term = format!("%{}%", search);
        clauses.push("(s.invoice_no LIKE ? OR c.name LIKE ? OR c.phone LIKE ?)".into());
        for _ in 0..3 {
            params.push(json!(term));
        }
    }
    for key in ["status", "payment_status", "sale_type"] {
        if let Some(v) = query.get(key).filter(|s| !s.is_empty()) {
            clauses.push(format!("s.{} = ?", key));
            params.push(json!(v));
        }
    }
    if let Some(customer_id) = i64_param(query, "customer_id") {
        clauses.push("s.customer_id = ?".into());
        params.push(json!(customer_id));
    }
    if let Some(from) = query.get("date_from").filter(|s| !s.is_empty()) {
        clauses.push("date(s.created_at) >= ?".into());
        params.push(json!(from));
    }
    if let Some(to) = query.get("date_to").filter(|s| !s.is_empty()) {
        clauses.push("date(s.created_at) <= ?".into());
        params.push(json!(to));
    }
    let sort = match query.get("sort").map(|s| s.as_str()) {
        Some("grand_total") => "s.grand_total",
        Some("invoice_no") => "s.invoice_no",
        _ => "s.created_at",
    };
    let dir = if query.get("dir").map(|s| s.as_str()) == Some("asc") {
        "ASC"
    } else {
        "DESC"
    };
    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", clauses.join(" AND "))
    };
    let count_sql = format!(
        "SELECT COUNT(*) FROM sales s LEFT JOIN customers c ON c.id = s.customer_id{}",
        where_sql
    );
    let total: i64 = conn
        .query_row(
            &count_sql,
            rusqlite::params_from_iter(params.iter().map(sql_param).collect::<Vec<_>>()),
            |r| r.get(0),
        )
        .unwrap_or(0);
    let all = matches!(
        query.get("all").map(|s| s.as_str()),
        Some("1") | Some("true")
    );
    if all {
        let sql = format!(
            "SELECT s.*, c.name AS customer_name, c.phone AS customer_phone, u.name AS user_name,
                    (SELECT COUNT(*) FROM sale_items si WHERE si.sale_id = s.id) AS items_count
             FROM sales s
             LEFT JOIN customers c ON c.id = s.customer_id
             LEFT JOIN users u ON u.id = s.user_id
             {} ORDER BY {} {}",
            where_sql, sort, dir,
        );
        let items = query_json_rows(conn, &sql, &params)
            .into_iter()
            .map(sale_summary_row_to_payload)
            .collect::<Vec<Value>>();
        return json_response(200, json!({ "data": items, "total": total }));
    }
    let page = i64_param(query, "page").unwrap_or(1).max(1);
    let per_page = i64_param(query, "per_page").unwrap_or(10).clamp(1, 100);
    let mut paged = params;
    paged.push(json!(per_page));
    paged.push(json!((page - 1) * per_page));
    let sql = format!(
        "SELECT s.*, c.name AS customer_name, c.phone AS customer_phone, u.name AS user_name,
                (SELECT COUNT(*) FROM sale_items si WHERE si.sale_id = s.id) AS items_count
         FROM sales s
         LEFT JOIN customers c ON c.id = s.customer_id
         LEFT JOIN users u ON u.id = s.user_id
         {} ORDER BY {} {} LIMIT ? OFFSET ?",
        where_sql, sort, dir,
    );
    let items = query_json_rows(conn, &sql, &paged)
        .into_iter()
        .map(sale_summary_row_to_payload)
        .collect::<Vec<Value>>();
    json_response(200, paginate_response(items, total, page, per_page))
}

fn sale_payload(conn: &Connection, sale_id: i64) -> Option<Value> {
    let mut sale = query_json_rows(conn, "SELECT * FROM sales WHERE id = ?1", &[json!(sale_id)])
        .into_iter()
        .next()?;
    let obj = sale.as_object_mut()?;
    let customer_id = obj.get("customer_id").cloned().unwrap_or(Value::Null);
    let user_id = obj.get("user_id").cloned().unwrap_or(Value::Null);
    let customer = customer_id.as_i64().and_then(|id| {
        query_json_rows(
            conn,
            "SELECT id, name, phone, outstanding_balance FROM customers WHERE id = ?1",
            &[json!(id)],
        )
        .into_iter()
        .next()
    });
    let user = query_json_rows(
        conn,
        "SELECT id, name FROM users WHERE id = ?1",
        &[json!(user_id)],
    )
    .into_iter()
    .next();
    obj.insert("customer".into(), customer.unwrap_or(Value::Null));
    obj.insert("user".into(), user.unwrap_or(Value::Null));

    let items: Vec<Value> = query_json_rows(
        conn,
        "SELECT si.*, p.name AS product_name, p.sku AS product_sku, p.barcode AS product_barcode,
                p.image_path AS product_image_path, u.name AS unit_name
         FROM sale_items si
         LEFT JOIN products p ON p.id = si.product_id
         LEFT JOIN units u ON u.id = si.unit_id
         WHERE si.sale_id = ?1 ORDER BY si.id",
        &[json!(sale_id)],
    )
    .into_iter()
    .map(|mut row| {
        if let Some(m) = row.as_object_mut() {
            let cp = money::cost_json(m.get("cost_price").unwrap_or(&Value::Null));
            m.insert("cost_price".into(), cp);
            let product_name = m.remove("product_name");
            let product_sku = m.remove("product_sku");
            let product_barcode = m.remove("product_barcode");
            let product_image_path = m.remove("product_image_path");
            let unit_name = m.remove("unit_name");
            let product_id = m.get("product_id").cloned().unwrap_or(Value::Null);
            let unit_id = m.get("unit_id").cloned().unwrap_or(Value::Null);
            m.insert(
                "product".into(),
                product_name
                    .map(|name| {
                        json!({
                            "id": product_id, "name": name, "sku": product_sku,
                            "barcode": product_barcode, "image_path": product_image_path,
                        })
                    })
                    .unwrap_or(Value::Null),
            );
            m.insert(
                "unit".into(),
                unit_name
                    .map(|name| json!({"id": unit_id, "name": name}))
                    .unwrap_or(Value::Null),
            );
        }
        row
    })
    .collect();
    let payments: Vec<Value> = query_json_rows(
        conn,
        "SELECT pay.*, u.name AS user_name
         FROM payments pay LEFT JOIN users u ON u.id = pay.user_id
         WHERE pay.sale_id = ?1 ORDER BY pay.id",
        &[json!(sale_id)],
    )
    .into_iter()
    .map(|mut row| {
        if let Some(m) = row.as_object_mut() {
            let user_name = m.remove("user_name");
            let user_id = m.get("user_id").cloned().unwrap_or(Value::Null);
            m.insert(
                "user".into(),
                user_name
                    .map(|name| json!({"id": user_id, "name": name}))
                    .unwrap_or(Value::Null),
            );
        }
        row
    })
    .collect();
    obj.insert("items".into(), json!(items));
    obj.insert("payments".into(), json!(payments));
    Some(sale)
}

fn sales_show(conn: &Connection, id: &str) -> ApiResponse {
    match id_param(id) {
        Ok(id) => match sale_payload(conn, id) {
            Some(v) => json_response(200, v),
            None => error_response(404, "Not found."),
        },
        Err(e) => e,
    }
}

fn generate_invoice_no(conn: &Connection) -> String {
    let date = conn
        .query_row("SELECT strftime('%Y%m%d','now')", [], |r| {
            r.get::<_, String>(0)
        })
        .unwrap_or_else(|_| "00000000".to_string());
    for _ in 0..100 {
        let n = (rand::random::<u32>() % 99999) + 1;
        let candidate = format!("INV-{}-{:05}", date, n);
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sales WHERE invoice_no = ?1",
                [&candidate],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            return candidate;
        }
    }
    format!("INV-{}-{}", date, rand::random::<u64>())
}

fn sales_store(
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
    let items = data
        .get("items")
        .and_then(|v| v.as_array())
        .filter(|a| !a.is_empty());
    if items.is_none() {
        errors.insert("items".into(), json!(["The items field is required."]));
    }
    let payment_method = str_field(&data, "payment_method")
        .unwrap_or("")
        .trim()
        .to_string();
    if !payment_method.is_empty()
        && !matches!(
            payment_method.as_str(),
            "cash" | "card" | "transfer" | "credit"
        )
    {
        errors.insert(
            "payment_method".into(),
            json!(["The selected payment method is invalid."]),
        );
    }
    let sale_type = str_field(&data, "sale_type")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("retail");
    if !matches!(sale_type, "retail" | "wholesale") {
        errors.insert(
            "sale_type".into(),
            json!(["The selected sale type is invalid."]),
        );
    }
    let discount_amount = i64_field(&data, "discount_amount").unwrap_or(0);
    if discount_amount < 0 {
        errors.insert(
            "discount_amount".into(),
            json!(["The discount amount field must be at least 0."]),
        );
    }
    let paid_amount = i64_field(&data, "paid_amount").unwrap_or(0);
    if paid_amount < 0 {
        errors.insert(
            "paid_amount".into(),
            json!(["The paid amount field must be at least 0."]),
        );
    }
    if let Some(note) = str_field(&data, "note") {
        if note.chars().count() > 1000 {
            errors.insert(
                "note".into(),
                json!(["The note field may not be greater than 1000 characters."]),
            );
        }
    }
    if let Some(customer_id) = i64_field(&data, "customer_id") {
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM customers WHERE id = ?1",
                [customer_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            errors.insert(
                "customer_id".into(),
                json!(["The selected customer id is invalid."]),
            );
        }
    }
    let split_payments: Option<Vec<(String, i64)>> = match data.get("payments") {
        Some(Value::Array(arr)) if !arr.is_empty() => {
            let mut parsed = Vec::new();
            for (idx, p) in arr.iter().enumerate() {
                let method = p
                    .get("method")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let amount = p.get("amount").and_then(|v| {
                    v.as_i64()
                        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                });
                if !matches!(method.as_str(), "cash" | "card" | "transfer") {
                    errors.insert(
                        format!("payments.{}.method", idx),
                        json!(["The selected method is invalid."]),
                    );
                }
                if amount.is_none() || amount.unwrap() < 1 {
                    errors.insert(
                        format!("payments.{}.amount", idx),
                        json!(["The amount field is required."]),
                    );
                }
                if let Some(a) = amount {
                    parsed.push((method, a));
                }
            }
            Some(parsed)
        }
        Some(_) => {
            errors.insert(
                "payments".into(),
                json!(["The payments field must be an array."]),
            );
            None
        }
        None => None,
    };
    if let Some(arr) = items {
        for (idx, item) in arr.iter().enumerate() {
            let pid = item.get("product_id").and_then(|v| {
                v.as_i64()
                    .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            });
            let qty = item.get("quantity").and_then(|v| {
                v.as_i64()
                    .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            });
            if pid.is_none() {
                errors.insert(
                    format!("items.{}.product_id", idx),
                    json!(["The product id field is required."]),
                );
            }
            if qty.is_none() || qty.unwrap() < 1 {
                errors.insert(
                    format!("items.{}.quantity", idx),
                    json!(["The quantity field is required."]),
                );
            }
            for key in ["unit_price", "discount_amount"] {
                if let Some(v) = item.get(key).and_then(|v| {
                    v.as_i64()
                        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                }) {
                    if v < 0 {
                        errors.insert(
                            format!("items.{}.{}", idx, key),
                            json!([format!("The {} field must be at least 0.", key)]),
                        );
                    }
                }
            }
        }
    }
    if !errors.is_empty() {
        return validation_response(errors);
    }
    let items = items.unwrap();
    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(e) => return error_response(500, &e.to_string()),
    };
    let mut lines: Vec<Line> = Vec::new();
    let mut reserved: HashMap<i64, i64> = HashMap::new();
    let mut subtotal = 0i64;
    for item in items {
        let product_id = item["product_id"].as_i64().unwrap_or(0);
        let product_row = query_json_rows(
            &tx,
            "SELECT * FROM products WHERE id = ?1",
            &[json!(product_id)],
        )
        .into_iter()
        .next();
        let product = match product_row {
            Some(v) => v,
            None => return validation_error("items", "ပစ္စည်း မတွေ့ရှိပါ"),
        };
        let base_unit_id = product["unit_id"].as_i64().unwrap_or(0);
        let stock = product["stock"].as_i64().unwrap_or(0);
        let name = product["name"].as_str().unwrap_or("").to_string();
        let unit_id = json_i64(item.get("unit_id").unwrap_or(&Value::Null)).unwrap_or(base_unit_id);
        let factors = product_conversion_factors(&tx, product_id);
        let base_cost_dec =
            money::decimal_from_value(&product["purchase_price"]).unwrap_or(Decimal::ZERO);
        let (conversion, default_price, unit_cost) = if unit_id == base_unit_id {
            (
                1i64,
                product["selling_price"].as_i64().unwrap_or(0),
                money::quant_cost(base_cost_dec),
            )
        } else {
            let pu = query_json_rows(&tx, "SELECT selling_price, purchase_price FROM product_units WHERE product_id = ?1 AND unit_id = ?2", &[json!(product_id), json!(unit_id)]).into_iter().next();
            match pu {
                Some(pu) => {
                    let conv = *factors.get(&unit_id).unwrap_or(&1);
                    let cost = match money::decimal_from_value(&pu["purchase_price"]) {
                        Some(d) => money::quant_cost(d),
                        None => money::multiply_factor(base_cost_dec, conv),
                    };
                    (conv, pu["selling_price"].as_i64().unwrap_or(0), cost)
                }
                None => return validation_error("items", format!("ယူနစ် မမှန်ပါ: {}", name)),
            }
        };
        let quantity = item["quantity"].as_i64().unwrap_or(1);
        let base_quantity = quantity * conversion;
        let entry = reserved.entry(product_id).or_insert(0);
        *entry += base_quantity;
        if stock < *entry {
            return validation_error("items", format!("လက်ကျန်မလုံလောက်ပါ: {}", name));
        }
        let unit_price =
            json_i64(item.get("unit_price").unwrap_or(&Value::Null)).unwrap_or(default_price);
        let line_discount =
            json_i64(item.get("discount_amount").unwrap_or(&Value::Null)).unwrap_or(0);
        let gross = unit_price * quantity;
        if line_discount > gross {
            return validation_error("items", format!("လျှော့ဈေး မမှန်ပါ: {}", name));
        }
        let line_total = gross - line_discount;
        subtotal += line_total;
        lines.push(Line {
            product_id,
            unit_id,
            quantity,
            base_quantity,
            unit_price,
            cost_price: unit_cost,
            discount_amount: line_discount,
            line_total,
        });
    }
    if discount_amount > subtotal {
        return validation_error("discount_amount", "လျှော့ဈေး စုစုပေါင်းထက် ပိုနေပါသည်");
    }
    let grand_total = subtotal - discount_amount;
    let (paid_amount, change_amount, applied_split) = match split_payments {
        Some(mut split) => {
            let split_total: i64 = split.iter().map(|(_, a)| *a).sum();
            let change = (split_total - grand_total).max(0);
            let mut overpayment = change;
            for i in (0..split.len()).rev() {
                if overpayment <= 0 {
                    break;
                }
                let deduct = split[i].1.min(overpayment);
                split[i].1 -= deduct;
                overpayment -= deduct;
            }
            let applied: Vec<(String, i64)> = split.into_iter().filter(|(_, a)| *a > 0).collect();
            (split_total, change, Some(applied))
        }
        None => {
            let paid = i64_field(&data, "paid_amount").unwrap_or(if payment_method == "credit" {
                0
            } else {
                grand_total
            });
            (paid, (paid - grand_total).max(0), None)
        }
    };
    let due_amount = (grand_total - paid_amount).max(0);
    let applied_payment = paid_amount.min(grand_total);
    let customer_id = i64_field(&data, "customer_id");
    let customer = if due_amount > 0 || payment_method == "credit" {
        let cid = match customer_id {
            Some(cid) => cid,
            None => return validation_error("customer_id", "အကြွေးရောင်းရန် ဖောက်သည် ရွေးချယ်ပါ"),
        };
        let row = query_json_rows(&tx, "SELECT * FROM customers WHERE id = ?1", &[json!(cid)])
            .into_iter()
            .next();
        let cust = match row {
            Some(v) => v,
            None => return validation_error("customer_id", "ဖောက်သည် မတွေ့ရှိပါ"),
        };
        let credit_limit = cust["credit_limit"].as_i64().unwrap_or(0);
        let outstanding = cust["outstanding_balance"].as_i64().unwrap_or(0);
        if due_amount > 0 && credit_limit > 0 && outstanding + due_amount > credit_limit {
            return validation_error("customer_id", "အကြွေးကန့်သတ်ချက် ကျော်လွန်နေပါသည်");
        }
        Some(cust)
    } else {
        None
    };
    let invoice_no = generate_invoice_no(&tx);
    if let Err(e) = tx.execute(
        "INSERT INTO sales (created_by, updated_by, invoice_no, customer_id, user_id, status, sale_type, subtotal,
                            discount_amount, grand_total, paid_amount, due_amount, change_amount,
                            payment_status, note)
         VALUES (?1, ?1, ?2, ?3, ?4, 'completed', ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            user.id, invoice_no, customer_id, user.id, sale_type, subtotal, discount_amount, grand_total,
            paid_amount, due_amount, change_amount,
            if due_amount > 0 { "due" } else { "paid" },
            nullable_str(&data, "note"),
        ],
    ) {
        return error_response(500, &e.to_string());
    }
    let sale_id = tx.last_insert_rowid();
    for line in &lines {
        if let Err(e) = tx.execute(
            "INSERT INTO sale_items (sale_id, product_id, unit_id, quantity, unit_price, cost_price, discount_amount, line_total)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![sale_id, line.product_id, line.unit_id, line.quantity, line.unit_price, line.cost_price, line.discount_amount, line.line_total],
        ) {
            return error_response(500, &e.to_string());
        }
        let updated = tx.execute(
            "UPDATE products SET stock = stock - ?1, updated_at = datetime('now') WHERE id = ?2 AND stock >= ?1",
            params![line.base_quantity, line.product_id],
        ).unwrap_or(0);
        if updated == 0 {
            return validation_error("items", "လက်ကျန်မလုံလောက်ပါ");
        }
        let movement_total_cost = money::total_cost(-line.base_quantity, &line.cost_price);
        if let Err(e) = tx.execute(
            "INSERT INTO stock_movements (product_id, user_id, type, quantity, unit_cost, conversion_factor, purchase_quantity, purchase_unit_cost, total_cost, reference_type, reference_id, note)
             VALUES (?1, ?2, 'sale', ?3, ?4, 1, ?5, ?6, ?7, 'App\\Models\\Sale', ?8, ?9)",
            params![
                line.product_id,
                user.id,
                -line.base_quantity,
                line.cost_price,
                -line.base_quantity,
                line.cost_price,
                movement_total_cost,
                sale_id,
                invoice_no
            ],
        ) {
            return error_response(500, &e.to_string());
        }
    }
    if let Some(split) = applied_split {
        for (method, amount) in split {
            if let Err(e) = tx.execute(
                "INSERT INTO payments (created_by, updated_by, sale_id, customer_id, user_id, amount, method, type, reference)
                 VALUES (?1, ?1, ?2, ?3, ?4, ?5, ?6, 'sale', ?7)",
                params![user.id, sale_id, customer_id, user.id, amount, method, invoice_no],
            ) {
                return error_response(500, &e.to_string());
            }
        }
    } else if applied_payment > 0 {
        let method = if payment_method.is_empty() || payment_method == "credit" {
            "cash"
        } else {
            payment_method.as_str()
        };
        if let Err(e) = tx.execute(
            "INSERT INTO payments (created_by, updated_by, sale_id, customer_id, user_id, amount, method, type, reference)
             VALUES (?1, ?1, ?2, ?3, ?4, ?5, ?6, 'sale', ?7)",
            params![user.id, sale_id, customer_id, user.id, applied_payment, method, invoice_no],
        ) {
            return error_response(500, &e.to_string());
        }
    }
    if let Some(cust) = customer {
        let cid = cust["id"].as_i64().unwrap_or(0);
        if due_amount > 0 {
            if let Err(e) = tx.execute(
                "UPDATE customers SET outstanding_balance = outstanding_balance + ?1, updated_at = datetime('now') WHERE id = ?2",
                params![due_amount, cid],
            ) {
                return error_response(500, &e.to_string());
            }
            let balance_after = tx
                .query_row(
                    "SELECT outstanding_balance FROM customers WHERE id = ?1",
                    [cid],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0);
            if let Err(e) = tx.execute(
                "INSERT INTO customer_credit_ledgers (customer_id, user_id, type, amount, balance_after, reference_type, reference_id, note)
                 VALUES (?1, ?2, 'sale', ?3, ?4, 'App\\Models\\Sale', ?5, ?6)",
                params![cid, user.id, due_amount, balance_after, sale_id, invoice_no],
            ) {
                return error_response(500, &e.to_string());
            }
        }
    }
    if let Err(e) = tx.commit() {
        return error_response(500, &e.to_string());
    }
    match sale_payload(conn, sale_id) {
        Some(v) => json_response(201, v),
        None => error_response(500, "Failed to load sale."),
    }
}

struct Line {
    product_id: i64,
    unit_id: i64,
    quantity: i64,
    base_quantity: i64,
    unit_price: i64,
    cost_price: String,
    discount_amount: i64,
    line_total: i64,
}

fn sales_destroy(conn: &mut Connection, id: &str) -> ApiResponse {
    let sale_id = match id_param(id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(e) => return error_response(500, &e.to_string()),
    };
    let sale = query_json_rows(&tx, "SELECT * FROM sales WHERE id = ?1", &[json!(sale_id)])
        .into_iter()
        .next();
    let sale = match sale {
        Some(v) => v,
        None => return error_response(404, "Not found."),
    };
    let invoice_no = sale["invoice_no"].as_str().unwrap_or("").to_string();
    let sale_user_id = sale["user_id"].as_i64().unwrap_or(0);
    let items = query_json_rows(
        &tx,
        "SELECT * FROM sale_items WHERE sale_id = ?1 ORDER BY id",
        &[json!(sale_id)],
    );
    for item in items {
        let product_id = item["product_id"].as_i64().unwrap_or(0);
        let movement = query_json_rows(
            &tx,
            "SELECT quantity FROM stock_movements
             WHERE reference_type = 'App\\Models\\Sale' AND reference_id = ?1 AND product_id = ?2 AND type = 'sale'
             ORDER BY id DESC LIMIT 1",
            &[json!(sale_id), json!(product_id)],
        ).into_iter().next();
        let base_quantity = movement
            .and_then(|m| m["quantity"].as_i64())
            .map(|q| q.abs())
            .unwrap_or_else(|| item["quantity"].as_i64().unwrap_or(0).abs());
        if let Err(e) = tx.execute(
            "UPDATE products SET stock = stock + ?1, updated_at = datetime('now') WHERE id = ?2",
            params![base_quantity, product_id],
        ) {
            return error_response(500, &e.to_string());
        }
        let product_cost = query_json_rows(
            &tx,
            "SELECT COALESCE(purchase_price, '0') AS purchase_price FROM products WHERE id = ?1",
            &[json!(product_id)],
        )
        .into_iter()
        .next()
        .and_then(|row| money::canonical_cost_string(&row["purchase_price"]))
        .unwrap_or_else(|| "0".to_string());
        let return_total_cost = money::total_cost(base_quantity, &product_cost);
        if let Err(e) = tx.execute(
            "INSERT INTO stock_movements (product_id, user_id, type, quantity, unit_cost, conversion_factor, purchase_quantity, purchase_unit_cost, total_cost, reference_type, reference_id, note)
             VALUES (?1, ?2, 'return', ?3, ?4, 1, ?5, ?6, ?7, 'App\\Models\\Sale', ?8, ?9)",
            params![
                product_id,
                sale_user_id,
                base_quantity,
                product_cost,
                base_quantity,
                product_cost,
                return_total_cost,
                sale_id,
                format!("Void {}", invoice_no)
            ],
        ) {
            return error_response(500, &e.to_string());
        }
    }
    let due_amount = sale["due_amount"].as_i64().unwrap_or(0);
    if let Some(customer_id) = sale["customer_id"].as_i64() {
        if due_amount > 0 {
            let outstanding: Option<i64> = tx
                .query_row(
                    "SELECT outstanding_balance FROM customers WHERE id = ?1",
                    [customer_id],
                    |r| r.get(0),
                )
                .optional()
                .unwrap_or(None);
            if let Some(outstanding) = outstanding {
                let revert = due_amount.min(outstanding);
                if revert > 0 {
                    if let Err(e) = tx.execute("UPDATE customers SET outstanding_balance = outstanding_balance - ?1 WHERE id = ?2", params![revert, customer_id]) {
                        return error_response(500, &e.to_string());
                    }
                    let balance_after = tx
                        .query_row(
                            "SELECT outstanding_balance FROM customers WHERE id = ?1",
                            [customer_id],
                            |r| r.get::<_, i64>(0),
                        )
                        .unwrap_or(0);
                    if let Err(e) = tx.execute(
                        "INSERT INTO customer_credit_ledgers (customer_id, user_id, type, amount, balance_after, reference_type, reference_id, note)
                         VALUES (?1, ?2, 'void', ?3, ?4, 'App\\Models\\Sale', ?5, ?6)",
                        params![customer_id, sale_user_id, -revert, balance_after, sale_id, format!("Void {}", invoice_no)],
                    ) {
                        return error_response(500, &e.to_string());
                    }
                }
            }
        }
    }
    if let Err(e) = tx.execute(
        "DELETE FROM payments WHERE sale_id = ?1 AND type = 'sale'",
        [sale_id],
    ) {
        return error_response(500, &e.to_string());
    }
    if let Err(e) = tx.execute("DELETE FROM sales WHERE id = ?1", [sale_id]) {
        return error_response(500, &e.to_string());
    }
    if let Err(e) = tx.commit() {
        return error_response(500, &e.to_string());
    }
    json_response(200, json!({ "message": "Deleted" }))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{SystemTime, UNIX_EPOCH};

    use serde_json::{json, Value};

    use super::super::{dispatch, ApiState};
    use crate::db;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TestApp {
        dir: std::path::PathBuf,
        state: Arc<ApiState>,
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
                std::env::temp_dir().join(format!("mini-mart-pos-sales-{}-{}", nanos, unique));
            let _ = fs::remove_dir_all(&dir);
            let db_path = dir.join("mini-mart-pos.sqlite");
            let media_dir = dir.join("media");
            fs::create_dir_all(&media_dir).unwrap();
            db::initialize(&db_path, &dir.join("backups")).unwrap();
            let mut conn = db::open_connection(&db_path).unwrap();
            db::seed_demo_data(&mut conn).unwrap();
            let state = Arc::new(ApiState {
                conn: Mutex::new(db::open_connection(&db_path).unwrap()),
                media_dir,
            });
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

        fn status(&self, method: &str, path: &str, body: Value) -> (u16, Value) {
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
            let parsed: Value = serde_json::from_slice(&resp.body).unwrap();
            assert!(
                resp.status < 500,
                "{} {}",
                resp.status,
                String::from_utf8_lossy(&resp.body)
            );
            (resp.status, parsed)
        }
    }

    impl Drop for TestApp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn split_payments_overpay_and_stock_void_match_laravel() {
        let app = TestApp::new();
        let (status, products) = app.status("GET", "/products?all=1", json!({}));
        assert_eq!(status, 200);
        let product = products["data"][0].clone();
        let pid = product["id"].as_i64().unwrap();
        let start_stock = product["stock"].as_i64().unwrap();
        let unit_id = product["unit_id"].as_i64().unwrap();
        let price = product["selling_price"].as_i64().unwrap();

        let (status, created) = app.status("POST", "/sales", json!({
            "items": [{ "product_id": pid, "unit_id": unit_id, "quantity": 2, "unit_price": price }],
            "payments": [{ "method": "cash", "amount": price * 2 + 500 }, { "method": "card", "amount": 100 }],
        }));
        assert_eq!(status, 201, "{}", created);
        let sale_id = created["id"].as_i64().unwrap();
        assert!(created["invoice_no"].as_str().unwrap().starts_with("INV-"));
        assert_eq!(created["grand_total"], price * 2);
        assert_eq!(created["paid_amount"], price * 2 + 600);
        assert_eq!(created["change_amount"], 600);
        assert_eq!(created["due_amount"], 0);
        assert_eq!(created["payment_status"], "paid");
        assert_eq!(created["payments"].as_array().unwrap().len(), 1);
        let paid_sum: i64 = created["payments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["amount"].as_i64().unwrap())
            .sum();
        assert_eq!(paid_sum, price * 2);
        assert_eq!(created["sale_type"], "retail");
        assert_eq!(created["items"][0]["line_total"], price * 2);

        let (status, after) = app.status("GET", &format!("/products/{}", pid), json!({}));
        assert_eq!(status, 200);
        assert_eq!(after["stock"], start_stock - 2);

        let (status, list) = app.status("GET", "/sales?search=INV-", json!({}));
        assert_eq!(status, 200);
        assert_eq!(list["total"], 1);
        assert_eq!(list["data"][0]["items_count"], 1);

        let (status, _) = app.status("DELETE", &format!("/sales/{}", sale_id), json!({}));
        assert_eq!(status, 200);
        let (status, restored) = app.status("GET", &format!("/products/{}", pid), json!({}));
        assert_eq!(status, 200);
        assert_eq!(restored["stock"], start_stock);
        let (status, movements) = app.status(
            "GET",
            &format!("/stock-movements?product_id={}&type=return", pid),
            json!({}),
        );
        assert_eq!(status, 200);
        assert_eq!(movements["total"], 1);
    }

    #[test]
    fn single_payment_overpay_records_tendered_amount_and_change() {
        let app = TestApp::new();
        let (status, products) = app.status("GET", "/products?all=1", json!({}));
        assert_eq!(status, 200);
        let product = &products["data"][0];
        let pid = product["id"].as_i64().unwrap();
        let unit_id = product["unit_id"].as_i64().unwrap();
        let price = product["selling_price"].as_i64().unwrap();
        let tendered = price + 500;

        let (status, created) = app.status(
            "POST",
            "/sales",
            json!({
                "payment_method": "cash",
                "paid_amount": tendered,
                "sale_type": "wholesale",
                "items": [{ "product_id": pid, "unit_id": unit_id, "quantity": 1 }],
            }),
        );
        assert_eq!(status, 201, "{}", created);
        assert_eq!(created["grand_total"], price);
        assert_eq!(created["paid_amount"], tendered);
        assert_eq!(created["change_amount"], 500);
        assert_eq!(created["due_amount"], 0);
        assert_eq!(created["payment_status"], "paid");
        assert_eq!(created["sale_type"], "wholesale");
        let paid_sum: i64 = created["payments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["amount"].as_i64().unwrap())
            .sum();
        assert_eq!(paid_sum, price);

        let (status, _) = app.status(
            "POST",
            "/sales",
            json!({
                "payment_method": "cash",
                "paid_amount": price,
                "sale_type": "invalid",
                "items": [{ "product_id": pid, "unit_id": unit_id, "quantity": 1 }],
            }),
        );
        assert_eq!(status, 422);
    }

    #[test]
    fn sale_type_filter_and_all_param_work_on_sales_index() {
        let app = TestApp::new();
        let (status, products) = app.status("GET", "/products?all=1", json!({}));
        assert_eq!(status, 200);
        let product = &products["data"][0];
        let pid = product["id"].as_i64().unwrap();
        let unit_id = product["unit_id"].as_i64().unwrap();
        let price = product["selling_price"].as_i64().unwrap();

        for i in 0..12 {
            let sale_type = if i < 3 { "wholesale" } else { "retail" };
            let (status, created) = app.status(
                "POST",
                "/sales",
                json!({
                    "payment_method": "cash",
                    "paid_amount": price,
                    "sale_type": sale_type,
                    "items": [{ "product_id": pid, "unit_id": unit_id, "quantity": 1 }],
                }),
            );
            assert_eq!(status, 201, "{}", created);
        }

        let (status, wholesale) = app.status("GET", "/sales?sale_type=wholesale", json!({}));
        assert_eq!(status, 200);
        assert_eq!(wholesale["total"], 3);
        for row in wholesale["data"].as_array().unwrap() {
            assert_eq!(row["sale_type"], "wholesale");
        }

        let (status, retail) = app.status("GET", "/sales?sale_type=retail&per_page=20", json!({}));
        assert_eq!(status, 200);
        assert_eq!(retail["total"], 9);
        for row in retail["data"].as_array().unwrap() {
            assert_eq!(row["sale_type"], "retail");
        }

        let (status, paged) = app.status("GET", "/sales", json!({}));
        assert_eq!(status, 200);
        assert_eq!(paged["total"], 12);
        assert_eq!(paged["data"].as_array().unwrap().len(), 10);

        let (status, all) = app.status("GET", "/sales?all=1", json!({}));
        assert_eq!(status, 200);
        assert_eq!(all["total"], 12);
        assert_eq!(all["data"].as_array().unwrap().len(), 12);

        let (status, all_wholesale) =
            app.status("GET", "/sales?sale_type=wholesale&all=true", json!({}));
        assert_eq!(status, 200);
        assert_eq!(all_wholesale["total"], 3);
        assert_eq!(all_wholesale["data"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn credit_sale_enforces_customer_limit_and_void_reverts_credit() {
        let app = TestApp::new();
        let (status, customer) = app.status("POST", "/customers", json!({ "name": "credit" }));
        assert_eq!(status, 201);
        let cid = customer["id"].as_i64().unwrap();
        app.state
            .conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE customers SET credit_limit = 1500 WHERE id = ?1",
                [cid],
            )
            .unwrap();
        let (_, products) = app.status("GET", "/products?all=1", json!({}));
        let p = products["data"][0].clone();
        let pid = p["id"].as_i64().unwrap();
        let uid = p["unit_id"].as_i64().unwrap();

        let (status, err) = app.status(
            "POST",
            "/sales",
            json!({
                "customer_id": cid,
                "payment_method": "credit",
                "items": [{ "product_id": pid, "unit_id": uid, "quantity": 1, "unit_price": 2000 }],
            }),
        );
        assert_eq!(status, 422);
        assert_eq!(err["errors"]["customer_id"][0], "အကြွေးကန့်သတ်ချက် ကျော်လွန်နေပါသည်");

        let (status, sale) = app.status(
            "POST",
            "/sales",
            json!({
                "customer_id": cid,
                "payment_method": "credit",
                "items": [{ "product_id": pid, "unit_id": uid, "quantity": 1, "unit_price": 1200 }],
            }),
        );
        assert_eq!(status, 201, "{}", sale);
        assert_eq!(sale["due_amount"], 1200);
        assert_eq!(sale["payment_status"], "due");
        assert_eq!(sale["payments"].as_array().unwrap().len(), 0);

        let (status, statement) =
            app.status("GET", &format!("/customers/{}/statement", cid), json!({}));
        assert_eq!(status, 200);
        assert_eq!(statement["summary"]["outstanding_balance"], 1200);
        assert_eq!(statement["ledgers"][0]["type"], "sale");

        let (status, _) = app.status(
            "DELETE",
            &format!("/sales/{}", sale["id"].as_i64().unwrap()),
            json!({}),
        );
        assert_eq!(status, 200);
        let (status, statement) =
            app.status("GET", &format!("/customers/{}/statement", cid), json!({}));
        assert_eq!(status, 200);
        assert_eq!(statement["summary"]["outstanding_balance"], 0);
        assert_eq!(statement["ledgers"][0]["type"], "void");
    }

    #[test]
    fn unit_conversion_sale_and_stock_guard_match_laravel() {
        let app = TestApp::new();
        let (_, products) = app.status("GET", "/products?all=1", json!({}));
        let product = products["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["barcode"] == "885000000001")
            .unwrap()
            .clone();
        let pid = product["id"].as_i64().unwrap();
        let start_stock = product["stock"].as_i64().unwrap();
        let carton = &product["product_units"][1];
        let unit_id = carton["unit_id"].as_i64().unwrap();
        let conversion = product["product_units"][0]["conversion_factor"]
            .as_i64()
            .unwrap()
            * carton["conversion_factor"].as_i64().unwrap();

        let (status, err) = app.status("POST", "/sales", json!({
            "items": [{ "product_id": pid, "unit_id": unit_id, "quantity": 999999, "unit_price": 1000 }],
        }));
        assert_eq!(status, 422);
        assert_eq!(
            err["errors"]["items"][0],
            format!("လက်ကျန်မလုံလောက်ပါ: {}", product["name"].as_str().unwrap())
        );

        let (status, sale) = app.status("POST", "/sales", json!({
            "items": [{ "product_id": pid, "unit_id": unit_id, "quantity": 1, "unit_price": 1000 }],
        }));
        assert_eq!(status, 201, "{}", sale);
        assert!(
            sale["items"][0]["cost_price"]
                .as_str()
                .unwrap()
                .parse::<i64>()
                .unwrap()
                > 0
        );
        let (_, after) = app.status("GET", &format!("/products/{}", pid), json!({}));
        assert_eq!(after["stock"], start_stock - conversion);
    }
}
