import { useEffect, useRef, useState } from 'react'
import { Camera, Flashlight, FlashlightOff, X } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { isAndroid, tauriInvoke } from '@/lib/tauri'

type Props = {
  open: boolean
  onOpenChange: (open: boolean) => void
  onDetected: (code: string) => void
}

type DetectorLike = { detect: (source: ImageBitmapSource) => Promise<Array<{ rawValue?: string }>> }

export function BarcodeScannerDialog({ open, onOpenChange, onDetected }: Props) {
  const videoRef = useRef<HTMLVideoElement>(null)
  const streamRef = useRef<MediaStream | null>(null)
  const rafRef = useRef<number | null>(null)
  const lastRef = useRef<{ code: string; at: number } | null>(null)
  const [error, setError] = useState('')
  const [torchOn, setTorchOn] = useState(false)
  const [torchSupported, setTorchSupported] = useState(false)
  const [manual, setManual] = useState('')

  useEffect(() => {
    if (!open) return
    let cancelled = false
    setError('')
    setTorchOn(false)
    setTorchSupported(false)
    const stop = () => {
      if (rafRef.current) { cancelAnimationFrame(rafRef.current); rafRef.current = null }
      streamRef.current?.getTracks().forEach((t) => t.stop())
      streamRef.current = null
    }
    const start = async () => {
      try {
        if (!navigator.mediaDevices?.getUserMedia) { setError('Camera API is not available on this device.'); return }
        const stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: { ideal: 'environment' }, width: { ideal: 1280 }, height: { ideal: 720 } }, audio: false })
        if (cancelled) { stream.getTracks().forEach((t) => t.stop()); return }
        streamRef.current = stream
        const video = videoRef.current
        if (!video) return
        video.srcObject = stream
        await video.play()
        const track = stream.getVideoTracks()[0]
        const caps = (track.getCapabilities?.() || {}) as { torch?: boolean }
        setTorchSupported(!!caps.torch)
        const BD = (window as unknown as { BarcodeDetector?: new (opts?: { formats?: string[] }) => DetectorLike }).BarcodeDetector
        const detector = BD ? new BD({ formats: ['ean_13', 'ean_8', 'code_128', 'code_39', 'qr_code', 'upc_a', 'upc_e', 'itf', 'codabar'] }) : null
        if (!detector && !isAndroid()) { setError('BarcodeDetector not supported in this WebView. Use a Bluetooth/USB scanner or manual entry.'); return }
        const canvas = document.createElement('canvas')
        const handleValue = (value: string) => {
          const now = Date.now()
          const last = lastRef.current
          if (!last || last.code !== value || now - last.at > 1500) {
            lastRef.current = { code: value, at: now }
            try { navigator.vibrate?.(60) } catch { /* ignore */ }
            onDetected(value)
            onOpenChange(false)
          }
        }
        const scan = async () => {
          if (cancelled || !videoRef.current) return
          try {
            if (videoRef.current.readyState >= 2) {
              let value = ''
              if (detector) {
                const codes = await detector.detect(videoRef.current)
                value = codes.find((c) => c.rawValue)?.rawValue?.trim() || ''
              } else {
                canvas.width = videoRef.current.videoWidth || 640
                canvas.height = videoRef.current.videoHeight || 480
                const ctx = canvas.getContext('2d')
                if (ctx) {
                  ctx.drawImage(videoRef.current, 0, 0, canvas.width, canvas.height)
                  const frame = canvas.toDataURL('image/jpeg', 0.8)
                  try {
                    const res = await tauriInvoke<{ code?: string }>('android_decode_barcode', { imageBase64: frame })
                    value = (res.code || '').trim()
                  } catch { /* no barcode in frame */ }
                }
              }
              if (value) handleValue(value)
            }
          } catch { /* frame */ }
          rafRef.current = requestAnimationFrame(() => { void scan() })
        }
        rafRef.current = requestAnimationFrame(() => { void scan() })
      } catch (err: any) {
        setError(err?.message || 'Unable to access camera. Check permission.')
      }
    }
    void start()
    return () => { cancelled = true; stop() }
  }, [open, onDetected, onOpenChange])

  const toggleTorch = async () => {
    const track = streamRef.current?.getVideoTracks()[0]
    if (!track) return
    try { await (track.applyConstraints as any)({ advanced: [{ torch: !torchOn }] }); setTorchOn(!torchOn) } catch { setError('Torch control is not supported.') }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle>Scan Barcode</DialogTitle>
          <DialogDescription>Use camera scan, or enter barcode manually.</DialogDescription>
        </DialogHeader>
        <div className="space-y-3">
          <div className="relative overflow-hidden rounded-md border bg-black">
            <video ref={videoRef} className="aspect-video w-full object-cover" muted playsInline autoPlay />
            {!error && <div className="pointer-events-none absolute inset-x-8 top-1/2 h-0.5 -translate-y-1/2 bg-primary/80" />}
          </div>
          {error && <p className="text-sm text-destructive">{error}</p>}
          <div className="flex flex-wrap gap-2">
            {torchSupported && <Button type="button" variant="outline" onClick={() => void toggleTorch()}>{torchOn ? <FlashlightOff className="mr-2 size-4" /> : <Flashlight className="mr-2 size-4" />}{torchOn ? 'Torch off' : 'Torch on'}</Button>}
            <Button type="button" variant="outline" onClick={() => onOpenChange(false)}><X className="mr-2 size-4" />Close</Button>
          </div>
          <div className="flex gap-2">
            <input className="flex h-10 w-full rounded-md border border-input bg-background px-3 py-2 text-sm" value={manual} onChange={(e) => setManual(e.target.value)} placeholder="Manual barcode" onKeyDown={(e) => { if (e.key === 'Enter' && manual.trim()) { e.preventDefault(); onDetected(manual.trim()); onOpenChange(false) } }} />
            <Button type="button" onClick={() => { if (manual.trim()) { onDetected(manual.trim()); onOpenChange(false) } }}><Camera className="mr-2 size-4" />Use</Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  )
}
