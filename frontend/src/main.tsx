import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
import App from './App.tsx'
import { AppErrorBoundary, BootstrapFailure } from './components/common/AppErrorBoundary'
import { initDesktopApi } from './lib/api'
import { initTheme } from './lib/theme'
import { initDesktopZoom } from './lib/zoom'
import { isTauri, recordDiagnostic } from './lib/tauri'

initTheme()

window.addEventListener('error', (event) => {
  recordDiagnostic('window-error', event.message, `${event.filename}:${event.lineno}:${event.colno}`)
})
window.addEventListener('unhandledrejection', (event) => {
  const reason = event.reason
  recordDiagnostic(
    'unhandled-rejection',
    reason instanceof Error ? reason.message : String(reason),
    reason instanceof Error ? reason.stack : undefined,
  )
})

async function bootstrap() {
  const root = createRoot(document.getElementById('root')!)
  try {
    await initDesktopApi()
    initDesktopZoom()
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err)
    recordDiagnostic('bootstrap', 'Desktop API bootstrap failed', message)
    if (isTauri()) {
      root.render(<BootstrapFailure message={message} />)
      return
    }
  }

  root.render(
    <AppErrorBoundary section="Application">
      <StrictMode>
        <App />
      </StrictMode>
    </AppErrorBoundary>,
  )
}

void bootstrap()
