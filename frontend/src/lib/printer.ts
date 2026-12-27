import { isDesktopTauri, isTauri, tauriInvoke } from './tauri'

export type PrinterConnectionType = 'usb' | 'bluetooth' | 'network' | 'system'

export type PrinterConfig = {
  defaultPrinterName: string
  connectionType: PrinterConnectionType
  printerIdentifier: string
  bluetoothDeviceId: string
  bluetoothAddress: string
  comPort: string
  networkHost: string
  networkPort: number
  paperWidthMm: 58 | 80
  printDensity: number
  codePage: string
  copies: number
  printLogo: boolean
  showStoreInfo: boolean
  showCashier: boolean
  showCustomer: boolean
  showBarcode: boolean
  showQr: boolean
  receiptFooter: string
  autoPrintAfterSale: boolean
  encodingStrategy: string
  lastError: string
  lastConnectedAt: string
}

export type DiscoveredPrinter = {
  name: string
  identifier: string
  connectionType: PrinterConnectionType | string
  status: string
  details: string
}

export type PrinterStatus = {
  connected: boolean
  message: string
  transport: string
  printerName: string
  identifier: string
}

export type PrintJob = {
  rasterBase64?: string
  textLines?: string[]
  cut?: boolean
  feedLines?: number
  openCashDrawer?: boolean
  copies?: number
  jobId?: string
}

export type PrintResult = {
  ok: boolean
  message: string
  transport: string
  jobId?: string | null
}

export const DEFAULT_PRINTER_CONFIG: PrinterConfig = {
  defaultPrinterName: '',
  connectionType: 'usb',
  printerIdentifier: '',
  bluetoothDeviceId: '',
  bluetoothAddress: '',
  comPort: '',
  networkHost: '',
  networkPort: 9100,
  paperWidthMm: 80,
  printDensity: 8,
  codePage: 'CP437',
  copies: 1,
  printLogo: false,
  showStoreInfo: true,
  showCashier: true,
  showCustomer: true,
  showBarcode: false,
  showQr: false,
  receiptFooter: '',
  autoPrintAfterSale: false,
  encodingStrategy: 'raster',
  lastError: '',
  lastConnectedAt: '',
}

const STORAGE_KEY = 'mini-mart-printer-config'

export function printerErrorMessage(err: unknown): string {
  if (typeof err === 'string') return err
  if (err instanceof Error) return err.message || err.name
  if (err && typeof err === 'object') {
    const obj = err as Record<string, unknown>
    if (typeof obj.message === 'string') return obj.message
    if (typeof obj.error === 'string') return obj.error
  }
  return 'Unknown printer error'
}

export function isDesktopPrinting(): boolean {
  return isDesktopTauri()
}

export function isMobileTauri(): boolean {
  return isTauri() && !isDesktopTauri()
}

export async function getPrinterConfig(): Promise<PrinterConfig> {
  if (isDesktopPrinting()) {
    try {
      return normalizeConfig(await tauriInvoke<PrinterConfig>('printer_get_config'))
    } catch {
      // fall back to local storage
    }
  }
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (!raw) return DEFAULT_PRINTER_CONFIG
    return normalizeConfig(JSON.parse(raw))
  } catch {
    return DEFAULT_PRINTER_CONFIG
  }
}

export async function savePrinterConfig(config: PrinterConfig): Promise<PrinterConfig> {
  const normalized = normalizeConfig(config)
  if (isDesktopPrinting()) {
    const saved = normalizeConfig(await tauriInvoke<PrinterConfig>('printer_save_config', { config: normalized }))
    localStorage.setItem(STORAGE_KEY, JSON.stringify(saved))
    return saved
  }
  localStorage.setItem(STORAGE_KEY, JSON.stringify(normalized))
  return normalized
}

export function isAndroidPrinting(): boolean {
  return isMobileTauri()
}

export function isNativePrinting(): boolean {
  return isDesktopPrinting() || isAndroidPrinting()
}

export type AndroidDiscoveryResult = {
  supported: boolean
  enabled: boolean
  devices: Array<{ name: string; address: string; bonded: boolean; deviceClass?: number; majorDeviceClass?: number }>
  message?: string
}

