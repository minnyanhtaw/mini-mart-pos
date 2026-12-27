import test from 'node:test'
import assert from 'node:assert/strict'
import { BarcodeWedge } from '../src/lib/barcode-wedge.ts'

function runTimers(timers: { id: number; fn: () => void; at: number; ms: number }[], now: number) {
  for (let i = timers.length - 1; i >= 0; i--) {
    if (timers[i].at + timers[i].ms <= now) {
      const due = timers[i]
      timers.splice(i, 1)
      due.fn()
    }
  }
}

test('default auto-submit enabled flushes fast scanner burst without Enter', () => {
  const scans: string[] = []
  const timers: { id: number; fn: () => void; at: number; ms: number }[] = []
  let now = 0
  let nextId = 1
  const wedge = new BarcodeWedge((code) => scans.push(code), {
    adaptive: true,
    minLength: 4,
    dedupeMs: 0,
    now: () => now,
    setTimer: (fn, ms) => { const id = nextId++; timers.push({ id, fn, at: now, ms }); return id },
    clearTimer: (id) => { const i = timers.findIndex((t) => t.id === id); if (i >= 0) timers.splice(i, 1) },
  })
  const runDue = () => runTimers(timers, now)
  for (const c of '123456789012') {
    now += 8
    wedge.pushText(c)
    runDue()
  }
  assert.deepEqual(scans, [])
  now += 250
  runDue()
  assert.deepEqual(scans, ['123456789012'])
})

test('auto-submit disabled does not auto-submit without Enter', () => {
  const scans: string[] = []
  const timers: { id: number; fn: () => void; at: number; ms: number }[] = []
  let now = 0
  let nextId = 1
  const wedge = new BarcodeWedge((code) => scans.push(code), {
    adaptive: true,
    autoSubmit: false,
    minLength: 4,
    dedupeMs: 0,
    now: () => now,
    setTimer: (fn, ms) => { const id = nextId++; timers.push({ id, fn, at: now, ms }); return id },
    clearTimer: (id) => { const i = timers.findIndex((t) => t.id === id); if (i >= 0) timers.splice(i, 1) },
  })
  const runDue = () => runTimers(timers, now)
  for (const c of '123456789012') {
    now += 8
    wedge.pushText(c)
    runDue()
  }
  assert.deepEqual(scans, [])
  now += 1000
  runDue()
  assert.deepEqual(scans, [])
  // Enter still flushes
  wedge.pushText('\r')
  assert.deepEqual(scans, ['123456789012'])
})

test('Enter/CR works when auto-submit is disabled', () => {
  const scans: string[] = []
  const wedge = new BarcodeWedge((code) => scans.push(code), {
    adaptive: true,
    autoSubmit: false,
    minLength: 4,
    dedupeMs: 0,
  })
  wedge.pushText('ABCD')
  wedge.pushText('\r')
  assert.deepEqual(scans, ['ABCD'])
})

test('Enter/CR works when auto-submit is enabled', () => {
  const scans: string[] = []
  const wedge = new BarcodeWedge((code) => scans.push(code), {
    adaptive: true,
    autoSubmit: true,
    minLength: 4,
    dedupeMs: 0,
  })
  wedge.pushText('ABCD')
  wedge.pushText('\n')
  assert.deepEqual(scans, ['ABCD'])
})

test('CR/LF normalization strips line endings', () => {
  const scans: string[] = []
  const wedge = new BarcodeWedge((code) => scans.push(code), {
    autoSubmit: true,
    minLength: 4,
  })
  wedge.pushText('ABCD\r\n')
  assert.deepEqual(scans, ['ABCD'])
  wedge.pushText('\nXYZW\r')
  assert.deepEqual(scans, ['ABCD', 'XYZW'])
})

test('ordinary manual typing is not auto-submitted', () => {
  const scans: string[] = []
  const timers: { id: number; fn: () => void; at: number; ms: number }[] = []
  let now = 0
  let nextId = 1
  const wedge = new BarcodeWedge((code) => scans.push(code), {
    adaptive: true,
    minLength: 4,
    dedupeMs: 0,
    now: () => now,
    setTimer: (fn, ms) => { const id = nextId++; timers.push({ id, fn, at: now, ms }); return id },
    clearTimer: (id) => { const i = timers.findIndex((t) => t.id === id); if (i >= 0) timers.splice(i, 1) },
  })
  const runDue = () => runTimers(timers, now)
  // slow human typing between chars
  for (const c of 'test') {
    now += 500
    wedge.pushText(c)
    runDue()
  }
  assert.deepEqual(scans, [])
  assert.equal(wedge.isBurst, false)
})

