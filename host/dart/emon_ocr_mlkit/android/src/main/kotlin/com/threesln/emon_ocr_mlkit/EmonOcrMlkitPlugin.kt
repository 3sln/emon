package com.threesln.emon_ocr_mlkit

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Build
import android.os.Handler
import android.os.Looper
import io.flutter.embedding.engine.plugins.FlutterPlugin
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.util.concurrent.Executors

/**
 * ML Kit text recognition as emon's OCR engine on Android (DEVLOG D895, D898, D896). Dart (`MlKitAdapter`) sends one request: the page's PNG, the region to read, the script; this answers
 * blocks, lines (with quads) and words with boxes, confidences and languages, in pixels of the PNG. Nothing here decides what emon needs: kin does that, and the Dart adapter says what this
 * engine is and is not.
 */
class EmonOcrMlkitPlugin : FlutterPlugin, MethodChannel.MethodCallHandler, EventChannel.StreamHandler {
    private lateinit var context: Context
    private lateinit var channel: MethodChannel
    private lateinit var events: EventChannel
    private val main = Handler(Looper.getMainLooper())
    private val worker = Executors.newSingleThreadExecutor()
    private var sink: EventChannel.EventSink? = null
    private val recognizers = Recognizers()
    // The executor owns this slot. Interleaved conversions can evict each other.
    private data class Page(val conversion: String, val id: Int, val bitmap: Bitmap)
    private var page: Page? = null
    private data class FullRead(val conversion: String, val id: Int, val script: String)
    // Keep small readings across page-slot evictions so a repeat can skip decoding and inference.
    private val fullReads = LinkedHashMap<FullRead, Reader.Reading>()
    private lateinit var installer: ModelInstallerApi
    private val scripts by lazy { BuildConfig.EMON_MLKIT_SCRIPTS.split(",").filter { recognizers.present(it) } }

    override fun onAttachedToEngine(binding: FlutterPlugin.FlutterPluginBinding) {
        context = binding.applicationContext
        channel = MethodChannel(binding.binaryMessenger, "com.3sln.emon/mlkit")
        channel.setMethodCallHandler(this)
        events = EventChannel(binding.binaryMessenger, "com.3sln.emon/mlkit/events")
        events.setStreamHandler(this)
        installer = ModelInstaller(context) { event -> main.post { sink?.success(event) } }
    }

    override fun onDetachedFromEngine(binding: FlutterPlugin.FlutterPluginBinding) {
        channel.setMethodCallHandler(null)
        events.setStreamHandler(null)
        worker.execute {
            clearPage()
            fullReads.clear()
            recognizers.close()
        }
        worker.shutdown()
    }

    override fun onListen(arguments: Any?, eventSink: EventChannel.EventSink?) {
        sink = eventSink
    }

    override fun onCancel(arguments: Any?) {
        sink = null
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "info" -> worker.execute {
                try {
                    val info = info()
                    main.post { result.success(info) }
                } catch (e: Exception) {
                    main.post { result.error("mlkit-unavailable", e.message ?: e.javaClass.simpleName, null) }
                }
            }
            "recognize" -> {
                val png = call.argument<ByteArray>("png")
                val conversion = call.argument<String>("conversion")
                val bitmap = call.argument<Int>("bitmap")
                val region = call.argument<List<Int>>("region")
                val script = call.argument<String>("script") ?: "latin"
                if (png == null && (conversion == null || bitmap == null)) {
                    result.error("usage", "no image", null)
                    return
                }
                worker.execute {
                    // Different segmentation modes can describe the same full-image ML Kit operation.
                    val key = if (region == null && conversion != null && bitmap != null) FullRead(conversion, bitmap, script) else null
                    val cached = key?.let(fullReads::get)
                    if (png == null && cached == null && !retains(conversion, bitmap)) {
                        main.post { result.success(mapOf("bitmapMissing" to true)) }
                        return@execute
                    }
                    try {
                        prepare(script)
                    } catch (e: Exception) {
                        main.post { result.error("mlkit-unavailable", e.message ?: e.javaClass.simpleName, null) }
                        return@execute
                    }
                    try {
                        val reading = cached ?: recognize(png, conversion, bitmap, region, script)
                        if (cached == null && key != null && reading.cacheable) {
                            if (fullReads.size == 3) fullReads.remove(fullReads.keys.first())
                            fullReads[key] = reading
                        }
                        val out = if (retains(conversion, bitmap)) reading.fields + ("bitmapRetained" to true) else reading.fields
                        main.post { result.success(out) }
                    } catch (e: Exception) {
                        main.post { result.error("mlkit", e.message ?: e.javaClass.simpleName, null) }
                    }
                }
            }
            "endConversion" -> {
                val conversion = call.arguments as? String
                worker.execute {
                    if (conversion != null) {
                        if (page?.conversion == conversion) clearPage()
                        fullReads.keys.removeAll { it.conversion == conversion }
                    }
                    main.post { result.success(null) }
                }
            }
            "install" -> {
                val requested = call.argument<List<String>>("scripts") ?: listOf("latin")
                worker.execute {
                    try {
                        for (script in requested.distinct()) prepare(script, reportReady = true)
                        main.post { result.success(null) }
                    } catch (e: Exception) {
                        main.post { result.error("mlkit-install", e.message ?: e.javaClass.simpleName, null) }
                    }
                }
            }
            else -> result.notImplemented()
        }
    }

    private fun retains(conversion: String?, id: Int?): Boolean =
        page?.let { it.conversion == conversion && it.id == id } == true

    private fun recognize(png: ByteArray?, conversion: String?, id: Int?, region: List<Int>?, script: String): Reader.Reading {
        val cached = page
        if (cached != null && cached.conversion == conversion && cached.id == id) {
            return Reader.read(recognizers, cached.bitmap, region, script)
        }
        clearPage()
        checkNotNull(png)
        val bitmap = BitmapFactory.decodeByteArray(png, 0, png.size)
            ?: throw IllegalArgumentException("the page is not a decodable image")
        if (conversion != null && id != null && bitmap.allocationByteCount <= 48 * 1024 * 1024) {
            page = Page(conversion, id, bitmap)
            return Reader.read(recognizers, bitmap, region, script)
        }
        try {
            return Reader.read(recognizers, bitmap, region, script)
        } finally {
            bitmap.recycle()
        }
    }

    private fun clearPage() {
        page?.bitmap?.recycle()
        page = null
    }

    private fun prepare(script: String, reportReady: Boolean = false) {
        check(script in scripts) { "ML Kit recognizer for $script is not included in this app" }
        installer.prepare(recognizers, script, reportReady)
    }

    // Availability at registration is the ability to acquire a model, even on a cold Play services installation.
    private fun info(): Map<String, Any?> {
        val have = scripts
        val reason = if (have.isEmpty()) "No ML Kit recognizers are included in this app" else installer.unavailableReason()
        return mapOf(
            "available" to (reason == null),
            "reason" to reason,
            "variant" to Variant.NAME,
            "library" to if (Variant.NAME == "bundled") "com.google.mlkit:text-recognition" else "com.google.android.gms:play-services-mlkit-text-recognition",
            "version" to BuildConfig.EMON_MLKIT_VERSION,
            "scripts" to have,
            "playServices" to installer.playServicesPresent(),
            "sdk" to Build.VERSION.SDK_INT,
        )
    }
}