export type AndroidConnectionStatus = {
  connected: boolean
  address: string
  transport: string
}

export async function androidRequestBluetoothPermissions(): Promise<{ granted: boolean; message: string }> {
  return tauriInvoke<{ granted: boolean; message: string }>('android_printer_request_permissions')
}

export async function androidEnableBluetooth(): Promise<{ enabled?: boolean; requested?: boolean; message: string }> {
  return tauriInvoke<{ enabled?: boolean; requested?: boolean; message: string }>('android_printer_enable_bluetooth')
}

export async function androidConnectPrinter(address: string): Promise<{ ok: boolean; connected: boolean; address: string; transport: string }> {
  return tauriInvoke<{ ok: boolean; connected: boolean; address: string; transport: string }>('android_printer_connect', { address })
}

export async function androidDisconnectPrinter(): Promise<{ ok: boolean; connected: boolean }> {
  return tauriInvoke<{ ok: boolean; connected: boolean }>('android_printer_disconnect')
}

export async function androidPrinterStatus(): Promise<AndroidConnectionStatus> {
  return tauriInvoke<AndroidConnectionStatus>('android_printer_status')
}

async function androidBluetoothPrint(address: string, payloadBase64: string): Promise<PrintResult> {
  try {
    const res = await tauriInvoke<{ ok: boolean; transport: string; strategy?: string }>('android_printer_print', { address, payloadBase64 })
    return { ok: true, message: `Printed via ${res.transport}${res.strategy ? ` (${res.strategy})` : ''}`, transport: res.transport }
  } catch (err: unknown) {
    return { ok: false, message: printerErrorMessage(err), transport: 'android-bluetooth-spp' }
  }
}

export async function androidTestPrintAscii(): Promise<PrintResult> {
  const config = await getPrinterConfig()
  const address = config.bluetoothAddress.trim() || config.printerIdentifier.trim()
  if (!address) {
    return { ok: false, message: 'Select a paired Bluetooth printer first.', transport: 'android-bluetooth-spp' }
  }
  try {
    const status = await androidPrinterStatus()
    const payloadBase64 = await tauriInvoke<string>('android_encode_ascii_test_receipt', {
      printerName: config.defaultPrinterName || address,
      status: status.connected ? `CONNECTED (${status.transport})` : 'CONNECTING',
      dateTime: new Date().toISOString().replace('T', ' ').slice(0, 19),
      paperWidthMm: config.paperWidthMm,
    })
    return await androidBluetoothPrint(address, payloadBase64)
  } catch (err: unknown) {
    return { ok: false, message: printerErrorMessage(err), transport: 'android-bluetooth-spp' }
  }
}

async function encodeTextJob(job: PrintJob, config: PrinterConfig): Promise<string> {
  const lines = job.textLines || []
  const chunks: string[] = ['\x1b@']
  if (lines.length > 0) {
    chunks.push('\x1ba\x01\x1bE\x01', lines[0], '\n', '\x1bE\x00\x1ba\x00')
    for (const line of lines.slice(1)) chunks.push(line, '\n')
  }
  chunks.push(config.paperWidthMm === 58 ? '------------------------------\n' : '--------------------------------\n')
  if (job.feedLines) chunks.push('\n'.repeat(Math.min(10, job.feedLines)))
  if (job.cut) chunks.push('\x1dV\x42\x00')
  const bytes = new TextEncoder().encode(chunks.join(''))
  let binary = ''
  for (const b of bytes) binary += String.fromCharCode(b)
  return btoa(binary)
}

