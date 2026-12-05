package com.threesln.emon_ocr_mlkit

import android.content.Context

/** Platform availability and readiness of the requested recogniser. */
interface ModelInstallerApi {
    fun unavailableReason(): String?
    fun prepare(recognizers: Recognizers, script: String, reportReady: Boolean = false)
    fun playServicesPresent(): Boolean
}

/** The variant's installer (`src/bundled` or `src/unbundled`), reporting each download as an event `{kind, pack, done, total, message}` for `Packs.events`. */
fun ModelInstaller(context: Context, report: (Map<String, Any?>) -> Unit): ModelInstallerApi = VariantInstaller(context, report)
