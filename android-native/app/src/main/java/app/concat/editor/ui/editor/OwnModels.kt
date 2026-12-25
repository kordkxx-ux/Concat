// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ui.editor

import android.app.Activity
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.ViewModelStoreOwner
import androidx.lifecycle.viewmodel.compose.LocalViewModelStoreOwner
import androidx.lifecycle.viewmodel.compose.viewModel

/** The models of each editor opened, kept while the activity is made anew. */
class EditorModels : ViewModel() {
    private val owners = HashMap<Int, ViewModelStoreOwner>()

    fun of(session: Int): ViewModelStoreOwner = owners.getOrPut(session) {
        object : ViewModelStoreOwner {
            override val viewModelStore = ViewModelStore()
        }
    }

    fun drop(session: Int) {
        owners.remove(session)?.viewModelStore?.clear()
    }

    override fun onCleared() {
        owners.values.forEach { it.viewModelStore.clear() }
        owners.clear()
    }
}

/**
 * [content] with models of its own, which go with it. The activity's kept
 * them until the app was closed: every project opened left some fifteen
 * behind, each with its copy of the edit, still hearing every event of the
 * engine, and a voiceover left running still held the microphone.
 */
@Composable
fun OwnModels(session: Int, content: @Composable () -> Unit) {
    val models: EditorModels = viewModel(key = "editors")
    val owner = remember(models, session) { models.of(session) }
    val activity = LocalContext.current as? Activity
    DisposableEffect(models, session) {
        // An activity made anew shows the same models again.
        onDispose { if (activity?.isChangingConfigurations != true) models.drop(session) }
    }
    CompositionLocalProvider(LocalViewModelStoreOwner provides owner, content = content)
}