export async function discoverPrinters(): Promise<DiscoveredPrinter[]> {
  if (isAndroidPrinting()) {
    const perm = await androidRequestBluetoothPermissions()
    if (!perm.granted) {
      throw new Error('Bluetooth Nearby Devices permission denied. Allow Bluetooth Connect for Mini Mart POS in Android Settings > Apps > Permissions, then tap Refresh.')
    }
    const res = await tauriInvoke<AndroidDiscoveryResult | string>('android_printer_list_devices')
    const data: AndroidDiscoveryResult = typeof res === 'string' ? JSON.parse(res) : res
    if (!data.supported) throw new Error('Bluetooth hardware is not available on this Android device.')
    if (!data.enabled) throw new Error('Bluetooth is turned off. Enable Bluetooth in Android Settings, then tap Refresh.')
    const rawDevices: unknown = data.devices
    const list = Array.isArray(rawDevices)
      ? rawDevices
      : typeof rawDevices === 'string'
        ? JSON.parse(rawDevices)
        : []
    if (!Array.isArray(list)) throw new Error('Unexpected Bluetooth device list from Android plugin.')
    if (list.length === 0) throw new Error(data.message || 'No paired Bluetooth devices found. Pair your printer in Android Settings > Bluetooth first, then tap Refresh.')
    return list.map((d) => ({
      name: d.name || d.address,
      identifier: d.address,
      connectionType: 'bluetooth',
      status: 'bonded',
      details: `${d.name || d.address} (${d.address}) · ${data.message || 'Paired in Android Bluetooth settings; Connect/Test Print verifies ESC/POS SPP.'}`,
    }))
  }
  if (!isDesktopPrinting()) return []
  return tauriInvoke<DiscoveredPrinter[]>('printer_discover')
}

export async function testPrinterConnection(): Promise<PrinterStatus> {
  if (isAndroidPrinting()) {
    const config = await getPrinterConfig()
    const address = config.bluetoothAddress.trim() || config.printerIdentifier.trim()
    if (!address) {
      return { connected: false, message: 'Select a paired Bluetooth printer first.', transport: 'android-bluetooth-spp', printerName: config.defaultPrinterName, identifier: '' }
    }
    try {
      const res = await androidConnectPrinter(address)
      return { connected: true, message: `Connected to ${res.transport} (SPP channel verified)`, transport: res.transport, printerName: config.defaultPrinterName, identifier: address }
    } catch (err: unknown) {
      return { connected: false, message: printerErrorMessage(err), transport: 'android-bluetooth-spp', printerName: config.defaultPrinterName, identifier: address }
    }
  }
  if (!isDesktopPrinting()) {
    return { connected: false, message: 'Native printer connection test is available in the desktop app only.', transport: 'web', printerName: '', identifier: '' }
  }
  return tauriInvoke<PrinterStatus>('printer_test_connection')
}

export async function printReceiptJob(job: PrintJob): Promise<PrintResult> {
  if (isAndroidPrinting()) {
    const config = await getPrinterConfig()
    const address = config.bluetoothAddress.trim() || config.printerIdentifier.trim()
    if (!address) return { ok: false, message: 'No Bluetooth printer address configured. Select a paired printer in Printer settings.', transport: 'android-bluetooth-spp' }
    let payloadBase64: string
    if (job.rasterBase64) {
      payloadBase64 = await tauriInvoke<string>('android_encode_escpos_png', {
        pngBase64: job.rasterBase64,
        paperWidthMm: config.paperWidthMm,
        feedLines: job.feedLines ?? 0,
        cut: job.cut ?? false,
      })
    } else {
      payloadBase64 = await encodeTextJob(job, config)
    }
    return androidBluetoothPrint(address, payloadBase64)
  }
  if (!isDesktopPrinting()) {
    return { ok: false, message: 'Native ESC/POS printing is available in the desktop app only.', transport: 'web' }
  }
  return tauriInvoke<PrintResult>('printer_print_job', { job })
}

export function normalizeConfig(input: Partial<PrinterConfig> | null | undefined): PrinterConfig {
  const c = { ...DEFAULT_PRINTER_CONFIG, ...(input || {}) }
  c.paperWidthMm = c.paperWidthMm === 58 ? 58 : 80
  c.copies = Math.min(5, Math.max(1, Number(c.copies) || 1))
  c.printDensity = Math.min(15, Math.max(1, Number(c.printDensity) || 8))
  c.networkPort = Number(c.networkPort) || 9100
  c.connectionType = (['usb', 'bluetooth', 'network', 'system'].includes(c.connectionType) ? c.connectionType : 'usb') as PrinterConnectionType
  return c
}
