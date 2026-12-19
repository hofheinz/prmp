package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Album
import androidx.compose.material.icons.filled.Movie
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil3.compose.SubcomposeAsyncImage
import io.github.hofheinz.prmp.app
import androidx.compose.ui.platform.LocalContext

/**
 * Album cover from the player, square, with a placeholder while loading or
 * if there is none ([albumId] null or empty, not paired, no cover). [size]
 * is the size fetched in pixels (128, 256, 512 or 1024; see
 * [io.github.hofheinz.prmp.api.ApiClient.coverUrl]), not the size shown,
 * which [modifier] sets; [corner] rounds it.
 */
@Composable
fun Cover(albumId: String?, size: Int, modifier: Modifier = Modifier, corner: Dp = 6.dp) {
    val api = LocalContext.current.app.repository.api
    val shape = RoundedCornerShape(corner)
    val m = modifier.aspectRatio(1f).clip(shape)
    if (albumId.isNullOrEmpty() || api == null) {
        Placeholder(m)
        return
    }
    SubcomposeAsyncImage(
        model = api.coverUrl(albumId, size),
        contentDescription = null,
        contentScale = ContentScale.Crop,
        modifier = m,
        loading = { Placeholder(Modifier.fillMaxSize()) },
        error = { Placeholder(Modifier.fillMaxSize()) },
    )
}

/**
 * Film poster (2:3) from the player, a placeholder if [hasPoster] is false
 * or not paired; [size] as for [Cover]; [version] changes when a new one
 * was stored, so the image cache does not show the old one.
 */
@Composable
fun Poster(videoId: Long, hasPoster: Boolean, size: Int, modifier: Modifier = Modifier, corner: Dp = 6.dp, version: Long = 0) {
    val api = LocalContext.current.app.repository.api
    val m = modifier.aspectRatio(2f / 3f).clip(RoundedCornerShape(corner))
    if (!hasPoster || api == null) {
        PosterPlaceholder(m)
        return
    }
    SubcomposeAsyncImage(
        model = api.posterUrl(videoId, size) + "&v=$version",
        contentDescription = null,
        contentScale = ContentScale.Crop,
        modifier = m,
        loading = { PosterPlaceholder(Modifier.fillMaxSize()) },
        error = { PosterPlaceholder(Modifier.fillMaxSize()) },
    )
}

@Composable
private fun PosterPlaceholder(modifier: Modifier) {
    Box(modifier.background(MaterialTheme.colorScheme.surfaceVariant), contentAlignment = Alignment.Center) {
        Icon(
            Icons.Filled.Movie,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.5f),
            modifier = Modifier.fillMaxSize().padding(12.dp),
        )
    }
}

@Composable
private fun Placeholder(modifier: Modifier) {
    Box(modifier.background(MaterialTheme.colorScheme.surfaceVariant), contentAlignment = Alignment.Center) {
        Icon(
            Icons.Filled.Album,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.5f),
            modifier = Modifier.fillMaxSize().padding(20.dp),
        )
    }
}
