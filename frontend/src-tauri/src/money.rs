use std::str::FromStr;

use rust_decimal::{Decimal, RoundingStrategy};
use serde_json::{json, Value};

pub const COST_SCALE: u32 = 10;
pub const MONEY_SCALE: u32 = 2;
const MAX_INTEGER_DIGITS: usize = 14;

fn scale_factor(scale: u32) -> Decimal {
    Decimal::from(10u64.pow(scale))
}

pub fn canonical(decimal: Decimal) -> String {
    if decimal.is_zero() {
        return "0".to_string();
    }
    let normalized = decimal.normalize();
    let plain = normalized.to_string();
    if plain == "-0" || plain.is_empty() {
        "0".to_string()
    } else {
        plain
    }
}

pub fn to_scale(decimal: Decimal, scale: u32) -> String {
    let rounded = decimal.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero);
    canonical(rounded)
}

pub fn quant_cost(decimal: Decimal) -> String {
    to_scale(decimal, COST_SCALE)
}

pub fn money(decimal: Decimal) -> String {
    to_scale(decimal, MONEY_SCALE)
}

pub fn multiply(left: Decimal, right: Decimal) -> String {
    match left.checked_mul(right) {
        Some(product) => quant_cost(product),
        None => quant_cost(Decimal::ZERO),
    }
}

pub fn multiply_factor(value: Decimal, factor: i64) -> String {
    multiply(value, Decimal::from(factor.max(1)))
}

pub fn divide(numerator: Decimal, denominator: i64) -> String {
    divide_to_scale(numerator, denominator, COST_SCALE)
}

pub fn divide_to_scale(numerator: Decimal, denominator: i64, scale: u32) -> String {
    let denom = Decimal::from(denominator.max(1));
    let factor = scale_factor(scale);
    if let Some(scaled) = numerator.checked_mul(factor) {
        if let Some(quotient) = scaled.checked_div(denom) {
            let rounded_int =
                quotient.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
            let mut result = rounded_int;
            if result.set_scale(scale).is_ok() {
                return canonical(result);
            }
        }
    }
    numerator
        .checked_div(denom)
        .map(|q| to_scale(q, scale))
        .unwrap_or_else(|| "0".to_string())
}

pub fn total_cost(signed_quantity: i64, purchase_unit_cost: &str) -> String {
    let unit = Decimal::from_str(purchase_unit_cost).unwrap_or(Decimal::ZERO);
    money(unit * Decimal::from(signed_quantity))
}

pub fn entry_quantity(signed_base_quantity: i64, conversion: i64) -> i64 {
    let value = Decimal::from(signed_base_quantity) / Decimal::from(conversion.max(1));
    let rounded = value.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
    rounded.to_i64().unwrap_or(0)
}

pub fn decimal_from_value(value: &Value) -> Option<Decimal> {
    match value {
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Decimal::from_str(trimmed).ok()
            }
        }
        Value::Number(n) => Decimal::from_str(&n.to_string()).ok(),
        _ => None,
    }
}

