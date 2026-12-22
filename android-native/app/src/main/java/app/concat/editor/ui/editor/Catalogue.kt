// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.ui.editor

import android.app.Application
import android.net.Uri
import android.provider.OpenableColumns
import android.util.Log
import app.concat.editor.R
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import app.concat.editor.api.PackageInfo
import app.concat.editor.concat
import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class CatalogueUi(val packages: List<PackageInfo> = emptyList(), val loaded: Boolean = false, val error: String? = null)

/** Every package the build knows (`catalogue.list`), read once per editor. */
class CatalogueViewModel(application: Application) : AndroidViewModel(application) {
    private val api = application.concat.api
    private val _ui = MutableStateFlow(CatalogueUi())
    val ui: StateFlow<CatalogueUi> = _ui

    fun load() {
        if (_ui.value.loaded && _ui.value.error == null) return
        viewModelScope.launch {
            try {
                val packages = api.catalogue()
                _ui.update { CatalogueUi(packages, loaded = true) }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                _ui.update { it.copy(loaded = true, error = error.message ?: getApplication<Application>().getString(R.string.phoneCatalogue_didNotLoad)) }
            }
        }
    }

    /** The LUTs picked made filters of, by the names their files had; [done] says how many. */
    fun importLuts(uris: List<Uri>, done: (Int) -> Unit) {
        val app = getApplication<Application>()
        viewModelScope.launch {
            var made = 0
            for (uri in uris) {
                try {
                    val file = withContext(Dispatchers.IO) {
                        val name = app.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                            ?.use { if (it.moveToFirst()) it.getString(0) else null } ?: "look.cube"
                        val safe = File(name).name.ifBlank { "look.cube" }
                        File(File(app.cacheDir, "luts").apply { mkdirs() }, safe).also { out ->
                            app.contentResolver.openInputStream(uri)?.use { from -> out.outputStream().use { from.copyTo(it) } }
                        }
                    }
                    api.looksImport(file.absolutePath)
                    made += 1
                } catch (error: CancellationException) {
                    throw error
                } catch (error: Exception) {
                    Log.w("overflow-lut", "a table was not read: ${error.message}")
                }
            }
            if (made > 0) runCatching { api.catalogue() }.onSuccess { all -> _ui.update { it.copy(packages = all, loaded = true) } }
            done(made)
        }
    }

    fun find(id: String): PackageInfo? = _ui.value.packages.firstOrNull { it.id == id }
}
