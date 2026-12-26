package com.linuxacme.voiletxterm

import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.painter.BitmapPainter
import androidx.compose.ui.graphics.toComposeImageBitmap
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Window
import androidx.compose.ui.window.application
import androidx.compose.ui.window.rememberWindowState
import com.linuxacme.voiletxterm.cli.CliAction
import com.linuxacme.voiletxterm.cli.CliParser
import com.linuxacme.voiletxterm.model.AppMeta
import com.linuxacme.voiletxterm.storage.ConfigStore
import com.linuxacme.voiletxterm.storage.CredentialStore
import com.linuxacme.voiletxterm.ui.MainWorkspace
import org.jetbrains.skia.Image
import kotlin.system.exitProcess

fun main(args: Array<String>) {
    when (val action = CliParser.parse(args)) {
        is CliAction.PrintAndExit -> {
            println(action.text)
            exitProcess(action.exitCode)
        }
        CliAction.AskPass -> {
            val sessionId = System.getenv("VOILETXTERM_ASKPASS_SESSION_ID").orEmpty()
            if (sessionId.isNotBlank()) {
                val pwd = CredentialStore().loadPassword(sessionId)
                if (!pwd.isNullOrEmpty()) {
                    println(pwd)
                    exitProcess(0)
                }
            }
            exitProcess(1)
        }
        is CliAction.LaunchUi -> {
            val configStore = ConfigStore()
            val credentialStore = CredentialStore(configStore.configDir)
            val initialConfig = configStore.loadConfig()

            application {
                val windowState = rememberWindowState(
                    width = initialConfig.windowWidthDp.coerceIn(720f, 3840f).dp,
                    height = initialConfig.windowHeightDp.coerceIn(480f, 2160f).dp
                )
                val appIcon = remember {
                    try {
                        val stream = AppMeta::class.java.classLoader.getResourceAsStream("voiletxterm.png")
                        if (stream != null) {
                            BitmapPainter(Image.makeFromEncoded(stream.readBytes()).toComposeImageBitmap())
                        } else null
                    } catch (_: Exception) {
                        null
                    }
                }

                Window(
                    onCloseRequest = ::exitApplication,
                    state = windowState,
                    title = AppMeta.APP_NAME,
                    icon = appIcon
                ) {
                    MainWorkspace(
                        configStore = configStore,
                        credentialStore = credentialStore,
                        themeOverride = action.themeOverride,
                        initialSessions = action.initialSessions
                    )
                }
            }
        }
    }
}
