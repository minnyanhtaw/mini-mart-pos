import { isDesktopTauri, isTauri, tauriInvoke } from './tauri'

export type BackupEntry = {
  name: string
  path: string
  sizeBytes: number
  modifiedAt: string
  kind: 'internal' | 'export' | 'safety'
  format: 'sqlite' | 'zip'
}

export type BackupSummary = {
  path: string
  sizeBytes: number
  createdAt: string
  sourcePlatform: string
  schemaVersion: number
  mediaFiles: number
  tableCounts: Record<string, number>
}

export type RestoreSummary = {
  createdAt: string
  sourcePlatform: string
  mediaRestored: number
  safetyBackup: string
  tableCounts: Record<string, number>
}

export type ExportOutcome =
  | { cancelled: true }
  | { cancelled: false; path?: string; uri?: string; bytes: number }

export type ImportOutcome =
  | { cancelled: true }
  | { cancelled: false; summary: RestoreSummary }

function isAndroidRuntime(): boolean {
  return isTauri() && !isDesktopTauri()
}

function isCancelledError(err: unknown): boolean {
  const message = err instanceof Error ? err.message : String(err ?? '')
  return /cancelled|canceled/i.test(message)
}

export const backupService = {
  isNative(): boolean {
    return isTauri()
  },
  isAndroid(): boolean {
    return isAndroidRuntime()
  },
  async list(): Promise<BackupEntry[]> {
    if (!isTauri()) return []
    return tauriInvoke<BackupEntry[]>('backup_list')
  },
  async create(): Promise<string> {
    if (!isTauri()) throw new Error('Native backups are available in the installed app.')
    return tauriInvoke<string>('backup_database')
  },
  async restore(path: string): Promise<void> {
    if (!isTauri()) throw new Error('Native restore is available in the installed app.')
    await tauriInvoke<unknown>('restore_database', { backupPath: path })
  },
  async exportBackup(): Promise<ExportOutcome> {
    if (!isTauri()) throw new Error('Backup export is available in the installed app.')
    if (isAndroidRuntime()) {
      try {
        const res = await tauriInvoke<{ ok: boolean; uri?: string; bytes: number }>(
          'android_backup_export',
        )
        return { cancelled: false, uri: res.uri, bytes: res.bytes }
      } catch (err) {
        if (isCancelledError(err)) return { cancelled: true }
        throw err
      }
    }
    const { save } = await import('@tauri-apps/plugin-dialog')
    const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19)
    const destination = await save({
      title: 'Export Mini Mart POS Backup',
      defaultPath: `mini-mart-pos-backup-${stamp}.zip`,
      filters: [{ name: 'Mini Mart POS Backup', extensions: ['zip'] }],
      canCreateDirectories: true,
    })
    if (!destination) return { cancelled: true }
    const summary = await tauriInvoke<BackupSummary>('backup_export_zip', {
      destination,
    })
    return { cancelled: false, path: summary.path, bytes: summary.sizeBytes }
  },
  async importBackup(): Promise<ImportOutcome> {
    if (!isTauri()) throw new Error('Backup import is available in the installed app.')
    if (isAndroidRuntime()) {
      try {
        const summary = await tauriInvoke<RestoreSummary>('android_backup_import')
        return { cancelled: false, summary }
      } catch (err) {
        if (isCancelledError(err)) return { cancelled: true }
        throw err
      }
    }
    const { open } = await import('@tauri-apps/plugin-dialog')
    const source = await open({
      title: 'Import Mini Mart POS Backup',
      multiple: false,
      directory: false,
      filters: [
        { name: 'Mini Mart POS Backup', extensions: ['zip', 'sqlite'] },
      ],
    })
    if (typeof source !== 'string') return { cancelled: true }
    const confirmed = window.confirm(
      `Restore "${source.split(/[\\/]/).pop() || source}"?\n\nThis replaces all current business data (products, stock, sales, customers, settings and images). An automatic safety backup will be created first. Continue?`,
    )
    if (!confirmed) return { cancelled: true }
    if (source.toLowerCase().endsWith('.zip')) {
      const summary = await tauriInvoke<RestoreSummary>('backup_import_zip', {
        sourcePath: source,
      })
      return { cancelled: false, summary }
    }
    await tauriInvoke<unknown>('restore_database', { backupPath: source })
    return {
      cancelled: false,
      summary: {
        createdAt: '',
        sourcePlatform: '',
        mediaRestored: 0,
        safetyBackup: '',
        tableCounts: {},
      },
    }
  },
}
