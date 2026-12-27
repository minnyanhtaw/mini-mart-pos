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

export async function discoverPrinters(): Promise<DiscoveredPrinter[]> {
  if (!isDesktopPrinting()) return []
  return tauriInvoke<DiscoveredPrinter[]>('printer_discover')
}

export async function testPrinterConnection(): Promise<PrinterStatus> {
  if (!isDesktopPrinting()) {
    return { connected: false, message: 'Native printer connection test is available in the desktop app only.', transport: 'web', printerName: '', identifier: '' }
  }
  return tauriInvoke<PrinterStatus>('printer_test_connection')
}

export async function printReceiptJob(job: PrintJob): Promise<PrintResult> {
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
