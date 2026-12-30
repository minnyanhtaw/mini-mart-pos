use std::collections::HashMap;
use std::str::FromStr;

use rusqlite::{params, Connection};
use rust_decimal::Decimal;
use serde_json::{json, Map, Value};

use crate::money;

use super::catalog::{query_json_rows, query_json_rows_bool, sql_param};
use super::{
    error_response, i64_param, json_response, paginate_response, parse_form, parse_json,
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
    let _ = content_type;
    let segments: Vec<&str> = path
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    match segments.as_slice() {
        ["dashboard"] if method == "GET" => dashboard_index(conn),
        ["reports", "summary"] if method == "GET" => reports_summary(conn, query),
        ["users"] => match method {
            "GET" => users_index(conn, user, query),
            "POST" => users_store(conn, user, body),
            _ => error_response(404, "Not found."),
        },
        ["users", id] => match method {
            "GET" => users_show(conn, user, id),
            "PUT" | "PATCH" => users_update(conn, user, id, body),
            "DELETE" => users_destroy(conn, user, id),
            _ => error_response(404, "Not found."),
        },
        ["settings"] => match method {
            "GET" => settings_index(conn, user),
            "PUT" => settings_update(conn, user, body),
            _ => error_response(404, "Not found."),
        },
        ["settings", "receipt"] if method == "GET" => settings_receipt(conn),
        _ => error_response(501, "Tauri local API endpoint not implemented yet."),
    }
}

fn sum_i64(conn: &Connection, sql: &str, params: &[Value]) -> i64 {
    let owned: Vec<rusqlite::types::Value> = params.iter().map(sql_param).collect();
    let refs: Vec<&dyn rusqlite::ToSql> = owned.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
    match conn.prepare(sql) {
        Ok(mut stmt) => stmt
            .query_row(refs.as_slice(), |r| r.get::<_, Option<i64>>(0))
            .unwrap_or(None)
            .unwrap_or(0),
        Err(_) => 0,
    }
}

fn sum_today_profit(conn: &Connection) -> Decimal {
    query_json_rows(
        conn,
        "SELECT si.cost_price, si.unit_price, si.quantity, si.discount_amount
         FROM sale_items si JOIN sales s ON s.id = si.sale_id
         WHERE date(s.created_at) = date('now') AND s.status = 'completed'
         ORDER BY si.id",
        &[],
    )
    .into_iter()
    .fold(Decimal::ZERO, |acc, row| {
        let unit_price = Decimal::from(row["unit_price"].as_i64().unwrap_or(0));
        let cost = money::decimal_from_value(&row["cost_price"]).unwrap_or(Decimal::ZERO);
        let quantity = Decimal::from(row["quantity"].as_i64().unwrap_or(0));
        let discount = Decimal::from(row["discount_amount"].as_i64().unwrap_or(0));
        acc + (unit_price - cost) * quantity - discount
    })
}

fn dashboard_index(conn: &Connection) -> ApiResponse {
    let today_sales = sum_i64(conn, "SELECT COALESCE(SUM(grand_total),0) FROM sales WHERE date(created_at) = date('now') AND status = 'completed'", &[]);
    let today_profit = money::money(sum_today_profit(conn));
    let total_revenue = sum_i64(
        conn,
        "SELECT COALESCE(SUM(grand_total),0) FROM sales WHERE status = 'completed'",
        &[],
    );
    let total_products: i64 = conn
        .query_row("SELECT COUNT(*) FROM products", [], |r| r.get(0))
        .unwrap_or(0);
    let low_stock_products: i64 = conn.query_row(
        "SELECT COUNT(*) FROM products WHERE is_active = 1 AND stock <= min_stock AND stock > 0",
        [],
        |r| r.get(0),
    ).unwrap_or(0);
    let out_of_stock_products: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM products WHERE is_active = 1 AND stock <= 0",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let total_customers: i64 = conn
        .query_row("SELECT COUNT(*) FROM customers", [], |r| r.get(0))
        .unwrap_or(0);
    let total_receivables = sum_i64(
        conn,
        "SELECT COALESCE(SUM(outstanding_balance),0) FROM customers",
        &[],
    );
    let due_customers_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM customers WHERE outstanding_balance > 0",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let recent_sales = query_json_rows(
        conn,
        "SELECT s.id, s.invoice_no, s.customer_id, s.grand_total, s.payment_status, s.status, s.created_at,
                c.name AS customer_name
         FROM sales s LEFT JOIN customers c ON c.id = s.customer_id
         ORDER BY s.id DESC LIMIT 8",
        &[],
    )
    .into_iter()
    .map(|mut row| {
        if let Some(obj) = row.as_object_mut() {
            let name = obj.remove("customer_name");
            let cid = obj.get("customer_id").cloned().unwrap_or(Value::Null);
            obj.insert("customer".into(), name.map(|n| json!({"id": cid, "name": n})).unwrap_or(Value::Null));
        }
        row
    })
    .collect::<Vec<Value>>();

    let best_selling = query_json_rows(
        conn,
        "SELECT si.product_id, SUM(si.quantity) AS qty, SUM(si.line_total) AS total, p.name AS product_name
         FROM sale_items si
         JOIN sales s ON s.id = si.sale_id
         LEFT JOIN products p ON p.id = si.product_id
         WHERE s.status = 'completed'
         GROUP BY si.product_id ORDER BY qty DESC LIMIT 5",
        &[],
    )
    .into_iter()
    .map(|mut row| {
        if let Some(obj) = row.as_object_mut() {
            let name = obj.remove("product_name");
            let pid = obj.get("product_id").cloned().unwrap_or(Value::Null);
            obj.insert("product".into(), name.map(|n| json!({"id": pid, "name": n})).unwrap_or(Value::Null));
        }
        row
    })
    .collect::<Vec<Value>>();

    let sales_chart = query_json_rows(
        conn,
        "WITH RECURSIVE days(d) AS (
            SELECT date('now', '-29 days')
            UNION ALL SELECT date(d, '+1 day') FROM days WHERE d < date('now')
         )
         SELECT d AS date, strftime('%b %d', d) AS label,
                COALESCE((SELECT SUM(grand_total) FROM sales WHERE status = 'completed' AND date(created_at) = d), 0) AS total
         FROM days ORDER BY d",
        &[],
    );

    json_response(
        200,
        json!({
            "stats": {
                "today_sales": today_sales,
                "today_profit": today_profit,
                "total_revenue": total_revenue,
                "total_products": total_products,
                "low_stock_products": low_stock_products,
                "out_of_stock_products": out_of_stock_products,
                "total_customers": total_customers,
                "total_receivables": total_receivables,
                "due_customers_count": due_customers_count,
            },
            "recent_sales": recent_sales,
            "best_selling": best_selling,
            "sales_chart": sales_chart,
        }),
    )
}

