use std::io::Write;
use std::net::TcpStream;
use std::time::Duration;

use super::{ConnectionType, PrinterConfig};

pub fn test_connection(config: &PrinterConfig) -> Result<String, String> {
    match config.connection_type {
        ConnectionType::Network => test_network(config),
        ConnectionType::Usb => test_usb(config),
        ConnectionType::Bluetooth => test_bluetooth(config),
        ConnectionType::System => test_system(config),
    }
}

pub fn send(config: &PrinterConfig, payload: &[u8]) -> Result<String, String> {
    match config.connection_type {
        ConnectionType::Network => send_network(config, payload),
        ConnectionType::Usb => send_usb(config, payload),
        ConnectionType::Bluetooth => send_bluetooth(config, payload),
        ConnectionType::System => send_system(config, payload),
    }
}

fn test_network(config: &PrinterConfig) -> Result<String, String> {
    let host = config.network_host.trim();
    if host.is_empty() {
        return Err("Network printer host/IP is required".into());
    }
    let addr = format!("{}:{}", host, config.network_port);
    let stream = TcpStream::connect_timeout(
        &addr
            .parse()
            .map_err(|e| format!("Invalid printer address {}: {}", addr, e))?,
        Duration::from_secs(3),
    )
    .map_err(|e| format!("Cannot connect to {}: {}", addr, e))?;
    stream.shutdown(std::net::Shutdown::Both).ok();
    Ok(format!("network:{}", addr))
}

fn send_network(config: &PrinterConfig, payload: &[u8]) -> Result<String, String> {
    let host = config.network_host.trim();
    if host.is_empty() {
        return Err("Network printer host/IP is required".into());
    }
    let addr = format!("{}:{}", host, config.network_port);
    let mut stream = TcpStream::connect_timeout(
        &addr
            .parse()
            .map_err(|e| format!("Invalid printer address {}: {}", addr, e))?,
        Duration::from_secs(5),
    )
    .map_err(|e| format!("Cannot connect to {}: {}", addr, e))?;
    stream.set_write_timeout(Some(Duration::from_secs(10))).ok();
    stream
        .write_all(payload)
        .map_err(|e| format!("Failed to send data to {}: {}", addr, e))?;
    stream.flush().ok();
    Ok(format!("network:{}", addr))
}

fn test_usb(config: &PrinterConfig) -> Result<String, String> {
    let port = config.com_port.trim();
    if !port.is_empty() {
        return test_serial_port(port);
    }
    // No direct USB ESC/POS without port/path; report clearly.
    let id = config.printer_identifier.trim();
    if !id.is_empty() {
        return Err(format!(
            "USB printer '{}' is selected but no COM/serial port is configured. Set a COM port (Windows) or device path, or use System Printer mode.",
            id
        ));
    }
    Err("No USB printer selected. Select a printer or configure a COM/serial port.".into())
}

fn send_usb(config: &PrinterConfig, payload: &[u8]) -> Result<String, String> {
    let port = config.com_port.trim();
    if !port.is_empty() {
        return send_serial_port(port, payload);
    }
    let id = config.printer_identifier.trim();
    if !id.is_empty() {
        return Err(format!(
            "USB printer '{}' is selected but no COM/serial port is configured. Configure a COM port or use System Printer mode.",
            id
        ));
    }
    Err("No USB printer configured".into())
}

fn test_bluetooth(config: &PrinterConfig) -> Result<String, String> {
    // Preferred: Bluetooth SPP exposed as serial/COM port.
    let port = config.com_port.trim();
    if !port.is_empty() {
        return test_serial_port(port).map(|p| format!("bluetooth-spp:{}", p));
    }

    #[cfg(target_os = "macos")]
    {
        return test_macos_bluetooth(config);
    }

    #[cfg(target_os = "windows")]
    {
        return Err("Bluetooth printer selected but no COM port configured. Pair the printer in Windows Bluetooth settings, find its outgoing COM port (SPP), then enter it here.".into());
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = config;
        Err("Bluetooth printing is not supported on this platform".into())
    }
}

