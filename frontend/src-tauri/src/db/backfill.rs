use std::collections::HashMap;
use std::str::FromStr;

use rusqlite::types::ValueRef;
use rusqlite::{params, Connection};
use rust_decimal::Decimal;

use crate::money;

fn cell_string(value: ValueRef<'_>) -> Option<String> {
    match value {
        ValueRef::Null => None,
        ValueRef::Integer(i) => Some(i.to_string()),
        ValueRef::Real(f) => Some(format!("{:.10}", f)),
        ValueRef::Text(bytes) => std::str::from_utf8(bytes).ok().map(|s| s.to_string()),
        ValueRef::Blob(_) => None,
    }
}

fn quant_or_zero(raw: Option<String>) -> String {
    raw.and_then(|s| Decimal::from_str(s.trim()).ok())
        .map(money::quant_cost)
        .unwrap_or_else(|| "0".to_string())
}

pub fn backfill_decimal_costs(conn: &Connection) -> Result<(), String> {
    let product_rows: Vec<(i64, i64, String)> = {
        let mut stmt = conn
            .prepare("SELECT id, unit_id, purchase_price FROM products ORDER BY id")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    quant_or_zero(cell_string(row.get_ref(2)?)),
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        rows
    };

    let mut base_unit_by_product: HashMap<i64, i64> = HashMap::new();
    for (id, unit_id, purchase_price) in &product_rows {
        base_unit_by_product.insert(*id, *unit_id);
        conn.execute(
            "UPDATE products SET purchase_price = ?1 WHERE id = ?2",
            params![purchase_price, id],
        )
        .map_err(|e| e.to_string())?;
    }

    let pu_rows: Vec<(i64, i64, i64, i64, Option<String>)> = {
        let mut stmt = conn
            .prepare("SELECT id, product_id, unit_id, conversion_factor, purchase_price FROM product_units ORDER BY id")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                let raw_price = cell_string(row.get_ref(4)?);
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    raw_price.map(|s| quant_or_zero(Some(s))),
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        rows
    };

    let mut unit_rows_by_product: HashMap<i64, Vec<(i64, i64)>> = HashMap::new();
    for (id, product_id, unit_id, conversion_factor, purchase_price) in &pu_rows {
        conn.execute(
            "UPDATE product_units SET purchase_price = ?1 WHERE id = ?2",
            params![purchase_price, id],
        )
        .map_err(|e| e.to_string())?;
        unit_rows_by_product
            .entry(*product_id)
            .or_default()
            .push((*unit_id, (*conversion_factor).max(1)));
    }

    let sale_item_ids: Vec<(i64, String)> = {
        let mut stmt = conn
            .prepare("SELECT id, cost_price FROM sale_items ORDER BY id")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    quant_or_zero(cell_string(row.get_ref(1)?)),
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        rows
    };
    for (id, cost_price) in sale_item_ids {
        conn.execute(
            "UPDATE sale_items SET cost_price = ?1 WHERE id = ?2",
            params![cost_price, id],
        )
        .map_err(|e| e.to_string())?;
    }

    let movements: Vec<(i64, i64, Option<i64>, String, i64, Option<String>)> = {
        let mut stmt = conn
            .prepare("SELECT id, product_id, unit_id, type, quantity, unit_cost FROM stock_movements ORDER BY id")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    cell_string(row.get_ref(5)?),
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        rows
    };

    for (id, product_id, unit_id, movement_type, quantity, raw_unit_cost) in movements {
        let is_sale = movement_type == "sale";
        let base_unit_id = base_unit_by_product.get(&product_id).copied().unwrap_or(0);
        let mut conversion = 1i64;
        if !is_sale {
            if let Some(uid) = unit_id {
                if uid != base_unit_id {
                    if let Some(rows) = unit_rows_by_product.get(&product_id) {
                        let mut cumulative = 1i64;
                        for (row_unit_id, factor) in rows {
                            cumulative = cumulative.saturating_mul((*factor).max(1));
                            if *row_unit_id == uid {
                                conversion = cumulative.max(1);
                                break;
                            }
                        }
                    }
                }
            }
        }

        let unit_cost = raw_unit_cost
            .and_then(|s| Decimal::from_str(s.trim()).ok())
            .map(money::quant_cost);
        let entry_qty = if is_sale {
            quantity
        } else {
            money::entry_quantity(quantity, conversion)
        };
        let purchase_unit_cost = unit_cost.as_ref().map(|uc| {
            if is_sale {
                uc.clone()
            } else {
                money::multiply_factor(Decimal::from_str(uc).unwrap_or(Decimal::ZERO), conversion)
            }
        });
        let total_cost = purchase_unit_cost
            .as_ref()
            .map(|puc| money::total_cost(entry_qty, puc));

        conn.execute(
            "UPDATE stock_movements SET unit_cost = ?1, conversion_factor = ?2, purchase_quantity = ?3, purchase_unit_cost = ?4, total_cost = ?5 WHERE id = ?6",
            params![unit_cost, if is_sale { 1 } else { conversion }, entry_qty, purchase_unit_cost, total_cost, id],
        )
        .map_err(|e| e.to_string())?;
    }

    Ok(())
}