fn valid_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && value[0..4].bytes().all(|b| b.is_ascii_digit())
        && value[5..7].bytes().all(|b| b.is_ascii_digit())
        && value[8..10].bytes().all(|b| b.is_ascii_digit())
}

fn reports_summary(conn: &Connection, query: &HashMap<String, String>) -> ApiResponse {
    for key in ["from", "to"] {
        if let Some(v) = query.get(key).filter(|s| !s.is_empty()) {
            if !valid_date(v) {
                return validation_response({
                    let mut errors = Map::new();
                    errors.insert(
                        key.into(),
                        json!([format!("The {} field must be a valid date.", key)]),
                    );
                    errors
                });
            }
        }
    }
    let from = query
        .get("from")
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| {
            conn.query_row("SELECT date('now', '-29 days')", [], |r| r.get(0))
                .unwrap_or_else(|_| "1970-01-01".to_string())
        });
    let to = query
        .get("to")
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| {
            conn.query_row("SELECT date('now')", [], |r| r.get(0))
                .unwrap_or_else(|_| "1970-01-01".to_string())
        });
    let range_params = [json!(from), json!(to)];
    let sales_total = sum_i64(conn, "SELECT COALESCE(SUM(grand_total),0) FROM sales WHERE status = 'completed' AND date(created_at) BETWEEN ?1 AND ?2", &range_params);
    let total_discount = sum_i64(conn, "SELECT COALESCE(SUM(discount_amount),0) FROM sales WHERE status = 'completed' AND date(created_at) BETWEEN ?1 AND ?2", &range_params);
    let sale_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sales WHERE status = 'completed' AND date(created_at) BETWEEN ?1 AND ?2",
        params![from, to],
        |r| r.get(0),
    ).unwrap_or(0);
    let cogs_dec = query_json_rows(
        conn,
        "SELECT si.cost_price, si.quantity
         FROM sale_items si JOIN sales s ON s.id = si.sale_id
         WHERE s.status = 'completed' AND date(s.created_at) BETWEEN ?1 AND ?2
         ORDER BY si.id",
        &range_params,
    )
    .into_iter()
    .fold(Decimal::ZERO, |acc, row| {
        let cost = money::decimal_from_value(&row["cost_price"]).unwrap_or(Decimal::ZERO);
        acc + cost * Decimal::from(row["quantity"].as_i64().unwrap_or(0))
    });
    let cogs_str = money::money(cogs_dec);
    let gross_profit =
        money::money(Decimal::from(sales_total) - Decimal::from_str(&cogs_str).unwrap_or(cogs_dec));
    let inventory_value_str = money::money(
        query_json_rows(
            conn,
            "SELECT purchase_price, stock FROM products ORDER BY id",
            &[],
        )
        .into_iter()
        .fold(Decimal::ZERO, |acc, row| {
            let price = money::decimal_from_value(&row["purchase_price"]).unwrap_or(Decimal::ZERO);
            acc + price * Decimal::from(row["stock"].as_i64().unwrap_or(0))
        }),
    );
    let average_sale = if sale_count > 0 {
        (sales_total + sale_count / 2) / sale_count
    } else {
        0
    };

    let mut payment_breakdown = Map::new();
    for row in query_json_rows(
        conn,
        "SELECT method, SUM(amount) AS total FROM payments
         WHERE type = 'sale' AND date(created_at) BETWEEN ?1 AND ?2 GROUP BY method",
        &range_params,
    ) {
        if let (Some(method), Some(total)) = (row["method"].as_str(), row["total"].as_i64()) {
            payment_breakdown.insert(method.to_string(), json!(total));
        }
    }

    let top_products = query_json_rows(
        conn,
        "SELECT si.product_id, SUM(si.quantity) AS qty, SUM(si.line_total) AS total,
                p.name AS product_name, p.sku AS product_sku
         FROM sale_items si JOIN sales s ON s.id = si.sale_id
         LEFT JOIN products p ON p.id = si.product_id
         WHERE s.status = 'completed' AND date(s.created_at) BETWEEN ?1 AND ?2
         GROUP BY si.product_id ORDER BY qty DESC LIMIT 10",
        &range_params,
    )
    .into_iter()
    .map(|mut row| {
        if let Some(obj) = row.as_object_mut() {
            let name = obj.remove("product_name");
            let sku = obj.remove("product_sku");
            let pid = obj.get("product_id").cloned().unwrap_or(Value::Null);
            obj.insert(
                "product".into(),
                name.map(|n| json!({"id": pid, "name": n, "sku": sku}))
                    .unwrap_or(Value::Null),
            );
        }
        row
    })
    .collect::<Vec<Value>>();

    let daily_sales = query_json_rows(
        conn,
        "SELECT date(created_at) AS date, SUM(grand_total) AS total, COUNT(*) AS count
         FROM sales WHERE status = 'completed' AND date(created_at) BETWEEN ?1 AND ?2
         GROUP BY date(created_at) ORDER BY date",
        &range_params,
    );

    let low_stock = query_json_rows_bool(
        conn,
        "SELECT p.*, u.name AS unit_name FROM products p LEFT JOIN units u ON u.id = p.unit_id
         WHERE p.is_active = 1 AND p.stock <= p.min_stock ORDER BY p.stock LIMIT 10",
        &[],
        &["is_active"],
    )
    .into_iter()
    .map(|mut row| {
        if let Some(obj) = row.as_object_mut() {
            let pp = money::cost_json(obj.get("purchase_price").unwrap_or(&Value::Null));
            obj.insert("purchase_price".into(), pp);
            let unit_name = obj.remove("unit_name");
            let uid = obj.get("unit_id").cloned().unwrap_or(Value::Null);
            obj.insert(
                "unit".into(),
                unit_name
                    .map(|n| json!({"id": uid, "name": n}))
                    .unwrap_or(Value::Null),
            );
        }
        row
    })
    .collect::<Vec<Value>>();

    let credit_extended = sum_i64(conn, "SELECT COALESCE(SUM(amount),0) FROM customer_credit_ledgers WHERE type = 'sale' AND date(created_at) BETWEEN ?1 AND ?2", &range_params);
    let collections_total = sum_i64(conn, "SELECT COALESCE(SUM(amount),0) FROM payments WHERE type = 'repayment' AND date(created_at) BETWEEN ?1 AND ?2", &range_params);
    let receivables_total = sum_i64(
        conn,
        "SELECT COALESCE(SUM(outstanding_balance),0) FROM customers",
        &[],
    );
    let top_debtors = query_json_rows(
        conn,
        "SELECT id, name, phone, outstanding_balance, credit_limit FROM customers
         WHERE outstanding_balance > 0 ORDER BY outstanding_balance DESC LIMIT 5",
        &[],
    );

    json_response(
        200,
        json!({
            "from": from,
            "to": to,
            "sales_total": sales_total,
            "total_discount": total_discount,
            "cogs": cogs_str,
            "gross_profit": gross_profit,
            "inventory_value": inventory_value_str,
            "sale_count": sale_count,
            "average_sale": average_sale,
            "payment_breakdown": payment_breakdown,
            "credit_extended": credit_extended,
            "collections_total": collections_total,
            "receivables_total": receivables_total,
            "top_debtors": top_debtors,
            "top_products": top_products,
            "daily_sales": daily_sales,
            "low_stock": low_stock,
        }),
    )
}

