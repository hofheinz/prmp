package io.github.hofheinz.prmp.ui.lights

import android.app.Application
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.lifecycle.AndroidViewModel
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
import kotlinx.coroutines.launch

/** The lights as the player sees them; every lights screen has its own. */
class LightsModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    private val _info = MutableStateFlow<LightsInfo?>(null)
    val info: StateFlow<LightsInfo?> = _info.asStateFlow()
    private val _busy = MutableStateFlow(false)
    val busy: StateFlow<Boolean> = _busy.asStateFlow()

    init {
        viewModelScope.launch { repo.lightsChanged.collect { refresh() } }
    }

    val admin: Boolean get() = repo.server.value?.role == "admin"

    fun refresh() {
        val api = repo.api ?: return
        viewModelScope.launch { runCatching { api.lights() }.onSuccess { _info.value = it } }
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

    /** Switch, dim or colour; the state shows up with the next refresh. */
    fun control(target: String, on: Boolean? = null, brightness: Int? = null, hex: String? = null, colorTemp: Int? = null) {
        run { controlLight(target, on, brightness, hex, colorTemp); delay(400); lights() }
    }
}

/** Refresh while the screen is shown (states change without events). */
@Composable
fun PollLights(vm: LightsModel, everyMs: Long = 2500) {
    LaunchedEffect(Unit) {
        while (true) {
            vm.refresh()
            delay(everyMs)
        }
    }
}
