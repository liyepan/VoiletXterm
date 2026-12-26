package com.linuxacme.voiletxterm.model

import kotlinx.serialization.Serializable
import java.util.Properties
import java.util.UUID

object AppMeta {
    val version: String by lazy {
        val props = Properties()
        AppMeta::class.java.classLoader.getResourceAsStream("voiletxterm-version.properties")?.use {
            props.load(it)
        }
        props.getProperty("version")?.trim()?.takeIf { it.isNotEmpty() } ?: "2.0.0"
    }
    const val APP_NAME = "VoiletXterm"
}

@Serializable
enum class Protocol(val displayName: String) {
    SSH("SSH"),
    TELNET("Telnet"),
    SERIAL("串口")
}

@Serializable
enum class ThemeMode(val label: String) {
    SYSTEM("跟随系统"),
    AUTO("按时间自动 (06:00–18:00)"),
    LIGHT("浅色"),
    DARK("深色")
}

@Serializable
enum class SeedPalette(val label: String, val accentHex: Long) {
    VIOLET("紫罗兰", 0xFF6750A4),
    OCEAN("深海蓝", 0xFF0061A4),
    EMERALD("翡翠青", 0xFF006C4C),
    ROSE("玫瑰金", 0xFF984061)
}

@Serializable
enum class SerialParity(val label: String) {
    NONE("None"),
    EVEN("Even"),
    ODD("Odd")
}

@Serializable
enum class SerialFlowControl(val label: String) {
    NONE("None"),
    RTS_CTS("RTS/CTS"),
    XON_XOFF("XON/XOFF")
}

@Serializable
data class SessionProfile(
    val id: String = UUID.randomUUID().toString(),
    val name: String = "",
    val protocol: Protocol = Protocol.SSH,
    // SSH & Telnet
    val host: String = "",
    val port: Int = 22,
    val username: String = "",
    val identityFile: String = "",
    val extraSshArgs: String = "",
    val hasSavedPassword: Boolean = false,
    // Serial
    val serialPort: String = "",
    val baudRate: Int = 115200,
    val dataBits: Int = 8,
    val parity: SerialParity = SerialParity.NONE,
    val stopBits: Int = 1,
    val flowControl: SerialFlowControl = SerialFlowControl.NONE,
    val localEcho: Boolean = false,
    // Grouping / metadata
    val group: String = "",
    val lastUsedAt: Long = 0L
) {
    fun effectiveTitle(): String {
        if (name.isNotBlank()) return name.trim()
        return when (protocol) {
            Protocol.SSH -> {
                val userPrefix = if (username.isNotBlank()) "${username}@" else ""
                val portSuffix = if (port != 22 && port > 0) ":$port" else ""
                "${userPrefix}${host.ifBlank { "ssh" }}${portSuffix}"
            }
            Protocol.TELNET -> {
                val portSuffix = if (port != 23 && port > 0) ":$port" else ""
                "telnet://${host.ifBlank { "host" }}${portSuffix}"
            }
            Protocol.SERIAL -> {
                "${serialPort.ifBlank { "serial" }}@${baudRate}"
            }
        }
    }

    fun subtitle(): String = when (protocol) {
        Protocol.SSH -> {
            val userPart = if (username.isNotBlank()) "$username@" else ""
            "$userPart$host:$port"
        }
        Protocol.TELNET -> "$host:$port"
        Protocol.SERIAL -> "$serialPort · ${baudRate} ${dataBits}${parity.name.first()}${stopBits}"
    }
}

@Serializable
data class AppConfig(
    val themeMode: ThemeMode = ThemeMode.SYSTEM,
    val seedPalette: SeedPalette = SeedPalette.VIOLET,
    val fontFamily: String = "JetBrains Mono NL",
    val fontSizeSp: Float = 14f,
    val scrollbackLines: Int = 5000,
    val autoCopyOnSelect: Boolean = true,
    val sidebarVisible: Boolean = true,
    val sidebarWidthDp: Float = 268f,
    val windowWidthDp: Float = 1280f,
    val windowHeightDp: Float = 820f
)
