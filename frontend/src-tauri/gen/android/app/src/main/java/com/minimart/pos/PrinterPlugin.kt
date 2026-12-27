package com.minimart.pos

import android.Manifest
import android.app.Activity
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.content.ContextCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import java.util.UUID

private val SPP_UUID: UUID = UUID.fromString("00001101-0000-1000-8000-00805F9B34FB")
private const val REQUEST_BLUETOOTH_CONNECT = 4201

@InvokeArg
internal class PrintEscPosArgs {
    lateinit var address: String
    lateinit var payloadBase64: String
}

@TauriPlugin
class PrinterPlugin(private val activity: Activity) : Plugin(activity) {
    private val io = CoroutineScope(Dispatchers.IO)

    private fun connectPermissionGranted(): Boolean {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            ContextCompat.checkSelfPermission(activity, Manifest.permission.BLUETOOTH_CONNECT) == PackageManager.PERMISSION_GRANTED
        } else {
            true
        }
    }

    private fun requestConnectPermission(): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && !connectPermissionGranted()) {
            activity.requestPermissions(arrayOf(Manifest.permission.BLUETOOTH_CONNECT), REQUEST_BLUETOOTH_CONNECT)
            return false
        }
        return true
    }

    @Command
    fun listBluetoothDevices(invoke: Invoke) {
        if (!requestConnectPermission()) {
            invoke.reject("BLUETOOTH_PERMISSION_REQUIRED: grant Nearby Devices/Bluetooth Connect permission and retry")
            return
        }
        io.launch {
            try {
                val adapter = BluetoothAdapter.getDefaultAdapter()
                val result = JSObject()
                val devices = mutableListOf<JSObject>()
                if (adapter == null) {
                    result.put("supported", false)
                    result.put("devices", devices)
                    result.put("message", "Bluetooth hardware is not available on this device")
                    invoke.resolve(result)
                    return@launch
                }
                if (!adapter.isEnabled) {
                    result.put("supported", true)
                    result.put("enabled", false)
                    result.put("devices", devices)
                    result.put("message", "Bluetooth is turned off")
                    invoke.resolve(result)
                    return@launch
                }
                @Suppress("MissingPermission")
                val bonded = adapter.bondedDevices
                for (device in bonded) {
                    val item = JSObject()
                    item.put("name", device.name ?: "")
                    item.put("address", device.address ?: "")
                    item.put("bonded", true)
                    devices.add(item)
                }
                result.put("supported", true)
                result.put("enabled", true)
                result.put("devices", devices)
                invoke.resolve(result)
            } catch (e: Exception) {
                invoke.reject("Bluetooth device listing failed: ${e.message ?: "unknown error"}")
            }
        }
    }

    @Command
    fun printEscPos(invoke: Invoke) {
        if (!requestConnectPermission()) {
            invoke.reject("BLUETOOTH_PERMISSION_REQUIRED: grant Nearby Devices/Bluetooth Connect permission and retry")
            return
        }
        val args = try {
            invoke.parseArgs(PrintEscPosArgs::class.java)
        } catch (e: Exception) {
            invoke.reject("Invalid print arguments: ${e.message ?: "unknown error"}")
            return
        }
        val address = args.address.trim()
        if (address.isEmpty()) {
            invoke.reject("Bluetooth printer address is required")
            return
        }
        val payload = try {
            android.util.Base64.decode(args.payloadBase64, android.util.Base64.DEFAULT)
        } catch (e: Exception) {
            invoke.reject("Invalid ESC/POS payload base64: ${e.message ?: "unknown error"}")
            return
        }
        io.launch {
            var socket: android.bluetooth.BluetoothSocket? = null
            try {
                val adapter = BluetoothAdapter.getDefaultAdapter()
                    ?: throw IllegalStateException("Bluetooth hardware is not available")
                if (!adapter.isEnabled) throw IllegalStateException("Bluetooth is turned off")
                @Suppress("MissingPermission")
                val device: BluetoothDevice = adapter.getRemoteDevice(address)
                @Suppress("MissingPermission")
                adapter.cancelDiscovery()
                @Suppress("MissingPermission")
                socket = device.createRfcommSocketToServiceRecord(SPP_UUID)
                socket.connect()
                val stream = socket.outputStream
                stream.write(payload)
                stream.flush()
                try { Thread.sleep(200) } catch (_: InterruptedException) { }
                val result = JSObject()
                result.put("ok", true)
                result.put("transport", "android-bluetooth-spp:$address")
                result.put("bytes", payload.size)
                invoke.resolve(result)
            } catch (e: Exception) {
                invoke.reject("Bluetooth ESC/POS print failed for $address: ${e.message ?: "unknown error"}")
            } finally {
                try { socket?.close() } catch (_: Exception) { }
            }
        }
    }
}
