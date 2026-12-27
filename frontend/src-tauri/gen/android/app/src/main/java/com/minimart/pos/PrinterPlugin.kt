package com.minimart.pos

import android.Manifest
import android.app.Activity
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothClass
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothSocket
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.util.Log
import androidx.core.content.ContextCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.IOException
import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

private val SPP_UUID: UUID = UUID.fromString("00001101-0000-1000-8000-00805F9B34FB")
private const val CONNECT_TIMEOUT_SECONDS = 8L
private const val RFCOMM_CHANNEL = 1
private const val LOG_TAG = "MiniMartPrinter"

@InvokeArg
internal class PrinterAddressArgs {
    lateinit var address: String
}

@InvokeArg
internal class PrintEscPosArgs {
    lateinit var address: String
    lateinit var payloadBase64: String
}

@TauriPlugin(
    permissions = [
        Permission(
            strings = [Manifest.permission.BLUETOOTH_CONNECT, Manifest.permission.BLUETOOTH_SCAN],
            alias = "bluetoothConnect"
        )
    ]
)
class PrinterPlugin(private val activity: Activity) : Plugin(activity) {
    private val io = Executors.newSingleThreadExecutor()
    private val connectExecutor = Executors.newCachedThreadPool()
    private var socket: BluetoothSocket? = null
    private var connectedAddress: String? = null
    private var connectionStrategy: String? = null
    private var lastPrintError: String = ""
    private var pendingPermissionInvoke: Invoke? = null
    private var pendingPermissionAction: (() -> Unit)? = null

    private fun hasConnectPermission(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return true
        return ContextCompat.checkSelfPermission(activity, Manifest.permission.BLUETOOTH_CONNECT) == PackageManager.PERMISSION_GRANTED
    }

    private fun withPermission(invoke: Invoke, onGranted: () -> Unit) {
        if (hasConnectPermission()) {
            onGranted()
            return
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            invoke.reject("BLUETOOTH_PERMISSION_DENIED: Android Bluetooth permission is not granted")
            return
        }
        pendingPermissionInvoke?.reject("BLUETOOTH_PERMISSION_DENIED: cancelled by a newer permission request")
        pendingPermissionInvoke = invoke
        pendingPermissionAction = onGranted
        requestPermissionForAlias("bluetoothConnect", invoke, "bluetoothPermissionCallback")
    }

    @PermissionCallback
    fun bluetoothPermissionCallback(invoke: Invoke) {
        val pending = pendingPermissionInvoke
        val action = pendingPermissionAction
        pendingPermissionInvoke = null
        pendingPermissionAction = null
        if (pending == null || action == null) return
        if (hasConnectPermission()) {
            action()
        } else {
            pending.reject("BLUETOOTH_PERMISSION_DENIED: grant Nearby Devices / Bluetooth Connect permission in Android Settings, then tap Refresh")
        }
    }

    @Command
    fun requestBluetoothPermissions(invoke: Invoke) {
        withPermission(invoke, {
            val result = JSObject()
            result.put("granted", true)
            result.put("message", "Bluetooth connect permission granted")
            invoke.resolve(result)
        })
    }

    @Command
    fun enableBluetooth(invoke: Invoke) {
        val adapter = BluetoothAdapter.getDefaultAdapter()
        if (adapter == null) {
            invoke.reject("Bluetooth hardware is not available on this device")
            return
        }
        if (adapter.isEnabled) {
            val result = JSObject()
            result.put("enabled", true)
            result.put("message", "Bluetooth is already on")
            invoke.resolve(result)
            return
        }
        activity.startActivity(Intent(BluetoothAdapter.ACTION_REQUEST_ENABLE))
        val result = JSObject()
        result.put("requested", true)
        result.put("message", "Bluetooth enable request sent. Tap Refresh after turning Bluetooth on.")
        invoke.resolve(result)
    }

    @Command
    fun listBluetoothDevices(invoke: Invoke) {
        withPermission(invoke, {
            io.execute {
                try {
                    val result = JSObject()
                    val devices = JSArray()
                    val adapter = BluetoothAdapter.getDefaultAdapter()
                    if (adapter == null) {
                        result.put("supported", false)
                        result.put("enabled", false)
                        result.put("devices", devices)
                        result.put("message", "Bluetooth hardware is not available on this device")
                        invoke.resolve(result)
                        return@execute
                    }
                    if (!adapter.isEnabled) {
                        result.put("supported", true)
                        result.put("enabled", false)
                        result.put("devices", devices)
                        result.put("message", "Bluetooth is turned off. Enable Bluetooth in Android Settings, then tap Refresh.")
                        invoke.resolve(result)
                        return@execute
                    }
                    @Suppress("MissingPermission")
                    val bonded = adapter.bondedDevices
                    for (device in bonded) {
                        val item = JSObject()
                        item.put("name", device.name ?: "")
                        item.put("address", device.address ?: "")
                        item.put("bonded", true)
                        @Suppress("MissingPermission")
                        val btClass: BluetoothClass? = try { device.bluetoothClass } catch (_: Exception) { null }
                        item.put("deviceClass", btClass?.deviceClass ?: 0)
                        item.put("majorDeviceClass", btClass?.majorDeviceClass ?: 0)
                        devices.put(item)
                    }
                    result.put("supported", true)
                    result.put("enabled", true)
                    result.put("devices", devices)
                    result.put("message", if (devices.length() == 0) "No bonded Bluetooth devices found. Pair your printer in Android Bluetooth settings first." else "Found ${devices.length()} bonded Bluetooth device(s).")
                    invoke.resolve(result)
                } catch (e: Exception) {
                    invoke.reject("Bluetooth device listing failed: ${e.message ?: "unknown error"}")
                }
            }
        })
    }

