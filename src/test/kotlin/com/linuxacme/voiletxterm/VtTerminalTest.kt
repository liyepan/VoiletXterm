package com.linuxacme.voiletxterm

import com.jediterm.terminal.TerminalColor
import com.jediterm.terminal.TextStyle
import com.linuxacme.voiletxterm.model.Protocol
import com.linuxacme.voiletxterm.model.SessionProfile
import com.linuxacme.voiletxterm.session.SessionState
import com.linuxacme.voiletxterm.session.SessionTransport
import com.linuxacme.voiletxterm.storage.CredentialStore
import com.linuxacme.voiletxterm.term.GridPos
import com.linuxacme.voiletxterm.term.JediTerminalEngine
import com.linuxacme.voiletxterm.term.KeyEncoder
import com.linuxacme.voiletxterm.term.TermPalette
import com.linuxacme.voiletxterm.term.TerminalController
import com.pty4j.PtyProcess
import com.pty4j.PtyProcessBuilder
import com.pty4j.WinSize
import org.junit.jupiter.api.Assertions.assertArrayEquals
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Assumptions.assumeTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.awt.event.KeyEvent as AwtKeyEvent
import java.io.File
import java.nio.charset.StandardCharsets
import java.nio.file.Files
import java.nio.file.Path
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

class VtTerminalTest {

    @Test
    fun jediTermBasicOutputSgr256AndTruecolor() {
        val engine = JediTerminalEngine(80, 24, 500, onReply = {}, onTitleChanged = {}, onBufferChanged = {})
        try {
            engine.feedText("\u001B[1;38;5;196mRED\u001B[0m \u001B[38;2;10;20;30;4mRGB\u001B[0m")
            engine.awaitIdle()

            val frame = engine.snapshotVisibleFrame(0)
            val row = frame.lines[0]
            assertEquals('R', row[0].char)
            assertEquals('E', row[1].char)
            assertEquals('D', row[2].char)
            assertTrue(row[0].style.hasOption(TextStyle.Option.BOLD))
            assertEquals(0xFFFF0000.toInt(), TermPalette.resolveArgb(row[0].style.foreground, true, true))
            assertEquals(TerminalColor.rgb(10, 20, 30), row[4].style.foreground)
            assertTrue(row[4].style.hasOption(TextStyle.Option.UNDERLINED))
        } finally {
            engine.close()
        }
    }

    @Test
    fun jediTermAlternateScreenPreservesPrimaryBufferAndCursor() {
        val engine = JediTerminalEngine(40, 10, 500, onReply = {}, onTitleChanged = {}, onBufferChanged = {})
        try {
            engine.feedText("Primary Line")
            engine.awaitIdle()
            val before = engine.snapshotVisibleFrame(0)
            assertEquals(0, before.cursorRow0)
            assertEquals(12, before.cursorCol0)

            engine.feedText("\u001B[?1049h\u001B[HInside Nano")
            engine.awaitIdle()
            val alt = engine.snapshotVisibleFrame(0)
            assertTrue(alt.usingAltScreen)
            assertTrue(engine.getScreenPlainText().startsWith("Inside Nano"))

            engine.feedText("\u001B[?1049l")
            engine.awaitIdle()
            val after = engine.snapshotVisibleFrame(0)
            assertFalse(after.usingAltScreen)
            assertTrue(engine.getScreenPlainText().startsWith("Primary Line"))
            assertEquals(12, after.cursorCol0)
        } finally {
            engine.close()
        }
    }

    @Test
    fun jediTermOscTitleAndDsrCursorPositionReply() {
        var title = ""
        val replies = mutableListOf<String>()
        val engine = JediTerminalEngine(
            80, 24, 500,
            onReply = { replies.add(String(it, StandardCharsets.UTF_8)) },
            onTitleChanged = { title = it },
            onBufferChanged = {}
        )
        try {
            engine.feedText("\u001B]0;user@server:~\u0007\u001B[5;10H\u001B[6n")
            engine.awaitIdle()
            assertEquals("user@server:~", title)
            assertTrue(replies.any { it == "\u001B[5;10R" }, "Expected DSR reply ESC[5;10R, got " + replies)
        } finally {
            engine.close()
        }
    }

