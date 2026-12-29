pub mod discovery;
pub mod escpos;
pub mod transport;

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

use crate::diagnostics;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionType {
    Usb,
    Bluetooth,
    Network,
    System,
}

impl Default for ConnectionType {
    fn default() -> Self {
        Self::Usb
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PrinterConfig {
    pub default_printer_name: String,
    pub connection_type: ConnectionType,
    pub printer_identifier: String,
    pub bluetooth_device_id: String,
    pub bluetooth_address: String,
    pub com_port: String,
    pub network_host: String,
    pub network_port: u16,
    pub paper_width_mm: u8,
    pub print_density: u8,
    pub code_page: String,
    pub copies: u8,
    pub print_logo: bool,
    pub logo_width_percent: u32,
    pub show_store_info: bool,
    pub show_cashier: bool,
    pub show_customer: bool,
    pub show_barcode: bool,
    pub show_qr: bool,
    pub receipt_footer: String,
    pub auto_print_after_sale: bool,
    pub encoding_strategy: String,
    pub last_error: String,
    pub last_connected_at: String,
}

impl Default for PrinterConfig {
    fn default() -> Self {
        Self {
            default_printer_name: String::new(),
            connection_type: ConnectionType::Usb,
            printer_identifier: String::new(),
            bluetooth_device_id: String::new(),
            bluetooth_address: String::new(),
            com_port: String::new(),
            network_host: String::new(),
            network_port: 9100,
            paper_width_mm: 80,
            print_density: 8,
            code_page: "CP437".to_string(),
            copies: 1,
            print_logo: false,
            logo_width_percent: 50,
            show_store_info: true,
            show_cashier: true,
            show_customer: true,
            show_barcode: false,
            show_qr: false,
            receipt_footer: String::new(),
            auto_print_after_sale: false,
            encoding_strategy: "raster".to_string(),
            last_error: String::new(),
            last_connected_at: String::new(),
        }
    }
}

impl PrinterConfig {
    pub fn sanitized(mut self) -> Self {
        self.paper_width_mm = if self.paper_width_mm == 58 { 58 } else { 80 };
        self.copies = self.copies.clamp(1, 5);
        self.print_density = self.print_density.clamp(1, 15);
        self.logo_width_percent = self.logo_width_percent.clamp(20, 100);
        self.network_port = if self.network_port == 0 {
            9100
        } else {
            self.network_port
        };
        self
    }

    pub fn dots_per_line(&self) -> u16 {
        if self.paper_width_mm == 58 {
            384
        } else {
            576
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PrintJob {
    pub raster_base64: Option<String>,
    pub text_lines: Option<Vec<String>>,
    pub cut: bool,
    pub feed_lines: u8,
    pub open_cash_drawer: bool,
    pub copies: Option<u8>,
    pub job_id: Option<String>,
}

impl Default for PrintJob {
    fn default() -> Self {
        Self {
            raster_base64: None,
            text_lines: None,
            cut: false,
            feed_lines: 0,
            open_cash_drawer: false,
            copies: None,
            job_id: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintResult {
    pub ok: bool,
    pub message: String,
    pub transport: String,
    pub job_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrinterStatus {
    pub connected: bool,
    pub message: String,
    pub transport: String,
    pub printer_name: String,
    pub identifier: String,
}

pub fn config_path(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("printer-settings.json")
}

pub fn load_config(data_dir: &Path) -> PrinterConfig {
    let path = config_path(data_dir);
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<PrinterConfig>(&text)
            .unwrap_or_default()
            .sanitized(),
        Err(_) => PrinterConfig::default(),
    }
}

pub fn save_config(data_dir: &Path, config: PrinterConfig) -> Result<PrinterConfig, String> {
    let config = config.sanitized();
    let text = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
    fs::write(config_path(data_dir), text).map_err(|e| e.to_string())?;
    Ok(config)
}

pub fn update_last_error(data_dir: &Path, message: &str) {
    let mut config = load_config(data_dir);
    config.last_error = message.chars().take(500).collect();
    let _ = save_config(data_dir, config);
}

pub fn mark_connected(data_dir: &Path) {
    let mut config = load_config(data_dir);
    config.last_error.clear();
    config.last_connected_at = chrono_like_now();
    let _ = save_config(data_dir, config);
}

pub fn utc_now_rfc3339() -> String {
    chrono_like_now()
}

fn chrono_like_now() -> String {
    // RFC3339-like UTC without chrono dependency
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // simple UTC formatting
    let days = (secs / 86400) as i64;
    let time_of_day = (secs % 86400) as i64;
    let hour = time_of_day / 3600;
    let min = (time_of_day % 3600) / 60;
    let sec = time_of_day % 60;
    // days since 1970-01-01
    let (year, month, day) = days_to_ymd(days);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, month, day, hour, min, sec
    )
}

fn days_to_ymd(mut days: i64) -> (i64, i64, i64) {
    // civil_from_days algorithm
    days += 719468;
    let era = if days >= 0 { days } else { days - 146096 } / 146097;
    let doe = days - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m, d)
}

pub fn bytes_from_base64(input: &str) -> Result<Vec<u8>, String> {
    // minimal base64 decoder (standard alphabet)
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    fn val(b: u8) -> Result<u8, String> {
        match b {
            b'A'..=b'Z' => Ok(b - b'A'),
            b'a'..=b'z' => Ok(b - b'a' + 26),
            b'0'..=b'9' => Ok(b - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            b'=' => Ok(0),
            _ => Err(format!("Invalid base64 character: {}", b as char)),
        }
    }
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    let mut i = 0;
    while i < bytes.len() {
        let chunk_len = (bytes.len() - i).min(4);
        if chunk_len < 2 {
            return Err("Invalid base64 length".into());
        }
        let mut v = [0u8; 4];
        let mut pad = 0usize;
        for j in 0..4 {
            if j < chunk_len {
                let b = bytes[i + j];
                if b == b'=' {
                    pad += 1;
                    v[j] = 0;
                } else {
                    v[j] = val(b)?;
                }
            } else {
                pad += 1;
            }
        }
        let n =
            ((v[0] as u32) << 18) | ((v[1] as u32) << 12) | ((v[2] as u32) << 6) | (v[3] as u32);
        out.push(((n >> 16) & 0xFF) as u8);
        if pad < 2 {
            out.push(((n >> 8) & 0xFF) as u8);
        }
        if pad < 1 {
            out.push((n & 0xFF) as u8);
        }
        i += chunk_len;
    }
    Ok(out)
}

pub fn encode_base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16
            | (chunk.get(1).copied().unwrap_or(0) as u32) << 8
            | chunk.get(2).copied().unwrap_or(0) as u32;
        out.push(ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn escpos_from_png_base64(png_base64: &str, paper_width_mm: u8) -> Result<String, String> {
    let png_bytes = bytes_from_base64(png_base64)?;
    let target_width = if paper_width_mm == 58 { 384 } else { 576 };
    let raster = escpos::raster_from_png(&png_bytes, target_width)?;
    Ok(encode_base64(&raster))
}

pub fn build_escpos_payload(config: &PrinterConfig, job: &PrintJob) -> Result<Vec<u8>, String> {
    let mut out: Vec<u8> = Vec::new();
    // Initialize
    out.extend_from_slice(&[0x1B, 0x40]); // ESC @
    if job.open_cash_drawer {
        out.extend_from_slice(&[0x1B, 0x70, 0x00, 0x19, 0xFA]); // pulse pin 2
    }
    if let Some(raster_b64) = &job.raster_base64 {
        let png_bytes = bytes_from_base64(raster_b64)?;
        let raster = escpos::raster_from_png(&png_bytes, config.dots_per_line())?;
        out.extend_from_slice(&raster);
    } else if let Some(lines) = &job.text_lines {
        // Simple text fallback (ASCII/Myanmar bytes passed as UTF-8 may not print on all printers; raster preferred)
        for line in lines {
            out.extend_from_slice(line.as_bytes());
            out.extend_from_slice(b"\n");
        }
    } else {
        return Err("Print job has no raster or text content".into());
    }
    let feed = job.feed_lines.min(10);
    if feed > 0 {
        out.extend_from_slice(&[0x1B, 0x64, feed]); // ESC d n
    }
    if job.cut {
        out.extend_from_slice(&[0x1D, 0x56, 0x00]); // GS V 0 full cut
    }
    Ok(out)
}

pub fn print_job(data_dir: &Path, job: PrintJob) -> PrintResult {
    let config = load_config(data_dir);
    let copies = job.copies.unwrap_or(config.copies).clamp(1, 5);
    let job_id = job.job_id.clone();
    let payload = match build_escpos_payload(&config, &job) {
        Ok(p) => p,
        Err(e) => {
            let msg = format!("Failed to build print data: {}", e);
            diagnostics::log("printer", &msg);
            update_last_error(data_dir, &msg);
            return PrintResult {
                ok: false,
                message: msg,
                transport: format!("{:?}", config.connection_type),
                job_id,
            };
        }
    };

    for copy in 0..copies {
        let result = transport::send(&config, &payload);
        match result {
            Ok(transport_name) => {
                diagnostics::log(
                    "printer",
                    &format!(
                        "print ok copy={} transport={} job={}",
                        copy + 1,
                        transport_name,
                        job_id.as_deref().unwrap_or("-")
                    ),
                );
            }
            Err(e) => {
                diagnostics::log(
                    "printer",
                    &format!("print failed copy={} error={}", copy + 1, e),
                );
                update_last_error(data_dir, &e);
                return PrintResult {
                    ok: false,
                    message: e,
                    transport: format!("{:?}", config.connection_type),
                    job_id,
                };
            }
        }
    }
    mark_connected(data_dir);
    PrintResult {
        ok: true,
        message: "Printed successfully".into(),
        transport: format!("{:?}", config.connection_type),
        job_id,
    }
}

pub fn test_connection(data_dir: &Path) -> PrinterStatus {
    let config = load_config(data_dir);
    match transport::test_connection(&config) {
        Ok(name) => {
            mark_connected(data_dir);
            PrinterStatus {
                connected: true,
                message: "Connection successful".into(),
                transport: name,
                printer_name: config.default_printer_name.clone(),
                identifier: effective_identifier(&config),
            }
        }
        Err(e) => {
            update_last_error(data_dir, &e);
            PrinterStatus {
                connected: false,
                message: e,
                transport: format!("{:?}", config.connection_type),
                printer_name: config.default_printer_name.clone(),
                identifier: effective_identifier(&config),
            }
        }
    }
}

pub fn effective_identifier(config: &PrinterConfig) -> String {
    match config.connection_type {
        ConnectionType::Usb => {
            if !config.printer_identifier.is_empty() {
                config.printer_identifier.clone()
            } else {
                config.com_port.clone()
            }
        }
        ConnectionType::Bluetooth => {
            if !config.com_port.is_empty() {
                config.com_port.clone()
            } else if !config.bluetooth_address.is_empty() {
                config.bluetooth_address.clone()
            } else {
                config.printer_identifier.clone()
            }
        }
        ConnectionType::Network => format!("{}:{}", config.network_host, config.network_port),
        ConnectionType::System => config.printer_identifier.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::PrinterConfig;

    #[test]
    fn logo_width_percent_defaults_and_clamps() {
        let default_cfg = PrinterConfig::default();
        assert_eq!(default_cfg.logo_width_percent, 50);

        let legacy: PrinterConfig =
            serde_json::from_str(r#"{"paperWidthMm":58,"printLogo":true}"#).unwrap();
        assert_eq!(legacy.logo_width_percent, 50);

        let low = PrinterConfig {
            logo_width_percent: 5,
            ..PrinterConfig::default()
        }
        .sanitized();
        assert_eq!(low.logo_width_percent, 20);

        let high = PrinterConfig {
            logo_width_percent: 250,
            ..PrinterConfig::default()
        }
        .sanitized();
        assert_eq!(high.logo_width_percent, 100);
    }
}