fn send_bluetooth(config: &PrinterConfig, payload: &[u8]) -> Result<String, String> {
    let port = config.com_port.trim();
    if !port.is_empty() {
        return send_serial_port(port, payload).map(|p| format!("bluetooth-spp:{}", p));
    }

    #[cfg(target_os = "macos")]
    {
        return send_macos_bluetooth(config, payload);
    }

    #[cfg(target_os = "windows")]
    {
        return Err("Bluetooth printer selected but no COM port configured. Configure the printer's SPP COM port.".into());
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = payload;
        Err("Bluetooth printing is not supported on this platform".into())
    }
}

fn test_serial_port(port: &str) -> Result<String, String> {
    let mut p = serialport::new(port, 9600)
        .timeout(Duration::from_secs(3))
        .open()
        .map_err(|e| format!("Cannot open serial port {}: {}", port, e))?;
    // no write, just open/close test
    let _ = p.write_data_terminal_ready(true);
    Ok(port.to_string())
}

fn send_serial_port(port: &str, payload: &[u8]) -> Result<String, String> {
    let mut p = serialport::new(port, 9600)
        .timeout(Duration::from_secs(5))
        .open()
        .map_err(|e| format!("Cannot open serial port {}: {}", port, e))?;
    p.write_all(payload)
        .map_err(|e| format!("Failed to write to {}: {}", port, e))?;
    p.flush()
        .map_err(|e| format!("Failed to flush {}: {}", port, e))?;
    // Give printer time to receive buffer before dropping on some adapters.
    std::thread::sleep(Duration::from_millis(200));
    Ok(port.to_string())
}

fn test_system(config: &PrinterConfig) -> Result<String, String> {
    let name = config.default_printer_name.trim().trim_matches('"');
    if name.is_empty() && config.printer_identifier.trim().is_empty() {
        return Err("No system printer selected".into());
    }
    let resolved = if !name.is_empty() {
        name
    } else {
        config.printer_identifier.trim().trim_matches('"')
    };
    // Best-effort existence check
    #[cfg(target_os = "windows")]
    {
        let found = super::discovery::windows_list_printers().unwrap_or_default();
        if found.iter().any(|p| p.name == resolved) {
            return Ok(format!("system:{}", resolved));
        }
        return Err(format!("System printer '{}' was not found. Refresh printer list and select an installed printer.", resolved));
    }
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("lpstat")
            .arg("-p")
            .arg(resolved)
            .output();
        match output {
            Ok(o) if o.status.success() => return Ok(format!("system:{}", resolved)),
            Ok(o) => {
                let stderr = String::from_utf8_lossy(&o.stderr).to_string();
                return Err(format!(
                    "System printer '{}' is not available: {}",
                    resolved,
                    stderr.trim()
                ));
            }
            Err(e) => return Err(format!("Cannot check printer '{}': {}", resolved, e)),
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = resolved;
        Err("System printer check not supported on this platform".into())
    }
}

fn send_system(config: &PrinterConfig, payload: &[u8]) -> Result<String, String> {
    let name = config.default_printer_name.trim().trim_matches('"');
    let resolved = if !name.is_empty() {
        name.to_string()
    } else {
        config
            .printer_identifier
            .trim()
            .trim_matches('"')
            .to_string()
    };
    if resolved.is_empty() {
        return Err("No system printer selected".into());
    }

    #[cfg(target_os = "windows")]
    {
        return send_windows_raw(&resolved, payload);
    }

    #[cfg(target_os = "macos")]
    {
        return send_macos_cups(&resolved, payload);
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = payload;
        Err("System printing is not supported on this platform".into())
    }
}