    @Test
    fun jediTermCjkWideCharactersAndSelectionExtraction() {
        val engine = JediTerminalEngine(20, 5, 500, onReply = {}, onTitleChanged = {}, onBufferChanged = {})
        try {
            engine.feedText("A中文B")
            engine.awaitIdle()
            val frame = engine.snapshotVisibleFrame(0)
            val row = frame.lines[0]
            assertEquals('A', row[0].char)
            assertFalse(row[0].isDoubleWidth)
            assertEquals('中', row[1].char)
            assertTrue(row[1].isDoubleWidth)
            assertTrue(row[2].isContinuation)
            assertEquals('文', row[3].char)
            assertTrue(row[3].isDoubleWidth)
            assertTrue(row[4].isContinuation)
            assertEquals('B', row[5].char)
            assertEquals("A中文B", engine.extractText(GridPos(0, 0), GridPos(0, 5)))
        } finally {
            engine.close()
        }
    }

    @Test
    fun jediTermScrollbackAndInTabSearch() {
        val engine = JediTerminalEngine(40, 4, 200, onReply = {}, onTitleChanged = {}, onBufferChanged = {})
        try {
            for (i in 1..12) {
                engine.feedText("line " + i + " needle\r\n")
            }
            engine.awaitIdle()
            assertTrue(engine.historyCount >= 6, "Expected scrollback >= 6, got " + engine.historyCount)
            val matches = engine.search("NEEDLE", ignoreCase = true)
            assertEquals(12, matches.size)
        } finally {
            engine.close()
        }
    }

    @Test
    fun keyEncoderHandlesNanoCtrlKeysAltKeysDecckmAndFunctionKeys() {
        val engine = JediTerminalEngine(80, 24, 100, onReply = {}, onTitleChanged = {}, onBufferChanged = {})
        try {
            val undef = AwtKeyEvent.CHAR_UNDEFINED
            assertArrayEquals(byteArrayOf(0x18), KeyEncoder.encodeAwtKeyPressed(AwtKeyEvent.VK_X, undef, false, false, true, engine.terminal))
            assertArrayEquals(byteArrayOf(0x0F), KeyEncoder.encodeAwtKeyPressed(AwtKeyEvent.VK_O, undef, false, false, true, engine.terminal))
            assertArrayEquals(byteArrayOf(0x07), KeyEncoder.encodeAwtKeyPressed(AwtKeyEvent.VK_G, undef, false, false, true, engine.terminal))
            assertArrayEquals(byteArrayOf(0x17), KeyEncoder.encodeAwtKeyPressed(AwtKeyEvent.VK_W, undef, false, false, true, engine.terminal))
            assertArrayEquals(byteArrayOf(0x0B), KeyEncoder.encodeAwtKeyPressed(AwtKeyEvent.VK_K, undef, false, false, true, engine.terminal))
            assertArrayEquals(byteArrayOf(0x15), KeyEncoder.encodeAwtKeyPressed(AwtKeyEvent.VK_U, undef, false, false, true, engine.terminal))
            assertArrayEquals(byteArrayOf(0x03), KeyEncoder.encodeAwtKeyPressed(AwtKeyEvent.VK_C, undef, false, false, true, engine.terminal))

            assertArrayEquals("\u001Bu".toByteArray(), KeyEncoder.encodeAwtKeyPressed(AwtKeyEvent.VK_U, undef, false, true, false, engine.terminal))
            assertArrayEquals("\u001B/".toByteArray(), KeyEncoder.encodeAwtKeyPressed(AwtKeyEvent.VK_SLASH, undef, false, true, false, engine.terminal))

            assertArrayEquals("\u001B[A".toByteArray(), KeyEncoder.encodeAwtKeyPressed(AwtKeyEvent.VK_UP, undef, false, false, false, engine.terminal))
            engine.feedText("\u001B[?1h")
            engine.awaitIdle()
            assertArrayEquals("\u001BOA".toByteArray(), KeyEncoder.encodeAwtKeyPressed(AwtKeyEvent.VK_UP, undef, false, false, false, engine.terminal))

            assertArrayEquals("\u001B[Z".toByteArray(), KeyEncoder.encodeAwtKeyPressed(AwtKeyEvent.VK_TAB, '\t', true, false, false, engine.terminal))
            assertArrayEquals("\u001B[200~abc\rdef\u001B[201~".toByteArray(), KeyEncoder.encodePaste("abc\ndef", bracketed = true))
        } finally {
            engine.close()
        }
    }

