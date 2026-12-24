// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.storage

import android.text.format.Formatter
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.concat.editor.R
import app.concat.editor.storage.PhoneStorage
import app.concat.editor.ui.components.IconAction
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Radii
import app.concat.editor.ui.theme.Spacing
import kotlinx.coroutines.delay

/** Picked files being copied in, over whichever screen is up. A copy done in a moment shows nothing. */
@Composable
fun CopyingCard(storage: PhoneStorage, modifier: Modifier = Modifier) {
    val copying by storage.copying.collectAsStateWithLifecycle()
    var shown by remember { mutableStateOf(false) }
    val going = copying != null
    LaunchedEffect(going) {
        shown = false
        if (going) {
            delay(400)
            shown = true
        }
    }
    val now = copying ?: return
    if (!shown) return
    val shape = RoundedCornerShape(Radii.lg)
    val context = LocalContext.current
    Row(
        modifier.safeDrawingPadding().padding(Spacing.md).fillMaxWidth()
            .background(ConcatColors.launchRaised, shape).border(1.dp, ConcatColors.line, shape)
            .padding(start = Spacing.lg, end = Spacing.xs, top = Spacing.sm, bottom = Spacing.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(stringResource(R.string.phoneStorage_copying, now.number, now.count), style = ConcatType.label, color = ConcatColors.fg)
            val fraction = now.fraction
            if (fraction != null) {
                LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth(), color = ConcatColors.accent)
            } else {
                LinearProgressIndicator(modifier = Modifier.fillMaxWidth(), color = ConcatColors.accent)
            }
            val done = Formatter.formatShortFileSize(context, now.done)
            Text(
                if (now.total > 0) stringResource(R.string.phoneStorage_of, done, Formatter.formatShortFileSize(context, now.total)) else done,
                style = ConcatType.caption, color = ConcatColors.fgDim,
            )
        }
        IconAction(ConcatIcons.Close, stringResource(R.string.common_cancel), storage::stopCopying, size = 18.dp)
    }
}
