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

async function androidBluetoothPrint(address: string, payloadBase64: string): Promise<PrintResult> {
  try {
    const res = await tauriInvoke<{ ok: boolean; transport: string }>('android_printer_print', { address, payloadBase64 })
    return { ok: true, message: `Printed via ${res.transport}`, transport: res.transport }
  } catch (err: any) {
    return { ok: false, message: err?.message || 'Android Bluetooth print failed', transport: 'android-bluetooth-spp' }
  }
}

async function encodeTextJob(job: PrintJob): Promise<string> {
  const lines = (job.textLines || []).join('\n') + '\n'
  const bytes = new TextEncoder().encode('\x1b@' + lines + (job.feedLines ? '\n'.repeat(job.feedLines) : '') + (job.cut ? '\x1dV\x42\x00' : ''))
  let binary = ''
  for (const b of bytes) binary += String.fromCharCode(b)
  return btoa(binary)
}

export async function discoverPrinters(): Promise<DiscoveredPrinter[]> {
  if (isAndroidPrinting()) {
    try {
      const res = await tauriInvoke<{ devices?: Array<{ name: string; address: string }>; message?: string }>('android_printer_list_devices')
      return (res.devices || []).map((d) => ({
        name: d.name || d.address,
        identifier: d.address,
        connectionType: 'bluetooth',
        status: 'bonded',
        details: res.message || 'Paired Bluetooth device. Test print verifies ESC/POS SPP support.',
      }))
    } catch {
      return []
    }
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
    const bytes = new TextEncoder().encode('\x1b@Mini Mart POS test\n\n')
    let binary = ''
    for (const b of bytes) binary += String.fromCharCode(b)
    const res = await androidBluetoothPrint(address, btoa(binary))
    return { connected: res.ok, message: res.message, transport: res.transport, printerName: config.defaultPrinterName, identifier: address }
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
    const payloadBase64 = job.rasterBase64 || await encodeTextJob(job)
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
