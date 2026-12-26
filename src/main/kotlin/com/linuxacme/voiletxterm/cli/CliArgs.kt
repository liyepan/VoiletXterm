package com.linuxacme.voiletxterm.cli

import com.linuxacme.voiletxterm.model.AppMeta
import com.linuxacme.voiletxterm.model.Protocol
import com.linuxacme.voiletxterm.model.SessionProfile
import com.linuxacme.voiletxterm.model.ThemeMode

sealed class CliAction {
    data class PrintAndExit(val text: String, val exitCode: Int = 0) : CliAction()
    data object AskPass : CliAction()
    data class LaunchUi(
        val themeOverride: ThemeMode? = null,
        val initialSessions: List<SessionProfile> = emptyList()
    ) : CliAction()
}

object CliParser {
    fun helpText(): String = """
        ${AppMeta.APP_NAME} ${AppMeta.version} — Compose Multiplatform Material 3 终端工作台

        用法:
          voiletxterm [选项] [目标...]

        选项:
          -v, --version              显示版本号并退出
          -h, --help                 显示帮助信息并退出
          --theme <mode>             覆盖主题模式: system | auto | light | dark

        目标格式:
          user@host[:port]           直接发起 SSH 连接
          ssh://[user@]host[:port]   直接发起 SSH 连接
          telnet://host[:port]       直接发起 Telnet 连接
          serial:<port>[@baud]       直接打开串口连接 (例: serial:/dev/ttyUSB0@115200)
    """.trimIndent()

    fun parse(args: Array<String>): CliAction {
        var themeOverride: ThemeMode? = null
        val sessions = mutableListOf<SessionProfile>()
        var i = 0
        while (i < args.size) {
            when (val arg = args[i]) {
                "--askpass" -> return CliAction.AskPass
                "-v", "--version" -> return CliAction.PrintAndExit("${AppMeta.APP_NAME} ${AppMeta.version}")
                "-h", "--help" -> return CliAction.PrintAndExit(helpText())
                "--theme" -> {
                    val value = args.getOrNull(i + 1)
                        ?: return CliAction.PrintAndExit("错误: --theme 需要参数 (system|auto|light|dark)", 2)
                    themeOverride = parseTheme(value)
                        ?: return CliAction.PrintAndExit("错误: 未知主题模式 '$value' (可选: system|auto|light|dark)", 2)
                    i++
                }
                else -> {
                    if (arg.startsWith("--theme=")) {
                        val value = arg.substringAfter("=")
                        themeOverride = parseTheme(value)
                            ?: return CliAction.PrintAndExit("错误: 未知主题模式 '$value'", 2)
                    } else if (!arg.startsWith("-")) {
                        val parsed = parseTargetUri(arg)
                        if (parsed != null) {
                            sessions.add(parsed)
                        } else {
                            return CliAction.PrintAndExit("错误: 无法解析目标 '$arg'", 2)
                        }
                    }
                }
            }
            i++
        }
        return CliAction.LaunchUi(themeOverride = themeOverride, initialSessions = sessions)
    }

    private fun parseTheme(raw: String): ThemeMode? = when (raw.trim().lowercase()) {
        "system" -> ThemeMode.SYSTEM
        "auto" -> ThemeMode.AUTO
        "light" -> ThemeMode.LIGHT
        "dark" -> ThemeMode.DARK
        else -> null
    }

    fun parseTargetUri(raw: String): SessionProfile? {
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return null

        // serial:/dev/ttyUSB0@115200 or serial://COM3@9600
        if (trimmed.startsWith("serial:", ignoreCase = true)) {
            val rest = trimmed.substring(7).removePrefix("//")
            if (rest.isBlank()) return null
            val parts = rest.split("@", limit = 2)
            val portName = parts[0].trim()
            if (portName.isEmpty()) return null
            val baud = parts.getOrNull(1)?.trim()?.toIntOrNull() ?: 115200
            return SessionProfile(
                name = "$portName@$baud",
                protocol = Protocol.SERIAL,
                serialPort = portName,
                baudRate = baud
            )
        }

        // telnet://host[:port]
        if (trimmed.startsWith("telnet://", ignoreCase = true)) {
            val rest = trimmed.substring(9).trim().removeSuffix("/")
            if (rest.isEmpty()) return null
            val (host, port) = splitHostPort(rest, 23) ?: return null
            return SessionProfile(
                name = "telnet://$host" + if (port != 23) ":$port" else "",
                protocol = Protocol.TELNET,
                host = host,
                port = port
            )
        }

        // ssh://[user@]host[:port] or [user@]host[:port]
        val sshRest = if (trimmed.startsWith("ssh://", ignoreCase = true)) {
            trimmed.substring(6).trim().removeSuffix("/")
        } else {
            trimmed
        }
        if (sshRest.isEmpty()) return null
        val user: String
        val hostPortPart: String
        val atIdx = sshRest.lastIndexOf('@')
        if (atIdx >= 0) {
            user = sshRest.substring(0, atIdx).trim()
            hostPortPart = sshRest.substring(atIdx + 1).trim()
        } else {
            user = ""
            hostPortPart = sshRest
        }
        val (host, port) = splitHostPort(hostPortPart, 22) ?: return null
        return SessionProfile(
            name = if (user.isNotEmpty()) "$user@$host" else host,
            protocol = Protocol.SSH,
            host = host,
            port = port,
            username = user
        )
    }

    private fun splitHostPort(input: String, defaultPort: Int): Pair<String, Int>? {
        if (input.isEmpty()) return null
        // IPv6 literal [::1]:2222
        if (input.startsWith("[")) {
            val closeIdx = input.indexOf(']')
            if (closeIdx < 0) return null
            val host = input.substring(1, closeIdx)
            val after = input.substring(closeIdx + 1)
            val port = if (after.startsWith(":")) {
                after.substring(1).toIntOrNull() ?: return null
            } else if (after.isEmpty()) {
                defaultPort
            } else {
                return null
            }
            return host to port
        }
        val colonIdx = input.lastIndexOf(':')
        if (colonIdx > 0 && input.indexOf(':') == colonIdx) {
            val host = input.substring(0, colonIdx).trim()
            val port = input.substring(colonIdx + 1).trim().toIntOrNull() ?: return null
            if (host.isEmpty() || port !in 1..65535) return null
            return host to port
        }
        return input to defaultPort
    }
}
