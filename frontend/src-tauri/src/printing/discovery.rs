use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredPrinter {
    pub name: String,
    pub identifier: String,
    pub connection_type: String, // usb | bluetooth | network | system
    pub status: String,
    pub details: String,
}

pub fn discover_all() -> Vec<DiscoveredPrinter> {
    let mut out = Vec::new();
    #[cfg(target_os = "windows")]
    {
        out.extend(windows_list_printers().unwrap_or_default());
        out.extend(windows_list_serial_ports());
    }
    #[cfg(target_os = "macos")]
    {
        out.extend(macos_list_printers().unwrap_or_default());
        out.extend(macos_list_serial_ports());
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        out.extend(list_serial_ports_generic());
    }
    // de-dupe by identifier+type
    out.sort_by(|a, b| {
        (a.connection_type.clone(), a.name.clone())
            .cmp(&(b.connection_type.clone(), b.name.clone()))
    });
    out.dedup_by(|a, b| {
        a.identifier == b.identifier
            && a.connection_type == b.connection_type
            && !a.identifier.is_empty()
    });
    out
}

fn list_serial_ports_generic() -> Vec<DiscoveredPrinter> {
    let mut out = Vec::new();
    if let Ok(ports) = serialport::available_ports() {
        for p in ports {
            let details = match &p.port_type {
                serialport::SerialPortType::UsbPort(info) => format!(
                    "USB VID:{:04x} PID:{:04x} {}",
                    info.vid,
                    info.pid,
                    info.product.clone().unwrap_or_default()
                ),
                serialport::SerialPortType::BluetoothPort => "Bluetooth serial port".into(),
                _ => format!("{:?}", p.port_type),
            };
            let conn = match &p.port_type {
                serialport::SerialPortType::BluetoothPort => "bluetooth",
                _ => "usb",
            };
            out.push(DiscoveredPrinter {
                name: p.port_name.clone(),
                identifier: p.port_name,
                connection_type: conn.into(),
                status: "available".into(),
                details,
            });
        }
    }
    out
}

#[cfg(target_os = "macos")]
fn macos_list_serial_ports() -> Vec<DiscoveredPrinter> {
    let mut out = list_serial_ports_generic();
    // Also scan /dev/cu.* for Bluetooth SPP devices that serialport may miss.
    if let Ok(dir) = std::fs::read_dir("/dev") {
        for entry in dir.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !name.starts_with("cu.") {
                continue;
            }
            let id = path.to_string_lossy().to_string();
            if out.iter().any(|p| p.identifier == id) {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            let is_bt = !lower.contains("bluetooth-incoming");
            if !is_bt {
                continue;
            }
            out.push(DiscoveredPrinter {
                name: name.trim_start_matches("cu.").to_string(),
                identifier: id.clone(),
                connection_type: "bluetooth".into(),
                status: "device-present".into(),
                details: "macOS serial device detected. Presence alone does not guarantee a working ESC/POS connection.".into(),
            });
        }
    }
    out
}

#[cfg(target_os = "windows")]
fn windows_list_serial_ports() -> Vec<DiscoveredPrinter> {
    list_serial_ports_generic()
        .into_iter()
        .map(|mut p| {
            if p.connection_type == "usb" {
                p.details = format!("Serial/COM port. {}", p.details);
            }
            p
        })
        .collect()
}

#[cfg(target_os = "windows")]
pub fn windows_list_printers() -> Result<Vec<DiscoveredPrinter>, String> {
    let script = r#"Get-Printer | Select-Object Name,PortName,DriverName,PrinterStatus | ConvertTo-Json -Compress"#;
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|e| format!("Failed to query printers: {}", e))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if stdout.is_empty() {
        return Ok(Vec::new());
    }
    let value: serde_json::Value = serde_json::from_str(&stdout).unwrap_or(serde_json::Value::Null);
    let arr = match value {
        serde_json::Value::Array(a) => a,
        serde_json::Value::Object(_) => vec![value],
        _ => Vec::new(),
    };
    Ok(arr
        .into_iter()
        .filter_map(|v| {
            let name = v.get("Name").and_then(|s| s.as_str())?.to_string();
            let port = v
                .get("PortName")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let driver = v
                .get("DriverName")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let status = v.get("PrinterStatus").and_then(|s| s.as_u64()).unwrap_or(0);
            Some(DiscoveredPrinter {
                name: name.clone(),
                identifier: name.clone(),
                connection_type: "system".into(),
                status: if status == 0 {
                    "available".into()
                } else {
                    format!("status:{}", status)
                },
                details: format!("Port: {} | Driver: {}", port, driver),
            })
        })
        .collect())
}

#[cfg(target_os = "macos")]
fn macos_list_printers() -> Result<Vec<DiscoveredPrinter>, String> {
    let output = std::process::Command::new("lpstat")
        .args(["-a"])
        .output()
        .map_err(|e| format!("Failed to query printers: {}", e))?;
    if !output.status.success() {
        return Ok(Vec::new());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut out = Vec::new();
    for line in stdout.lines() {
        let name = line.split_whitespace().next().unwrap_or("").trim();
        if name.is_empty() {
            continue;
        }
        out.push(DiscoveredPrinter {
            name: name.to_string(),
            identifier: name.to_string(),
            connection_type: "system".into(),
            status: "available".into(),
            details: line.trim().to_string(),
        });
    }
    Ok(out)
}
