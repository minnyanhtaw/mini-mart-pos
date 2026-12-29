import { useEffect, useRef, useState } from 'react'
import { toast } from 'sonner'
import { Archive, Database, Download, HardDrive, Keyboard, Monitor, Moon, Printer, RefreshCw, ShieldAlert, Sun, Upload, Usb, Wifi, Bluetooth } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { SearchableSelect } from '@/components/ui/searchable-select'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { api } from '@/lib/api'
import { applyTheme, getTheme, type ThemeMode } from '@/lib/theme'
import { useKeyboardSettings } from '@/hooks/useKeyboardSettings'
import { DEFAULT_KEYBOARD_SETTINGS, type KeyboardSettings } from '@/lib/keyboard-settings'
import {
  androidConnectPrinter,
  androidDisconnectPrinter,
  androidEnableBluetooth,
  androidPrinterStatus,
  androidTestPrintAscii,
  DEFAULT_PRINTER_CONFIG,
  discoverPrintersDetailed,
  getPrinterConfig,
  isAndroidPrinting,
  isDesktopPrinting,
  isLikelyPrinterDevice,
  isNativePrinting,
  printReceiptJob,
  printerErrorMessage,
  savePrinterConfig,
  testPrinterConnection,
  type DiscoveredPrinter,
  type PrinterConfig,
  type PrinterConnectionType,
} from '@/lib/printer'
import { renderReceiptPngBase64, shopLogoUrl } from '@/lib/receipt'
import { backupService, type BackupEntry } from '@/lib/backup'

const themes: { value: ThemeMode; label: string; icon: typeof Sun }[] = [
  { value: 'light', label: 'အလင်း', icon: Sun },
  { value: 'dark', label: 'အမည်း', icon: Moon },
  { value: 'system', label: 'စနစ်အလိုက်', icon: Monitor },
]

function formatBackupSize(bytes: number): string {
  if (!bytes) return '0 B'
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}

function formatBackupDate(seconds: string): string {
  return seconds ? new Date(Number(seconds) * 1000).toLocaleString() : '—'
}

const connectionOptions: { value: PrinterConnectionType; label: string; icon: typeof Usb }[] = [
  { value: 'usb', label: 'USB / Serial', icon: Usb },
  { value: 'bluetooth', label: 'Bluetooth', icon: Bluetooth },
  { value: 'network', label: 'Network / LAN', icon: Wifi },
  { value: 'system', label: 'System Printer', icon: Printer },
]

const checkoutShortcutOptions: KeyboardSettings['checkoutShortcut'][] = ['F8', 'F7', 'F9']
const printShortcutOptions: KeyboardSettings['printShortcut'][] = ['F9', 'F10', 'F11']

type SettingsTab = 'general' | 'printer' | 'keyboard' | 'appearance' | 'backup'