fn require_users_manage(user: &AuthUser) -> Option<ApiResponse> {
    if user.has_permission("users.manage") {
        None
    } else {
        Some(error_response(403, "This action is unauthorized."))
    }
}

fn require_settings_manage(user: &AuthUser) -> Option<ApiResponse> {
    if user.has_permission("settings.manage") {
        None
    } else {
        Some(error_response(403, "This action is unauthorized."))
    }
}

fn user_payload(conn: &Connection, id: i64) -> Option<Value> {
    let mut row = query_json_rows_bool(
        conn,
        "SELECT id, name, email, phone, email_verified_at, is_active, created_at, updated_at FROM users WHERE id = ?1",
        &[json!(id)],
        &["is_active"],
    )
    .into_iter()
    .next()?;
    let permissions = query_json_rows(
        conn,
        "SELECT p.id, p.name, p.slug, p.\"group\" FROM permissions p
         JOIN permission_user pu ON pu.permission_id = p.id
         WHERE pu.user_id = ?1 ORDER BY p.\"group\", p.name",
        &[json!(id)],
    );
    row.as_object_mut()?
        .insert("permissions".into(), json!(permissions));
    Some(row)
}

fn users_index(conn: &Connection, user: &AuthUser, query: &HashMap<String, String>) -> ApiResponse {
    if let Some(e) = require_users_manage(user) {
        return e;
    }
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<Value> = Vec::new();
    if let Some(search) = query.get("search").filter(|s| !s.is_empty()) {
        let term = format!("%{}%", search);
        clauses.push("(name LIKE ? OR email LIKE ? OR phone LIKE ?)".into());
        for _ in 0..3 {
            params.push(json!(term));
        }
    }
    if let Some(permission) = query.get("permission").filter(|s| !s.is_empty()) {
        clauses.push("EXISTS (SELECT 1 FROM permission_user pu JOIN permissions p ON p.id = pu.permission_id WHERE pu.user_id = users.id AND p.slug = ?)".into());
        params.push(json!(permission));
    }
    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", clauses.join(" AND "))
    };
    let ids: Vec<i64> =
        match conn.prepare(&format!("SELECT id FROM users{} ORDER BY name", where_sql)) {
            Ok(mut stmt) => {
                let owned: Vec<rusqlite::types::Value> = params.iter().map(sql_param).collect();
                let refs: Vec<&dyn rusqlite::ToSql> =
                    owned.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
                stmt.query_map(refs.as_slice(), |r| r.get::<_, i64>(0))
                    .map(|rows| rows.filter_map(Result::ok).collect())
                    .unwrap_or_default()
            }
            Err(e) => return error_response(500, &e.to_string()),
        };
    let total = ids.len() as i64;
    let page = i64_param(query, "page").unwrap_or(1).max(1);
    let per_page = i64_param(query, "per_page").unwrap_or(10).clamp(1, 100);
    let selected: Vec<i64> = if super::bool_param(query, "all") {
        ids
    } else {
        ids.into_iter()
            .skip(((page - 1) * per_page) as usize)
            .take(per_page as usize)
            .collect()
    };
    let items: Vec<Value> = selected
        .iter()
        .filter_map(|id| user_payload(conn, *id))
        .collect();
    if super::bool_param(query, "all") {
        return json_response(200, json!({ "data": items }));
    }
    json_response(200, paginate_response(items, total, page, per_page))
}

