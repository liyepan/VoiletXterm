package com.linuxacme.voiletxterm

import com.linuxacme.voiletxterm.model.Protocol
import com.linuxacme.voiletxterm.model.SessionProfile
import com.linuxacme.voiletxterm.session.SessionTransport
import com.linuxacme.voiletxterm.storage.CredentialStore
import com.linuxacme.voiletxterm.term.GridPos
import com.linuxacme.voiletxterm.term.TerminalController
import com.linuxacme.voiletxterm.ui.ClipboardActions
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.io.ByteArrayOutputStream
import java.nio.charset.StandardCharsets
import java.nio.file.Path

class ClipboardActionsTest {

    private class RecordingTransport : SessionTransport {
        val written = ByteArrayOutputStream()
        override fun start(
            cols: Int,
            rows: Int,
            onData: (ByteArray) -> Unit,
            onConnected: () -> Unit,
            onDisconnected: (String) -> Unit
        ) {
            onConnected()
        }
        override fun write(bytes: ByteArray) {
            synchronized(written) { written.write(bytes) }
        }
        override fun resize(cols: Int, rows: Int) {}
        override fun close() {}
        fun text(): String = synchronized(written) { String(written.toByteArray(), StandardCharsets.UTF_8) }
    }

    private fun controller(tmp: Path, transport: RecordingTransport) = TerminalController(
        profile = SessionProfile(name = "clip", protocol = Protocol.SSH, host = "localhost"),
        credentialStore = CredentialStore(tmp),
        transportFactory = { transport }
    ).also { it.connect() }

    @Test
    fun copyButtonCopiesSelectionAndKeepsIt(@TempDir tmp: Path) {
        val transport = RecordingTransport()
        val c = controller(tmp, transport)
        try {
            assertFalse(ClipboardActions.hasSelection(c))
            var copied: String? = null
            assertFalse(ClipboardActions.copySelection(c) { copied = it })
            assertEquals(null, copied)

            c.engine.feedText("hello world")
            c.engine.awaitIdle()
            c.setSelection(GridPos(0, 0), GridPos(0, 4))
            assertTrue(ClipboardActions.hasSelection(c))
            assertTrue(ClipboardActions.copySelection(c) { copied = it })
            assertEquals("hello", copied)
            // Selection must survive the copy
            assertEquals("hello", c.getSelectedText())
            assertTrue(ClipboardActions.hasSelection(c))
        } finally {
            c.close()
        }
    }

    @Test
    fun pasteButtonHonorsBracketedPasteMode(@TempDir tmp: Path) {
        val transport = RecordingTransport()
        val c = controller(tmp, transport)
        try {
            assertFalse(ClipboardActions.pasteClipboard(c) { null })
            assertFalse(ClipboardActions.pasteClipboard(c) { "" })

            assertTrue(ClipboardActions.pasteClipboard(c) { "abc" })
            assertEquals("abc", transport.text())

            c.engine.feedText("\u001B[?2004h")
            c.engine.awaitIdle()
            assertTrue(c.engine.bracketedPasteMode)
            assertTrue(ClipboardActions.pasteClipboard(c) { "x\ny" })
            assertEquals("abc\u001B[200~x\ry\u001B[201~", transport.text())
        } finally {
            c.close()
        }
    }
}
