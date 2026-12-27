import { chromium } from 'playwright-core'

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
const cdpUrl = process.env.CDP_URL || 'http://127.0.0.1:9222'

let browser = null
for (let attempt = 0; attempt < 60; attempt++) {
  try {
    browser = await chromium.connectOverCDP(cdpUrl)
    break
  } catch {
    await sleep(500)
  }
}
if (!browser) throw new Error(`Could not connect to WebView2 CDP at ${cdpUrl}`)

const context = browser.contexts()[0]
const page = context.pages()[0] || await context.newPage()

page.on('console', (msg) => {
  console.log(`[console.${msg.type()}] ${msg.text()}`)
})
page.on('pageerror', (err) => {
  console.log(`[pageerror] ${err.stack || err.message}`)
})
page.on('requestfailed', (req) => {
  console.log(`[requestfailed] ${req.method()} ${req.url()} ${req.failure()?.errorText || ''}`)
})
page.on('response', async (res) => {
  if (!res.url().includes('/api/v1')) return
  let body = ''
  try { body = (await res.text()).slice(0, 500) } catch {}
  console.log(`[api ${res.status()}] ${res.request().method()} ${res.url()} content-type=${res.headers()['content-type'] || ''} body=${body}`)
})

await page.waitForSelector('#email', { timeout: 30000 })
console.log('[before]', JSON.stringify(await page.evaluate(async () => {
  let bootstrap = null
  let bootstrapError = null
  try {
    bootstrap = await window.__TAURI_INTERNALS__.invoke('desktop_bootstrap')
  } catch (e) {
    bootstrapError = String(e)
  }
  return {
    url: location.href,
    protocol: location.protocol,
    desktopApiUrl: window.desktop?.apiUrl ?? null,
    bootstrap,
    bootstrapError,
    localStorage: { ...localStorage },
  }
})))

await page.fill('#email', 'admin@gmail.com')
await page.fill('#password', 'asdffdsa')
await page.click('button[type="submit"]')
await sleep(6000)

console.log('[after]', JSON.stringify(await page.evaluate(() => ({
  url: location.href,
  bodyText: document.body.innerText.slice(0, 4000),
  rootHtmlLength: document.getElementById('root')?.innerHTML.length ?? -1,
  localStorage: { ...localStorage },
}))))
await page.screenshot({ path: process.env.SCREENSHOT_PATH || 'diagnose-after-login.png', fullPage: false })
await browser.close()
console.log('[done]')