    @Test
    fun realNanoOverPtyEditsSavesAndExitsCleanly(@TempDir tmp: Path) {
        val nanoBin = File("/usr/bin/nano")
        assumeTrue(nanoBin.exists() && nanoBin.canExecute(), "nano is not installed on this runner; skipping real nano E2E test")

        val targetFile = tmp.resolve("nano-e2e-test.txt")
        val exitedLatch = CountDownLatch(1)

        val ptyTransport = object : SessionTransport {
            @Volatile var proc: PtyProcess? = null
            override fun start(
                cols: Int,
                rows: Int,
                onData: (ByteArray) -> Unit,
                onConnected: () -> Unit,
                onDisconnected: (String) -> Unit
            ) {
                val env = HashMap(System.getenv())
                env["TERM"] = "xterm-256color"
                env["COLORTERM"] = "truecolor"
                env["LANG"] = "C.UTF-8"
                val p = PtyProcessBuilder(arrayOf(nanoBin.absolutePath, "--ignorercfiles", targetFile.toAbsolutePath().toString()))
                    .setEnvironment(env)
                    .setInitialColumns(cols)
                    .setInitialRows(rows)
                    .setRedirectErrorStream(true)
                    .start()
                proc = p
                onConnected()
                Thread({
                    val buf = ByteArray(4096)
                    val ins = p.inputStream
                    while (true) {
                        val n = try { ins.read(buf) } catch (_: Exception) { -1 }
                        if (n <= 0) break
                        onData(buf.copyOf(n))
                    }
                    val code = try { p.waitFor() } catch (_: Exception) { -1 }
                    onDisconnected("nano exited (" + code + ")")
                    exitedLatch.countDown()
                }, "nano-e2e-reader").apply { isDaemon = true; start() }
            }

            override fun write(bytes: ByteArray) {
                proc?.outputStream?.let { it.write(bytes); it.flush() }
            }

            override fun resize(cols: Int, rows: Int) {
                proc?.winSize = WinSize(cols, rows)
            }

            override fun close() {
                proc?.destroyForcibly()
            }
        }

        val controller = TerminalController(
            profile = SessionProfile(name = "nano-test", protocol = Protocol.SSH, host = "localhost"),
            credentialStore = CredentialStore(tmp),
            transportFactory = { ptyTransport }
        )

        try {
            controller.connect()

            var screen = ""
            val deadline = System.currentTimeMillis() + 5000
            while (System.currentTimeMillis() < deadline) {
                screen = controller.engine.getScreenPlainText()
                if (screen.contains("GNU nano") && screen.contains("^X") && screen.contains("^O")) break
                Thread.sleep(50)
            }
            assertTrue(screen.contains("GNU nano"), "Expected GNU nano header on screen, got:\n" + screen)
            assertTrue(screen.contains("^O") && screen.contains("^X"), "Expected nano bottom shortcut bar (^O, ^X), got:\n" + screen)

            val expectedLine = "Hello from VoiletXterm JediTerm v2.1.0!"
            controller.sendBytes(KeyEncoder.encodeText(expectedLine))
            Thread.sleep(150)

            assertTrue(controller.encodeAndSendAwtKey(AwtKeyEvent.VK_O, AwtKeyEvent.CHAR_UNDEFINED, false, false, true))
            Thread.sleep(200)
            assertTrue(controller.encodeAndSendAwtKey(AwtKeyEvent.VK_ENTER, '\n', false, false, false))
            Thread.sleep(200)
            assertTrue(controller.encodeAndSendAwtKey(AwtKeyEvent.VK_X, AwtKeyEvent.CHAR_UNDEFINED, false, false, true))

            assertTrue(exitedLatch.await(5, TimeUnit.SECONDS), "Expected nano to exit cleanly after Ctrl+O, Enter, Ctrl+X")
            assertEquals(SessionState.DISCONNECTED, controller.snapshot.value.state)
            assertTrue(Files.exists(targetFile), "Expected nano to create " + targetFile)
            val savedContent = Files.readString(targetFile, StandardCharsets.UTF_8).trim()
            assertEquals(expectedLine, savedContent)
        } finally {
            controller.close()
        }
    }
}