    @Command
    fun printerConnectionStatus(invoke: Invoke) {
        val current = socket
        val result = JSObject()
        val connected = current != null && current.isConnected
        result.put("connected", connected)
        result.put("address", connectedAddress ?: "")
        result.put("transport", if (connected) "android-bluetooth-spp:$connectedAddress" else "")
        result.put("strategy", if (connected) (connectionStrategy ?: "SPP") else "")
        result.put("lastPrintError", lastPrintError)
        invoke.resolve(result)
    }

    @Command
    fun connectPrinter(invoke: Invoke) {
        withPermission(invoke, {
            val args = try {
                invoke.parseArgs(PrinterAddressArgs::class.java)
            } catch (e: Exception) {
                invoke.reject("Invalid printer address: ${e.message ?: "unknown error"}")
                return@withPermission
            }
            val address = args.address.trim()
            if (address.isEmpty()) {
                invoke.reject("Bluetooth printer address is required")
                return@withPermission
            }
            io.execute {
                try {
                    openSocket(address)
                    val result = JSObject()
                    result.put("ok", true)
                    result.put("connected", true)
                    result.put("address", address)
                    result.put("transport", "android-bluetooth-spp:$address")
                    result.put("strategy", connectionStrategy ?: "SPP")
                    invoke.resolve(result)
                } catch (e: Exception) {
                    closeSocket()
                    val message = e.message ?: describeError(e)
                    lastPrintError = message
                    Log.e(LOG_TAG, "connect_error address=$address error=$message")
                    invoke.reject("Bluetooth SPP connection failed for $address: $message")
                }
            }
        })
    }

    @Command
    fun disconnectPrinter(invoke: Invoke) {
        closeSocket()
        val result = JSObject()
        result.put("ok", true)
        result.put("connected", false)
        invoke.resolve(result)
    }

    @Command
    fun printEscPos(invoke: Invoke) {
        withPermission(invoke, {
            val args = try {
                invoke.parseArgs(PrintEscPosArgs::class.java)
            } catch (e: Exception) {
                invoke.reject("Invalid print arguments: ${e.message ?: "unknown error"}")
                return@withPermission
            }
            val address = args.address.trim()
            if (address.isEmpty()) {
                invoke.reject("Bluetooth printer address is required")
                return@withPermission
            }
            val payload = try {
                android.util.Base64.decode(args.payloadBase64, android.util.Base64.DEFAULT)
            } catch (e: Exception) {
                invoke.reject("Invalid ESC/POS payload base64: ${e.message ?: "unknown error"}")
                return@withPermission
            }
            io.execute {
                Log.d(LOG_TAG, "print_start address=$address bytes=${payload.size}")
                var lastError = ""
                for (attempt in 0..2) {
                    try {
                        val active = socket
                        if (active == null || !active.isConnected || connectedAddress != address) {
                            closeSocket()
                            openSocket(address, attempt)
                        }
                        val current = socket ?: throw IOException("Bluetooth socket is not open")
                        if (!current.isConnected) throw IOException("Bluetooth socket disconnected before printing")
                        val out = try {
                            current.outputStream
                                ?: throw IOException("No output stream returned by Bluetooth socket")
                        } catch (e: Exception) {
                            throw IOException("Failed to open SPP output stream: ${describeError(e)}")
                        }
                        var written = 0
                        try {
                            while (written < payload.size) {
                                val chunk = minOf(4096, payload.size - written)
                                out.write(payload, written, chunk)
                                written += chunk
                            }
                        } catch (e: Exception) {
                            val message = if (isConnectionLoss(e)) {
                                "Printer connection lost during printing after $written/${payload.size} bytes"
                            } else {
                                "Failed to write printer data after $written/${payload.size} bytes: ${describeError(e)}"
                            }
                            throw IOException(message)
                        }
                        try {
                            out.flush()
                        } catch (e: Exception) {
                            throw IOException("Failed to flush printer data after $written bytes: ${describeError(e)}")
                        }
                        Thread.sleep(150)
                        Log.d(LOG_TAG, "print_ok address=$address bytes=$written strategy=$connectionStrategy attempt=${attempt + 1}")
                        lastPrintError = ""
                        val result = JSObject()
                        result.put("ok", true)
                        result.put("transport", "android-bluetooth-spp:$address")
                        result.put("strategy", connectionStrategy ?: "SPP")
                        result.put("bytes", written)
                        invoke.resolve(result)
                        return@execute
                    } catch (e: Exception) {
                        lastError = e.message ?: describeError(e)
                        Log.w(LOG_TAG, "print_attempt_failed address=$address attempt=${attempt + 1} strategy=$connectionStrategy error=$lastError")
                        lastPrintError = lastError
                        closeSocket()
                    }
                }
                val message = "Bluetooth ESC/POS print failed for $address after 3 attempts: ${lastError.ifBlank { "unknown error" }}"
                lastPrintError = message
                Log.e(LOG_TAG, "print_error $message")
                invoke.reject(message)
            }
        })
    }

