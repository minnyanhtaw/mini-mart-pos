package com.minimart.pos

import android.app.Activity
import android.content.Intent
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.IOException
import java.util.concurrent.Executors

@InvokeArg
internal class ExportBackupArgs {
    lateinit var sourcePath: String
    var suggestedName: String? = null
}

@InvokeArg
internal class ImportBackupArgs {
    lateinit var targetPath: String
}

@TauriPlugin
class BackupPlugin(private val activity: Activity) : Plugin(activity) {
    private val io = Executors.newSingleThreadExecutor()
    private var pendingExportSource: String? = null
    private var pendingImportTarget: String? = null

    @Command
    fun exportBackup(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(ExportBackupArgs::class.java)
        } catch (e: Exception) {
            invoke.reject("Invalid backup export arguments: ${e.message ?: "unknown error"}")
            return
        }
        val source = File(args.sourcePath)
        if (!source.isFile) {
            invoke.reject("Backup archive is not ready: ${args.sourcePath}")
            return
        }
        pendingExportSource = args.sourcePath
        val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "application/zip"
            putExtra(Intent.EXTRA_TITLE, args.suggestedName ?: defaultExportName())
            addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
        }
        startActivityForResult(invoke, intent, "onExportBackupResult")
    }

    @ActivityCallback
    fun onExportBackupResult(invoke: Invoke, result: ActivityResult) {
        val source = pendingExportSource
        pendingExportSource = null
        val uri = if (result.resultCode == Activity.RESULT_OK) result.data?.data else null
        if (source == null || uri == null) {
            invoke.reject("Backup export was cancelled")
            return
        }
        io.execute {
            try {
                val input = FileInputStream(File(source))
                var bytes = 0L
                input.use { src ->
                    val out = activity.contentResolver.openOutputStream(uri, "wt")
                        ?: throw IOException("Unable to open selected document for writing")
                    out.use { dest ->
                        val buffer = ByteArray(65536)
                        while (true) {
                            val read = src.read(buffer)
                            if (read <= 0) break
                            dest.write(buffer, 0, read)
                            bytes += read
                        }
                        dest.flush()
                    }
                }
                val res = JSObject()
                res.put("ok", true)
                res.put("uri", uri.toString())
                res.put("bytes", bytes)
                invoke.resolve(res)
            } catch (e: Exception) {
                invoke.reject("Backup export failed: ${e.message ?: "unknown error"}")
            }
        }
    }

    @Command
    fun importBackup(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(ImportBackupArgs::class.java)
        } catch (e: Exception) {
            invoke.reject("Invalid backup import arguments: ${e.message ?: "unknown error"}")
            return
        }
        pendingImportTarget = args.targetPath
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(
                Intent.EXTRA_MIME_TYPES,
                arrayOf("application/zip", "application/x-zip-compressed", "application/octet-stream")
            )
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
        }
        startActivityForResult(invoke, intent, "onImportBackupResult")
    }

    @ActivityCallback
    fun onImportBackupResult(invoke: Invoke, result: ActivityResult) {
        val target = pendingImportTarget
        pendingImportTarget = null
        val uri = if (result.resultCode == Activity.RESULT_OK) result.data?.data else null
        if (target == null || uri == null) {
            invoke.reject("Backup import was cancelled")
            return
        }
        io.execute {
            try {
                val dest = File(target)
                dest.parentFile?.mkdirs()
                var bytes = 0L
                val input = activity.contentResolver.openInputStream(uri)
                    ?: throw IOException("Unable to open selected document for reading")
                input.use { src ->
                    val out = FileOutputStream(dest, false)
                    out.use { sink ->
                        val buffer = ByteArray(65536)
                        while (true) {
                            val read = src.read(buffer)
                            if (read <= 0) break
                            sink.write(buffer, 0, read)
                            bytes += read
                        }
                        sink.flush()
                    }
                }
                val res = JSObject()
                res.put("ok", true)
                res.put("uri", uri.toString())
                res.put("bytes", bytes)
                invoke.resolve(res)
            } catch (e: Exception) {
                invoke.reject("Backup import failed: ${e.message ?: "unknown error"}")
            }
        }
    }

    private fun defaultExportName(): String {
        val stamp = java.text.SimpleDateFormat("yyyyMMdd-HHmmss", java.util.Locale.US)
            .format(java.util.Date())
        return "mini-mart-pos-backup-$stamp.zip"
    }
}