pub fn parse_cost_value(value: &Value) -> Option<Decimal> {
    let raw = match value {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let decimal = parse_non_negative_cost(&raw)?;
    Some(decimal)
}

fn parse_non_negative_cost(raw: &str) -> Option<Decimal> {
    if raw.is_empty() || raw.contains('e') || raw.contains('E') {
        return None;
    }
    let (negative, digits) = if let Some(rest) = raw.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = raw.strip_prefix('+') {
        (false, rest)
    } else {
        (false, raw)
    };
    let mut parts = digits.split('.');
    let int_part = parts.next().unwrap_or("");
    let frac_part = parts.next();
    if parts.next().is_some() {
        return None;
    }
    if !int_part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if let Some(frac) = frac_part {
        if !frac.bytes().all(|b| b.is_ascii_digit()) || frac.len() > COST_SCALE as usize {
            return None;
        }
    }
    if int_part.is_empty() && frac_part.unwrap_or("").is_empty() {
        return None;
    }
    let int_trimmed = int_part.trim_start_matches('0');
    if int_trimmed.len() > MAX_INTEGER_DIGITS {
        return None;
    }
    let mut normalized = String::new();
    if negative {
        normalized.push('-');
    }
    normalized.push_str(if int_part.is_empty() { "0" } else { int_part });
    if let Some(frac) = frac_part {
        if !frac.is_empty() {
            normalized.push('.');
            normalized.push_str(frac);
        }
    }
    let decimal = Decimal::from_str(&normalized).ok()?;
    if decimal < Decimal::ZERO {
        return None;
    }
    Some(decimal)
}

pub fn cost_json(value: &Value) -> Value {
    match decimal_from_value(value) {
        Some(d) => json!(quant_cost(d)),
        None => Value::Null,
    }
}

pub fn money_json(value: &Value) -> Value {
    match decimal_from_value(value) {
        Some(d) => json!(money(d)),
        None => Value::Null,
    }
}

pub fn canonical_cost_string(value: &Value) -> Option<String> {
    decimal_from_value(value).map(quant_cost)
}

trait ToI64Decimal {
    fn to_i64(&self) -> Option<i64>;
}

impl ToI64Decimal for Decimal {
    fn to_i64(&self) -> Option<i64> {
        self.to_string().parse::<i64>().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dec(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    #[test]
    fn quantizes_and_formats_without_scientific_notation_or_negative_zero() {
        assert_eq!(divide(dec("5000"), 6), "833.3333333333");
        assert_eq!(
            quant_cost(dec("833.3333333333") * Decimal::from(6)),
            "4999.9999999998"
        );
        assert_eq!(multiply_factor(dec("833.3333333333"), 6), "4999.9999999998");
        assert_eq!(quant_cost(dec("123.45") * Decimal::from(10)), "1234.5");
        assert_eq!(quant_cost(dec("1200")), "1200");
        assert_eq!(quant_cost(dec("-0.00000000000")), "0");
        assert_eq!(quant_cost(dec("0.000000000000001")), "0");
        assert_eq!(money(dec("-0.001")), "0");
        assert_eq!(money(dec("2.345")), "2.35");
        assert_eq!(money(dec("-2.345")), "-2.35");
        assert_eq!(total_cost(-2, "258.3333333333"), "-516.67");
        assert_eq!(total_cost(2, "5000"), "10000");
        assert_eq!(entry_quantity(5, 2), 3);
        assert_eq!(entry_quantity(-5, 2), -3);
        assert_eq!(entry_quantity(-120, 60), -2);
        assert_eq!(entry_quantity(3, 6), 1);
        assert_eq!(entry_quantity(2, 6), 0);
    }

    #[test]
    fn strict_cost_parsing_matches_decimal_0_10_and_min_0_rules() {
        assert_eq!(parse_cost_value(&json!("100.5")), Some(dec("100.5")));
        assert_eq!(parse_cost_value(&json!(100.5)), Some(dec("100.5")));
        assert_eq!(parse_cost_value(&json!(0)), Some(Decimal::ZERO));
        assert_eq!(
            parse_cost_value(&json!("0.0000000001")),
            Some(dec("0.0000000001"))
        );
        assert_eq!(parse_cost_value(&json!(".5")), Some(dec("0.5")));
        assert_eq!(parse_cost_value(&json!("-0")), Some(Decimal::ZERO));

        assert!(parse_cost_value(&json!("-5")).is_none());
        assert!(parse_cost_value(&json!(-0.5)).is_none());
        assert!(parse_cost_value(&json!("1.12345678901")).is_none());
        assert!(parse_cost_value(&json!("abc")).is_none());
        assert!(parse_cost_value(&json!("1e-3")).is_none());
        assert!(parse_cost_value(&Value::Bool(true)).is_none());
        assert!(parse_cost_value(&Value::Null).is_none());
        assert!(parse_cost_value(&json!("")).is_none());
    }

    #[test]
    fn divide_is_exact_at_scale_without_double_rounding() {
        assert_eq!(divide_to_scale(dec("1"), 32, 0), "0");
        assert_eq!(divide_to_scale(dec("16"), 32, 0), "1");
        assert_eq!(divide_to_scale(dec("48"), 32, 0), "2");
        assert_eq!(divide_to_scale(dec("5"), 2, 0), "3");
        assert_eq!(
            divide_to_scale(dec("1"), 20000000000i64, 10),
            "0.0000000001"
        );
    }
}