fn users_show(conn: &Connection, user: &AuthUser, id: &str) -> ApiResponse {
    if let Some(e) = require_users_manage(user) {
        return e;
    }
    match id.parse::<i64>() {
        Ok(id) => match user_payload(conn, id) {
            Some(v) => json_response(200, v),
            None => error_response(404, "Not found."),
        },
        Err(_) => error_response(404, "Not found."),
    }
}

fn validate_user_data(
    conn: &Connection,
    data: &Map<String, Value>,
    exclude_id: Option<i64>,
) -> Result<
    (
        String,
        String,
        Option<String>,
        Option<String>,
        bool,
        Option<Vec<i64>>,
    ),
    ApiResponse,
> {
    let mut errors = Map::new();
    let name = data
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() || name.chars().count() > 255 {
        errors.insert("name".into(), json!(["The name field is required."]));
    }
    let email = data
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if email.is_empty() || email.chars().count() > 255 || !super::valid_email(&email) {
        errors.insert("email".into(), json!(["The email field is required."]));
    } else {
        let exists: i64 = match exclude_id {
            Some(id) => conn
                .query_row(
                    "SELECT COUNT(*) FROM users WHERE email = ?1 AND id != ?2",
                    params![email, id],
                    |r| r.get(0),
                )
                .unwrap_or(0),
            None => conn
                .query_row(
                    "SELECT COUNT(*) FROM users WHERE email = ?1",
                    [&email],
                    |r| r.get(0),
                )
                .unwrap_or(0),
        };
        if exists > 0 {
            errors.insert("email".into(), json!(["The email has already been taken."]));
        }
    }
    let phone = data
        .get("phone")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(p) = &phone {
        if p.chars().count() > 50 {
            errors.insert(
                "phone".into(),
                json!(["The phone field may not be greater than 50 characters."]),
            );
        }
    }
    let password = data
        .get("password")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    if exclude_id.is_none() && password.as_ref().map_or(true, |p| p.chars().count() < 8) {
        errors.insert(
            "password".into(),
            json!(["The password field must be at least 8 characters."]),
        );
    } else if let Some(p) = &password {
        if p.chars().count() < 8 {
            errors.insert(
                "password".into(),
                json!(["The password field must be at least 8 characters."]),
            );
        }
    }
    let is_active = match data.get("is_active") {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(1) != 0,
        Some(Value::String(s)) => !matches!(s.as_str(), "0" | "false" | "False" | "off" | "no"),
        _ => true,
    };
    let permission_ids: Option<Vec<i64>> = match data.get("permission_ids") {
        Some(Value::Array(arr)) => {
            let mut ids = Vec::new();
            for (idx, v) in arr.iter().enumerate() {
                match v
                    .as_i64()
                    .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                {
                    Some(pid) => {
                        let exists: i64 = conn
                            .query_row(
                                "SELECT COUNT(*) FROM permissions WHERE id = ?1",
                                [pid],
                                |r| r.get(0),
                            )
                            .unwrap_or(0);
                        if exists == 0 {
                            errors.insert(
                                format!("permission_ids.{}", idx),
                                json!(["The selected permission id is invalid."]),
                            );
                        }
                        ids.push(pid);
                    }
                    None => {
                        errors.insert(
                            format!("permission_ids.{}", idx),
                            json!(["The selected permission id is invalid."]),
                        );
                    }
                }
            }
            Some(ids)
        }
        Some(Value::Null) | None => None,
        Some(_) => {
            errors.insert(
                "permission_ids".into(),
                json!(["The permission ids field must be an array."]),
            );
            None
        }
    };
    if !errors.is_empty() {
        return Err(validation_response(errors));
    }
    Ok((name, email, phone, password, is_active, permission_ids))
}

