// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

package app.concat.editor.ai

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import app.concat.editor.R
import app.concat.editor.ui.components.GhostButton
import app.concat.editor.ui.icons.ConcatIcons
import app.concat.editor.ui.theme.ConcatColors
import app.concat.editor.ui.theme.ConcatType
import app.concat.editor.ui.theme.Spacing
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A service's key put in, tried at once, and kept only on this phone. */
@Composable
fun ConnectDialog(accounts: Accounts, provider: Provider, onDismiss: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    // Never saved with the screen's state: it is a secret.
    var key by remember { mutableStateOf("") }
    var address by remember { mutableStateOf(accounts.address) }
    var trying by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val connected = provider in accounts.connected
    AlertDialog(
        onDismissRequest = { if (!trying) onDismiss() },
        containerColor = ConcatColors.launchRaised,
        title = { Text(provider.title, style = ConcatType.title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(Spacing.sm)) {
                Text(stringResource(R.string.phoneAi_keyNote), style = ConcatType.label, color = ConcatColors.fgMuted)
                if (provider.site.isNotEmpty()) {
                    GhostButton(stringResource(R.string.phoneAi_getKey), {
                        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(provider.site)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
                    }, icon = ConcatIcons.ArrowUpRight, modifier = Modifier.fillMaxWidth())
                } else {
                    OutlinedTextField(
                        value = address, onValueChange = { address = it }, singleLine = true,
                        label = { Text(stringResource(R.string.phoneAi_address)) },
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                OutlinedTextField(
                    value = key,
                    onValueChange = { key = it },
                    singleLine = true,
                    label = { Text(stringResource(R.string.phoneAi_key)) },
                    placeholder = { if (connected) Text("••••••••") },
                    visualTransformation = PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                    modifier = Modifier.fillMaxWidth(),
                )
                if (trying) Text(stringResource(R.string.phoneAi_checking), style = ConcatType.label, color = ConcatColors.fgMuted)
                error?.let { Text(it, style = ConcatType.label, color = ConcatColors.warn) }
            }
        },
        confirmButton = {
            TextButton(enabled = !trying && (key.trim().length > 8 || connected), onClick = {
                trying = true
                error = null
                scope.launch {
                    val wrong = withContext(Dispatchers.IO) {
                        runCatching {
                            if (provider == Provider.Other) accounts.useAddress(address)
                            if (key.isNotBlank()) accounts.setKey(provider, key)
                            accounts.check(provider)
                        }.exceptionOrNull()
                    }
                    trying = false
                    if (wrong == null) onDismiss() else error = wrong.message ?: wrong.javaClass.simpleName
                }
            }) { Text(stringResource(R.string.phoneAi_keepKey)) }
        },
        dismissButton = {
            if (connected) {
                TextButton(enabled = !trying, onClick = {
                    scope.launch {
                        withContext(Dispatchers.IO) { accounts.setKey(provider, null) }
                        onDismiss()
                    }
                }) { Text(stringResource(R.string.phoneAi_disconnect), color = ConcatColors.danger) }
            }
            TextButton(enabled = !trying, onClick = onDismiss) { Text(stringResource(R.string.common_cancel)) }
        },
    )
}