    @Synchronized
    private fun closeSocket() {
        try { socket?.close() } catch (_: Exception) { }
        socket = null
        connectedAddress = null
        connectionStrategy = null
    }

    @Synchronized
    private fun openSocket(address: String, startIndex: Int = 0) {
        val adapter = adapterOrErrorOrThrow()
        @Suppress("MissingPermission")
        val device: BluetoothDevice = adapter.getRemoteDevice(address)
        val all = listOf(
            "SPP UUID" to {
                @Suppress("MissingPermission")
                device.createRfcommSocketToServiceRecord(SPP_UUID)
            },
            "RFCOMM channel $RFCOMM_CHANNEL" to {
                @Suppress("MissingPermission")
                device.javaClass.getMethod("createRfcommSocket", Int::class.javaPrimitiveType)
                    .invoke(device, RFCOMM_CHANNEL) as BluetoothSocket
            },
            "insecure SPP UUID" to {
                @Suppress("MissingPermission")
                device.createInsecureRfcommSocketToServiceRecord(SPP_UUID)
            },
            "insecure RFCOMM channel $RFCOMM_CHANNEL" to {
                @Suppress("MissingPermission")
                device.javaClass.getMethod("createInsecureRfcommSocket", Int::class.javaPrimitiveType)
                    .invoke(device, RFCOMM_CHANNEL) as BluetoothSocket
            }
        )
        val bluegiga = address.uppercase().startsWith("00:12:5B")
        val order = if (bluegiga) listOf(1, 0, 3, 2) else listOf(0, 1, 2, 3)
        val ordered = (startIndex until startIndex + order.size).map { order[it % order.size] }
        val failures = mutableListOf<String>()
        Log.d(LOG_TAG, "connect_start address=$address preferred=${all[ordered[0]].first}")
        for (index in ordered) {
            val (label, factory) = all[index]
            @Suppress("MissingPermission")
            adapter.cancelDiscovery()
            val candidate = try {
                factory()
            } catch (e: Exception) {
                val message = "$label: ${describeError(e)}"
                failures.add(message)
                Log.w(LOG_TAG, "connect_factory_failed $message")
                continue
            } ?: run {
                failures.add("$label: null socket")
                continue
            }
            var future: java.util.concurrent.Future<*>? = null
            try {
                future = connectExecutor.submit { candidate.connect() }
                future.get(CONNECT_TIMEOUT_SECONDS, TimeUnit.SECONDS)
                if (!candidate.isConnected) throw IOException("socket closed immediately after connect")
                val out = candidate.outputStream
                    ?: throw IOException("SPP output stream is unavailable")
                out.flush()
                socket = candidate
                connectedAddress = address
                connectionStrategy = label
                Log.d(LOG_TAG, "connect_ok address=$address strategy=$label")
                return
            } catch (e: TimeoutException) {
                future?.cancel(true)
                try { candidate.close() } catch (_: Exception) { }
                failures.add("$label: timed out after ${CONNECT_TIMEOUT_SECONDS}s")
                Log.w(LOG_TAG, "connect_timeout strategy=$label")
            } catch (e: Exception) {
                future?.cancel(true)
                try { candidate.close() } catch (_: Exception) { }
                failures.add("$label: ${describeError(e)}")
                Log.w(LOG_TAG, "connect_failed strategy=$label error=${describeError(e)}")
            }
        }
        throw IOException("Bluetooth SPP connection failed for $address after ${ordered.size} strategies (${failures.joinToString("; ")})")
    }

    private fun describeError(error: Throwable): String {
        val parts = mutableListOf<String>()
        var current: Throwable? = error
        while (current != null && parts.size < 4) {
            parts.add("${current.javaClass.simpleName}: ${current.message ?: "no message"}")
            current = current.cause
        }
        return parts.joinToString(" -> ")
    }

    private fun isConnectionLoss(error: Throwable): Boolean {
        val text = describeError(error).lowercase()
        return listOf("broken pipe", "connection reset", "socket closed", "not connected", "transport endpoint", "connection aborted")
            .any { text.contains(it) }
    }

    private fun adapterOrErrorOrThrow(): BluetoothAdapter {
        val adapter = BluetoothAdapter.getDefaultAdapter()
            ?: throw IOException("Bluetooth hardware is not available on this device")
        if (!adapter.isEnabled) throw IOException("Bluetooth is turned off")
        return adapter
    }
}
