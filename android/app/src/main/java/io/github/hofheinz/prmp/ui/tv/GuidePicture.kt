package io.github.hofheinz.prmp.ui.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import coil3.compose.AsyncImage
import io.github.hofheinz.prmp.api.Programme
import io.github.hofheinz.prmp.app

/**
 * The picture of [p], cropped to [modifier]'s size: the small one the player
 * made (0.8.52), or the one at the guide's address if there is none or the
 * player cannot get it. [large]: the full picture, with the small one in its
 * place until it is there.
 */
@Composable
internal fun GuidePicture(p: Programme, shape: Shape, background: Color, modifier: Modifier, large: Boolean = false) {
    val api = LocalContext.current.app.repository.api
    val small = p.smallImage?.let { api?.guideImageUrl(it) }
    var failed by remember(small) { mutableStateOf(false) }
    Box(modifier.clip(shape).background(background)) {
        if (small != null && !failed) Picture(small, onError = { failed = true })
        if (small == null || failed || large) Picture(p.image)
    }
}

@Composable
private fun Picture(url: String?, onError: () -> Unit = {}) {
    AsyncImage(
        model = url,
        contentDescription = null,
        contentScale = ContentScale.Crop,
        onError = { onError() },
        modifier = Modifier.fillMaxSize(),
    )
}
