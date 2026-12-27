use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredPrinter {
    pub name: String,
    pub identifier: String,
    pub connection_type: String,
    pub status: String,
    pub details: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bonded: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connected: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printer_compatible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub major_device_class: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveryReport {
    pub devices: Vec<DiscoveredPrinter>,
    pub bonded_bluetooth_count: usize,
    pub windows_bluetooth_error: Option<String>,
}

impl DiscoveredPrinter {
    fn new(
        name: String,
        identifier: String,
        connection_type: &str,
        status: &str,
        details: String,
    ) -> Self {
        Self {
            name,
            identifier,
            connection_type: connection_type.into(),
            status: status.into(),
            details,
            address: None,
            bonded: None,
            connected: None,
            printer_compatible: None,
            major_device_class: None,
        }
    }
}

pub fn printer_compatibility(name: &str, class_of_device: Option<u32>) -> (bool, &'static str) {
    let major = class_of_device.map(|cod| (cod >> 8) & 0x1f);
    let lower = name.to_ascii_lowercase();
    let name_hint = [
        "printer", "aprintr", "xt4131", "thermal", "receipt", "esc/pos", "escpos", "pos-", "58mm",
        "80mm", "rpp0", "epson", "star ", "xprinter", "gprinter",
    ]
    .iter()
    .any(|needle| lower.contains(needle));
    if name_hint || major == Some(0x06) {
        (true, "Likely printer / imaging device")
    } else {
        (false, "Paired device — printer compatibility unknown")
    }
}

pub fn format_bluetooth_address_bytes(rg_bytes: [u8; 6]) -> String {
    format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        rg_bytes[5], rg_bytes[4], rg_bytes[3], rg_bytes[2], rg_bytes[1], rg_bytes[0]
    )
}

pub fn decode_utf16_name(raw: &[u16]) -> String {
    let len = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    String::from_utf16_lossy(&raw[..len]).trim().to_string()
}

pub fn discover_with_report() -> DiscoveryReport {
    let mut out = Vec::new();
    let mut bonded_bluetooth_count = 0usize;
    let mut windows_bluetooth_error = None;

    #[cfg(target_os = "windows")]
    {
        match windows_list_bonded_bluetooth() {
            Ok(devices) => {
                bonded_bluetooth_count = devices.len();
                out.extend(devices);
            }
            Err(e) => {
                eprintln!("[printer-discovery] Bluetooth enumeration failed: {e}");
                windows_bluetooth_error = Some(e);
            }
        }
        out.extend(windows_list_serial_ports());
        if let Ok(printers) = windows_list_printers() {
            out.extend(printers);
        }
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

    out.sort_by(|a, b| {
        (a.connection_type.clone(), a.name.clone())
            .cmp(&(b.connection_type.clone(), b.name.clone()))
    });
    out.dedup_by(|a, b| {
        a.identifier == b.identifier
            && a.connection_type == b.connection_type
            && !a.identifier.is_empty()
    });

    DiscoveryReport {
        devices: out,
        bonded_bluetooth_count,
        windows_bluetooth_error,
    }
}

pub fn discover_all() -> Vec<DiscoveredPrinter> {
    discover_with_report().devices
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
            let (compatible, _) = printer_compatibility(&p.port_name, None);
            let mut item = DiscoveredPrinter::new(
                p.port_name.clone(),
                p.port_name,
                conn,
                "available",
                details,
            );
            item.printer_compatible = Some(compatible);
            out.push(item);
        }
    }
    out
}

