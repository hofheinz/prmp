package io.github.hofheinz.prmp.ui.lights

import android.app.Application
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.viewModelScope
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.app
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.launch

/** The lights as the player sees them; every lights screen has its own. */
class LightsModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    private val _info = MutableStateFlow<LightsInfo?>(null)
    val info: StateFlow<LightsInfo?> = _info.asStateFlow()
    private val _busy = MutableStateFlow(false)
    val busy: StateFlow<Boolean> = _busy.asStateFlow()

    init {
        // One after the other: lights in motion report often, and only the newest state counts.
        viewModelScope.launch {
            repo.lightsChanged.conflate().collect {
                load()
                delay(200)
            }
        }
    }

    val admin: Boolean get() = repo.server.value?.role == "admin"

    fun refresh() {
        viewModelScope.launch { load() }
    }

    private suspend fun load() {
        val api = repo.api ?: return
        runCatching { api.lights() }.onSuccess { _info.value = it }
    }

    /** Run a call; a [LightsInfo] it returns becomes the new state. Errors show as a message. */
    fun run(after: (LightsInfo?) -> Unit = {}, onError: () -> Unit = {}, block: suspend ApiClient.() -> Any?) {
        val api = repo.api ?: return
        viewModelScope.launch {
            _busy.value = true
            try {
                val r = api.block()
                if (r is LightsInfo) _info.value = r else refresh()
                after(r as? LightsInfo)
            } catch (e: ApiException) {
                repo.report(e)
                onError()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                repo.report(e.message ?: e.toString())
                onError()
            } finally {
                _busy.value = false
            }
        }
    }

    /**
     * Names typed for newly added devices (IEEE → name), kept here so that
     * they survive the wizard's list items scrolling away or the screen being
     * recreated; saved by [saveNewNames] when the wizard is left.
     */
    val newNames = mutableStateMapOf<String, String>()

    /**
     * Rename every new device whose typed name differs from its current one.
     * Runs in the app's scope, so leaving the screen does not cancel it.
     */
    fun saveNewNames() {
        val i = _info.value
        val pending = newNames.toMap()
        newNames.clear()
        pending.forEach { (ieee, typed) ->
            val name = typed.trim()
            if (name.isBlank() || name.any { it in "/+#" }) return@forEach
            if (i != null && i.device(ieee)?.name == name) return@forEach
            repo.command { renameLightDevice(ieee, name) }
        }
    }

    override fun onCleared() {
        // However the wizard was left (back gesture, another tab), keep the names.
        saveNewNames()
    }

    /** Switch, dim or colour; the state shows up with the next refresh. */
    fun control(target: String, on: Boolean? = null, brightness: Int? = null, hex: String? = null, colorTemp: Int? = null) {
        run { controlLight(target, on, brightness, hex, colorTemp); delay(400); lights() }
    }
}

/** Refresh while the screen is shown (states change without events). */
@Composable
fun PollLights(vm: LightsModel, everyMs: Long = 2500) = WhileShown(everyMs) { vm.refresh() }

/** Runs [block] now and [everyMs] after it ended, over and over, while the app is on screen. */
@Composable
fun WhileShown(everyMs: Long, block: suspend () -> Unit) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val now by rememberUpdatedState(block)
    LaunchedEffect(lifecycle, everyMs) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                now()
                delay(everyMs)
            }
        }
    }
}