fn sync_permissions(conn: &Connection, user_id: i64, permission_ids: &[i64]) -> Result<(), String> {
    conn.execute("DELETE FROM permission_user WHERE user_id = ?1", [user_id])
        .map_err(|e| e.to_string())?;
    for pid in permission_ids {
        conn.execute(
            "INSERT OR IGNORE INTO permission_user (permission_id, user_id) VALUES (?1, ?2)",
            params![pid, user_id],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn users_store(conn: &mut Connection, actor: &AuthUser, body: &[u8]) -> ApiResponse {
    if let Some(e) = require_users_manage(actor) {
        return e;
    }
    let data = match parse_json(body) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (name, email, phone, password, is_active, permission_ids) =
        match validate_user_data(conn, &data, None) {
            Ok(v) => v,
            Err(e) => return e,
        };
    let hash = match bcrypt::hash(password.unwrap_or_default(), bcrypt::DEFAULT_COST) {
        Ok(h) => h,
        Err(e) => return error_response(500, &e.to_string()),
    };
    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(e) => return error_response(500, &e.to_string()),
    };
    if let Err(e) = tx.execute(
        "INSERT INTO users (name, email, phone, password, is_active) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![name, email, phone, hash, is_active as i64],
    ) {
        return error_response(422, &e.to_string());
    }
    let id = tx.last_insert_rowid();
    if let Some(ids) = permission_ids {
        if let Err(e) = sync_permissions(&tx, id, &ids) {
            return error_response(500, &e);
        }
    }
    if let Err(e) = tx.commit() {
        return error_response(500, &e.to_string());
    }
    json_response(201, user_payload(conn, id).unwrap_or(json!({})))
}

fn users_update(conn: &mut Connection, actor: &AuthUser, id: &str, body: &[u8]) -> ApiResponse {
    if let Some(e) = require_users_manage(actor) {
        return e;
    }
    let user_id = match id.parse::<i64>() {
        Ok(v) => v,
        Err(_) => return error_response(404, "Not found."),
    };
    let data = match parse_json(body) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if user_payload(conn, user_id).is_none() {
        return error_response(404, "Not found.");
    }
    let (name, email, phone, password, is_active, permission_ids) =
        match validate_user_data(conn, &data, Some(user_id)) {
            Ok(v) => v,
            Err(e) => return e,
        };
    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(e) => return error_response(500, &e.to_string()),
    };
    let hash = match password {
        Some(p) => match bcrypt::hash(p, bcrypt::DEFAULT_COST) {
            Ok(h) => Some(h),
            Err(e) => return error_response(500, &e.to_string()),
        },
        None => None,
    };
    if let Err(e) = tx.execute(
        "UPDATE users SET name = ?1, email = ?2, phone = ?3, is_active = ?4, updated_at = datetime('now') WHERE id = ?5",
        params![name, email, phone, is_active as i64, user_id],
    ) {
        return error_response(500, &e.to_string());
    }
    if let Some(h) = hash {
        if let Err(e) = tx.execute(
            "UPDATE users SET password = ?1 WHERE id = ?2",
            params![h, user_id],
        ) {
            return error_response(500, &e.to_string());
        }
    }
    if let Some(ids) = permission_ids {
        if let Err(e) = sync_permissions(&tx, user_id, &ids) {
            return error_response(500, &e);
        }
    }
    if let Err(e) = tx.commit() {
        return error_response(500, &e.to_string());
    }
    json_response(200, user_payload(conn, user_id).unwrap_or(json!({})))
}

fn users_destroy(conn: &Connection, actor: &AuthUser, id: &str) -> ApiResponse {
    if let Some(e) = require_users_manage(actor) {
        return e;
    }
    let user_id = match id.parse::<i64>() {
        Ok(v) => v,
        Err(_) => return error_response(404, "Not found."),
    };
    if user_id == actor.id {
        return json_response(422, json!({ "message": "မိမိအကောင့်ကို ဖျက်၍မရပါ" }));
    }
    match conn.execute("DELETE FROM users WHERE id = ?1", [user_id]) {
        Ok(0) => error_response(404, "Not found."),
        Ok(_) => json_response(200, json!({ "message": "Deleted" })),
        Err(e) => error_response(500, &e.to_string()),
    }
}

const SETTING_KEYS: &[&str] = &[
    "shop_name",
    "currency",
    "phone",
    "address",
    "allow_negative_stock",
    "receipt_footer",
];

fn settings_map(conn: &Connection) -> Value {
    let mut result = Map::new();
    for row in query_json_rows(conn, "SELECT key, value FROM settings", &[]) {
        if let (Some(key), Some(value)) = (row["key"].as_str(), row["value"].as_str()) {
            result.insert(key.to_string(), json!(value));
        }
    }
    let mut ordered = Map::new();
    for key in SETTING_KEYS {
        ordered.insert(
            (*key).to_string(),
            result.get(*key).cloned().unwrap_or(Value::Null),
        );
    }
    let logo_path = result
        .get("shop_logo")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .trim_start_matches('/')
        .to_string();
    if logo_path.is_empty() {
        ordered.insert("shop_logo".into(), Value::Null);
        ordered.insert("shop_logo_url".into(), Value::Null);
    } else {
        ordered.insert("shop_logo".into(), json!(logo_path));
        ordered.insert(
            "shop_logo_url".into(),
            json!(format!("/storage/{}", logo_path)),
        );
    }
    Value::Object(ordered)
}

fn settings_index(conn: &Connection, user: &AuthUser) -> ApiResponse {
    if let Some(e) = require_settings_manage(user) {
        return e;
    }
    json_response(200, json!({ "data": settings_map(conn) }))
}

fn settings_receipt(conn: &Connection) -> ApiResponse {
    let stored = settings_map(conn);
    let mut receipt = Map::new();
    for key in [
        "shop_name",
        "phone",
        "address",
        "currency",
        "receipt_footer",
        "shop_logo",
        "shop_logo_url",
    ] {
        receipt.insert(
            key.to_string(),
            stored.get(key).cloned().unwrap_or(Value::Null),
        );
    }
    json_response(200, json!({ "data": receipt }))
}

fn settings_update(conn: &mut Connection, user: &AuthUser, body: &[u8]) -> ApiResponse {
    if let Some(e) = require_settings_manage(user) {
        return e;
    }
    let data = match parse_json(body) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let settings = match data.get("settings").and_then(|v| v.as_object()) {
        Some(obj) => obj,
        None => {
            let mut errors = Map::new();
            errors.insert(
                "settings".into(),
                json!(["The settings field is required."]),
            );
            return validation_response(errors);
        }
    };
    for (key, value) in settings {
        if !SETTING_KEYS.contains(&key.as_str()) {
            return json_response(422, json!({ "message": format!("ခွင့်မပြုသော ဆက်တင်: {}", key) }));
        }
        if !value.is_null() && !value.is_boolean() && !value.is_number() && !value.is_string() {
            return json_response(422, json!({ "message": format!("တန်ဖိုး မမှန်ပါ: {}", key) }));
        }
    }
    let tx = match conn.transaction() {
        Ok(t) => t,
        Err(e) => return error_response(500, &e.to_string()),
    };
    for (key, value) in settings {
        let text = match value {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            _ => value.to_string(),
        };
        if let Err(e) = tx.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = datetime('now')",
            params![key, text],
        ) {
            return error_response(500, &e.to_string());
        }
    }
    if let Err(e) = tx.commit() {
        return error_response(500, &e.to_string());
    }
    json_response(200, json!({ "data": settings_map(conn) }))
}

