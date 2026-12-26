import { Component, type ErrorInfo, type ReactNode } from 'react'
import { AlertTriangle } from 'lucide-react'
import { api } from '@/lib/api'
import { clearSession } from '@/lib/auth'
import { isDesktopShell, recordDiagnostic } from '@/lib/tauri'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'

type Props = {
  section?: string
  children: ReactNode
}

type State = {
  error: Error | null
}

function goToLogin() {
  clearSession()
  if (isDesktopShell()) {
    window.location.hash = '#/login'
    window.location.reload()
  } else {
    window.location.href = '/login'
  }
}

export function BootstrapFailure({ message }: { message: string }) {
  return (
    <main className="min-h-screen bg-background p-6 text-foreground">
      <div className="mx-auto flex min-h-[calc(100vh-3rem)] max-w-2xl items-center justify-center">
        <Card className="w-full border-destructive/50">
          <CardHeader>
            <CardTitle className="flex items-center gap-2 text-destructive">
              <AlertTriangle className="size-5" />
              Desktop startup failed
            </CardTitle>
            <CardDescription>
              The local API could not be initialized. Check diagnostics.log in the application data folder.
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-4">
            <pre className="max-h-64 overflow-auto whitespace-pre-wrap rounded bg-muted p-3 text-xs text-foreground">{message}</pre>
            <Button onClick={() => window.location.reload()}>Retry</Button>
          </CardContent>
        </Card>
      </div>
    </main>
  )
}

export class AppErrorBoundary extends Component<Props, State> {
  state: State = { error: null }

  static getDerivedStateFromError(error: Error): State {
    return { error }
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    recordDiagnostic(
      'react-error',
      `${this.props.section || 'Application'} render error: ${error.message}`,
      `${window.location.href} | baseURL=${api.defaults.baseURL} | ${info.componentStack || ''}`.slice(0, 1800),
    )
  }

  render() {
    const { error } = this.state
    if (!error) return this.props.children
    return (
      <main className="min-h-screen bg-background p-6 text-foreground">
        <div className="mx-auto flex min-h-[calc(100vh-3rem)] max-w-2xl items-center justify-center">
          <Card className="w-full border-destructive/50">
            <CardHeader>
              <CardTitle className="flex items-center gap-2 text-destructive">
                <AlertTriangle className="size-5" />
                {this.props.section || 'Application'} encountered an error
              </CardTitle>
              <CardDescription>
                The screen was kept visible so you can recover or inspect diagnostics.log in the application data folder.
              </CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <pre className="max-h-64 overflow-auto whitespace-pre-wrap rounded bg-muted p-3 text-xs text-foreground">
                {error.message}
                {error.stack ? `\n\n${error.stack}` : ''}
              </pre>
              <div className="flex flex-wrap gap-2">
                <Button onClick={() => window.location.reload()}>Retry</Button>
                <Button variant="outline" onClick={goToLogin}>Back to login</Button>
              </div>
            </CardContent>
          </Card>
        </div>
      </main>
    )
  }
}
