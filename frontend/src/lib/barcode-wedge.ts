import { hasEnterSuffix, normalizeBarcodeInput } from './keyboard-settings.ts'

type TimerHandle = ReturnType<typeof setTimeout>

export type BarcodeWedgeOptions = {
  timeoutMs?: number
  adaptive?: boolean
  autoSubmit?: boolean
  minLength?: number
  dedupeMs?: number
  now?: () => number
  setTimer?: (fn: () => void, ms: number) => TimerHandle
  clearTimer?: (handle: TimerHandle) => void
}

export class BarcodeWedge {
  private buffer = ''
  private timer: TimerHandle | null = null
  private lastCode = ''
  private lastAt = 0
  private startAt: number | null = null
  private lastCharAt: number | null = null
  private maxGap = 0
  private lastLength = 0
  private lastAvgGapMs = 0
  private readonly timeoutMs: number
  private readonly adaptive: boolean
  private readonly autoSubmit: boolean
  private readonly minLength: number
  private readonly dedupeMs: number
  private readonly now: () => number
  private readonly setTimer: (fn: () => void, ms: number) => TimerHandle
  private readonly clearTimer: (handle: TimerHandle) => void

  private readonly onScan: (code: string, burst: boolean) => void

  constructor(onScan: (code: string, burst: boolean) => void, options: BarcodeWedgeOptions = {}) {
    this.onScan = onScan
    this.timeoutMs = Math.max(0, options.timeoutMs ?? 0)
    this.adaptive = options.adaptive ?? false
    this.autoSubmit = options.autoSubmit ?? true
    this.minLength = Math.max(1, options.minLength ?? 4)
    this.dedupeMs = Math.max(0, options.dedupeMs ?? 1200)
    this.now = options.now ?? Date.now
    this.setTimer = options.setTimer ?? setTimeout
    this.clearTimer = options.clearTimer ?? clearTimeout
  }

  private autoDelayMs(): number {
    return Math.min(1200, Math.max(200, Math.round(this.maxGap * 2.5 + 60)))
  }

  get lastScanLength(): number {
    return this.lastLength
  }

  get lastScanAvgGapMs(): number {
    return this.lastAvgGapMs
  }

  get isBurst(): boolean {
    if (this.lastCharAt === null || this.startAt === null) return false
    const length = normalizeBarcodeInput(this.buffer).length
    if (length < this.minLength) return false
    if (this.maxGap > 600) return false
    const averageGap = (this.lastCharAt - this.startAt) / Math.max(1, length - 1)
    return averageGap <= 400
  }

  pushText(text: string): string {
    if (hasEnterSuffix(text)) {
      this.buffer += text
      return this.flush(true)
    }
    const at = this.now()
    if (!this.buffer) this.startAt = at
    if (this.lastCharAt !== null) this.maxGap = Math.max(this.maxGap, at - this.lastCharAt)
    this.lastCharAt = at
    this.buffer += text
    if (this.autoSubmit && (this.adaptive || this.timeoutMs > 0)) {
      this.clear()
      this.timer = this.setTimer(() => {
        this.timer = null
        if (this.buffer.length >= this.minLength) this.flush()
      }, this.adaptive ? this.autoDelayMs() : this.timeoutMs)
    }
    return ''
  }

  flush(forceBurst = false): string {
    this.clear()
    const burst = forceBurst || this.isBurst
    const code = normalizeBarcodeInput(this.buffer)
    this.lastLength = code.length
    this.lastAvgGapMs = this.lastCharAt !== null && this.startAt !== null
      ? Math.round((this.lastCharAt - this.startAt) / Math.max(1, Math.max(1, code.length) - 1))
      : 0
    const at = this.now()
    if (this.dedupeMs > 0 && code === this.lastCode && at - this.lastAt < this.dedupeMs) {
      this.startAt = null
      this.lastCharAt = null
      this.maxGap = 0
      this.buffer = ''
      return ''
    }
    this.startAt = null
    this.lastCharAt = null
    this.maxGap = 0
    this.buffer = ''
    if (code.length < this.minLength) return ''
    this.lastCode = code
    this.lastAt = at
    if (!this.adaptive || burst) this.onScan(code, burst)
    return code
  }

  reset(): void {
    this.clear()
    this.buffer = ''
    this.startAt = null
    this.lastCharAt = null
    this.maxGap = 0
  }

  clear(): void {
    if (this.timer !== null) {
      this.clearTimer(this.timer)
      this.timer = null
    }
  }

  get current(): string {
    return this.buffer
  }
}