test('duplicate scan prevention', () => {
  const scans: string[] = []
  let now = 0
  const wedge = new BarcodeWedge((code) => scans.push(code), {
    adaptive: true,
    minLength: 4,
    dedupeMs: 1200,
    now: () => now,
  })
  wedge.pushText('1234')
  wedge.pushText('\r')
  assert.deepEqual(scans, ['1234'])
  // immediate repeat within dedupe window is discarded
  wedge.pushText('1234')
  wedge.pushText('\r')
  assert.deepEqual(scans, ['1234'])
  now += 1300
  wedge.pushText('1234')
  wedge.pushText('\r')
  assert.deepEqual(scans, ['1234', '1234'])
})

test('last scan length and avg gap are recorded', () => {
  const scans: string[] = []
  const timers: { id: number; fn: () => void; at: number; ms: number }[] = []
  let now = 0
  let nextId = 1
  const wedge = new BarcodeWedge((code) => scans.push(code), {
    adaptive: true,
    minLength: 4,
    dedupeMs: 0,
    now: () => now,
    setTimer: (fn, ms) => { const id = nextId++; timers.push({ id, fn, at: now, ms }); return id },
    clearTimer: (id) => { const i = timers.findIndex((t) => t.id === id); if (i >= 0) timers.splice(i, 1) },
  })
  const runDue = () => runTimers(timers, now)
  for (const c of '1234') {
    now += 8
    wedge.pushText(c)
    runDue()
  }
  assert.equal(wedge.lastScanLength, 0)
  assert.equal(wedge.lastScanAvgGapMs, 0)
  now += 250
  runDue()
  assert.deepEqual(scans, ['1234'])
  assert.equal(wedge.lastScanLength, 4)
  assert.equal(wedge.lastScanAvgGapMs, 8)
})

test('short buffer is discarded', () => {
  const scans: string[] = []
  const wedge = new BarcodeWedge((code) => scans.push(code), { minLength: 4 })
  assert.equal(wedge.pushText('AB\n'), '')
  assert.deepEqual(scans, [])
})

test('flush with forceBurst submits even slow input', () => {
  const scans: string[] = []
  const timers: { id: number; fn: () => void; at: number; ms: number }[] = []
  let now = 0
  let nextId = 1
  const wedge = new BarcodeWedge((code) => scans.push(code), {
    adaptive: true,
    minLength: 4,
    autoSubmit: false,
    now: () => now,
    setTimer: (fn, ms) => { const id = nextId++; timers.push({ id, fn, at: now, ms }); return id },
    clearTimer: (id) => { const i = timers.findIndex((t) => t.id === id); if (i >= 0) timers.splice(i, 1) },
  })
  const runDue = () => runTimers(timers, now)
  now += 700
  wedge.pushText('9')
  now += 700
  wedge.pushText('9')
  now += 700
  wedge.pushText('8')
  now += 700
  wedge.pushText('8')
  runDue()
  assert.equal(wedge.isBurst, false)
  wedge.pushText('\r')
  assert.deepEqual(scans, ['9988'])
})

test('isBurst respects max gap and average gap limits', () => {
  const timers: { id: number; fn: () => void; at: number; ms: number }[] = []
  let now = 0
  let nextId = 1
  const wedge = new BarcodeWedge(() => {}, {
    minLength: 4,
    now: () => now,
    setTimer: (fn, ms) => { const id = nextId++; timers.push({ id, fn, at: now, ms }); return id },
    clearTimer: (id) => { const i = timers.findIndex((t) => t.id === id); if (i >= 0) timers.splice(i, 1) },
  })
  const runDue = () => runTimers(timers, now)

  // fast chars within limits => burst
  for (const c of '1234') {
    now += 8
    wedge.pushText(c)
    runDue()
  }
  assert.equal(wedge.isBurst, true)
  wedge.reset()

  // slow gap exceeding maxGap => not burst
  const slow = new BarcodeWedge(() => {}, {
    minLength: 4,
    now: () => now,
    setTimer: (fn, ms) => { const id = nextId++; timers.push({ id, fn, at: now, ms }); return id },
    clearTimer: (id) => { const i = timers.findIndex((t) => t.id === id); if (i >= 0) timers.splice(i, 1) },
  })
  slow.pushText('1')
  now += 700
  slow.pushText('2')
  slow.pushText('3')
  slow.pushText('4')
  assert.equal(slow.isBurst, false)
})
