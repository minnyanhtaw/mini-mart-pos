import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
import App from './App.tsx'
import { initDesktopApi } from './lib/api'
import { initTheme } from './lib/theme'

initTheme()

async function bootstrap() {
  try {
    await initDesktopApi()
  } catch (err) {
    console.error('Desktop API bootstrap failed, falling back to configured base URL', err)
  }

  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  )
}

void bootstrap()
