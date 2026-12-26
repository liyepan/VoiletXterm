package com.linuxacme.voiletxterm

import com.linuxacme.voiletxterm.term.GridPos
import com.linuxacme.voiletxterm.term.KeyEncoder
import com.linuxacme.voiletxterm.term.SpecialKey
import com.linuxacme.voiletxterm.term.TermColor
import com.linuxacme.voiletxterm.term.TerminalBuffer
import com.linuxacme.voiletxterm.term.VtParser
import org.junit.jupiter.api.Assertions.assertArrayEquals
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class VtTerminalTest {

    @Test
    fun basicOutputSgr256AndTruecolor() {
        val buf = TerminalBuffer(80, 24)
        val parser = VtParser(buf)
        parser.feedText("\u001B[1;38;5;196mRED\u001B[0m \u001B[38;2;10;20;30;4mRGB\u001B[0m")

        val line = buf.getScreenLine(0)
        assertEquals("RED RGB", line.toPlainString())
        assertTrue(line.cells[0].style.bold)
        assertEquals(TermColor.Indexed(196), line.cells[0].style.fg)
        assertEquals(TermColor.Rgb(10, 20, 30), line.cells[4].style.fg)
        assertTrue(line.cells[4].style.underline)
    }

    @Test
    fun alternateScreenPreservesPrimaryBufferAndCursor() {
        val buf = TerminalBuffer(40, 10)
        val parser = VtParser(buf)
        parser.feedText("Primary Line")
        assertEquals(0, buf.cursorRow)
        assertEquals(12, buf.cursorCol)

        parser.feedText("\u001B[?1049h")
        assertTrue(buf.usingAltScreen)
        parser.feedText("Inside Vim")
        assertEquals("Inside Vim", buf.getScreenLine(0).toPlainString())

        parser.feedText("\u001B[?1049l")
        assertFalse(buf.usingAltScreen)
        assertEquals("Primary Line", buf.getScreenLine(0).toPlainString())
        assertEquals(12, buf.cursorCol)
    }

    @Test
    fun oscTitleAndDsrCursorPositionReply() {
        val buf = TerminalBuffer(80, 24)
        var title = ""
        val replies = mutableListOf<String>()
        val parser = VtParser(
            buffer = buf,
            onReply = { replies.add(String(it)) },
            onTitleChanged = { title = it }
        )
        parser.feedText("\u001B]0;user@server:~\u0007\u001B[5;10H\u001B[6n")
        assertEquals("user@server:~", title)
        assertEquals("user@server:~", buf.title)
        assertEquals(listOf("\u001B[5;10R"), replies)
    }

    @Test
    fun cjkWideCharactersAndSelectionExtraction() {
        val buf = TerminalBuffer(20, 5)
        val parser = VtParser(buf)
        parser.feedText("A中文B")
        val line = buf.getScreenLine(0)
        assertEquals('A'.code, line.cells[0].codePoint)
        assertEquals(1, line.cells[0].width)
        assertEquals('中'.code, line.cells[1].codePoint)
        assertEquals(2, line.cells[1].width)
        assertTrue(line.cells[2].isContinuation)
        assertEquals('文'.code, line.cells[3].codePoint)
        assertEquals(2, line.cells[3].width)
        assertTrue(line.cells[4].isContinuation)
        assertEquals('B'.code, line.cells[5].codePoint)
        assertEquals("A中文B", buf.extractText(GridPos(0, 0), GridPos(0, 5)))
    }

    @Test
    fun scrollbackAndInTabSearch() {
        val buf = TerminalBuffer(40, 4, maxScrollback = 100)
        val parser = VtParser(buf)
        for (i in 1..10) {
            parser.feedText("line $i needle\r\n")
        }
        assertTrue(buf.scrollbackSize >= 6)
        val matches = buf.search("NEEDLE", ignoreCase = true)
        assertEquals(10, matches.size)
    }

    @Test
    fun keyEncoderHandlesDecckmModifiersCtrlAndBracketedPaste() {
        assertArrayEquals("\u001B[A".toByteArray(), KeyEncoder.encodeSpecial(SpecialKey.UP, applicationCursor = false))
        assertArrayEquals("\u001BOA".toByteArray(), KeyEncoder.encodeSpecial(SpecialKey.UP, applicationCursor = true))
        assertArrayEquals("\u001B[1;5C".toByteArray(), KeyEncoder.encodeSpecial(SpecialKey.RIGHT, ctrl = true))
        assertArrayEquals("\u001B[Z".toByteArray(), KeyEncoder.encodeSpecial(SpecialKey.TAB, shift = true))
        assertArrayEquals(byteArrayOf(3), KeyEncoder.encodeCtrlChar('c'))
        assertArrayEquals("\u001B[200~abc\rdef\u001B[201~".toByteArray(), KeyEncoder.encodePaste("abc\ndef", bracketed = true))
    }
}
