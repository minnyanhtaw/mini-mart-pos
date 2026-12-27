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
                    invoke.reject("Bluetooth SPP connection failed for $address: ${e.message ?: "unknown error"}")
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
                var lastError: Exception? = null
                for (attempt in 1..2) {
                    try {
                        val active = socket
                        if (active == null || !active.isConnected || connectedAddress != address) {
                            closeSocket()
                            openSocket(address)
                        }
                        val out = socket?.outputStream ?: throw IOException("Bluetooth SPP output stream is unavailable")
                        out.write(payload)
                        out.flush()
                        Thread.sleep(120)
                        val result = JSObject()
                        result.put("ok", true)
                        result.put("transport", "android-bluetooth-spp:$address")
                        result.put("strategy", connectionStrategy ?: "SPP")
                        result.put("bytes", payload.size)
                        invoke.resolve(result)
                        return@execute
                    } catch (e: Exception) {
                        lastError = e
                        closeSocket()
                    }
                }
                val cause = lastError?.cause ?: lastError
                invoke.reject("Bluetooth ESC/POS print failed for $address after 2 attempts: ${cause?.message ?: "unknown error"}")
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
    private fun openSocket(address: String) {
        val adapter = adapterOrErrorOrThrow()
        @Suppress("MissingPermission")
        val device: BluetoothDevice = adapter.getRemoteDevice(address)
        val strategies = listOf(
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
        val failures = mutableListOf<String>()
        for ((label, factory) in strategies) {
            @Suppress("MissingPermission")
            adapter.cancelDiscovery()
            val candidate = try {
                factory()
            } catch (e: Exception) {
                val cause = e.cause ?: e
                failures.add("$label: ${cause.message ?: "unavailable"}")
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
                return
            } catch (e: TimeoutException) {
                future?.cancel(true)
                try { candidate.close() } catch (_: Exception) { }
                failures.add("$label: timed out after ${CONNECT_TIMEOUT_SECONDS}s")
            } catch (e: Exception) {
                future?.cancel(true)
                try { candidate.close() } catch (_: Exception) { }
                val cause = e.cause ?: e
                failures.add("$label: ${cause.message ?: "connection failed"}")
            }
        }
        throw IOException("Bluetooth SPP connection failed for $address after ${strategies.size} attempts (${failures.joinToString("; ")})")
    }

    private fun adapterOrErrorOrThrow(): BluetoothAdapter {
        val adapter = BluetoothAdapter.getDefaultAdapter()
            ?: throw IOException("Bluetooth hardware is not available on this device")
        if (!adapter.isEnabled) throw IOException("Bluetooth is turned off")
        return adapter
    }
}
