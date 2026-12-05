package com.threesln.emon_ocr_mlkit

import android.content.Context

object Variant {
    const val NAME = "bundled"
}

/** The models are in the app: nothing to download, and no need for Google Play services. */
class VariantInstaller(private val context: Context, private val report: (Map<String, Any?>) -> Unit) : ModelInstallerApi {
    override fun unavailableReason(): String? = null

    override fun prepare(recognizers: Recognizers, script: String, reportReady: Boolean) {
        check(recognizers.get(script) != null) { "ML Kit recognizer for $script is unavailable" }
        if (reportReady) report(mapOf("kind" to "done", "pack" to "mlkit-text-$script", "done" to 0, "total" to 0))
    }

    override fun playServicesPresent(): Boolean = try {
        context.packageManager.getPackageInfo("com.google.android.gms", 0)
        true
    } catch (e: Exception) {
        false
    }
}
