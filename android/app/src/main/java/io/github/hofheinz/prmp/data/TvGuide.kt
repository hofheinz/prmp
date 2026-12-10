package io.github.hofheinz.prmp.data

import io.github.hofheinz.prmp.api.ApiException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.flow.takeWhile
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import java.io.IOException

/** A free guide for Swiss channels (XMLTV, updated nightly; github.com/mathewmeconry/TV7_EPG_Data), suggested in the settings. */
const val DEFAULT_GUIDE_URL = "https://raw.githubusercontent.com/mathewmeconry/TV7_EPG_Data/master/tv7_epg.xml.gz"

/**
 * Since 0.6.14 the player fetches the TV guide itself (settings format 3).
 * An app that fetched it before hands its address over once: on the first
 * connection to a player that takes guide addresses and has none yet, if
 * this device is admin, the player gets the address with automatic updates
 * on. The local setting is dropped either way, unless the player could not
 * be asked (no answer, or a player before 0.6.14).
 */
class GuideHandover(
    private val repository: PlayerRepository,
    private val settings: UiSettings,
    private val scope: CoroutineScope,
) {
    fun start() {
        if (settings.guideHandover == null) return
        scope.launch {
            repository.connection.filter { it == Connection.CONNECTED }
                .takeWhile { settings.guideHandover != null }
                .collect {
                    val capabilities = withTimeoutOrNull(30_000) {
                        repository.status.mapNotNull { it?.status?.server?.capabilities }.first()
                    }
                    if (capabilities != null) handOver(capabilities)
                }
        }
    }

    private suspend fun handOver(capabilities: List<String>) {
        val url = settings.guideHandover ?: return
        if ("tv_guide_source" !in capabilities) return
        val api = repository.api ?: return
        try {
            repository.refreshRole()
            if (repository.server.value?.role == "admin" && api.guideSource().url == null) {
                api.setGuideSource(url = url, auto = true)
            }
            settings.guideHandedOver()
        } catch (e: ApiException) {
            settings.guideHandedOver()
        } catch (e: IOException) {
            // Not reachable now: on the next connection.
        }
    }
}