export function SettingsPage() {
  const [tab, setTab] = useState<SettingsTab>('general')
  const [form, setForm] = useState({
    shop_name: '',
    currency: 'MMK',
    phone: '',
    address: '',
    receipt_footer: '',
    allow_negative_stock: false,
  })
  const [shopLogo, setShopLogo] = useState<{ path: string | null; url: string | null }>({ path: null, url: null })
  const [logoBusy, setLogoBusy] = useState(false)
  const logoInputRef = useRef<HTMLInputElement>(null)
  const [error, setError] = useState(false)
  const [saving, setSaving] = useState(false)
  const [theme, setTheme] = useState<ThemeMode>(() => getTheme())
  const [keyboard, setKeyboard] = useKeyboardSettings()

  const [printer, setPrinter] = useState<PrinterConfig>(DEFAULT_PRINTER_CONFIG)
  const [printerSaving, setPrinterSaving] = useState(false)
  const [discovering, setDiscovering] = useState(false)
  const [testing, setTesting] = useState(false)
  const [printingTest, setPrintingTest] = useState(false)
  const [devices, setDevices] = useState<DiscoveredPrinter[]>([])
  const [discoveryError, setDiscoveryError] = useState<string>('')
  const [bondedBluetoothCount, setBondedBluetoothCount] = useState(0)
  const [windowsBluetoothError, setWindowsBluetoothError] = useState('')
  const discoveringRef = useRef(false)
  const [androidConnected, setAndroidConnected] = useState(false)
  const [printerStatus, setPrinterStatus] = useState<string>('')
  const [backups, setBackups] = useState<BackupEntry[]>([])
  const [backupBusy, setBackupBusy] = useState(false)
  const [backupStatus, setBackupStatus] = useState('')

  const set = (k: string, v: string | boolean) => {
    setForm((f) => ({ ...f, [k]: v }))
    if (k === 'shop_name') setError(false)
  }
  const setP = <K extends keyof PrinterConfig>(k: K, v: PrinterConfig[K]) => setPrinter((p) => ({ ...p, [k]: v }))

  const selectDevice = (d: DiscoveredPrinter) => {
    const id = d.identifier || d.name
    if (!id) return
    setP('printerIdentifier', id)
    setP('defaultPrinterName', d.name || id)
    const mac = d.address || id
    if (d.connectionType === 'bluetooth' && /^[0-9A-Fa-f:]{17}$/.test(mac)) setP('bluetoothAddress', mac)
    if (['bluetooth', 'usb', 'system', 'network'].includes(d.connectionType)) {
      setP('connectionType', d.connectionType as PrinterConnectionType)
    }
    if (id.startsWith('/dev/') || /^COM\d+/i.test(id)) setP('comPort', id)
  }

  const onDiscover = async () => {
    if (discoveringRef.current) return
    discoveringRef.current = true
    setDiscovering(true)
    setDiscoveryError('')
    setWindowsBluetoothError('')
    let timer: ReturnType<typeof setTimeout> | undefined
    try {
      const report = await Promise.race([
        discoverPrintersDetailed(),
        new Promise<never>((_, reject) => {
          timer = setTimeout(() => reject(new Error('Printer discovery timed out after 20 seconds.')), 20000)
        }),
      ])
      setDevices(report.devices)
      setBondedBluetoothCount(report.bondedBluetoothCount)
      setWindowsBluetoothError(report.windowsBluetoothError || '')
      console.info('[printer-discovery]', {
        totalBondedBluetooth: report.bondedBluetoothCount,
        receivedByReact: report.devices.length,
        afterFiltering: report.devices.length,
        rendered: report.devices.length,
        devices: report.devices.map((d) => ({
          name: d.name,
          address: d.address || d.identifier,
          connectionType: d.connectionType,
          compatible: isLikelyPrinterDevice(d),
        })),
      })
      if (isAndroidPrinting() && report.devices.length === 1) {
        const only = report.devices[0]
        setPrinter((p) => (p.bluetoothAddress || p.printerIdentifier ? p : {
          ...p,
          connectionType: 'bluetooth',
          printerIdentifier: only.identifier,
          defaultPrinterName: only.name,
          bluetoothAddress: only.identifier,
        }))
      }
      if (report.devices.length === 0) {
        const msg = 'No paired Bluetooth devices or printers found. Pair your printer in OS Bluetooth settings, then tap Refresh.'
        setDiscoveryError(msg)
        toast.info(msg)
      } else toast.success(`Found ${report.devices.length} device(s) (${report.bondedBluetoothCount} paired Bluetooth)`)
    } catch (err: unknown) {
      const msg = printerErrorMessage(err)
      setDiscoveryError(msg)
      toast.error(msg)
    } finally {
      if (timer) clearTimeout(timer)
      discoveringRef.current = false
      setDiscovering(false)
    }
  }

  useEffect(() => {
    api.get('/settings').then((r) => {
      const d = r.data.data || {}
      setForm({
        shop_name: d.shop_name ?? '',
        currency: d.currency ?? 'MMK',
        phone: d.phone ?? '',
        address: d.address ?? '',
        receipt_footer: d.receipt_footer ?? '',
        allow_negative_stock: d.allow_negative_stock === '1' || d.allow_negative_stock === true,
      })
      setShopLogo({ path: d.shop_logo ?? null, url: d.shop_logo_url ?? null })
    }).catch(() => undefined)
    void getPrinterConfig().then((cfg) => {
      setPrinter(cfg)
      if (isAndroidPrinting()) {
        void androidPrinterStatus().then((s) => setAndroidConnected(s.connected)).catch(() => undefined)
        void onDiscover()
      }
    })
    if (backupService.isNative()) void backupService.list().then(setBackups).catch(() => undefined)
  }, [])

  const onConnectAndroid = async () => {
    const address = printer.bluetoothAddress.trim() || printer.printerIdentifier.trim()
    if (!address) { toast.error('Select a paired Bluetooth printer first.'); return }
    setTesting(true)
    try {
      await savePrinterConfig(printer)
      const res = await androidConnectPrinter(address)
      setAndroidConnected(true)
      const msg = `Connected to ${res.transport} (SPP channel verified)`
      setPrinterStatus(msg)
      toast.success(msg)
    } catch (err: unknown) {
      setAndroidConnected(false)
      const msg = printerErrorMessage(err)
      setPrinterStatus(msg)
      toast.error(msg)
    } finally { setTesting(false) }
  }

  const onDisconnectAndroid = async () => {
    try {
      await androidDisconnectPrinter()
      setAndroidConnected(false)
      setPrinterStatus('Bluetooth printer disconnected')
      toast.success('Bluetooth printer disconnected')
    } catch (err: any) {
      toast.error(err?.message || 'Disconnect failed')
    }
  }

  const onEnableBluetooth = async () => {
    try {
      const res = await androidEnableBluetooth()
      toast.message(res.message)
    } catch (err: any) {
      toast.error(err?.message || 'Could not request Bluetooth enable')
    }
  }

  const onSavePrinter = async () => {
    setPrinterSaving(true)
    try {
      const saved = await savePrinterConfig({ ...printer, receiptFooter: printer.receiptFooter || form.receipt_footer })
      setPrinter(saved)
      toast.success('Printer settings saved')
    } catch (err: any) {
      toast.error(err?.message || 'Failed to save printer settings')
    } finally { setPrinterSaving(false) }
  }

  const onTestConnection = async () => {
    setTesting(true)
    try {
      const saved = await savePrinterConfig(printer)
      setPrinter(saved)
      const res = await testPrinterConnection()
      setPrinterStatus(res.message)
      if (res.connected) toast.success(res.message)
      else toast.error(res.message)
    } catch (err: unknown) {
      const msg = printerErrorMessage(err)
      setPrinterStatus(msg)
      toast.error(msg)
    } finally { setTesting(false) }
  }

  const onTestPrintAscii = async () => {
    setPrintingTest(true)
    try {
      await savePrinterConfig(printer)
      const result = await androidTestPrintAscii()
      setPrinterStatus(result.message)
      if (result.ok) toast.success(result.message)
      else toast.error(result.message)
    } catch (err: unknown) {
      const msg = printerErrorMessage(err)
      setPrinterStatus(msg)
      toast.error(msg)
    } finally { setPrintingTest(false) }
  }

  const onUploadLogo = async (file: File) => {
    if (file.size > 2 * 1024 * 1024) {
      toast.error('Logo image must be 2MB or smaller (PNG, JPG, WebP).')
      return
    }
    setLogoBusy(true)
    try {
      const fd = new FormData()
      fd.append('logo', file)
      const { data } = await api.post('/settings/logo', fd)
      const d = data.data || {}
      setShopLogo({ path: d.shop_logo ?? null, url: d.shop_logo_url ?? null })
      toast.success('Shop logo uploaded')
    } catch (err: unknown) {
      const data = (err as { response?: { data?: { message?: string; errors?: Record<string, string[]> } } })?.response?.data
      toast.error(data?.errors?.logo?.[0] || data?.message || 'Logo upload failed')
    } finally {
      setLogoBusy(false)
      if (logoInputRef.current) logoInputRef.current.value = ''
    }
  }

  const onRemoveLogo = async () => {
    setLogoBusy(true)
    try {
      const { data } = await api.delete('/settings/logo')
      const d = data.data || {}
      setShopLogo({ path: d.shop_logo ?? null, url: d.shop_logo_url ?? null })
      toast.success('Shop logo removed')
    } catch {
      toast.error('Failed to remove shop logo')
    } finally {
      setLogoBusy(false)
    }
  }

  const onTestPrint = async () => {
    setPrintingTest(true)
    try {
      const saved = await savePrinterConfig(printer)
      setPrinter(saved)
      const now = new Date().toISOString()
      const sample = {
        shopName: form.shop_name || 'Mini Mart POS',
        logoUrl: shopLogoUrl({ shop_logo: shopLogo.path, shop_logo_url: shopLogo.url }) || null,
        shopAddress: form.address,
        shopPhone: form.phone,
        receiptFooter: printer.receiptFooter || form.receipt_footer,
        invoiceNo: 'TEST-PRINT',
        createdAt: now,
        cashierName: 'Test Cashier',
        customerName: 'Walk-in Customer',
        items: [
          { name: 'Coffee Mix 3in1', unitName: 'pack', quantity: 2, unitPrice: 2500, lineTotal: 5000 },
          { name: 'Myanmar Noodle / မြန်မာခေါက်ဆွဲ', unitName: 'pcs', quantity: 1, unitPrice: 800, lineTotal: 800 },
        ],
        subtotal: 5800,
        discountAmount: 300,
        grandTotal: 5500,
        paidAmount: 6000,
        dueAmount: 0,
        changeAmount: 500,
        payments: [{ method: 'cash', amount: 6000 }],
        note: 'Sample receipt / နမူနာဘောက်ချာ',
      }
      const rasterBase64 = await renderReceiptPngBase64(sample, saved)
      const result = await printReceiptJob({
        rasterBase64,
        cut: true,
        feedLines: 3,
        copies: saved.copies,
        jobId: `test-${Date.now()}`,
      })
      setPrinterStatus(result.message)
      if (result.ok) toast.success(result.message)
      else toast.error(result.message)
    } catch (err: unknown) {
      const msg = printerErrorMessage(err)
      setPrinterStatus(msg)
      toast.error(msg)
    } finally { setPrintingTest(false) }
  }

  const tabs: { id: SettingsTab; label: string }[] = [
    { id: 'general', label: 'General' },
    { id: 'printer', label: 'Printer' },
    { id: 'keyboard', label: 'Keyboard' },
    { id: 'appearance', label: 'Appearance' },
    { id: 'backup', label: 'Backup / Restore' },
  ]

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'ဆက်တင်များ' }]} />
      <PageHeader title="ဆက်တင်များ" description="ဆိုင်အချက်အလက်၊ ပရင်တာနှင့် စနစ်ဆက်တင်" />

      <div className="flex flex-wrap gap-2">
        {tabs.map((t) => (
          <Button key={t.id} type="button" variant={tab === t.id ? 'default' : 'outline'} onClick={() => setTab(t.id)}>
            {t.label}
          </Button>
        ))}
      </div>

      {tab === 'general' && (
      <Card className="max-w-4xl">
        <CardHeader><CardTitle>ဆိုင်အချက်အလက်</CardTitle></CardHeader>
        <CardContent>
          <form className="space-y-4" onSubmit={(e) => {
            e.preventDefault()
            if (!form.shop_name.trim()) { setError(true); return }
            setSaving(true)
            api.put('/settings', {
              settings: {
                shop_name: form.shop_name.trim(),
                currency: form.currency.trim(),
                phone: form.phone.trim(),
                address: form.address.trim(),
                receipt_footer: form.receipt_footer.trim(),
                allow_negative_stock: form.allow_negative_stock ? '1' : '0',
              },
            }).then(() => toast.success('ဆက်တင် သိမ်းပြီးပါပြီ'))
              .catch((err: any) => toast.error(err.response?.data?.message || 'သိမ်း၍မရပါ'))
              .finally(() => setSaving(false))
          }} noValidate>
            <div className="space-y-2">
              <Label required>ဆိုင်အမည်</Label>
              <Input value={form.shop_name} aria-invalid={error} onChange={(e) => set('shop_name', e.target.value)} />
              {error && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
            </div>
            <div className="grid gap-4 sm:grid-cols-2">
              <div className="space-y-2"><Label>ငွေကြေး</Label><Input value={form.currency} onChange={(e) => set('currency', e.target.value)} /></div>
              <div className="space-y-2"><Label>ဆိုင်ဖုန်းနံပါတ်</Label><Input value={form.phone} onChange={(e) => set('phone', e.target.value)} /></div>
              <div className="space-y-2"><Label>ဆိုင်လိပ်စာ</Label><Input value={form.address} onChange={(e) => set('address', e.target.value)} /></div>
            </div>
            <div className="space-y-2"><Label>ဘောက်ချာအောက်စာသား</Label><Input value={form.receipt_footer} onChange={(e) => set('receipt_footer', e.target.value)} /></div>
            <div className="space-y-2">
              <Label>ဆိုင်လိုဂို / Shop Logo</Label>
              <div className="flex flex-wrap items-center gap-4 rounded-md border p-3">
                <div className="flex h-20 w-32 items-center justify-center rounded border bg-white p-1">
                  {shopLogo.path ? (
                    <img src={shopLogoUrl({ shop_logo: shopLogo.path, shop_logo_url: shopLogo.url })} alt="Shop logo" className="max-h-full max-w-full object-contain" />
                  ) : (
                    <span className="text-center text-[11px] text-muted-foreground">Default app icon</span>
                  )}
                </div>
                <div className="space-y-2 text-xs text-muted-foreground">
                  <p>PNG, JPG or WebP (max 2MB). Used when &quot;Print logo&quot; is enabled in Printer settings. If no custom logo is uploaded, the default app icon is printed.</p>
                  <div className="flex gap-2">
                    <input
                      ref={logoInputRef}
                      type="file"
                      accept="image/png,image/jpeg,image/webp"
                      className="hidden"
                      onChange={(e) => { const f = e.target.files?.[0]; if (f) void onUploadLogo(f) }}
                    />
                    <Button type="button" variant="outline" size="sm" disabled={logoBusy} onClick={() => logoInputRef.current?.click()}>
                      {logoBusy ? 'Processing...' : shopLogo.path ? 'Change Logo' : 'Upload Logo'}
                    </Button>
                    {shopLogo.path && (
                      <Button type="button" variant="outline" size="sm" disabled={logoBusy} onClick={() => void onRemoveLogo()}>Remove</Button>
                    )}
                  </div>
                </div>
              </div>
            </div>
            <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={form.allow_negative_stock} onChange={(e) => set('allow_negative_stock', e.target.checked)} />လက်ကျန်အနုတ်ပြဖွင့်ရန်</label>
            <div className="flex gap-2">
              <Button type="button" variant="outline" onClick={() => void api.get('/settings').then((r) => { const d = r.data.data || {}; setForm({ shop_name: d.shop_name ?? '', currency: d.currency ?? 'MMK', phone: d.phone ?? '', address: d.address ?? '', receipt_footer: d.receipt_footer ?? '', allow_negative_stock: d.allow_negative_stock === '1' || d.allow_negative_stock === true }) })}>မပြုလုပ်တော့ပါ</Button>
              <Button type="submit" disabled={saving}>{saving ? 'သိမ်းနေသည်...' : 'သိမ်းမည်'}</Button>
            </div>
          </form>
        </CardContent>
      </Card>
      )}

      {tab === 'printer' && (
      <Card className="max-w-4xl">
        <CardHeader>
          <CardTitle>Printer / Receipt Printing</CardTitle>
          <CardDescription>
            Configure ESC/POS receipt printing. {isAndroidPrinting() ? 'Android: bonded Bluetooth SPP printers are discovered and printed natively.' : isDesktopPrinting() ? 'Desktop native printing is available.' : 'Web mode: settings are saved locally; native ESC/POS printing requires the installed app.'}
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-5">
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            {connectionOptions.map(({ value, label, icon: Icon }) => (
              <button key={value} type="button" onClick={() => setP('connectionType', value)}
                className={`flex items-center gap-2 rounded-md border p-3 text-left text-sm ${printer.connectionType === value ? 'border-primary bg-primary/5' : 'hover:bg-muted/40'}`}>
                <Icon className="size-4" />
                <span>{label}</span>
              </button>
            ))}
          </div>

          {isAndroidPrinting() && (
            <div className="rounded-md border bg-muted/30 p-3 text-sm">
              <p className="font-medium">Bluetooth connection: {androidConnected ? 'Connected (SPP)' : 'Not connected'}</p>
              <p className="mt-1 text-xs text-muted-foreground">Pairing in Android Settings is not a print connection; Connect or Test Connection opens the RFCOMM/SPP channel.</p>
              <div className="mt-2 flex flex-wrap gap-2">
                <Button type="button" size="sm" onClick={() => void onConnectAndroid()} disabled={testing || !printer.bluetoothAddress}>
                  {testing ? 'Connecting...' : 'Connect'}
                </Button>
                <Button type="button" size="sm" variant="outline" onClick={() => void onDisconnectAndroid()} disabled={!androidConnected}>
                  Disconnect
                </Button>
              </div>
            </div>
          )}

          {discoveryError && <div className="rounded-md border border-destructive/40 bg-destructive/5 p-3 text-sm text-destructive">{discoveryError}</div>}

          <div className="flex flex-wrap gap-2">
            <Button type="button" variant="outline" onClick={() => void onDiscover()} disabled={discovering || !isNativePrinting()}>
              <RefreshCw className={`mr-2 size-4 ${discovering ? 'animate-spin' : ''}`} />
              {discovering ? 'Refreshing...' : isAndroidPrinting() ? 'Refresh Paired Devices' : 'Discover Printers'}
            </Button>
            {isAndroidPrinting() && (
              <Button type="button" variant="outline" onClick={() => void onEnableBluetooth()}>
                <Bluetooth className="mr-2 size-4" />Enable Bluetooth
              </Button>
            )}
            <Button type="button" variant="outline" onClick={() => void onTestConnection()} disabled={testing}>
              {testing ? 'Testing...' : 'Test Connection'}
            </Button>
            {isAndroidPrinting() && (
              <Button type="button" variant="outline" onClick={() => void onTestPrintAscii()} disabled={printingTest}>
                <Printer className="mr-2 size-4" />{printingTest ? 'Printing...' : 'Test Print (Plain ASCII)'}
              </Button>
            )}
            <Button type="button" variant="outline" onClick={() => void onTestPrint()} disabled={printingTest}>
              <Printer className="mr-2 size-4" />{printingTest ? 'Printing...' : 'Test Print (Formatted Receipt)'}
            </Button>
            <Button type="button" onClick={() => void onSavePrinter()} disabled={printerSaving}>
              {printerSaving ? 'Saving...' : 'Save Printer Settings'}
            </Button>
          </div>

          {printerStatus && (
            <div className="rounded-md border bg-muted/30 p-3 text-sm">
              <p className="font-medium">Last printer status</p>
              <p className="mt-1 text-muted-foreground break-words">{printerStatus}</p>
            </div>
          )}

          <div className="grid gap-4 md:grid-cols-2">
            <div className="space-y-2">
              <Label>Discovered device / printer</Label>
              <SearchableSelect
                value={printer.printerIdentifier || printer.defaultPrinterName}
                placeholder={isNativePrinting() ? 'Select discovered printer/device' : 'Installed app required for discovery'}
                onChange={(v) => {
                  const found = devices.find((d) => d.identifier === v || d.name === v)
                  if (found) selectDevice(found)
                  else setP('printerIdentifier', v)
                }}
                options={[
                  { value: '', label: 'Manual / none', match: '' },
                  ...devices.map((d) => ({
                    value: d.identifier || d.name,
                    label: `${d.name} (${d.connectionType}${isLikelyPrinterDevice(d) ? ', likely printer' : ''})`,
                    match: `${d.name} ${d.address || d.identifier} ${d.details}`,
                  })),
                ]}
              />
              {devices.length > 0 && (
                <p className="text-xs text-muted-foreground">
                  Windows bonded: {bondedBluetoothCount} · Received: {devices.length} · After filtering: {devices.length} · Rendered: {devices.length}
                </p>
              )}
              {windowsBluetoothError && (
                <p className="text-xs text-amber-700 dark:text-amber-300">Bluetooth enumeration warning: {windowsBluetoothError}</p>
              )}
              {devices.length === 0 && !discovering && isNativePrinting() && (
                <p className="text-xs text-muted-foreground">No paired Bluetooth devices or printers returned. Pair your printer in OS Bluetooth settings, then click Refresh.</p>
              )}
            </div>
            <div className="space-y-2">
              <Label>Default printer name</Label>
              <Input value={printer.defaultPrinterName} onChange={(e) => setP('defaultPrinterName', e.target.value)} placeholder="Printer display name" />
            </div>

            {(printer.connectionType === 'bluetooth' || printer.connectionType === 'usb') && (
              <div className="space-y-2">
                <Label>COM / Serial port (Windows SPP or device path)</Label>
                <Input value={printer.comPort} onChange={(e) => setP('comPort', e.target.value)} placeholder="e.g. COM5 or /dev/cu.XT4131A-14D5" />
                <p className="text-xs text-muted-foreground">For Bluetooth ESC/POS printers, use the printer's SPP/virtual COM port when available. Do not assume macOS pairing means printing works.</p>
              </div>
            )}

            {printer.connectionType === 'bluetooth' && (
              <>
                <div className="space-y-2">
                  <Label>Bluetooth device address / ID</Label>
                  <Input value={printer.bluetoothAddress} onChange={(e) => setP('bluetoothAddress', e.target.value)} placeholder="00:12:5B:01:14:D5 or device id" />
                </div>
                <div className="space-y-2">
                  <Label>Bluetooth device ID (optional)</Label>
                  <Input value={printer.bluetoothDeviceId} onChange={(e) => setP('bluetoothDeviceId', e.target.value)} placeholder="Platform-specific device id" />
                </div>
              </>
            )}

            {printer.connectionType === 'network' && (
              <>
                <div className="space-y-2">
                  <Label>Printer IP / Host</Label>
                  <Input value={printer.networkHost} onChange={(e) => setP('networkHost', e.target.value)} placeholder="192.168.1.50" />
                </div>
                <div className="space-y-2">
                  <Label>Port</Label>
                  <Input type="number" min={1} max={65535} value={String(printer.networkPort)} onChange={(e) => setP('networkPort', Number(e.target.value) || 9100)} />
                </div>
              </>
            )}

            <div className="space-y-2">
              <Label>Paper width</Label>
              <SearchableSelect value={String(printer.paperWidthMm)} onChange={(v) => setP('paperWidthMm', (Number(v) === 58 ? 58 : 80))} options={[{ value: '58', label: '58mm' }, { value: '80', label: '80mm' }]} />
            </div>
            <div className="space-y-2">
              <Label>Copies</Label>
              <Input type="number" min={1} max={5} value={String(printer.copies)} onChange={(e) => setP('copies', Math.min(5, Math.max(1, Number(e.target.value) || 1)))} />
            </div>
            <div className="space-y-2">
              <Label>Print density (1-15)</Label>
              <Input type="number" min={1} max={15} value={String(printer.printDensity)} onChange={(e) => setP('printDensity', Math.min(15, Math.max(1, Number(e.target.value) || 8)))} />
            </div>
            <div className="space-y-2">
              <Label>Code page / encoding note</Label>
              <Input value={printer.codePage} onChange={(e) => setP('codePage', e.target.value)} placeholder="CP437 / UTF-8" />
              <p className="text-xs text-muted-foreground">Burmese receipts use raster image rendering for compatibility.</p>
            </div>
          </div>

          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {[
              ['autoPrintAfterSale', 'Automatic print after successful sale'],
              ['showStoreInfo', 'Show store info'],
              ['showCashier', 'Show cashier'],
              ['showCustomer', 'Show customer'],
              ['printLogo', 'Print logo'],
              ['showBarcode', 'Show barcode'],
              ['showQr', 'Show QR'],
            ].map(([key, label]) => (
              <label key={key} className="flex items-center gap-2 text-sm">
                <input type="checkbox" checked={Boolean(printer[key as keyof PrinterConfig])} onChange={(e) => setP(key as keyof PrinterConfig, e.target.checked as never)} />
                {label}
              </label>
            ))}
          </div>
          <div className={`space-y-2 rounded-md border p-3 ${printer.printLogo ? '' : 'opacity-60'}`}>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <Label>Logo size (% of paper width)</Label>
              <div className="flex items-center gap-1">
                <Input
                  type="number"
                  min={20}
                  max={100}
                  value={printer.logoWidthPercent}
                  disabled={!printer.printLogo}
                  onChange={(e) => setP('logoWidthPercent', Math.min(100, Math.max(20, Number(e.target.value) || 20)))}
                  className="w-20"
                />
                <span className="text-sm text-muted-foreground">%</span>
              </div>
            </div>
            <input
              type="range"
              min={20}
              max={100}
              step={5}
              value={printer.logoWidthPercent}
              disabled={!printer.printLogo}
              onChange={(e) => setP('logoWidthPercent', Number(e.target.value))}
              className="w-full accent-primary"
              aria-label="Logo size percent"
            />
            <p className="text-xs text-muted-foreground">
              From 20% (small) to 100% (full paper width). 50% = half of paper width; logo keeps its proportions.
            </p>
          </div>
          <p className="text-xs text-muted-foreground">
            Barcode and QR encode the invoice number. Logo uses the shop logo from General settings (or the default app icon). Customer line is hidden for walk-in sales. Save Printer Settings to apply to new sales, Browser Print, and reprints, then use &quot;Test Print (Formatted Receipt)&quot; to preview.
          </p>

          <div className="space-y-2">
            <Label>Receipt footer override</Label>
            <Input value={printer.receiptFooter} onChange={(e) => setP('receiptFooter', e.target.value)} placeholder="Leave empty to use shop receipt footer" />
          </div>

          <div className="rounded-md border border-amber-300/60 bg-amber-50/50 p-3 text-xs text-amber-900 dark:text-amber-200">
            <p className="font-medium">Bluetooth note for APRINTER / ESC-POS devices</p>
            <p className="mt-1">Android: pair the printer in Android Bluetooth settings, then Discover and select it to print ESC/POS over Bluetooth SPP (grant Nearby Devices permission). Windows: pair and select the Bluetooth SPP COM port. macOS: pairing or /dev/cu.* visibility does not guarantee a working RFCOMM print channel; use USB/LAN or a system printer if needed.</p>
          </div>

          {printer.lastError && <p className="text-xs text-destructive">Last saved error: {printer.lastError}</p>}
        </CardContent>
      </Card>
      )}

      {tab === 'keyboard' && (
      <Card className="max-w-4xl">
        <CardHeader>
          <CardTitle className="flex items-center gap-2"><Keyboard className="size-4" />Keyboard &amp; Barcode Scanner</CardTitle>
          <CardDescription>Configure POS shortcuts for keyboard-first checkout and receipt printing. Changes apply immediately without restart.</CardDescription>
        </CardHeader>
        <CardContent className="space-y-5">
          <div className="space-y-3">
            <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={keyboard.shortcutsEnabled} onChange={(e) => setKeyboard({ shortcutsEnabled: e.target.checked })} />Enable keyboard shortcuts</label>
            <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={keyboard.autoFocusBarcode} onChange={(e) => setKeyboard({ autoFocusBarcode: e.target.checked })} />Return focus to barcode input after checkout</label>
            <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={keyboard.confirmCheckoutWithCtrlEnter} onChange={(e) => setKeyboard({ confirmCheckoutWithCtrlEnter: e.target.checked })} />Complete sale with Ctrl + Enter (Enter never completes a sale)</label>
            <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={keyboard.scannerAutoSubmit} onChange={(e) => setKeyboard({ scannerAutoSubmit: e.target.checked })} />Auto-submit barcode scans without Enter</label>
            <p className="text-xs text-muted-foreground">When on, completed scans are added to the cart automatically. When off, press Enter after every barcode scan.</p>
          </div>

          <div className="space-y-2">
            <Label>Checkout shortcut</Label>
            <div className="flex flex-wrap gap-2">
              {checkoutShortcutOptions.map((key) => (
                <Button key={key} type="button" variant={keyboard.checkoutShortcut === key ? 'default' : 'outline'} aria-pressed={keyboard.checkoutShortcut === key} onClick={() => setKeyboard({ checkoutShortcut: key })}>{key}</Button>
              ))}
            </div>
          </div>

          <div className="space-y-2">
            <Label>Receipt print / reprint shortcut</Label>
            <div className="flex flex-wrap gap-2">
              {printShortcutOptions.map((key) => (
                <Button key={key} type="button" variant={keyboard.printShortcut === key ? 'default' : 'outline'} aria-pressed={keyboard.printShortcut === key} onClick={() => setKeyboard({ printShortcut: key })}>{key}</Button>
              ))}
            </div>
            <p className="text-xs text-muted-foreground">F9 prints or reprints the receipt. If checkout also uses F9, the print shortcut moves to F10 to avoid conflict.</p>
          </div>

          <Button type="button" variant="outline" onClick={() => setKeyboard(DEFAULT_KEYBOARD_SETTINGS)}>Reset to defaults</Button>
        </CardContent>
      </Card>
      )}

      {tab === 'backup' && (
      <Card className="max-w-4xl">
        <CardHeader><CardTitle>Backup &amp; Restore</CardTitle><CardDescription>Cross-platform backup for Android and Windows: database, product images, business settings and sales history in one ZIP archive</CardDescription></CardHeader>
        <CardContent className="space-y-4">
          <div className="grid gap-2 rounded-md border bg-muted/30 p-3 text-sm sm:grid-cols-2">
            <div><span className="text-muted-foreground">Last Backup Date: </span><span className="font-medium">{backups.length ? formatBackupDate(backups[0].modifiedAt) : '—'}</span></div>
            <div><span className="text-muted-foreground">Backup File Size: </span><span className="font-medium">{backups.length ? formatBackupSize(backups[0].sizeBytes) : '—'}</span></div>
          </div>
          <div className="flex flex-wrap gap-2">
            <Button type="button" disabled={backupBusy || !backupService.isNative()} onClick={async () => {
              setBackupBusy(true); setBackupStatus('Creating internal SQLite backup…')
              try {
                await backupService.create()
                setBackups(await backupService.list())
                toast.success('Internal backup created')
              } catch (err: any) { toast.error(err?.message || 'Backup failed') } finally { setBackupBusy(false); setBackupStatus('') }
            }}><Database className="mr-2 size-4" />Create Internal Backup</Button>
            <Button type="button" variant="outline" disabled={backupBusy || !backupService.isNative()} onClick={async () => {
              setBackupBusy(true); setBackupStatus(backupService.isAndroid() ? 'Choose a destination in Downloads, Documents or a cloud provider…' : 'Preparing ZIP archive and opening Save dialog…')
              try {
                const outcome = await backupService.exportBackup()
                if (outcome.cancelled) { toast.info('Export cancelled'); return }
                setBackups(await backupService.list())
                toast.success(`Backup exported (${formatBackupSize(outcome.bytes)})`)
              } catch (err: any) { toast.error(err?.message || 'Export failed') } finally { setBackupBusy(false); setBackupStatus('') }
            }}><Download className="mr-2 size-4" />Export Backup</Button>
            <Button type="button" variant="outline" disabled={backupBusy || !backupService.isNative()} onClick={async () => {
              setBackupBusy(true); setBackupStatus(backupService.isAndroid() ? 'Choose a backup file from Downloads, Documents or a cloud provider…' : 'Opening file picker and validating backup…')
              try {
                const outcome = await backupService.importBackup()
                if (outcome.cancelled) { toast.info('Import cancelled'); return }
                setBackups(await backupService.list())
                toast.success('Backup restored. Reloading…')
                setTimeout(() => window.location.reload(), 700)
              } catch (err: any) { toast.error(err?.message || 'Import failed') } finally { setBackupBusy(false); setBackupStatus('') }
            }}><Upload className="mr-2 size-4" />Import Backup</Button>
            <Button type="button" variant="outline" disabled={backupBusy || !backupService.isNative()} onClick={async () => {
              setBackupBusy(true); setBackupStatus('Refreshing backup history…')
              try { setBackups(await backupService.list()) } catch (err: any) { toast.error(err?.message || 'Cannot load backups') } finally { setBackupBusy(false); setBackupStatus('') }
            }}><RefreshCw className="mr-2 size-4" />Refresh</Button>
          </div>
          {backupStatus && <p className="text-xs text-muted-foreground">{backupStatus}</p>}
          <p className="text-xs text-muted-foreground">
            <HardDrive className="mr-1 inline size-3.5" />Internal backups are SQLite snapshots stored privately on this device. Exported backups are portable ZIP files (database, product images, settings and history) you can move between Android and Windows. Existing exported files are never silently overwritten.
          </p>
          <p className="flex items-start gap-2 text-xs text-amber-700 dark:text-amber-300">
            <ShieldAlert className="mt-0.5 size-3.5 shrink-0" />Restoring replaces current business data. A full safety backup is created automatically first; corrupted or incompatible ZIP files are rejected before any data is changed, and hardware-specific printer settings are preserved when restoring across devices.
          </p>
          {!backupService.isNative() && <p className="text-xs text-amber-700 dark:text-amber-300">Backup/restore requires the installed Tauri desktop or Android app.</p>}
          <div className="space-y-2">
            <p className="text-sm font-medium">Backup History</p>
            {backups.length === 0 ? <p className="text-sm text-muted-foreground">No backups yet.</p> : backups.map((b) => (
              <div key={b.path} className="flex flex-wrap items-center justify-between gap-2 rounded-md border p-3 text-sm">
                <div>
                  <p className="font-medium">{b.name}</p>
                  <p className="text-xs text-muted-foreground">
                    <span className="mr-2 inline-flex items-center gap-1 rounded bg-secondary px-1.5 py-0.5 text-[10px] font-medium">
                      {b.kind === 'safety' ? 'Safety backup' : b.kind === 'export' ? 'Exported ZIP' : 'Internal SQLite'}
                      {b.format === 'zip' ? <Archive className="size-3" /> : <Database className="size-3" />}
                    </span>
                    {formatBackupSize(b.sizeBytes)} · {formatBackupDate(b.modifiedAt)}
                  </p>
                </div>
                <Button type="button" variant="outline" disabled={backupBusy} onClick={async () => {
                  if (!window.confirm(`Restore "${b.name}"?\n\nThis replaces all current business data (products, stock, sales, customers, settings and images). An automatic safety backup will be created first. Continue?`)) return
                  setBackupBusy(true); setBackupStatus(`Validating and restoring ${b.name}…`)
                  try { await backupService.restore(b.path); toast.success('Backup restored. Reloading…'); setTimeout(() => window.location.reload(), 700) } catch (err: any) { toast.error(err?.message || 'Restore failed') } finally { setBackupBusy(false); setBackupStatus('') }
                }}>Restore</Button>
              </div>
            ))}
          </div>
        </CardContent>
      </Card>
      )}

      {tab === 'appearance' && (
      <Card className="max-w-4xl">
        <CardHeader><CardTitle>အသွင်အပြင် (Theme)</CardTitle></CardHeader>
        <CardContent className="space-y-3">
          <p className="text-sm text-muted-foreground">စိတ်ကြိုက် အလင်း/အမည်း အသွင်အပြင် ရွေးချယ်ပါ</p>
          <div className="flex flex-wrap gap-2">
            {themes.map(({ value, label, icon: Icon }) => (
              <Button key={value} type="button" variant={theme === value ? 'default' : 'outline'}
                aria-pressed={theme === value}
                onClick={() => {
                  setTheme(value)
                  applyTheme(value)
                  toast.success('အသွင်အပြင် ပြောင်းလဲပြီးပါပြီ')
                }}>
                <Icon className="mr-2 size-4" />{label}
              </Button>
            ))}
          </div>
        </CardContent>
      </Card>
      )}
    </div>
  )
}
