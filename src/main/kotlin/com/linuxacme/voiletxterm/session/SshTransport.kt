package com.linuxacme.voiletxterm.session

import com.linuxacme.voiletxterm.model.SessionProfile
import com.linuxacme.voiletxterm.storage.CredentialStore
import com.pty4j.PtyProcess
import com.pty4j.PtyProcessBuilder
import com.pty4j.WinSize
import java.io.File
import java.nio.charset.StandardCharsets
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.attribute.PosixFilePermissions
import java.util.concurrent.atomic.AtomicBoolean

class SshTransport(
    private val profile: SessionProfile,
    private val credentialStore: CredentialStore
) : SessionTransport {

    @Volatile private var process: PtyProcess? = null
    @Volatile private var desiredCols: Int = 80
    @Volatile private var desiredRows: Int = 24
    private var readerThread: Thread? = null
    private val closed = AtomicBoolean(false)
    private var askpassScript: Path? = null
    private var askpassSecretFile: Path? = null

    override fun start(
        cols: Int,
        rows: Int,
        onData: (ByteArray) -> Unit,
        onConnected: () -> Unit,
        onDisconnected: (String) -> Unit
    ) {
        desiredCols = cols.coerceAtLeast(10)
        desiredRows = rows.coerceAtLeast(4)
        val thread = Thread({
            try {
                val cmd = buildSshCommand()
                val env = HashMap(System.getenv())
                env["TERM"] = "xterm-256color"
                env["COLORTERM"] = "truecolor"
                env.putIfAbsent("LANG", "en_US.UTF-8")

                val savedPassword = if (profile.hasSavedPassword) {
                    credentialStore.loadPassword(profile.id)
                } else {
                    null
                }

                if (!savedPassword.isNullOrEmpty()) {
                    val script = createAskpassHelper(savedPassword)
                    env["SSH_ASKPASS"] = script.toAbsolutePath().toString()
                    env["SSH_ASKPASS_REQUIRE"] = "force"
                    env.putIfAbsent("DISPLAY", ":0")
                }

                val initCols = desiredCols
                val initRows = desiredRows
                val builder = PtyProcessBuilder(cmd.toTypedArray())
                    .setEnvironment(env)
                    .setInitialColumns(initCols)
                    .setInitialRows(initRows)
                    .setRedirectErrorStream(true)
                    .setDirectory(System.getProperty("user.home"))

                val proc = builder.start()
                process = proc

                val latestC = desiredCols
                val latestR = desiredRows
                if (latestC != initCols || latestR != initRows) {
                    try {
                        proc.winSize = WinSize(latestC, latestR)
                    } catch (_: Exception) {
                    }
                }

                onConnected()

                val input = proc.inputStream
                val buf = ByteArray(8192)
                while (!closed.get()) {
                    val n = input.read(buf)
                    if (n < 0) break
                    if (n > 0) {
                        onData(buf.copyOf(n))
                    }
                }

                val exitCode = try {
                    proc.waitFor()
                } catch (_: InterruptedException) {
                    -1
                }
                cleanupAskpass()
                if (!closed.get()) {
                    onDisconnected("SSH 进程已退出 (code=$exitCode)")
                }
            } catch (e: Exception) {
                cleanupAskpass()
                if (!closed.get()) {
                    onDisconnected("SSH 启动失败: " + (e.message ?: e.javaClass.simpleName))
                }
            }
        }, "voiletxterm-ssh-" + profile.id.take(8))
        thread.isDaemon = true
        readerThread = thread
        thread.start()
    }

    private fun buildSshCommand(): List<String> {
        val os = System.getProperty("os.name").lowercase()
        val sshBin = if (os.contains("win")) {
            val sysSsh = File("C:\\Windows\\System32\\OpenSSH\\ssh.exe")
            if (sysSsh.exists()) sysSsh.absolutePath else "ssh"
        } else {
            "ssh"
        }

        val cmd = mutableListOf(sshBin)
        if (profile.port > 0 && profile.port != 22) {
            cmd.add("-p")
            cmd.add(profile.port.toString())
        }
        if (profile.identityFile.isNotBlank()) {
            cmd.add("-i")
            cmd.add(expandHome(profile.identityFile.trim()))
        }
        if (profile.extraSshArgs.isNotBlank()) {
            cmd.addAll(splitArgs(profile.extraSshArgs))
        }
        val target = if (profile.username.isNotBlank()) {
            profile.username.trim() + "@" + profile.host.trim()
        } else {
            profile.host.trim()
        }
        cmd.add(target)
        return cmd
    }

    private fun createAskpassHelper(password: String): Path {
        val os = System.getProperty("os.name").lowercase()
        val tmpDir = Files.createTempDirectory("voiletxterm-askpass-")
        val secretFile = tmpDir.resolve("secret")
        Files.write(secretFile, password.toByteArray(StandardCharsets.UTF_8))
        askpassSecretFile = secretFile

        return if (os.contains("win")) {
            val script = tmpDir.resolve("askpass.cmd")
            val content = listOf(
                "@echo off",
                "set \"PROMPT=%~1\"",
                "echo %PROMPT% | findstr /I /C:\"continue connecting\" >nul",
                "if %ERRORLEVEL%==0 (",
                "  echo yes",
                ") else (",
                "  type \"" + secretFile.toAbsolutePath().toString() + "\"",
                ")"
            ).joinToString("\r\n") + "\r\n"
            Files.writeString(script, content, StandardCharsets.UTF_8)
            askpassScript = script
            script
        } else {
            try {
                Files.setPosixFilePermissions(tmpDir, PosixFilePermissions.fromString("rwx------"))
                Files.setPosixFilePermissions(secretFile, PosixFilePermissions.fromString("rw-------"))
            } catch (_: Exception) {
            }
            val script = tmpDir.resolve("askpass.sh")
            val escapedSecret = secretFile.toAbsolutePath().toString().replace("'", "'\\''")
            val content = listOf(
                "#!/bin/sh",
                "case \"\$1\" in",
                "  *\"continue connecting\"*) printf 'yes\\n' ;;",
                "  *) cat '$escapedSecret' ; printf '\\n' ;;",
                "esac"
            ).joinToString("\n") + "\n"
            Files.writeString(script, content, StandardCharsets.UTF_8)
            try {
                Files.setPosixFilePermissions(script, PosixFilePermissions.fromString("rwx------"))
            } catch (_: Exception) {
                script.toFile().setExecutable(true, true)
            }
            askpassScript = script
            script
        }
    }

    private fun cleanupAskpass() {
        try {
            askpassSecretFile?.let { Files.deleteIfExists(it) }
            askpassScript?.let {
                Files.deleteIfExists(it)
                Files.deleteIfExists(it.parent)
            }
        } catch (_: Exception) {
        } finally {
            askpassSecretFile = null
            askpassScript = null
        }
    }

    override fun write(bytes: ByteArray) {
        try {
            val out = process?.outputStream ?: return
            out.write(bytes)
            out.flush()
        } catch (_: Exception) {
        }
    }

    override fun resize(cols: Int, rows: Int) {
        desiredCols = cols.coerceAtLeast(10)
        desiredRows = rows.coerceAtLeast(4)
        try {
            process?.winSize = WinSize(desiredCols, desiredRows)
        } catch (_: Exception) {
        }
    }

    override fun close() {
        if (!closed.compareAndSet(false, true)) return
        try {
            process?.destroyForcibly()
        } catch (_: Exception) {
        }
        cleanupAskpass()
    }

    companion object {
        private fun expandHome(path: String): String {
            return if (path.startsWith("~/") || path == "~") {
                System.getProperty("user.home") + path.substring(1)
            } else {
                path
            }
        }

        private fun splitArgs(raw: String): List<String> {
            val out = mutableListOf<String>()
            val current = StringBuilder()
            var quote: Char? = null
            for (ch in raw) {
                when {
                    quote != null -> {
                        if (ch == quote) quote = null else current.append(ch)
                    }
                    ch == '"' || ch == '\'' -> quote = ch
                    ch.isWhitespace() -> {
                        if (current.isNotEmpty()) {
                            out.add(current.toString())
                            current.setLength(0)
                        }
                    }
                    else -> current.append(ch)
                }
            }
            if (current.isNotEmpty()) out.add(current.toString())
            return out
        }
    }
}