#[cfg(target_os = "macos")]
fn test_macos_bluetooth(config: &PrinterConfig) -> Result<String, String> {
    let addr = config.bluetooth_address.trim();
    let name = config.default_printer_name.trim();
    // Try to find a matching serial device
    if let Some(dev) = find_macos_serial_device(name, addr) {
        return test_serial_port(&dev).map(|p| format!("bluetooth-spp:{}", p));
    }
    Err(format!(
        "Bluetooth printer '{}' ({}) is paired but no active serial/RFCOMM port was found. On macOS this model may not expose a stable SPP printing channel; use USB/LAN or a system printer if available. Do not trust /dev/cu.* existence alone.",
        if name.is_empty() { "unknown" } else { name },
        if addr.is_empty() { "no address" } else { addr }
    ))
}

#[cfg(target_os = "macos")]
fn send_macos_bluetooth(config: &PrinterConfig, payload: &[u8]) -> Result<String, String> {
    let addr = config.bluetooth_address.trim();
    let name = config.default_printer_name.trim();
    if let Some(dev) = find_macos_serial_device(name, addr) {
        return send_serial_port(&dev, payload).map(|p| format!("bluetooth-spp:{}", p));
    }
    Err(format!(
        "Cannot print: no active Bluetooth serial/RFCOMM port for '{}' ({}). Pairing alone does not guarantee ESC/POS transport on macOS.",
        if name.is_empty() { "unknown" } else { name },
        if addr.is_empty() { "no address" } else { addr }
    ))
}

#[cfg(target_os = "macos")]
fn find_macos_serial_device(name: &str, _addr: &str) -> Option<String> {
    let dir = std::fs::read_dir("/dev").ok()?;
    let mut candidates = Vec::new();
    let name_norm = name.to_ascii_lowercase().replace(' ', "").replace('-', "");
    for entry in dir.flatten() {
        let p = entry.path();
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !fname.starts_with("cu.") {
            continue;
        }
        let lower = fname.to_ascii_lowercase();
        if lower.contains("bluetooth") || lower.contains("incoming") {
            continue;
        }
        // Match by name fragment
        if !name_norm.is_empty() {
            let fname_norm = lower.replace("cu.", "").replace('-', "").replace('.', "");
            if fname_norm.contains(&name_norm) || name_norm.contains(&fname_norm) {
                candidates.push(p.to_string_lossy().to_string());
            }
        } else {
            candidates.push(p.to_string_lossy().to_string());
        }
    }
    // Prefer XT/serial-like names
    candidates.sort();
    candidates.into_iter().next()
}

#[cfg(target_os = "macos")]
fn send_macos_cups(printer_name: &str, payload: &[u8]) -> Result<String, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new("lp")
        .args(["-d", printer_name, "-o", "raw"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to start lp: {}", e))?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin
            .write_all(payload)
            .map_err(|e| format!("Failed to send print data to lp: {}", e))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("lp failed: {}", e))?;
    if out.status.success() {
        Ok(format!("system:{}", printer_name))
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(format!(
            "macOS print failed for '{}': {}",
            printer_name,
            if stderr.is_empty() {
                "unknown error".into()
            } else {
                stderr
            }
        ))
    }
}