#[cfg(target_os = "macos")]
fn macos_list_serial_ports() -> Vec<DiscoveredPrinter> {
    let mut out = list_serial_ports_generic();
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
            let display = name.trim_start_matches("cu.").to_string();
            let (compatible, _) = printer_compatibility(&display, None);
            let mut item = DiscoveredPrinter::new(
                display,
                id.clone(),
                "bluetooth",
                "device-present",
                "macOS serial device detected. Presence alone does not guarantee a working ESC/POS connection.".into(),
            );
            item.printer_compatible = Some(compatible);
            out.push(item);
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
pub fn windows_list_bonded_bluetooth() -> Result<Vec<DiscoveredPrinter>, String> {
    use windows::core::BOOL;
    use windows::Win32::Devices::Bluetooth::{
        BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindNextDevice,
        BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS,
    };

    let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: BOOL(1),
        fReturnRemembered: BOOL(1),
        fReturnUnknown: BOOL(0),
        fReturnConnected: BOOL(1),
        fIssueInquiry: BOOL(0),
        cTimeoutMultiplier: 0,
        hRadio: Default::default(),
    };

    let info_size = std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32;
    let mut info = BLUETOOTH_DEVICE_INFO {
        dwSize: info_size,
        ..Default::default()
    };

    unsafe {
        let handle = BluetoothFindFirstDevice(&params, &mut info)
            .map_err(|e| format!("Windows Bluetooth enumeration failed: {e}"))?;
        let mut out = Vec::new();
        loop {
            let address = format_bluetooth_address_bytes(unsafe { info.Address.Anonymous.rgBytes });
            let raw_name = decode_utf16_name(&info.szName);
            let name = if raw_name.is_empty() {
                address.clone()
            } else {
                raw_name
            };
            let bonded = info.fRemembered.0 != 0 || info.fAuthenticated.0 != 0;
            let connected = info.fConnected.0 != 0;
            let class_of_device = info.ulClassofDevice;
            let major = (class_of_device >> 8) & 0x1f;
            let (compatible, compatibility_label) =
                printer_compatibility(&name, Some(class_of_device));
            let status = if connected {
                "connected"
            } else if bonded {
                "paired"
            } else {
                "discovered"
            };
            let details = format!(
                "Address: {} | {} | Class: 0x{:06x}",
                address, compatibility_label, class_of_device
            );
            let mut item =
                DiscoveredPrinter::new(name, address.clone(), "bluetooth", status, details);
            item.address = Some(address);
            item.bonded = Some(bonded);
            item.connected = Some(connected);
            item.printer_compatible = Some(compatible);
            item.major_device_class = Some(major);
            out.push(item);

            info = BLUETOOTH_DEVICE_INFO {
                dwSize: info_size,
                ..Default::default()
            };
            if BluetoothFindNextDevice(handle, &mut info).is_err() {
                break;
            }
        }
        let _ = BluetoothFindDeviceClose(handle);
        Ok(out)
    }
}

#[cfg(target_os = "windows")]
unsafe fn pcwstr_to_string(ptr: windows::core::PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *ptr.0.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr.0, len))
        .trim()
        .to_string()
}

#[cfg(target_os = "windows")]
pub fn windows_list_printers() -> Result<Vec<DiscoveredPrinter>, String> {
    use windows::Win32::Graphics::Printing::{EnumPrintersW, PRINTER_ENUM_LOCAL, PRINTER_INFO_4W};

    unsafe {
        let mut needed = 0u32;
        let mut returned = 0u32;
        let _ = EnumPrintersW(
            PRINTER_ENUM_LOCAL,
            None,
            4,
            None,
            &mut needed,
            &mut returned,
        );
        if needed == 0 {
            return Ok(Vec::new());
        }
        let mut buffer = vec![0u8; needed as usize];
        EnumPrintersW(
            PRINTER_ENUM_LOCAL,
            None,
            4,
            Some(&mut buffer),
            &mut needed,
            &mut returned,
        )
        .map_err(|e| format!("Failed to enumerate Windows printers: {e}"))?;
        let entries = std::slice::from_raw_parts(
            buffer.as_ptr() as *const PRINTER_INFO_4W,
            returned as usize,
        );
        let mut out = Vec::new();
        for entry in entries {
            let name = pcwstr_to_string(entry.pPrinterName);
            if name.is_empty() {
                continue;
            }
            let mut item = DiscoveredPrinter::new(
                name.clone(),
                name,
                "system",
                "available",
                "Windows system printer (spooler)".into(),
            );
            item.printer_compatible = Some(true);
            out.push(item);
        }
        Ok(out)
    }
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
        let mut item = DiscoveredPrinter::new(
            name.to_string(),
            name.to_string(),
            "system",
            "available",
            line.trim().to_string(),
        );
        item.printer_compatible = Some(true);
        out.push(item);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bluetooth_address_bytes_are_reversed_to_canonical_mac() {
        assert_eq!(
            format_bluetooth_address_bytes([0xD5, 0x14, 0x01, 0x5B, 0x12, 0x00]),
            "00:12:5B:01:14:D5"
        );
    }

    #[test]
    fn utf16_name_stops_at_null() {
        let mut raw = [0u16; 248];
        for (i, c) in "APRINTER AP-L38".encode_utf16().enumerate() {
            raw[i] = c;
        }
        assert_eq!(decode_utf16_name(&raw), "APRINTER AP-L38");
    }

    #[test]
    fn compatibility_detects_printer_names_and_imaging_class() {
        assert!(printer_compatibility("XT4131A-14D5", Some(0x000648)).0);
        assert!(printer_compatibility("Imaging Device", Some(0x000600)).0);
        assert!(!printer_compatibility("Living Room Speaker", Some(0x000418)).0);
        assert!(!printer_compatibility("Wireless Mouse", Some(0x000508)).0);
        assert!(!printer_compatibility("Unknown Gadget", None).0);
    }
}
