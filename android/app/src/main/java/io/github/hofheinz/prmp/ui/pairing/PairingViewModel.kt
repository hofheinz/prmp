package io.github.hofheinz.prmp.ui.pairing

import android.app.Application
import android.os.Build
import android.provider.Settings
import android.util.Log
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.data.LocalNetwork
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.PairingInfo
import io.github.hofheinz.prmp.data.ServerConfig
import io.github.hofheinz.prmp.data.Token
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.io.IOException
import kotlin.coroutines.cancellation.CancellationException

/** The pairing screen's fields, progress and error message (null: none). */
data class PairingUiState(
    val deviceName: String = "",
    val host: String = "",
    val port: String = PairingInfo.DEFAULT_PORT.toString(),
    val code: String = "",
    val busy: Boolean = false,
    val error: String? = null,
    /** Manual entry: fingerprint the user has to confirm before pairing. */
    val confirmFingerprint: String? = null,
)

private const val TAG = "prmp"

/**
 * Pairs the app with a player: by QR code or link (fingerprint known) at
 * once, or by manual entry, where the certificate's fingerprint is fetched
 * first and shown for the user to compare with the TV. On success the new
 * [ServerConfig] goes to [io.github.hofheinz.prmp.data.PlayerRepository.setServer],
 * which replaces any earlier pairing.
 */
class PairingViewModel(application: Application) : AndroidViewModel(application) {
    private val ctx get() = getApplication<Application>()
    private val _state = MutableStateFlow(PairingUiState(deviceName = defaultDeviceName()))
    val state: StateFlow<PairingUiState> = _state.asStateFlow()

    private var pendingManual: PairingInfo? = null

    private fun defaultDeviceName(): String =
        Settings.Global.getString(getApplication<Application>().contentResolver, Settings.Global.DEVICE_NAME)
            ?.takeIf { it.isNotBlank() } ?: Build.MODEL

    /** Change the fields; clears the error. */
    fun edit(f: (PairingUiState) -> PairingUiState) = _state.update { f(it).copy(error = null) }

    /** From the QR code or a prmp:// link: the fingerprint is known, pair at once. */
    fun pairWith(info: PairingInfo) {
        val fp = info.fingerprint
        if (fp == null) {
            _state.update { it.copy(host = info.host, port = info.port.toString(), code = info.code) }
            startManual()
            return
        }
        pair(info, fp)
    }

    /** Manual entry: learn the certificate fingerprint and let the user compare it. */
    fun startManual() {
        val s = _state.value
        val info = PairingInfo.fromParts(s.host, s.port, null, s.code)
        if (info == null) {
            _state.update { it.copy(error = ctx.getString(R.string.pair_error_fields)) }
            return
        }
        _state.update { it.copy(busy = true, error = null) }
        viewModelScope.launch {
            try {
                val fp = ApiClient.probeFingerprint(info.host, info.port)
                pendingManual = info.copy(fingerprint = fp)
                _state.update { it.copy(busy = false, confirmFingerprint = fp) }
            } catch (e: IOException) {
                Log.w(TAG, "probe ${info.host}:${info.port} failed", e)
                _state.update { it.copy(busy = false, error = unreachable(info, e)) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.e(TAG, "probe ${info.host}:${info.port} failed", e)
                _state.update { it.copy(busy = false, error = ctx.getString(R.string.pair_error_unexpected, e.toString())) }
            }
        }
    }

    /** The user's answer to the fingerprint shown: pair, or drop it. */
    fun confirmFingerprint(ok: Boolean) {
        val info = pendingManual
        _state.update { it.copy(confirmFingerprint = null) }
        if (ok && info?.fingerprint != null) pair(info, info.fingerprint)
    }

    private fun pair(info: PairingInfo, fingerprint: String) {
        val name = _state.value.deviceName.trim().ifEmpty { Build.MODEL }
        _state.update { it.copy(busy = true, error = null) }
        viewModelScope.launch {
            try {
                val res = ApiClient.pair(info.host, info.port, fingerprint, info.code, name)
                ctx.app.repository.setServer(
                    ServerConfig(info.host, info.port, fingerprint, Token(res.token), res.device.id, res.device.role),
                )
                _state.update { it.copy(busy = false) }
            } catch (e: ApiException) {
                Log.w(TAG, "pairing refused: ${e.status} ${e.code}")
                val msg = when (e.code) {
                    "wrong_code" -> ctx.getString(R.string.pair_error_wrong_code)
                    "no_pairing" -> ctx.getString(R.string.pair_error_no_pairing)
                    "pairing_locked" -> ctx.getString(R.string.pair_error_locked)
                    "rate_limited" -> ctx.getString(R.string.pair_error_rate_limited)
                    "old_app" -> ctx.getString(R.string.banner_old_app)
                    else -> if (e.status == 404) ctx.getString(R.string.banner_old_player) else e.message ?: e.code
                }
                _state.update { it.copy(busy = false, error = msg) }
            } catch (e: IOException) {
                Log.w(TAG, "pairing with ${info.host}:${info.port} failed", e)
                val msg = if (e is javax.net.ssl.SSLException || e.cause is java.security.cert.CertificateException) {
                    ctx.getString(R.string.pair_error_certificate)
                } else {
                    unreachable(info, e)
                }
                _state.update { it.copy(busy = false, error = msg) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.e(TAG, "pairing with ${info.host}:${info.port} failed", e)
                _state.update { it.copy(busy = false, error = ctx.getString(R.string.pair_error_unexpected, e.toString())) }
            }
        }
    }

    private fun unreachable(info: PairingInfo, e: Throwable): String {
        val base = if (LocalNetwork.missing(ctx)) {
            ctx.getString(R.string.pair_error_local_network)
        } else {
            ctx.getString(R.string.pair_error_unreachable, info.host, info.port)
        }
        return base + "\n" + ctx.getString(R.string.pair_error_detail, LocalNetwork.describe(e))
    }

    /** Show why scanning the QR code failed. */
    fun scanFailed(message: String) = _state.update { it.copy(busy = false, error = message) }
}