#[cfg(target_os = "windows")]
fn send_windows_raw(printer_name: &str, payload: &[u8]) -> Result<String, String> {
    // Write raw bytes via PowerShell/.NET RawPrinterHelper approach using a temp file and copy /b to printer port is unreliable.
    // Use PowerShell to call Win32 printing APIs.
    let temp = std::env::temp_dir().join(format!("mini-mart-pos-print-{}.bin", std::process::id()));
    std::fs::write(&temp, payload)
        .map_err(|e| format!("Failed to create temp print file: {}", e))?;
    let temp_str = temp.to_string_lossy().to_string();
    let name_escaped = printer_name.replace("'", "''");
    let script = format!(
        r#"
$printerName = '{name}'
$path = '{path}'
$bytes = [System.IO.File]::ReadAllBytes($path)
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class RawPrinter {{
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Ansi)]
  public class DOCINFOA {{
    [MarshalAs(UnmanagedType.LPStr)] public string pDocName;
    [MarshalAs(UnmanagedType.LPStr)] public string pOutputFile;
    [MarshalAs(UnmanagedType.LPStr)] public string pDataType;
  }}
  [DllImport("winspool.Drv", EntryPoint="OpenPrinterA", SetLastError=true, CharSet=CharSet.Ansi)]
  public static extern bool OpenPrinter(string szPrinter, out IntPtr hPrinter, IntPtr pd);
  [DllImport("winspool.Drv", EntryPoint="ClosePrinter", SetLastError=true)]
  public static extern bool ClosePrinter(IntPtr hPrinter);
  [DllImport("winspool.Drv", EntryPoint="StartDocPrinterA", SetLastError=true, CharSet=CharSet.Ansi)]
  public static extern bool StartDocPrinter(IntPtr hPrinter, int level, [In] DOCINFOA di);
  [DllImport("winspool.Drv", EntryPoint="EndDocPrinter", SetLastError=true)]
  public static extern bool EndDocPrinter(IntPtr hPrinter);
  [DllImport("winspool.Drv", EntryPoint="StartPagePrinter", SetLastError=true)]
  public static extern bool StartPagePrinter(IntPtr hPrinter);
  [DllImport("winspool.Drv", EntryPoint="EndPagePrinter", SetLastError=true)]
  public static extern bool EndPagePrinter(IntPtr hPrinter);
  [DllImport("winspool.Drv", EntryPoint="WritePrinter", SetLastError=true)]
  public static extern bool WritePrinter(IntPtr hPrinter, IntPtr pBytes, int dwCount, out int dwWritten);
  public static void SendBytes(string printerName, byte[] bytes) {{
    IntPtr hPrinter;
    if (!OpenPrinter(printerName.Normalize(), out hPrinter, IntPtr.Zero)) throw new Exception("OpenPrinter failed: " + Marshal.GetLastWin32Error());
    var di = new DOCINFOA(); di.pDocName = "Mini Mart POS Receipt"; di.pDataType = "RAW";
    if (!StartDocPrinter(hPrinter, 1, di)) {{ ClosePrinter(hPrinter); throw new Exception("StartDocPrinter failed: " + Marshal.GetLastWin32Error()); }}
    if (!StartPagePrinter(hPrinter)) {{ EndDocPrinter(hPrinter); ClosePrinter(hPrinter); throw new Exception("StartPagePrinter failed: " + Marshal.GetLastWin32Error()); }}
    IntPtr pUnmanagedBytes = Marshal.AllocCoTaskMem(bytes.Length);
    Marshal.Copy(bytes, 0, pUnmanagedBytes, bytes.Length);
    int written = 0;
    bool ok = WritePrinter(hPrinter, pUnmanagedBytes, bytes.Length, out written);
    Marshal.FreeCoTaskMem(pUnmanagedBytes);
    EndPagePrinter(hPrinter);
    EndDocPrinter(hPrinter);
    ClosePrinter(hPrinter);
    if (!ok || written != bytes.Length) throw new Exception("WritePrinter failed: written=" + written + " err=" + Marshal.GetLastWin32Error());
  }}
}}
"@
[RawPrinter]::SendBytes($printerName, $bytes)
"#,
        name = name_escaped,
        path = temp_str.replace("'", "''")
    );
    let mut command = std::process::Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0);
    }
    let output = command
        .output()
        .map_err(|e| format!("Failed to run PowerShell raw print: {}", e))?;
    let _ = std::fs::remove_file(&temp);
    if output.status.success() {
        Ok(format!("system:{}", printer_name))
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        Err(format!(
            "Windows raw print to '{}' failed: {}",
            printer_name,
            if detail.is_empty() {
                "unknown error".into()
            } else {
                detail
            }
        ))
    }
}