pub(super) fn settings_logo_upload(
    media_dir: &std::path::Path,
    conn: &Connection,
    user: &AuthUser,
    content_type: &str,
    body: &[u8],
) -> ApiResponse {
    if let Some(e) = require_settings_manage(user) {
        return e;
    }
    let (_, file) = match parse_form(body, content_type) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (filename, bytes) = match file {
        Some(f) => f,
        None => {
            let mut errors = Map::new();
            errors.insert("logo".into(), json!(["The logo field is required."]));
            return validation_response(errors);
        }
    };
    let path = match super::catalog::save_image_in(media_dir, "settings", "logo", &filename, &bytes)
    {
        Ok(p) => p,
        Err(e) => return e,
    };
    let old: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'shop_logo'",
            [],
            |r| r.get(0),
        )
        .ok();
    let saved = conn.execute(
        "INSERT INTO settings (key, value) VALUES ('shop_logo', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = datetime('now')",
        params![path],
    );
    if let Err(e) = saved {
        super::catalog::remove_image(media_dir, &path);
        return error_response(500, &e.to_string());
    }
    if let Some(old_path) = old {
        if old_path.starts_with("settings/") && old_path != path {
            super::catalog::remove_image(media_dir, &old_path);
        }
    }
    json_response(200, json!({ "data": settings_map(conn) }))
}

