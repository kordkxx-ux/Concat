// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor

import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.net.Uri
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import app.concat.editor.engine.Wakefulness
import app.concat.editor.settings.AppSettings
import app.concat.editor.ui.EngineFailedScreen
import app.concat.editor.ui.editor.EditorScreen
import app.concat.editor.ui.editor.OwnModels
import app.concat.editor.ui.projects.ProjectsScreen
import app.concat.editor.ui.settings.SettingsScreen
import app.concat.editor.ui.settings.AppLanguage
import app.concat.editor.ui.share.ShareIn
import app.concat.editor.ui.share.sharedFiles
import app.concat.editor.ui.storage.CopyingCard
import app.concat.editor.ui.theme.ConcatTheme
import kotlinx.coroutines.launch

/** Three screens: the projects, the editor on one of them, and settings. */
class MainActivity : ComponentActivity() {
    override fun attachBaseContext(newBase: Context) = super.attachBaseContext(AppLanguage.wrap(newBase))

    /** Files another app shared, until it is said where they go. */
    private var shared by mutableStateOf<List<Uri>>(emptyList())

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        sharedFiles(intent).takeIf { it.isNotEmpty() }?.let { shared = it }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        // Light bar icons over the dark theme, whatever the phone's own setting.
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        // For a run driven over adb: --es open <project folder> [--es tool captions|speech]
        val opening = intent.getStringExtra("open")
        val openingTool = intent.getStringExtra("tool")
        AppSettings.load(applicationContext)
        val failure = concat.engineFailure
        if (failure != null) {
            setContent { ConcatTheme { EngineFailedScreen(failure) } }
            return
        }
        // Not again for the same intent, when the screen is made anew.
        if (savedInstanceState == null) shared = sharedFiles(intent)
        Smoke.run(concat)
        // The screen stays on while the engine runs a job (#695).
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                Wakefulness.held.collect { held ->
                    if (held) {
                        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                    } else {
                        window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                    }
                }
            }
        }
        setContent {
            ConcatTheme {
                // Buzzes only for those who want them.
                val buzz = LocalHapticFeedback.current
                val haptics = remember(buzz) {
                    object : HapticFeedback {
                        override fun performHapticFeedback(hapticFeedbackType: HapticFeedbackType) {
                            if (AppSettings.haptics) buzz.performHapticFeedback(hapticFeedbackType)
                        }
                    }
                }
                CompositionLocalProvider(LocalHapticFeedback provides haptics) {
                var open by rememberSaveable { mutableStateOf(opening) }
                var tool by rememberSaveable { mutableStateOf(openingTool) }
                // A new editor each time a project opens, even the same one again.
                var session by rememberSaveable { mutableIntStateOf(0) }
                var settings by rememberSaveable { mutableStateOf(false) }
                var settingsPage by rememberSaveable { mutableStateOf<String?>(null) }
                if (BuildConfig.SMOKE) {
                    LaunchedEffect(Unit) {
                        Smoke.sideways.collect { on ->
                            requestedOrientation = if (on) ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE else ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
                        }
                    }
                    LaunchedEffect(Unit) {
                        Smoke.show.collect { shown ->
                            session += 1
                            tool = shown?.second
                            // A screen outside the editor is shown with no project.
                            settingsPage = shown?.second?.takeIf { it.startsWith("settings") }?.substringAfter('.', "")
                            settings = settingsPage != null
                            open = shown?.first?.ifEmpty { null }
                        }
                    }
                }
                val path = open
                if (path == null && settings) {
                    key(settingsPage) {
                        SettingsScreen(onBack = {
                            settings = false
                            settingsPage = null
                        }, start = settingsPage)
                    }
                } else if (path == null) {
                    ProjectsScreen(
                        onOpen = { project, startTool ->
                            session += 1
                            tool = startTool
                            open = project
                        },
                        onSettings = { settings = true },
                    )
                } else {
                    // Another opening is another screen: nothing of the last one's stays up.
                    key(session) {
                        OwnModels(session) {
                            EditorScreen(path, session, onClosed = {
                                open = null
                                tool = null
                            }, startTool = tool)
                        }
                    }
                }
                Box(Modifier.fillMaxSize()) { CopyingCard(concat.storage, Modifier.align(Alignment.TopCenter)) }
                if (shared.isNotEmpty()) {
                    ShareIn(shared, open = path, onOpen = { project ->
                        shared = emptyList()
                        if (project != open) {
                            session += 1
                            tool = null
                            settings = false
                            open = project
                        }
                    }, onDismiss = { shared = emptyList() })
                }
                }
            }
        }
    }
}
