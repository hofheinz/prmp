package io.github.hofheinz.prmp.ui.videos

import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.ui.tv.TvScreen

/** The Videos tab: the film library and live TV, as the player offers them. */
@Composable
fun VideosTab(caps: List<String>, onVideo: (Long) -> Unit, onSeries: (String) -> Unit, onManageChannels: () -> Unit) {
    val films = "video" in caps
    val tv = "tv" in caps
    var page by rememberSaveable { mutableIntStateOf(0) }
    val header: @Composable () -> Unit = {
        if (films && tv) {
            PrimaryTabRow(selectedTabIndex = page) {
                Tab(selected = page == 0, onClick = { page = 0 }, text = { Text(stringResource(R.string.videos_films)) })
                Tab(selected = page == 1, onClick = { page = 1 }, text = { Text(stringResource(R.string.tv_title)) })
            }
        }
    }
    if (tv && (!films || page == 1)) {
        TvScreen(header = header, onManage = onManageChannels)
    } else {
        VideosScreen(onVideo = onVideo, onSeries = onSeries, header = header)
    }
}
