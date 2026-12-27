package io.github.hofheinz.prmp.ui.lights

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/** The lights as the player has them; every lights screen has its own. */
open class LightsModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    private val appScope = application.app.scope
    val info = Loader(repo, viewModelScope) { lights() }

    init {
        // One after the other: lights in motion report often, and only the newest state counts.
        viewModelScope.launch {
            repo.lightsChanged.conflate().collect {
                info.refresh()
                delay(200)
            }
        }
    }

    val admin: Boolean get() = repo.server.value?.role == "admin"

    /**
     * Runs a call to its end, also when the screen is left meanwhile. The
     * lights it answers with are shown, then [after] goes on; a failure is
     * said, and [failed] goes on.
     */
    fun run(after: (LightsInfo?) -> Unit = {}, failed: () -> Unit = {}, block: suspend ApiClient.() -> Any) {
        appScope.launch {
            val answer = repo.ask(block)
            if (!viewModelScope.isActive) return@launch
            if (answer == null) return@launch failed()
            if (answer is LightsInfo) info.show(answer) else info.load()
            after(answer as? LightsInfo)
        }
    }

    /** Switches, dims or colours [target], a light or a group. */
    fun control(target: String, on: Boolean? = null, brightness: Int? = null, hex: String? = null, colorTemp: Int? = null) {
        // The player knows the new state at once with its own stick, a moment later with Zigbee2MQTT.
        val again = { _: LightsInfo? ->
            viewModelScope.launch {
                delay(500)
                info.refresh()
            }
            Unit
        }
        run(after = again) { controlLight(target, on, brightness, hex, colorTemp) }
    }
}
