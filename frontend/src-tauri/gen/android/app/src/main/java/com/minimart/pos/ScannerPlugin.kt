package com.minimart.pos

import android.app.Activity
import android.graphics.BitmapFactory
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.google.zxing.BinaryBitmap
import com.google.zxing.MultiFormatReader
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.common.HybridBinarizer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import android.util.Base64

@InvokeArg
internal class DecodeBarcodeArgs {
    lateinit var imageBase64: String
}

@TauriPlugin
class ScannerPlugin(private val activity: Activity) : Plugin(activity) {
    private val io = CoroutineScope(Dispatchers.IO)

    @Command
    fun decodeBarcode(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(DecodeBarcodeArgs::class.java)
        } catch (e: Exception) {
            invoke.reject("Invalid image argument")
            return
        }
        io.launch {
            try {
                val raw = args.imageBase64.substringAfter(',')
                val bytes = Base64.decode(raw, Base64.NO_WRAP)
                val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
                    ?: throw IllegalArgumentException("Cannot decode image frame")
                val width = bitmap.width
                val height = bitmap.height
                val pixels = IntArray(width * height)
                bitmap.getPixels(pixels, 0, width, 0, 0, width, height)
                bitmap.recycle()
                val source = RGBLuminanceSource(width, height, pixels)
                val result = MultiFormatReader().decode(BinaryBitmap(HybridBinarizer(source)))
                val out = JSObject()
                out.put("code", result.text)
                out.put("format", result.barcodeFormat.name)
                invoke.resolve(out)
            } catch (e: Exception) {
                invoke.reject("NO_BARCODE")
            }
        }
    }
}
