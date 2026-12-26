package com.linuxacme.voiletxterm.term

import java.nio.ByteBuffer
import java.nio.CharBuffer
import java.nio.charset.CodingErrorAction
import java.nio.charset.StandardCharsets

class VtParser(
    private val buffer: TerminalBuffer,
    private val onReply: (ByteArray) -> Unit = {},
    private val onBell: () -> Unit = {},
    private val onTitleChanged: (String) -> Unit = {}
) {
    private enum class State {
        GROUND,
        ESCAPE,
        ESCAPE_INTERMEDIATE,
        CSI_ENTRY,
        CSI_PARAM,
        OSC_STRING,
        OSC_ESC,
        DCS_IGNORE,
        DCS_ESC
    }

    private var state = State.GROUND
    private val csiBuf = StringBuilder()
    private val oscBuf = StringBuilder()
    private var escIntermediate: Char = '\u0000'

    private val utf8Decoder = StandardCharsets.UTF_8.newDecoder()
        .onMalformedInput(CodingErrorAction.REPLACE)
        .onUnmappableCharacter(CodingErrorAction.REPLACE)
    private var pendingBytes = ByteArray(0)
    private var highSurrogate: Char = '\u0000'

    fun feed(bytes: ByteArray, offset: Int = 0, length: Int = bytes.size - offset) {
        if (length <= 0) return
        val combined = if (pendingBytes.isEmpty()) {
            ByteBuffer.wrap(bytes, offset, length)
        } else {
            val merged = ByteArray(pendingBytes.size + length)
            System.arraycopy(pendingBytes, 0, merged, 0, pendingBytes.size)
            System.arraycopy(bytes, offset, merged, pendingBytes.size, length)
            pendingBytes = ByteArray(0)
            ByteBuffer.wrap(merged)
        }

        val charBuf = CharBuffer.allocate(combined.remaining() + 4)
        utf8Decoder.decode(combined, charBuf, false)
        if (combined.hasRemaining()) {
            pendingBytes = ByteArray(combined.remaining())
            combined.get(pendingBytes)
        }
        charBuf.flip()
        while (charBuf.hasRemaining()) {
            val ch = charBuf.get()
            if (Character.isHighSurrogate(ch)) {
                highSurrogate = ch
            } else if (Character.isLowSurrogate(ch) && highSurrogate != '\u0000') {
                val cp = Character.toCodePoint(highSurrogate, ch)
                highSurrogate = '\u0000'
                processCodePoint(cp)
            } else {
                if (highSurrogate != '\u0000') {
                    processCodePoint(0xFFFD)
                    highSurrogate = '\u0000'
                }
                processCodePoint(ch.code)
            }
        }
    }

    fun feedText(text: String) {
        feed(text.toByteArray(StandardCharsets.UTF_8))
    }

    private fun processCodePoint(cp: Int) {
        when (state) {
            State.GROUND -> handleGround(cp)
            State.ESCAPE -> handleEscape(cp)
            State.ESCAPE_INTERMEDIATE -> handleEscapeIntermediate(cp)
            State.CSI_ENTRY, State.CSI_PARAM -> handleCsi(cp)
            State.OSC_STRING -> handleOsc(cp)
            State.OSC_ESC -> {
                if (cp == '\\'.code) {
                    finishOsc()
                    state = State.GROUND
                } else {
                    oscBuf.append('\u001B')
                    state = State.OSC_STRING
                    handleOsc(cp)
                }
            }
            State.DCS_IGNORE -> {
                if (cp == 0x1B) state = State.DCS_ESC
                else if (cp == 0x07) state = State.GROUND
            }
            State.DCS_ESC -> {
                state = if (cp == '\\'.code) State.GROUND else State.DCS_IGNORE
            }
        }
    }

    private fun handleGround(cp: Int) {
        when (cp) {
            0x00, 0x05 -> Unit
            0x07 -> onBell()
            0x08 -> buffer.backspace()
            0x09 -> buffer.tab()
            0x0A, 0x0B, 0x0C -> {
                buffer.lineFeed()
                if (buffer.lineFeedNewLineMode) buffer.carriageReturn()
            }
            0x0D -> buffer.carriageReturn()
            0x0E -> buffer.decSpecialGraphics = true
            0x0F -> buffer.decSpecialGraphics = false
            0x1B -> {
                escIntermediate = '\u0000'
                state = State.ESCAPE
            }
            else -> {
                if (cp >= 0x20 && cp != 0x7F) {
                    buffer.putCodePoint(cp, wcwidth(cp))
                }
            }
        }
    }

    private fun handleEscape(cp: Int) {
        when (cp) {
            '['.code -> {
                csiBuf.setLength(0)
                state = State.CSI_ENTRY
            }
            ']'.code -> {
                oscBuf.setLength(0)
                state = State.OSC_STRING
            }
            'P'.code, 'X'.code, '^'.code, '_'.code -> {
                state = State.DCS_IGNORE
            }
            '('.code, ')'.code, '*'.code, '+'.code, '#'.code -> {
                escIntermediate = cp.toChar()
                state = State.ESCAPE_INTERMEDIATE
            }
            '7'.code -> {
                buffer.saveCursor()
                state = State.GROUND
            }
            '8'.code -> {
                buffer.restoreCursor()
                state = State.GROUND
            }
            'D'.code -> {
                buffer.lineFeed()
                state = State.GROUND
            }
            'E'.code -> {
                buffer.carriageReturn()
                buffer.lineFeed()
                state = State.GROUND
            }
            'H'.code -> {
                buffer.setTabStop()
                state = State.GROUND
            }
            'M'.code -> {
                buffer.reverseIndex()
                state = State.GROUND
            }
            'c'.code -> {
                buffer.reset()
                state = State.GROUND
            }
            '='.code, '>'.code -> {
                state = State.GROUND
            }
            else -> state = State.GROUND
        }
    }

    private fun handleEscapeIntermediate(cp: Int) {
        if (escIntermediate == '(') {
            buffer.decSpecialGraphics = (cp == '0'.code)
        } else if (escIntermediate == '#' && cp == '8'.code) {
            for (r in 0 until buffer.rows) {
                val line = buffer.getScreenLine(r)
                for (c in 0 until buffer.cols) {
                    line.cells[c] = Cell('E'.code)
                }
            }
        }
        state = State.GROUND
    }

    private fun handleCsi(cp: Int) {
        if (cp < 0x20) {
            if (cp == 0x1B) {
                state = State.ESCAPE
            } else if (cp == 0x08) {
                buffer.backspace()
            } else if (cp == 0x0D) {
                buffer.carriageReturn()
            } else if (cp == 0x0A) {
                buffer.lineFeed()
            }
            return
        }
        if (cp in 0x40..0x7E) {
            dispatchCsi(csiBuf.toString(), cp.toChar())
            state = State.GROUND
        } else {
            if (csiBuf.length < 128) csiBuf.append(cp.toChar())
            state = State.CSI_PARAM
        }
    }

    private fun handleOsc(cp: Int) {
        when (cp) {
            0x07 -> {
                finishOsc()
                state = State.GROUND
            }
            0x1B -> state = State.OSC_ESC
            else -> {
                if (oscBuf.length < 1024) oscBuf.appendCodePoint(cp)
            }
        }
    }

    private fun finishOsc() {
        val raw = oscBuf.toString()
        val sep = raw.indexOf(';')
        if (sep < 0) return
        val cmd = raw.substring(0, sep)
        val payload = raw.substring(sep + 1)
        when (cmd) {
            "0", "1", "2" -> {
                buffer.title = payload
                onTitleChanged(payload)
            }
            "10" -> if (payload == "?") onReply("\u001B]10;rgb:e6e6/e1e1/e5e5\u0007".toByteArray())
            "11" -> if (payload == "?") onReply("\u001B]11;rgb:1414/1212/1818\u0007".toByteArray())
        }
    }

    private fun dispatchCsi(rawParams: String, finalChar: Char) {
        val isPrivate = rawParams.startsWith("?")
        val isGreater = rawParams.startsWith(">")
        val cleaned = when {
            isPrivate || isGreater -> rawParams.substring(1)
            rawParams.startsWith("!") -> rawParams.substring(1)
            else -> rawParams
        }
        val paramPart = cleaned.trimEnd(' ', '!', '"', '\'', '$')
        val params = if (paramPart.isEmpty()) {
            emptyList()
        } else {
            paramPart.split(';').map { it.substringBefore(':').toIntOrNull() ?: 0 }
        }
        fun p(index: Int, default: Int): Int {
            val v = params.getOrNull(index) ?: 0
            return if (v == 0) default else v
        }

        if (isPrivate) {
            when (finalChar) {
                'h' -> params.forEach { setDecPrivateMode(it, true) }
                'l' -> params.forEach { setDecPrivateMode(it, false) }
            }
            return
        }

        if (isGreater) {
            if (finalChar == 'c') {
                onReply("\u001B[>0;200;0c".toByteArray())
            }
            return
        }

        when (finalChar) {
            'A' -> {
                buffer.pendingWrap = false
                val limit = if (buffer.cursorRow >= buffer.scrollTop) buffer.scrollTop else 0
                buffer.cursorRow = (buffer.cursorRow - p(0, 1)).coerceAtLeast(limit)
            }
            'B', 'e' -> {
                buffer.pendingWrap = false
                val limit = if (buffer.cursorRow <= buffer.scrollBottom) buffer.scrollBottom else buffer.rows - 1
                buffer.cursorRow = (buffer.cursorRow + p(0, 1)).coerceAtMost(limit)
            }
            'C', 'a' -> {
                buffer.pendingWrap = false
                buffer.cursorCol = (buffer.cursorCol + p(0, 1)).coerceAtMost(buffer.cols - 1)
            }
            'D' -> {
                buffer.pendingWrap = false
                buffer.cursorCol = (buffer.cursorCol - p(0, 1)).coerceAtLeast(0)
            }
            'E' -> {
                buffer.pendingWrap = false
                buffer.cursorCol = 0
                buffer.cursorRow = (buffer.cursorRow + p(0, 1)).coerceAtMost(buffer.rows - 1)
            }
            'F' -> {
                buffer.pendingWrap = false
                buffer.cursorCol = 0
                buffer.cursorRow = (buffer.cursorRow - p(0, 1)).coerceAtLeast(0)
            }
            'G', '\u0060' -> {
                buffer.pendingWrap = false
                buffer.cursorCol = (p(0, 1) - 1).coerceIn(0, buffer.cols - 1)
            }
            'H', 'f' -> {
                buffer.moveCursorTo(p(0, 1), p(1, 1))
            }
            'd' -> {
                buffer.pendingWrap = false
                buffer.cursorRow = (p(0, 1) - 1).coerceIn(0, buffer.rows - 1)
            }
            'J' -> buffer.eraseInDisplay(params.getOrNull(0) ?: 0)
            'K' -> buffer.eraseInLine(params.getOrNull(0) ?: 0)
            'X' -> buffer.eraseCharacters(p(0, 1))
            'L' -> buffer.insertLines(p(0, 1))
            'M' -> buffer.deleteLines(p(0, 1))
            '@' -> buffer.insertCells(p(0, 1))
            'P' -> buffer.deleteCells(p(0, 1))
            'S' -> buffer.scrollUp(p(0, 1))
            'T' -> buffer.scrollDown(p(0, 1))
            'r' -> {
                val top = p(0, 1)
                val bottom = p(1, buffer.rows)
                buffer.setScrollRegion(top, bottom)
            }
            's' -> buffer.saveCursor()
            'u' -> buffer.restoreCursor()
            'g' -> buffer.clearTabStop(params.getOrNull(0) ?: 0)
            'h' -> params.forEach { setAnsiMode(it, true) }
            'l' -> params.forEach { setAnsiMode(it, false) }
            'm' -> handleSgr(if (params.isEmpty()) listOf(0) else params)
            'n' -> {
                when (params.getOrNull(0) ?: 0) {
                    5 -> onReply("\u001B[0n".toByteArray())
                    6 -> {
                        val r = buffer.cursorRow + 1
                        val c = buffer.cursorCol + 1
                        onReply(("\u001B[" + r + ";" + c + "R").toByteArray())
                    }
                }
            }
            'c' -> {
                if ((params.getOrNull(0) ?: 0) == 0) {
                    onReply("\u001B[?62;22c".toByteArray())
                }
            }
        }
    }

    private fun setAnsiMode(mode: Int, enabled: Boolean) {
        when (mode) {
            4 -> buffer.insertMode = enabled
            20 -> buffer.lineFeedNewLineMode = enabled
        }
    }

    private fun setDecPrivateMode(mode: Int, enabled: Boolean) {
        when (mode) {
            1 -> buffer.applicationCursorKeys = enabled
            6 -> {
                buffer.originMode = enabled
                buffer.moveCursorTo(1, 1)
            }
            7 -> buffer.autoWrapMode = enabled
            25 -> buffer.cursorVisible = enabled
            47, 1047 -> if (enabled) buffer.enterAltScreen(saveCursor = false, clearAlt = true) else buffer.exitAltScreen(restoreCursor = false)
            1048 -> if (enabled) buffer.saveCursor() else buffer.restoreCursor()
            1049 -> if (enabled) buffer.enterAltScreen(saveCursor = true, clearAlt = true) else buffer.exitAltScreen(restoreCursor = true)
            1000, 1002, 1003 -> buffer.mouseReportingMode = if (enabled) mode else 0
            1006 -> buffer.sgrMouseMode = enabled
            2004 -> buffer.bracketedPasteMode = enabled
        }
    }

    private fun handleSgr(params: List<Int>) {
        var style = buffer.currentStyle
        var i = 0
        while (i < params.size) {
            when (val code = params[i]) {
                0 -> style = CellStyle.DEFAULT
                1 -> style = style.copy(bold = true)
                2 -> style = style.copy(dim = true)
                3 -> style = style.copy(italic = true)
                4 -> style = style.copy(underline = true)
                7 -> style = style.copy(inverse = true)
                9 -> style = style.copy(strikethrough = true)
                21, 22 -> style = style.copy(bold = false, dim = false)
                23 -> style = style.copy(italic = false)
                24 -> style = style.copy(underline = false)
                27 -> style = style.copy(inverse = false)
                29 -> style = style.copy(strikethrough = false)
                in 30..37 -> style = style.copy(fg = TermColor.Indexed(code - 30))
                38 -> {
                    val mode = params.getOrNull(i + 1)
                    if (mode == 5 && i + 2 < params.size) {
                        style = style.copy(fg = TermColor.Indexed(params[i + 2]))
                        i += 2
                    } else if (mode == 2 && i + 4 < params.size) {
                        style = style.copy(fg = TermColor.Rgb(params[i + 2], params[i + 3], params[i + 4]))
                        i += 4
                    }
                }
                39 -> style = style.copy(fg = TermColor.DefaultFg)
                in 40..47 -> style = style.copy(bg = TermColor.Indexed(code - 40))
                48 -> {
                    val mode = params.getOrNull(i + 1)
                    if (mode == 5 && i + 2 < params.size) {
                        style = style.copy(bg = TermColor.Indexed(params[i + 2]))
                        i += 2
                    } else if (mode == 2 && i + 4 < params.size) {
                        style = style.copy(bg = TermColor.Rgb(params[i + 2], params[i + 3], params[i + 4]))
                        i += 4
                    }
                }
                49 -> style = style.copy(bg = TermColor.DefaultBg)
                in 90..97 -> style = style.copy(fg = TermColor.Indexed(code - 90 + 8))
                in 100..107 -> style = style.copy(bg = TermColor.Indexed(code - 100 + 8))
            }
            i++
        }
        buffer.currentStyle = style
    }

    companion object {
        fun wcwidth(cp: Int): Int {
            if (cp < 0x20 || cp == 0x7F) return 0
            if (cp in 0x0300..0x036F || cp in 0x1AB0..0x1AFF || cp in 0x1DC0..0x1DFF || cp in 0x20D0..0x20FF || cp in 0xFE20..0xFE2F) {
                return 0
            }
            val isWide = cp in 0x1100..0x115F ||
                cp == 0x2329 || cp == 0x232A ||
                cp in 0x2E80..0x303E ||
                cp in 0x3040..0xA4CF ||
                cp in 0xAC00..0xD7A3 ||
                cp in 0xF900..0xFAFF ||
                cp in 0xFE10..0xFE19 ||
                cp in 0xFE30..0xFE6F ||
                cp in 0xFF00..0xFF60 ||
                cp in 0xFFE0..0xFFE6 ||
                cp in 0x1F300..0x1FAFF ||
                cp in 0x20000..0x3FFFD
            return if (isWide) 2 else 1
        }
    }
}
