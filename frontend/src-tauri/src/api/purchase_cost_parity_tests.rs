use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use rusqlite::params;
use serde_json::{json, Map, Value};

use super::{dispatch, ApiState};
use crate::db;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestApp {
    dir: PathBuf,
    state: ApiState,
    token: String,
}

impl TestApp {
    fn new() -> Self {
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "mini-mart-pos-cost-parity-{}-{}",
            std::process::id(),
            unique
        ));
        let _ = fs::remove_dir_all(&dir);
        let db_path = dir.join("mini-mart-pos.sqlite");
        let media_dir = dir.join("media");
        fs::create_dir_all(&media_dir).unwrap();
        let init_conn = db::initialize(&db_path, &dir.join("backups")).unwrap();
        drop(init_conn);
        let state = ApiState {
            conn: Mutex::new(db::open_connection(&db_path).unwrap()),
            media_dir,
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
        assert_eq!(login.status, 200);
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
        let value = serde_json::from_slice(&resp.body).unwrap_or(Value::Null);
        (resp.status, value)
    }

    fn request(&self, method: &str, path: &str, body: Value, expected_status: u16) -> Value {
        let (status, value) = self.status(method, path, body);
        assert_eq!(
            status, expected_status,
            "{} {} -> {:?}",
            method, path, value
        );
        value
    }

    fn make_unit(&self, name: &str) -> i64 {
        let conn = self.state.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO units (name, base_value, is_active) VALUES (?1, 1, 1)",
            [name],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn bottle_and_card(&self) -> (i64, i64) {
        (self.make_unit("Bottle"), self.make_unit("Card"))
    }

    fn create_product(&self, overrides: Value) -> Value {
        let mut body: Map<String, Value> = overrides.as_object().unwrap().clone();
        body.entry("is_active").or_insert(json!(true));
        self.request("POST", "/products", Value::Object(body), 201)
    }

    fn get_product(&self, id: i64) -> Value {
        self.request("GET", &format!("/products/{}", id), json!({}), 200)
    }

    fn summary(&self) -> Value {
        self.request("GET", "/reports/summary", json!({}), 200)
    }

    fn product_stock(&self, id: i64) -> i64 {
        let conn = self.state.conn.lock().unwrap();
        conn.query_row("SELECT stock FROM products WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .unwrap()
    }

    fn movement_count(&self) -> i64 {
        let conn = self.state.conn.lock().unwrap();
        conn.query_row("SELECT COUNT(*) FROM stock_movements", [], |r| r.get(0))
            .unwrap()
    }

    fn unit_purchase_price(&self, product_id: i64, unit_id: i64) -> Option<String> {
        let conn = self.state.conn.lock().unwrap();
        conn.query_row(
            "SELECT purchase_price FROM product_units WHERE product_id = ?1 AND unit_id = ?2",
            params![product_id, unit_id],
            |r| r.get(0),
        )
        .unwrap()
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_card_of_six_bottles_at_5000_reconciles_without_losing_precision() {
    let app = TestApp::new();
    let (bottle, card) = app.bottle_and_card();

    let created = app.create_product(json!({
        "unit_id": bottle,
        "name": "Water 5000",
        "purchase_price": "5000",
        "selling_price": 1000,
        "stock": 0,
        "restock_unit_id": card,
        "restock_quantity": 1,
        "restock_cost": "5000",
        "product_units": [
            {"unit_id": card, "conversion_factor": 6, "selling_price": 10000},
        ],
    }));

    assert_eq!(created["purchase_price"], json!("833.3333333333"));
    assert_eq!(created["stock"], json!(6));
    assert_eq!(created["selling_price"], json!(1000));
    assert_eq!(created["product_units"][0]["purchase_price"], json!("5000"));
    assert_eq!(created["product_units"][0]["selling_price"], json!(10000));
    assert_eq!(created["product_units"][0]["conversion_factor"], json!(6));

    let product_id = created["id"].as_i64().unwrap();
    let movements = app.request(
        "GET",
        &format!("/stock-movements?product_id={}", product_id),
        json!({}),
        200,
    );
    assert_eq!(movements["data"][0]["type"], json!("opening"));
    assert_eq!(movements["data"][0]["quantity"], json!(6));
    assert_eq!(movements["data"][0]["unit_cost"], json!("833.3333333333"));
    assert_eq!(movements["data"][0]["entry_conversion"], json!(6));
    assert_eq!(movements["data"][0]["conversion_factor"], json!(6));
    assert_eq!(movements["data"][0]["purchase_quantity"], json!(1));
    assert_eq!(movements["data"][0]["purchase_unit_cost"], json!("5000"));
    assert_eq!(movements["data"][0]["total_cost"], json!("5000"));

    let summary = app.summary();
    assert_eq!(summary["cogs"], json!("0"));
    assert_eq!(summary["inventory_value"], json!("5000"));

    let adjusted = app.request(
        "POST",
        "/inventory/adjustments",
        json!({
            "product_id": product_id,
            "type": "in",
            "quantity": 1,
            "unit_id": card,
            "unit_cost": "5000",
        }),
        201,
    );
    assert_eq!(adjusted["unit_cost"], json!("833.3333333333"));
    assert_eq!(adjusted["purchase_unit_cost"], json!("5000"));
    assert_eq!(adjusted["purchase_quantity"], json!(1));
    assert_eq!(adjusted["total_cost"], json!("5000"));
    assert_eq!(adjusted["entry_conversion"], json!(6));
    assert_eq!(adjusted["quantity"], json!(6));
    assert_eq!(adjusted["product"]["stock"], json!(12));
    assert_eq!(
        adjusted["product"]["purchase_price"],
        json!("833.3333333333")
    );

    assert_eq!(app.summary()["inventory_value"], json!("10000"));
}

#[test]
fn b_quantities_one_two_three_six_bottles_cost_exactly() {
    let app = TestApp::new();
    let (bottle, card) = app.bottle_and_card();

    let created = app.create_product(json!({
        "unit_id": bottle,
        "name": "Water B",
        "purchase_price": "833.3333333333",
        "selling_price": 1000,
        "stock": 24,
        "restock_unit_id": bottle,
        "product_units": [
            {"unit_id": card, "conversion_factor": 6, "selling_price": 10000},
        ],
    }));

    assert_eq!(created["purchase_price"], json!("833.3333333333"));
    assert_eq!(created["stock"], json!(24));
    assert_eq!(created["product_units"][0]["purchase_price"], Value::Null);

    let product_id = created["id"].as_i64().unwrap();

    let steps = [
        (1, 1000, 1000, "833.33", "166.67", "19166.67", "-833.33", 23),
        (2, 2000, 3000, "2500", "500", "17500", "-1666.67", 21),
        (3, 3000, 6000, "5000", "1000", "15000", "-2500", 18),
        (6, 6000, 12000, "10000", "2000", "10000", "-5000", 12),
    ];

    for (
        qty,
        line_total,
        sales_total,
        cogs,
        gross_profit,
        inventory_value,
        movement_total,
        stock,
    ) in steps
    {
        let sale = app.request(
            "POST",
            "/sales",
            json!({
                "payment_method": "cash",
                "items": [{"product_id": product_id, "unit_id": bottle, "quantity": qty, "unit_price": 1000}],
            }),
            201,
        );
        assert_eq!(sale["items"][0]["cost_price"], json!("833.3333333333"));
        assert_eq!(sale["items"][0]["quantity"], json!(qty));
        assert_eq!(sale["items"][0]["unit_price"], json!(1000));
        assert_eq!(sale["items"][0]["line_total"], json!(line_total));
        assert_eq!(sale["grand_total"], json!(line_total));

        let movement: (
            i64,
            Option<String>,
            Option<i64>,
            Option<i64>,
            Option<String>,
            Option<String>,
        ) = {
            let conn = app.state.conn.lock().unwrap();
            conn.query_row(
                "SELECT quantity, unit_cost, conversion_factor, purchase_quantity, purchase_unit_cost, total_cost FROM stock_movements WHERE product_id = ?1 AND type = 'sale' ORDER BY id DESC LIMIT 1",
                [product_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                },
            )
            .unwrap()
        };
        assert_eq!(movement.0, -qty);
        assert_eq!(movement.1.as_deref(), Some("833.3333333333"));
        assert_eq!(movement.2, Some(1));
        assert_eq!(movement.3, Some(-qty));
        assert_eq!(movement.4.as_deref(), Some("833.3333333333"));
        assert_eq!(movement.5.as_deref(), Some(movement_total));

        let summary = app.summary();
        assert_eq!(summary["sales_total"], json!(sales_total));
        assert_eq!(summary["cogs"], json!(cogs));
        assert_eq!(summary["gross_profit"], json!(gross_profit));
        assert_eq!(summary["inventory_value"], json!(inventory_value));
        assert_eq!(app.product_stock(product_id), stock);
    }

    let dashboard = app.request("GET", "/dashboard", json!({}), 200);
    assert_eq!(dashboard["stats"]["today_profit"], json!("2000"));
}

#[test]
fn c_chained_box_strip_tablet_uses_10x10_equals_100_conversion() {
    let app = TestApp::new();
    let tablet = app.make_unit("Tablet");
    let strip = app.make_unit("Strip");
    let box_id = app.make_unit("Box");

    let created = app.create_product(json!({
        "unit_id": tablet,
        "name": "Tablet Chain",
        "purchase_price": "50000",
        "selling_price": 150,
        "stock": 0,
        "restock_unit_id": box_id,
        "restock_quantity": 2,
        "restock_cost": "50000",
        "product_units": [
            {"unit_id": strip, "conversion_factor": 10, "selling_price": 1200},
            {"unit_id": box_id, "conversion_factor": 10, "selling_price": 11500},
        ],
    }));

    assert_eq!(created["purchase_price"], json!("500"));
    assert_eq!(created["stock"], json!(200));
    assert_eq!(created["product_units"][0]["purchase_price"], json!("5000"));
    assert_eq!(created["product_units"][0]["conversion_factor"], json!(10));
    assert_eq!(
        created["product_units"][1]["purchase_price"],
        json!("50000")
    );
    assert_eq!(created["product_units"][1]["conversion_factor"], json!(10));

    let product_id = created["id"].as_i64().unwrap();

    let movements = app.request(
        "GET",
        &format!("/stock-movements?product_id={}", product_id),
        json!({}),
        200,
    );
    assert_eq!(movements["data"][0]["entry_conversion"], json!(100));
    assert_eq!(movements["data"][0]["purchase_quantity"], json!(2));
    assert_eq!(movements["data"][0]["purchase_unit_cost"], json!("50000"));
    assert_eq!(movements["data"][0]["unit_cost"], json!("500"));
    assert_eq!(movements["data"][0]["total_cost"], json!("100000"));

    let adjusted = app.request(
        "POST",
        "/inventory/adjustments",
        json!({
            "product_id": product_id,
            "type": "in",
            "quantity": 1,
            "unit_id": box_id,
            "unit_cost": "12345",
        }),
        201,
    );
    assert_eq!(adjusted["unit_cost"], json!("123.45"));
    assert_eq!(adjusted["purchase_unit_cost"], json!("12345"));
    assert_eq!(adjusted["purchase_quantity"], json!(1));
    assert_eq!(adjusted["total_cost"], json!("12345"));
    assert_eq!(adjusted["entry_conversion"], json!(100));

    let product = app.get_product(product_id);
    assert_eq!(product["purchase_price"], json!("123.45"));
    assert_eq!(
        product["product_units"][0]["purchase_price"],
        json!("1234.5")
    );
    assert_eq!(
        product["product_units"][1]["purchase_price"],
        json!("12345")
    );
    assert_eq!(product["product_units"][0]["selling_price"], json!(1200));
    assert_eq!(product["product_units"][1]["selling_price"], json!(11500));

    let box_sale = app.request(
        "POST",
        "/sales",
        json!({
            "payment_method": "cash",
            "items": [{"product_id": product_id, "unit_id": box_id, "quantity": 1}],
        }),
        201,
    );
    assert_eq!(box_sale["items"][0]["cost_price"], json!("12345"));
    assert_eq!(box_sale["items"][0]["quantity"], json!(1));
    assert_eq!(box_sale["items"][0]["unit_price"], json!(11500));
    assert_eq!(box_sale["grand_total"], json!(11500));

    let strip_sale = app.request(
        "POST",
        "/sales",
        json!({
            "payment_method": "cash",
            "items": [{"product_id": product_id, "unit_id": strip, "quantity": 2}],
        }),
        201,
    );
    assert_eq!(strip_sale["items"][0]["cost_price"], json!("1234.5"));
    assert_eq!(strip_sale["items"][0]["quantity"], json!(2));
    assert_eq!(strip_sale["items"][0]["unit_price"], json!(1200));
    assert_eq!(strip_sale["grand_total"], json!(2400));

    assert_eq!(app.product_stock(product_id), 180);
}

#[test]
fn d_restock_updates_current_cost_and_stock_preserving_history_and_rollback() {
    let app = TestApp::new();
    let (bottle, card) = app.bottle_and_card();

    let created = app.create_product(json!({
        "unit_id": bottle,
        "name": "Water D",
        "purchase_price": "1000",
        "selling_price": 1500,
        "stock": 12,
        "restock_unit_id": bottle,
        "product_units": [
            {"unit_id": card, "conversion_factor": 6, "selling_price": 8000},
        ],
    }));

    let product_id = created["id"].as_i64().unwrap();
    let opening_id: i64 = {
        let conn = app.state.conn.lock().unwrap();
        conn.query_row(
            "SELECT id FROM stock_movements WHERE product_id = ?1 AND type = 'opening'",
            [product_id],
            |r| r.get(0),
        )
        .unwrap()
    };

    let first_sale = app.request(
        "POST",
        "/sales",
        json!({
            "payment_method": "cash",
            "items": [{"product_id": product_id, "unit_id": bottle, "quantity": 2, "unit_price": 1500}],
        }),
        201,
    );
    let sale_item_id = first_sale["items"][0]["id"].as_i64().unwrap();
    assert_eq!(first_sale["items"][0]["cost_price"], json!("1000"));
    let sale_movement_id: i64 = {
        let conn = app.state.conn.lock().unwrap();
        conn.query_row(
            "SELECT id FROM stock_movements WHERE product_id = ?1 AND type = 'sale'",
            [product_id],
            |r| r.get(0),
        )
        .unwrap()
    };

    let adjusted = app.request(
        "POST",
        "/inventory/adjustments",
        json!({
            "product_id": product_id,
            "type": "in",
            "quantity": 3,
            "unit_id": card,
            "unit_cost": "5000",
        }),
        201,
    );
    assert_eq!(adjusted["unit_cost"], json!("833.3333333333"));
    assert_eq!(adjusted["purchase_unit_cost"], json!("5000"));
    assert_eq!(adjusted["total_cost"], json!("15000"));
    assert_eq!(adjusted["purchase_quantity"], json!(3));
    assert_eq!(adjusted["quantity"], json!(18));
    assert_eq!(adjusted["product"]["stock"], json!(28));
    assert_eq!(
        adjusted["product"]["purchase_price"],
        json!("833.3333333333")
    );

    let read_cost = |sql: &str, id: i64| -> String {
        let conn = app.state.conn.lock().unwrap();
        conn.query_row(sql, [id], |r| r.get::<_, String>(0))
            .unwrap()
    };
    assert_eq!(
        read_cost(
            "SELECT cost_price FROM sale_items WHERE id = ?1",
            sale_item_id
        ),
        "1000"
    );
    assert_eq!(
        read_cost(
            "SELECT unit_cost FROM stock_movements WHERE id = ?1",
            opening_id
        ),
        "1000"
    );
    assert_eq!(
        read_cost(
            "SELECT unit_cost FROM stock_movements WHERE id = ?1",
            sale_movement_id
        ),
        "1000"
    );

    let product = app.get_product(product_id);
    assert_eq!(product["purchase_price"], json!("833.3333333333"));
    assert_eq!(product["stock"], json!(28));
    assert_eq!(product["product_units"][0]["purchase_price"], json!("5000"));
    assert_eq!(product["product_units"][0]["selling_price"], json!(8000));

    let card_sale = app.request(
        "POST",
        "/sales",
        json!({
            "payment_method": "cash",
            "items": [{"product_id": product_id, "unit_id": card, "quantity": 1}],
        }),
        201,
    );
    assert_eq!(card_sale["items"][0]["cost_price"], json!("5000"));
    assert_eq!(card_sale["items"][0]["unit_price"], json!(8000));
    assert_eq!(card_sale["grand_total"], json!(8000));

    let movement_count = app.movement_count();

    let (status, body) = app.status(
        "POST",
        "/inventory/adjustments",
        json!({
            "product_id": product_id,
            "type": "out",
            "quantity": 100,
            "unit_id": card,
            "unit_cost": "99999",
        }),
    );
    assert_eq!(status, 422);
    assert!(body["errors"]["quantity"].is_array());

    let (status, body) = app.status(
        "POST",
        "/inventory/adjustments",
        json!({
            "product_id": product_id,
            "type": "in",
            "quantity": 1,
            "unit_id": card,
            "unit_cost": "12.12345678901",
        }),
    );
    assert_eq!(status, 422);
    assert!(body["errors"]["unit_cost"].is_array());

    let product = app.get_product(product_id);
    assert_eq!(product["stock"], json!(22));
    assert_eq!(product["purchase_price"], json!("833.3333333333"));
    assert_eq!(app.movement_count(), movement_count);
    assert_eq!(
        read_cost(
            "SELECT cost_price FROM sale_items WHERE id = ?1",
            sale_item_id
        ),
        "1000"
    );
}

#[test]
fn e_selling_prices_unchanged_by_restock_and_independently_editable() {
    let app = TestApp::new();
    let (bottle, card) = app.bottle_and_card();

    let created = app.create_product(json!({
        "unit_id": bottle,
        "name": "Price Independence",
        "purchase_price": "1000",
        "selling_price": 1500,
        "wholesale_price": 1400,
        "stock": 6,
        "restock_unit_id": bottle,
        "product_units": [
            {"unit_id": card, "conversion_factor": 6, "selling_price": 9000, "wholesale_price": 8500},
        ],
    }));

    let product_id = created["id"].as_i64().unwrap();
    let card_row_id = created["product_units"][0]["id"].as_i64().unwrap();

    let adjusted = app.request(
        "POST",
        "/inventory/adjustments",
        json!({
            "product_id": product_id,
            "type": "in",
            "quantity": 2,
            "unit_id": card,
            "unit_cost": "12000",
        }),
        201,
    );
    assert_eq!(adjusted["product"]["purchase_price"], json!("2000"));

    let product = app.get_product(product_id);
    assert_eq!(product["selling_price"], json!(1500));
    assert_eq!(product["wholesale_price"], json!(1400));
    assert_eq!(product["purchase_price"], json!("2000"));
    assert_eq!(product["product_units"][0]["selling_price"], json!(9000));
    assert_eq!(product["product_units"][0]["wholesale_price"], json!(8500));
    assert_eq!(
        product["product_units"][0]["purchase_price"],
        json!("12000")
    );

    let updated = app.request(
        "PATCH",
        &format!("/products/{}/prices", product_id),
        json!({
            "selling_price": 1600,
            "wholesale_price": 1450,
            "product_units": [
                {"id": card_row_id, "selling_price": 9800, "wholesale_price": 9200},
            ],
        }),
        200,
    );
    assert_eq!(updated["selling_price"], json!(1600));
    assert_eq!(updated["wholesale_price"], json!(1450));
    assert_eq!(updated["purchase_price"], json!("2000"));
    assert_eq!(updated["product_units"][0]["selling_price"], json!(9800));
    assert_eq!(
        updated["product_units"][0]["purchase_price"],
        json!("12000")
    );

    let sale = app.request(
        "POST",
        "/sales",
        json!({
            "payment_method": "cash",
            "items": [{"product_id": product_id, "unit_id": card, "quantity": 1, "unit_price": 12345}],
        }),
        201,
    );
    assert_eq!(sale["items"][0]["cost_price"], json!("12000"));
    assert_eq!(sale["items"][0]["unit_price"], json!(12345));
    assert_eq!(sale["items"][0]["line_total"], json!(12345));

    app.request(
        "POST",
        "/inventory/adjustments",
        json!({
            "product_id": product_id,
            "type": "in",
            "quantity": 1,
            "unit_id": card,
            "unit_cost": "15000",
        }),
        201,
    );

    let product = app.get_product(product_id);
    assert_eq!(product["selling_price"], json!(1600));
    assert_eq!(product["purchase_price"], json!("2500"));
    assert_eq!(product["product_units"][0]["selling_price"], json!(9800));
    assert_eq!(
        product["product_units"][0]["purchase_price"],
        json!("15000")
    );
}

#[test]
fn f_cross_platform_literal_cost_snapshot_contract() {
    let app = TestApp::new();
    let bottle = app.make_unit("F-Bottle");
    let pack = app.make_unit("F-Pack");

    let created = app.create_product(json!({
        "unit_id": bottle,
        "name": "Parity F",
        "purchase_price": "250",
        "selling_price": 300,
        "stock": 0,
        "restock_unit_id": pack,
        "restock_quantity": 2,
        "restock_cost": "3000",
        "product_units": [
            {"unit_id": pack, "conversion_factor": 12, "selling_price": 3500},
        ],
    }));

    assert_eq!(created["purchase_price"], json!("250"));
    assert_eq!(created["stock"], json!(24));
    assert_eq!(created["product_units"][0]["purchase_price"], json!("3000"));

    let product_id = created["id"].as_i64().unwrap();

    let adjusted = app.request(
        "POST",
        "/inventory/adjustments",
        json!({
            "product_id": product_id,
            "type": "in",
            "quantity": 1,
            "unit_id": pack,
            "unit_cost": "3100",
        }),
        201,
    );
    assert_eq!(adjusted["unit_cost"], json!("258.3333333333"));
    assert_eq!(adjusted["purchase_unit_cost"], json!("3100"));
    assert_eq!(adjusted["total_cost"], json!("3100"));
    assert_eq!(
        adjusted["product"]["purchase_price"],
        json!("258.3333333333")
    );

    let first_sale = app.request(
        "POST",
        "/sales",
        json!({
            "payment_method": "cash",
            "items": [{"product_id": product_id, "unit_id": bottle, "quantity": 3, "unit_price": 300}],
        }),
        201,
    );
    assert_eq!(
        first_sale["items"][0]["cost_price"],
        json!("258.3333333333")
    );
    assert_eq!(first_sale["items"][0]["line_total"], json!(900));
    assert_eq!(first_sale["grand_total"], json!(900));

    let pack_sale = app.request(
        "POST",
        "/sales",
        json!({
            "payment_method": "cash",
            "items": [{"product_id": product_id, "unit_id": pack, "quantity": 1}],
        }),
        201,
    );
    assert_eq!(pack_sale["items"][0]["cost_price"], json!("3100"));
    assert_eq!(pack_sale["items"][0]["unit_price"], json!(3500));
    assert_eq!(pack_sale["grand_total"], json!(3500));

    let updated = app.request(
        "PUT",
        &format!("/products/{}", product_id),
        json!({
            "unit_id": bottle,
            "name": "Parity F",
            "purchase_price": "258.3333333333",
            "selling_price": 300,
            "is_active": true,
            "product_units": [
                {"unit_id": pack, "conversion_factor": 12, "purchase_price": null, "selling_price": 3500},
            ],
        }),
        200,
    );
    assert_eq!(updated["purchase_price"], json!("258.3333333333"));
    assert_eq!(updated["product_units"][0]["unit_id"], json!(pack));
    assert_eq!(updated["product_units"][0]["purchase_price"], Value::Null);

    let derived_sale = app.request(
        "POST",
        "/sales",
        json!({
            "payment_method": "cash",
            "items": [{"product_id": product_id, "unit_id": pack, "quantity": 1}],
        }),
        201,
    );
    assert_eq!(
        derived_sale["items"][0]["cost_price"],
        json!("3099.9999999996")
    );
    assert_eq!(derived_sale["items"][0]["unit_price"], json!(3500));

    let out = app.request(
        "POST",
        "/inventory/adjustments",
        json!({
            "product_id": product_id,
            "type": "out",
            "quantity": 2,
            "unit_id": bottle,
        }),
        201,
    );
    assert_eq!(out["unit_cost"], json!("258.3333333333"));
    assert_eq!(out["purchase_unit_cost"], json!("258.3333333333"));
    assert_eq!(out["purchase_quantity"], json!(-2));
    assert_eq!(out["quantity"], json!(-2));
    assert_eq!(out["total_cost"], json!("-516.67"));
    assert_eq!(out["product"]["purchase_price"], json!("258.3333333333"));
    assert_eq!(out["product"]["stock"], json!(7));
}

#[test]
fn purchase_return_out_and_sale_void_preserve_prior_cost_snapshots() {
    let app = TestApp::new();
    let (bottle, card) = app.bottle_and_card();

    let created = app.create_product(json!({
        "unit_id": bottle,
        "name": "Returns Policy",
        "purchase_price": "1800",
        "selling_price": 2500,
        "stock": 24,
        "restock_unit_id": bottle,
        "product_units": [
            {"unit_id": card, "conversion_factor": 6, "purchase_price": "10800", "selling_price": 12600},
        ],
    }));

    let product_id = created["id"].as_i64().unwrap();

    let restock = app.request(
        "POST",
        "/inventory/adjustments",
        json!({
            "product_id": product_id,
            "type": "in",
            "quantity": 2,
            "unit_id": card,
            "unit_cost": "12600",
        }),
        201,
    );
    let restock_id = restock["id"].as_i64().unwrap();
    assert_eq!(restock["total_cost"], json!("25200"));

    let sale = app.request(
        "POST",
        "/sales",
        json!({
            "payment_method": "cash",
            "items": [{"product_id": product_id, "unit_id": card, "quantity": 1}],
        }),
        201,
    );
    assert_eq!(sale["items"][0]["cost_price"], json!("12600"));
    let sale_id = sale["id"].as_i64().unwrap();

    let out = app.request(
        "POST",
        "/inventory/adjustments",
        json!({
            "product_id": product_id,
            "type": "out",
            "quantity": 1,
            "unit_id": card,
            "unit_cost": "9999",
        }),
        201,
    );
    assert_eq!(out["type"], json!("out"));
    assert_eq!(out["quantity"], json!(-6));
    assert_eq!(out["conversion_factor"], json!(6));
    assert_eq!(out["purchase_quantity"], json!(-1));
    assert_eq!(out["purchase_unit_cost"], json!("9999"));
    assert_eq!(out["unit_cost"], json!("1666.5"));
    assert_eq!(out["total_cost"], json!("-9999"));
    assert_eq!(out["product"]["purchase_price"], json!("2100"));
    assert_eq!(out["product"]["stock"], json!(24));

    app.request("DELETE", &format!("/sales/{}", sale_id), json!({}), 200);

    let product = app.get_product(product_id);
    assert_eq!(product["stock"], json!(30));
    assert_eq!(product["purchase_price"], json!("2100"));
    assert_eq!(
        app.unit_purchase_price(product_id, card),
        Some("12600".into())
    );

    let restock_snapshots: (Option<String>, Option<String>) = {
        let conn = app.state.conn.lock().unwrap();
        conn.query_row(
            "SELECT purchase_unit_cost, total_cost FROM stock_movements WHERE id = ?1",
            [restock_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    };
    assert_eq!(restock_snapshots.0.as_deref(), Some("12600"));
    assert_eq!(restock_snapshots.1.as_deref(), Some("25200"));

    let return_movement: (
        i64,
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<i64>,
    ) = {
        let conn = app.state.conn.lock().unwrap();
        conn.query_row(
            "SELECT quantity, unit_cost, purchase_quantity, purchase_unit_cost, total_cost, unit_id FROM stock_movements WHERE product_id = ?1 AND type = 'return' ORDER BY id DESC LIMIT 1",
            [product_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .unwrap()
    };
    assert_eq!(return_movement.0, 6);
    assert_eq!(return_movement.1.as_deref(), Some("2100"));
    assert_eq!(return_movement.2, Some(6));
    assert_eq!(return_movement.3.as_deref(), Some("2100"));
    assert_eq!(return_movement.4.as_deref(), Some("12600"));
    assert_eq!(return_movement.5, None);
}

#[test]
fn product_cost_decimal_validation_and_canonicalization_match_contract() {
    let app = TestApp::new();
    let bottle = app.make_unit("Val-Bottle");
    let card = app.make_unit("Val-Card");

    let base_payload = json!({
        "unit_id": bottle,
        "name": "Val Product",
        "purchase_price": "833.3333333333",
        "selling_price": 1000,
        "stock": 0,
    });

    for bad in [
        json!("-5"),
        json!("-0.5"),
        json!("1.12345678901"),
        json!("1234.56789012345"),
        json!("abc"),
        json!("1e-3"),
        json!(true),
        Value::Null,
    ] {
        let mut payload = base_payload.clone();
        payload["purchase_price"] = bad;
        let (status, body) = app.status("POST", "/products", payload);
        assert_eq!(status, 422, "expected 422 for purchase_price {:?}", body);
        assert!(body["errors"]["purchase_price"].is_array());
    }

    for bad in [
        json!("-5"),
        json!("-0.5"),
        json!("12.12345678901"),
        json!("abc"),
        json!("1e-3"),
        json!(true),
    ] {
        let mut payload = base_payload.clone();
        payload["restock_unit_id"] = json!(bottle);
        payload["restock_cost"] = bad;
        let (status, body) = app.status("POST", "/products", payload);
        assert_eq!(status, 422);
        assert!(body["errors"]["restock_cost"].is_array());
    }

    for bad in [
        json!("-1"),
        json!("0.00000000001"),
        json!("abc"),
        json!(false),
    ] {
        let mut payload = base_payload.clone();
        payload["product_units"] = json!([
            {"unit_id": card, "conversion_factor": 6, "selling_price": 5000, "purchase_price": bad}
        ]);
        let (status, body) = app.status("POST", "/products", payload);
        assert_eq!(status, 422);
        assert!(body["errors"]["product_units.0.purchase_price"].is_array());
    }

    let mut bad_update = base_payload.clone();
    bad_update["purchase_price"] = json!("-0.1");
    assert_eq!(app.status("POST", "/products", bad_update).0, 422);

    let ok_store = app.create_product(json!({
        "unit_id": bottle,
        "name": "Precision Store",
        "purchase_price": "1234.5678901234",
        "selling_price": 2000,
        "stock": 0,
    }));
    assert_eq!(ok_store["purchase_price"], json!("1234.5678901234"));
    let product_id = ok_store["id"].as_i64().unwrap();

    let invalid_update = app.status(
        "PUT",
        &format!("/products/{}", product_id),
        json!({
            "unit_id": bottle,
            "name": "Precision Store",
            "purchase_price": "999999999999999",
            "selling_price": 2000,
        }),
    );
    assert_eq!(invalid_update.0, 422);
    assert!(invalid_update.1["errors"]["purchase_price"].is_array());
    assert_eq!(
        app.get_product(product_id)["purchase_price"],
        json!("1234.5678901234")
    );

    let updated = app.request(
        "PUT",
        &format!("/products/{}", product_id),
        json!({
            "unit_id": bottle,
            "name": "Precision Store",
            "purchase_price": 123.45,
            "restock_cost": 999999,
            "selling_price": 2000,
            "is_active": true,
            "product_units": [
                {"unit_id": card, "conversion_factor": 6, "purchase_price": "741.5", "selling_price": 900}
            ],
        }),
        200,
    );
    assert_eq!(updated["purchase_price"], json!("123.45"));
    assert_eq!(
        updated["product_units"][0]["purchase_price"],
        json!("741.5")
    );

    let zeroed = app.request(
        "PUT",
        &format!("/products/{}", product_id),
        json!({
            "unit_id": bottle,
            "name": "Precision Store",
            "purchase_price": "-0",
            "selling_price": 2000,
            "is_active": true,
            "product_units": [
                {"unit_id": card, "conversion_factor": 6, "purchase_price": null, "selling_price": 900}
            ],
        }),
        200,
    );
    assert_eq!(zeroed["purchase_price"], json!("0"));
    assert_eq!(zeroed["product_units"][0]["purchase_price"], Value::Null);
}