pub(super) fn settings_logo_delete(
    media_dir: &std::path::Path,
    conn: &Connection,
    user: &AuthUser,
) -> ApiResponse {
    if let Some(e) = require_settings_manage(user) {
        return e;
    }
    let old: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'shop_logo'",
            [],
            |r| r.get(0),
        )
        .ok();
    if let Some(old_path) = old {
        if old_path.starts_with("settings/") {
            super::catalog::remove_image(media_dir, &old_path);
        }
    }
    if let Err(e) = conn.execute(
        "INSERT INTO settings (key, value) VALUES ('shop_logo', '')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = datetime('now')",
        [],
    ) {
        return error_response(500, &e.to_string());
    }
    json_response(200, json!({ "data": settings_map(conn) }))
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
                std::env::temp_dir().join(format!("mini-mart-pos-dashboard-{}-{}", nanos, unique));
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

        fn call(&self, method: &str, path: &str, token: Option<&str>, body: Value) -> (u16, Value) {
            let bearer = token.map(|t| format!("Bearer {}", t));
            let resp = dispatch(
                &self.state,
                method,
                &format!("/api/v1{}", path),
                "application/json",
                bearer.as_deref(),
                &serde_json::to_vec(&body).unwrap(),
                "127.0.0.1",
                "test",
            );
            let parsed: Value = serde_json::from_slice(&resp.body).unwrap();
            assert!(
                resp.status < 500,
                "{} {}: {}",
                method,
                path,
                String::from_utf8_lossy(&resp.body)
            );
            (resp.status, parsed)
        }

        fn status(&self, method: &str, path: &str, body: Value) -> (u16, Value) {
            self.call(method, path, Some(&self.token), body)
        }
    }

    impl Drop for TestApp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn dashboard_and_reports_match_laravel() {
        let app = TestApp::new();
        let (status, products) = app.status("GET", "/products?all=1", json!({}));
        assert_eq!(status, 200);
        let product = &products["data"][0];
        let pid = product["id"].as_i64().unwrap();
        let unit_id = product["unit_id"].as_i64().unwrap();
        let price = product["selling_price"].as_i64().unwrap();
        let (status, sale) = app.status("POST", "/sales", json!({
            "items": [{ "product_id": pid, "unit_id": unit_id, "quantity": 2, "unit_price": price }],
            "payments": [{ "method": "cash", "amount": price * 2 }],
        }));
        assert_eq!(status, 201, "{}", sale);

        let (status, dashboard) = app.status("GET", "/dashboard", json!({}));
        assert_eq!(status, 200);
        assert_eq!(dashboard["stats"]["today_sales"], price * 2);
        assert_eq!(dashboard["stats"]["total_revenue"], price * 2);
        assert_eq!(dashboard["stats"]["total_customers"], 4);
        assert_eq!(dashboard["sales_chart"].as_array().unwrap().len(), 30);
        assert_eq!(dashboard["recent_sales"][0]["id"], sale["id"]);
        assert_eq!(
            dashboard["recent_sales"][0]["customer"]["name"],
            sale["customer"]["name"]
        );
        assert_eq!(dashboard["best_selling"][0]["qty"], 2);
        assert_eq!(
            dashboard["best_selling"][0]["product"]["name"],
            product["name"]
        );
        let today_profit = dashboard["stats"]["today_profit"]
            .as_str()
            .unwrap()
            .parse::<rust_decimal::Decimal>()
            .unwrap();
        assert!(today_profit > rust_decimal::Decimal::ZERO);

        {
            let conn = app.state.conn.lock().unwrap();
            conn.execute("UPDATE products SET stock = min_stock WHERE id = ?1", [pid])
                .unwrap();
        }
        let (status, report) = app.status("GET", "/reports/summary", json!({}));
        assert_eq!(status, 200);
        assert_eq!(report["sales_total"], price * 2);
        assert_eq!(report["sale_count"], 1);
        assert_eq!(report["average_sale"], price * 2);
        let cogs_dec = report["cogs"]
            .as_str()
            .unwrap()
            .parse::<rust_decimal::Decimal>()
            .unwrap();
        let gross_dec = report["gross_profit"]
            .as_str()
            .unwrap()
            .parse::<rust_decimal::Decimal>()
            .unwrap();
        assert_eq!(
            gross_dec,
            rust_decimal::Decimal::from(report["sales_total"].as_i64().unwrap()) - cogs_dec
        );
        assert!(report["inventory_value"].is_string());
        assert_eq!(report["payment_breakdown"]["cash"], price * 2);
        assert_eq!(report["daily_sales"][0]["total"], price * 2);
        assert_eq!(report["top_products"][0]["qty"], 2);
        assert_eq!(
            report["top_products"][0]["product"]["name"],
            product["name"]
        );
        assert_eq!(report["top_debtors"].as_array().unwrap().len(), 2);
        assert!(report["low_stock"].as_array().unwrap().len() > 0);
        assert!(report["low_stock"][0]["unit"]["name"].is_string());

        let (status, errors) = app.status("GET", "/reports/summary?from=not-a-date", json!({}));
        assert_eq!(status, 422);
        assert!(errors["errors"]["from"].is_array());
    }

    #[test]
    fn users_crud_permissions_and_self_delete_guard_match_laravel() {
        let app = TestApp::new();
        let (status, catalog) = app.status("GET", "/users/permissions", json!({}));
        assert_eq!(status, 200);
        assert_eq!(catalog["data"].as_array().unwrap().len(), 8);
        let perm_id = catalog["data"][0]["id"].as_i64().unwrap();
        let perm_slug = catalog["data"][0]["slug"].as_str().unwrap().to_string();

        let (status, created) = app.status(
            "POST",
            "/users",
            json!({
                "name": "Cashier One",
                "email": "cashier@example.com",
                "phone": "0912345678",
                "password": "password123",
                "permission_ids": [perm_id],
            }),
        );
        assert_eq!(status, 201, "{}", created);
        let user_id = created["id"].as_i64().unwrap();
        assert_eq!(created["is_active"], true);
        assert_eq!(created["permissions"][0]["slug"], perm_slug);
        assert!(created.get("password").is_none());

        let (status, login) = app.call(
            "POST",
            "/login",
            None,
            json!({
                "email": "cashier@example.com", "password": "password123",
            }),
        );
        assert_eq!(status, 200, "{}", login);
        let cashier_token = login["token"].as_str().unwrap().to_string();
        let (status, forbidden) = app.call("GET", "/users", Some(&cashier_token), json!({}));
        assert_eq!(status, 403);
        assert_eq!(forbidden["message"], "This action is unauthorized.");

        let (status, filtered) = app.status(
            "GET",
            &format!("/users?permission={}", perm_slug),
            json!({}),
        );
        assert_eq!(status, 200);
        assert!(filtered["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|u| u["id"] == user_id));

        let (status, updated) = app.status(
            "PUT",
            &format!("/users/{}", user_id),
            json!({
                "name": "Cashier Two",
                "email": "cashier@example.com",
                "is_active": false,
                "permission_ids": [],
            }),
        );
        assert_eq!(status, 200, "{}", updated);
        assert_eq!(updated["name"], "Cashier Two");
        assert_eq!(updated["is_active"], false);
        assert_eq!(updated["permissions"].as_array().unwrap().len(), 0);

        let (status, dup) = app.status(
            "POST",
            "/users",
            json!({
                "name": "Dup", "email": "cashier@example.com", "password": "password123",
            }),
        );
        assert_eq!(status, 422);
        assert!(dup["errors"]["email"].is_array());

        let (status, short) = app.status(
            "POST",
            "/users",
            json!({
                "name": "Short", "email": "short@example.com", "password": "123",
            }),
        );
        assert_eq!(status, 422);
        assert!(short["errors"]["password"].is_array());

        let (status, own) = app.status("DELETE", "/users/1", json!({}));
        assert_eq!(status, 422);
        assert_eq!(own["message"], "မိမိအကောင့်ကို ဖျက်၍မရပါ");

        let (status, deleted) = app.status("DELETE", &format!("/users/{}", user_id), json!({}));
        assert_eq!(status, 200);
        assert_eq!(deleted["message"], "Deleted");
        let (status, _missing) = app.status("GET", &format!("/users/{}", user_id), json!({}));
        assert_eq!(status, 404);
    }

    #[test]
    fn settings_update_and_receipt_match_laravel() {
        let app = TestApp::new();
        let (status, settings) = app.status("GET", "/settings", json!({}));
        assert_eq!(status, 200);
        assert_eq!(settings["data"]["shop_name"], "Mini Mart");
        assert!(settings["data"].get("tax_rate").is_none());

        let (status, receipt) = app.status("GET", "/settings/receipt", json!({}));
        assert_eq!(status, 200);
        assert_eq!(receipt["data"]["shop_name"], "Mini Mart");
        assert!(receipt["data"].get("allow_negative_stock").is_none());

        let (status, updated) = app.status(
            "PUT",
            "/settings",
            json!({
                "settings": { "shop_name": "Mini Mart Branch 2", "receipt_footer": "Thank you" },
            }),
        );
        assert_eq!(status, 200, "{}", updated);
        assert_eq!(updated["data"]["shop_name"], "Mini Mart Branch 2");
        assert_eq!(updated["data"]["receipt_footer"], "Thank you");

        let (status, receipt) = app.status("GET", "/settings/receipt", json!({}));
        assert_eq!(status, 200);
        assert_eq!(receipt["data"]["shop_name"], "Mini Mart Branch 2");
        assert_eq!(receipt["data"]["receipt_footer"], "Thank you");

        let (status, unknown) =
            app.status("PUT", "/settings", json!({ "settings": { "tax_rate": 5 } }));
        assert_eq!(status, 422);
        assert_eq!(unknown["message"], "ခွင့်မပြုသော ဆက်တင်: tax_rate");

        let (status, non_scalar) = app.status(
            "PUT",
            "/settings",
            json!({ "settings": { "phone": ["x"] } }),
        );
        assert_eq!(status, 422);
        assert_eq!(non_scalar["message"], "တန်ဖိုး မမှန်ပါ: phone");
    }

    fn multipart_image(filename: &str, content_type: &str, bytes: &[u8]) -> (String, Vec<u8>) {
        let boundary = "XBOUNDARY123";
        let mut body = Vec::new();
        body.extend_from_slice(format!("--{}\r\n", boundary).as_bytes());
        body.extend_from_slice(
            format!(
                "Content-Disposition: form-data; name=\"logo\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
                filename, content_type
            )
            .as_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend_from_slice(format!("\r\n--{}--\r\n", boundary).as_bytes());
        (format!("multipart/form-data; boundary={}", boundary), body)
    }

    #[test]
    fn shop_logo_upload_serve_and_delete_roundtrip() {
        let app = TestApp::new();
        let (status, receipt) = app.status("GET", "/settings/receipt", json!({}));
        assert_eq!(status, 200);
        assert!(receipt["data"]["shop_logo"].is_null());
        assert!(receipt["data"]["shop_logo_url"].is_null());

        let png1: &[u8] = b"\x89PNG\r\n\x1a\nfirst-logo-bytes";
        let (ct, body) = multipart_image("logo.png", "image/png", png1);
        let bearer = format!("Bearer {}", app.token);
        let resp = dispatch(
            &app.state,
            "POST",
            "/api/v1/settings/logo",
            &ct,
            Some(&bearer),
            &body,
            "127.0.0.1",
            "test",
        );
        assert_eq!(resp.status, 200, "{}", String::from_utf8_lossy(&resp.body));
        let v: Value = serde_json::from_slice(&resp.body).unwrap();
        let first_path = v["data"]["shop_logo"].as_str().unwrap().to_string();
        assert!(first_path.starts_with("settings/"));
        assert_eq!(
            v["data"]["shop_logo_url"].as_str().unwrap(),
            format!("/storage/{}", first_path)
        );
        let first_disk = app.state.media_dir.join(&first_path);
        assert!(first_disk.exists());

        let resp = dispatch(
            &app.state,
            "GET",
            &format!("/storage/{}", first_path),
            "application/json",
            None,
            &[],
            "127.0.0.1",
            "test",
        );
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, png1);

        let (status, receipt) = app.status("GET", "/settings/receipt", json!({}));
        assert_eq!(status, 200);
        assert_eq!(receipt["data"]["shop_logo"], first_path.as_str());

        let png2: &[u8] = b"\x89PNG\r\n\x1a\nsecond-logo-bytes";
        let (ct2, body2) = multipart_image("logo2.png", "image/png", png2);
        let resp2 = dispatch(
            &app.state,
            "POST",
            "/api/v1/settings/logo",
            &ct2,
            Some(&bearer),
            &body2,
            "127.0.0.1",
            "test",
        );
        assert_eq!(resp2.status, 200);
        let v2: Value = serde_json::from_slice(&resp2.body).unwrap();
        let second_path = v2["data"]["shop_logo"].as_str().unwrap().to_string();
        assert_ne!(second_path, first_path);
        assert!(!first_disk.exists());
        assert!(app.state.media_dir.join(&second_path).exists());

        let (bad_ct, bad_body) = multipart_image("notes.txt", "text/plain", b"not an image");
        let bad_resp = dispatch(
            &app.state,
            "POST",
            "/api/v1/settings/logo",
            &bad_ct,
            Some(&bearer),
            &bad_body,
            "127.0.0.1",
            "test",
        );
        assert_eq!(bad_resp.status, 422);

        let unauth = dispatch(
            &app.state,
            "POST",
            "/api/v1/settings/logo",
            &ct2,
            None,
            &body2,
            "127.0.0.1",
            "test",
        );
        assert_eq!(unauth.status, 401);

        let (status, deleted) = app.status("DELETE", "/settings/logo", json!({}));
        assert_eq!(status, 200);
        assert!(deleted["data"]["shop_logo"].is_null());
        assert!(deleted["data"]["shop_logo_url"].is_null());
        assert!(!app.state.media_dir.join(&second_path).exists());
    }
}
