package com.threesln.emon_ocr_mlkit

import android.content.Context
import android.os.SystemClock
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailability
import com.google.android.gms.common.moduleinstall.InstallStatusListener
import com.google.android.gms.common.moduleinstall.ModuleInstall
import com.google.android.gms.common.moduleinstall.ModuleInstallRequest
import com.google.android.gms.common.moduleinstall.ModuleInstallStatusUpdate
import com.google.android.gms.common.moduleinstall.ModuleInstallStatusUpdate.InstallState
import com.google.android.gms.common.api.OptionalModuleApi
import com.google.android.gms.tasks.Tasks
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

object Variant {
    const val NAME = "unbundled"
}

/**
 * The models are kept by Google Play services: about 260 KB each in the app, downloaded when first needed (and updated silently). Play services reports the download, which is what
 * `Packs.events` carries (`mlkit-text-<script>`); without Play services the engine is unavailable and a turnkey falls back to Tesseract.
 */
class VariantInstaller(private val context: Context, private val report: (Map<String, Any?>) -> Unit) : ModelInstallerApi {
    private val ready = mutableSetOf<String>()
    private val playServices = GoogleApiAvailability.getInstance()

    override fun unavailableReason(): String? {
        val status = playServices.isGooglePlayServicesAvailable(context)
        return if (status == ConnectionResult.SUCCESS) null
        else "Google Play services is unavailable: ${playServices.getErrorString(status)}"
    }

    override fun playServicesPresent(): Boolean = unavailableReason() == null

    override fun prepare(recognizers: Recognizers, script: String, reportReady: Boolean) {
        unavailableReason()?.let { throw IllegalStateException(it) }
        val pack = "mlkit-text-$script"
        if (script in ready) {
            if (reportReady) event("done", pack)
            return
        }
        val api = recognizers.get(script) as? OptionalModuleApi
            ?: throw IllegalStateException("ML Kit recognizer for $script is unavailable")
        val client = ModuleInstall.getClient(context)
        val deadline = SystemClock.elapsedRealtime() + 15_000L
        fun timeLeft() = (deadline - SystemClock.elapsedRealtime()).coerceAtLeast(0L)
        val installed = try {
            Tasks.await(client.areModulesAvailable(api), timeLeft(), TimeUnit.MILLISECONDS).areModulesAvailable()
        } catch (e: TimeoutException) {
            throw IllegalStateException("Timed out checking for the $script ML Kit model", e)
        }
        if (installed) {
            ready.add(script)
            if (reportReady) event("done", pack)
            return
        }
        event("start", pack)
        val completion = CountDownLatch(1)
        val terminal = AtomicReference<ModuleInstallStatusUpdate>()
        val active = AtomicBoolean(true)
        val listener = InstallStatusListener { update ->
            if (!active.get()) return@InstallStatusListener
            when (update.installState) {
                InstallState.STATE_COMPLETED, InstallState.STATE_FAILED, InstallState.STATE_CANCELED -> {
                    if (terminal.compareAndSet(null, update)) completion.countDown()
                }
                else -> if (terminal.get() == null) event("progress", pack, update)
            }
        }
        var terminalKind = "failed"
        try {
            val request = ModuleInstallRequest.newBuilder().addApi(api).setListener(listener).build()
            val response = Tasks.await(client.installModules(request), timeLeft(), TimeUnit.MILLISECONDS)
            if (!response.areModulesAlreadyInstalled()) {
                if (!completion.await(timeLeft(), TimeUnit.MILLISECONDS)) throw TimeoutException()
                val update = terminal.get()
                when (update.installState) {
                    InstallState.STATE_COMPLETED -> Unit
                    InstallState.STATE_CANCELED -> {
                        terminalKind = "cancelled"
                        throw IllegalStateException("Google Play services cancelled the $script model installation")
                    }
                    else -> throw IllegalStateException("Google Play services could not install the $script model (error ${update.errorCode})")
                }
            }
            ready.add(script)
            event("done", pack, terminal.get())
        } catch (e: Exception) {
            val message = if (e is TimeoutException) "Timed out waiting for the $script ML Kit model"
                else e.message ?: e.javaClass.simpleName
            event(terminalKind, pack, terminal.get(), message)
            throw IllegalStateException(message, e)
        } finally {
            active.set(false)
            runCatching { client.unregisterListener(listener) }
        }
    }

    private fun event(kind: String, pack: String, update: ModuleInstallStatusUpdate? = null, message: String? = null) {
        val info = update?.progressInfo
        report(mapOf("kind" to kind, "pack" to pack, "done" to (info?.bytesDownloaded ?: 0L),
            "total" to (info?.totalBytesToDownload ?: 0L), "message" to message))
    }
}
