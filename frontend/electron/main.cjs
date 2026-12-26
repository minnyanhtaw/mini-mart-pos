const { app, BrowserWindow, dialog } = require('electron')
const path = require('node:path')
const fs = require('node:fs')
const crypto = require('node:crypto')
const { spawn, spawnSync } = require('node:child_process')

const devUrl = process.env.VITE_DEV_SERVER_URL
const desktopPort = Number(process.env.DESKTOP_PORT || 8765)
const desktopApiBase = process.env.DESKTOP_API_URL || `http://127.0.0.1:${desktopPort}`
const desktopApiUrl = `${desktopApiBase}/api/v1`
const healthUrl = `${desktopApiBase}/up`

const resourcesDir = app.isPackaged
  ? process.resourcesPath
  : path.join(__dirname, '../resources/win')
const phpDir = path.join(resourcesDir, 'php')
const phpExe = path.join(phpDir, process.platform === 'win32' ? 'php.exe' : 'php')
const phpIni = path.join(phpDir, 'php.ini')
const phpExtDir = path.join(phpDir, 'ext')
const backendDir = path.join(resourcesDir, 'backend')
const setupScript = path.join(resourcesDir, 'scripts', 'setup-windows.bat')
const envFile = path.join(app.getPath('userData'), 'desktop-env.json')

let phpServer = null

function desktopEnv() {
  if (fs.existsSync(envFile)) return JSON.parse(fs.readFileSync(envFile, 'utf8'))
  const env = {
    APP_NAME: 'Mini Mart POS',
    APP_ENV: 'local',
    APP_KEY: `base64:${crypto.randomBytes(32).toString('base64')}`,
    APP_DEBUG: 'false',
    APP_URL: desktopApiBase,
    APP_LOCALE: 'en',
    APP_FALLBACK_LOCALE: 'en',
    APP_TIMEZONE: 'UTC',
    DB_CONNECTION: 'sqlite',
    DB_DATABASE: path.join(app.getPath('userData'), 'database', 'database.sqlite').replace(/\\/g, '/'),
    FILESYSTEM_DISK: 'public',
    SESSION_DRIVER: 'database',
    CACHE_STORE: 'database',
    QUEUE_CONNECTION: 'database',
    LOG_CHANNEL: 'single',
  }
  fs.writeFileSync(envFile, JSON.stringify(env, null, 2))
  return env
}

async function isBackendReady() {
  try {
    const res = await fetch(healthUrl, { signal: AbortSignal.timeout(1500) })
    return res.ok
  } catch {
    return false
  }
}

function runWindowsSetup(env) {
  return new Promise((resolve, reject) => {
    const child = spawn('cmd.exe', ['/c', setupScript], {
      cwd: process.resourcesPath,
      env: { ...process.env, ...env },
      windowsHide: true,
      stdio: ['ignore', 'pipe', 'pipe'],
    })
    let output = ''
    child.stdout.on('data', (d) => { output += d.toString() })
    child.stderr.on('data', (d) => { output += d.toString() })
    child.on('error', reject)
    child.on('close', (code) => {
      if (code === 0) resolve()
      else reject(new Error(`Setup failed (exit ${code}): ${output.slice(-2000)}`))
    })
  })
}

function phpArgs(args) {
  return ['-n', '-c', phpIni, '-d', `extension_dir=${phpExtDir}`, ...args]
}

function startPhpServer(env) {
  phpServer = spawn(phpExe, phpArgs(['artisan', 'serve', '--host=127.0.0.1', `--port=${desktopPort}`]), {
    cwd: backendDir,
    env: { ...process.env, ...env, PHP_INI_SCAN_DIR: '' },
    windowsHide: true,
    stdio: 'ignore',
  })
  phpServer.on('exit', () => { phpServer = null })
}

function stopPhpServer() {
  if (!phpServer || !phpServer.pid) return
  try {
    spawnSync('taskkill', ['/PID', String(phpServer.pid), '/T', '/F'], { windowsHide: true })
  } catch {
    try { phpServer.kill() } catch {}
  }
  phpServer = null
}

function createStatusWindow() {
  const html = `<body style="font-family:system-ui,sans-serif;display:flex;align-items:center;justify-content:center;height:100vh;margin:0;background:#fafafa;color:#18181b"><div style="text-align:center"><div style="font-size:16px;font-weight:600">Mini Mart POS</div><div style="font-size:13px;margin-top:8px;color:#52525b">Setting up local database...</div></div></body>`
  const win = new BrowserWindow({
    width: 420,
    height: 220,
    frame: false,
    resizable: false,
    icon: path.join(__dirname, 'icon.png'),
    webPreferences: { contextIsolation: true, nodeIntegration: false },
  })
  win.loadURL(`data:text/html;charset=utf-8,${encodeURIComponent(html)}`)
  return win
}

function createWindow() {
  const win = new BrowserWindow({
    width: 1280,
    height: 800,
    icon: path.join(__dirname, 'icon.png'),
    webPreferences: {
      preload: path.join(__dirname, 'preload.cjs'),
      contextIsolation: true,
      nodeIntegration: false,
      additionalArguments: [`--desktop-api-url=${desktopApiUrl}`],
    },
  })

  if (devUrl) {
    win.loadURL(devUrl)
    win.webContents.openDevTools({ mode: 'detach' })
  } else {
    win.loadFile(path.join(__dirname, '../dist/index.html'))
  }
}

async function start() {
  if (app.isPackaged && process.platform === 'win32') {
    const env = desktopEnv()
    if (!(await isBackendReady())) {
      const status = createStatusWindow()
      try {
        await runWindowsSetup(env)
        startPhpServer(env)
        for (let i = 0; i < 60; i++) {
          if (await isBackendReady()) break
          await new Promise((r) => setTimeout(r, 1000))
        }
        if (!(await isBackendReady())) throw new Error('Backend did not become ready after setup')
        createWindow()
        status.close()
      } catch (err) {
        status.close()
        stopPhpServer()
        dialog.showErrorBox('Mini Mart POS setup failed', String(err.message || err))
        app.quit()
      }
      return
    }
  }

  createWindow()
}

app.whenReady().then(() => {
  void start()

  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createWindow()
  })
})

app.on('before-quit', stopPhpServer)

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit()
})
