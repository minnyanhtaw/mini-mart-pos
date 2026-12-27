import { isTauri, tauriInvoke } from './tauri'

export type BackupEntry = {
  name: string
  path: string
  sizeBytes: number
  modifiedAt: string
}

export const backupService = {
  isNative(): boolean {
    return isTauri()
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
    await tauriInvoke<void>('restore_database', { backupPath: path })
  },
}
