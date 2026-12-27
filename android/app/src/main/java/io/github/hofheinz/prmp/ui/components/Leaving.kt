package io.github.hofheinz.prmp.ui.components

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import io.github.hofheinz.prmp.R

/**
 * The way back from a form that is saved, for its top bar; Android's own
 * way back does the same. With [changed] it asks first whether to save.
 */
@Composable
fun rememberLeaving(changed: Boolean, onSave: () -> Unit, onBack: () -> Unit): () -> Unit {
    var asking by rememberSaveable { mutableStateOf(false) }
    BackHandler(enabled = changed) { asking = true }
    if (asking) {
        AlertDialog(
            onDismissRequest = { asking = false },
            title = { Text(stringResource(R.string.unsaved_title)) },
            text = { Text(stringResource(R.string.unsaved_text)) },
            confirmButton = {
                TextButton(onClick = {
                    asking = false
                    onSave()
                }) { Text(stringResource(R.string.action_save)) }
            },
            dismissButton = {
                FlowRow {
                    TextButton(onClick = {
                        asking = false
                        onBack()
                    }) { Text(stringResource(R.string.unsaved_discard)) }
                    TextButton(onClick = { asking = false }) { Text(stringResource(R.string.action_cancel)) }
                }
            },
        )
    }
    return { if (changed) asking = true else onBack() }
}
