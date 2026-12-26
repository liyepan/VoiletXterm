package com.linuxacme.voiletxterm.term

import com.jediterm.core.Color as JediColor
import com.jediterm.core.input.MouseEvent as JediMouseEvent
import com.jediterm.core.input.MouseWheelEvent as JediMouseWheelEvent
import com.jediterm.core.util.TermSize
import com.jediterm.terminal.CursorShape
import com.jediterm.terminal.RequestOrigin
import com.jediterm.terminal.TerminalDataStream
import com.jediterm.terminal.TerminalDisplay
import com.jediterm.terminal.TerminalOutputStream
import com.jediterm.terminal.TextStyle
import com.jediterm.terminal.emulator.JediEmulator
import com.jediterm.terminal.emulator.mouse.MouseFormat
import com.jediterm.terminal.emulator.mouse.MouseMode
import com.jediterm.terminal.model.JediTerminal
import com.jediterm.terminal.model.StyleState
import com.jediterm.terminal.model.TerminalLine
import com.jediterm.terminal.model.TerminalSelection
import com.jediterm.terminal.model.TerminalTextBuffer
import com.jediterm.terminal.util.CharUtils
import java.nio.ByteBuffer
import java.nio.CharBuffer
import java.nio.charset.CodingErrorAction
import java.nio.charset.StandardCharsets
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.atomic.AtomicBoolean

class StreamingTerminalDataStream : TerminalDataStream {
    private val queue = LinkedBlockingQueue<CharArray>()
    private val closed = AtomicBoolean(false)
    private var current: CharArray = CharArray(0)
    private var offset: Int = 0
    private val pushback = StringBuilder()

    private val utf8Lock = Any()
    private val utf8Decoder = StandardCharsets.UTF_8.newDecoder()
        .onMalformedInput(CodingErrorAction.REPLACE)
        .onUnmappableCharacter(CodingErrorAction.REPLACE)
    private var pendingBytes = ByteArray(0)

    fun feedBytes(bytes: ByteArray, off: Int = 0, len: Int = bytes.size - off) {
        if (len <= 0 || closed.get()) return
        val chars: CharArray = synchronized(utf8Lock) {
            val combined = if (pendingBytes.isEmpty()) {
                ByteBuffer.wrap(bytes, off, len)
            } else {
                val merged = ByteArray(pendingBytes.size + len)
                System.arraycopy(pendingBytes, 0, merged, 0, pendingBytes.size)
                System.arraycopy(bytes, off, merged, pendingBytes.size, len)
                pendingBytes = ByteArray(0)
                ByteBuffer.wrap(merged)
            }
            val out = CharBuffer.allocate(combined.remaining() + 4)
            utf8Decoder.decode(combined, out, false)
            if (combined.hasRemaining()) {
                pendingBytes = ByteArray(combined.remaining())
                combined.get(pendingBytes)
            }
            out.flip()
            val arr = CharArray(out.remaining())
            out.get(arr)
            arr
        }
        if (chars.isNotEmpty()) {
            queue.put(chars)
        }
    }

    fun close() {
        if (closed.compareAndSet(false, true)) {
            queue.offer(EOF_SENTINEL)
        }
    }

    private fun ensureData() {
        if (pushback.isNotEmpty()) return
        while (offset >= current.size) {
            val next = try {
                queue.take()
            } catch (_: InterruptedException) {
                throw TerminalDataStream.EOF()
            }
            if (next === EOF_SENTINEL) {
                throw TerminalDataStream.EOF()
            }
            current = next
            offset = 0
        }
    }

    override fun getChar(): Char {
        if (pushback.isNotEmpty()) {
            val last = pushback.length - 1
            val c = pushback[last]
            pushback.setLength(last)
            return c
        }
        ensureData()
        return current[offset++]
    }

    override fun pushChar(c: Char) {
        pushback.append(c)
    }

    override fun readNonControlCharacters(maxChars: Int): String {
        if (pushback.isNotEmpty()) {
            val sb = StringBuilder()
            while (pushback.isNotEmpty() && sb.length < maxChars) {
                val c = pushback[pushback.length - 1]
                if (c < ' ') break
                pushback.setLength(pushback.length - 1)
                sb.append(c)
            }
            if (sb.isNotEmpty()) return sb.toString()
        }
        ensureData()
        val start = offset
        var end = offset
        val limit = minOf(current.size, offset + maxChars)
        while (end < limit && current[end] >= ' ') {
            end++
        }
        if (end == start) {
            return ""
        }
        offset = end
        return String(current, start, end - start)
    }

    override fun pushBackBuffer(bytes: CharArray, length: Int) {
        for (i in (length - 1) downTo 0) {
            pushback.append(bytes[i])
        }
    }

    override fun isEmpty(): Boolean = pushback.isEmpty() && offset >= current.size && queue.isEmpty()

    companion object {
        private val EOF_SENTINEL = CharArray(0)
    }
}

data class RenderCell(
    val char: Char,
    val style: TextStyle,
    val isDoubleWidth: Boolean,
    val isContinuation: Boolean
)

data class RenderFrame(
    val cols: Int,
    val rows: Int,
    val historyCount: Int,
    val topAbsRow: Int,
    val cursorCol0: Int,
    val cursorRow0: Int,
    val cursorVisible: Boolean,
    val usingAltScreen: Boolean,
    val lines: List<List<RenderCell>>
)

class JediTerminalEngine(
    initialCols: Int = 80,
    initialRows: Int = 24,
    maxScrollback: Int = 5000,
    private val onReply: (ByteArray) -> Unit,
    private val onTitleChanged: (String) -> Unit,
    private val onBufferChanged: () -> Unit
) {
    val styleState = StyleState()
    val textBuffer = TerminalTextBuffer(initialCols.coerceAtLeast(2), initialRows.coerceAtLeast(2), styleState, maxScrollback)

    @Volatile var cursorVisible: Boolean = true
        private set
    @Volatile var bracketedPasteMode: Boolean = false
        private set
    @Volatile var mouseMode: MouseMode = MouseMode.MOUSE_REPORTING_NONE
        private set
    @Volatile var mouseFormat: MouseFormat = MouseFormat.MOUSE_FORMAT_XTERM
        private set
    @Volatile var currentTitle: String = ""
    @Volatile private var ready: Boolean = false
        private set

    private val display = object : TerminalDisplay {
        override fun setCursor(x: Int, y: Int) {
            if (ready) onBufferChanged()
        }
        override fun setCursorShape(cursorShape: CursorShape?) {}
        override fun beep() {}
        override fun scrollArea(scrollRegionTop: Int, scrollRegionSize: Int, dy: Int) {
            if (ready) onBufferChanged()
        }
        override fun setCursorVisible(isCursorVisible: Boolean) {
            cursorVisible = isCursorVisible
            if (ready) onBufferChanged()
        }
        override fun useAlternateScreenBuffer(useAlternateScreenBuffer: Boolean) {
            if (ready) onBufferChanged()
        }
        override fun getWindowTitle(): String = currentTitle
        override fun setWindowTitle(name: String) {
            currentTitle = name
            onTitleChanged(name)
        }
        override fun getSelection(): TerminalSelection? = null
        override fun terminalMouseModeSet(mouseMode: MouseMode) {
            this@JediTerminalEngine.mouseMode = mouseMode
        }
        override fun setMouseFormat(mouseFormat: MouseFormat) {
            this@JediTerminalEngine.mouseFormat = mouseFormat
        }
        override fun ambiguousCharsAreDoubleWidth(): Boolean = false
        override fun setBracketedPasteMode(enabled: Boolean) {
            bracketedPasteMode = enabled
        }
        override fun getWindowForeground(): JediColor = JediColor(0xE6, 0xE1, 0xE5)
        override fun getWindowBackground(): JediColor = JediColor(0x14, 0x12, 0x18)
    }

    val terminal: JediTerminal = JediTerminal(display, textBuffer, styleState).apply {
        setAltSendsEscape(true)
        setTerminalOutput(object : TerminalOutputStream {
            override fun sendBytes(response: ByteArray, userInput: Boolean) {
                onReply(response)
            }
            override fun sendString(string: String, userInput: Boolean) {
                onReply(string.toByteArray(StandardCharsets.UTF_8))
            }
        })
    }

    private val dataStream = StreamingTerminalDataStream()
    private val emulator = JediEmulator(dataStream, terminal)
    private val stopped = AtomicBoolean(false)
    private val emulatorThread: Thread

    init {
        ready = true
        textBuffer.addModelListener {
            if (ready) onBufferChanged()
        }
        emulatorThread = Thread({
            try {
                while (!stopped.get() && emulator.hasNext()) {
                    emulator.next()
                }
            } catch (_: TerminalDataStream.EOF) {
                // Clean shutdown
            } catch (_: Exception) {
                // Ignore stream shutdown errors
            }
        }, "voiletxterm-jediterm-emu").apply {
            isDaemon = true
            start()
        }
    }

    val cols: Int get() = textBuffer.width
    val rows: Int get() = textBuffer.height
    val historyCount: Int get() = if (textBuffer.isUsingAlternateBuffer) 0 else textBuffer.historyLinesCount
    val totalLines: Int get() = historyCount + rows

    fun feedBytes(bytes: ByteArray, offset: Int = 0, length: Int = bytes.size - offset) {
        dataStream.feedBytes(bytes, offset, length)
    }

    fun feedText(text: String) {
        feedBytes(text.toByteArray(StandardCharsets.UTF_8))
    }

    fun awaitIdle(timeoutMs: Long = 2000) {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (!dataStream.isEmpty() && System.currentTimeMillis() < deadline) {
            Thread.sleep(5)
        }
        Thread.sleep(15)
    }

    fun resize(newCols: Int, newRows: Int) {
        val c = newCols.coerceIn(10, 400)
        val r = newRows.coerceIn(4, 200)
        if (c == textBuffer.width && r == textBuffer.height) return
        terminal.resize(TermSize(c, r), RequestOrigin.User)
        if (ready) onBufferChanged()
    }

    fun isMouseReportingActive(): Boolean = mouseMode != MouseMode.MOUSE_REPORTING_NONE

    fun handleMousePressed(col0: Int, row0: Int, buttonCode: Int, modifiers: Int) {
        if (!isMouseReportingActive()) return
        terminal.mousePressed(col0, row0, JediMouseEvent(buttonCode, modifiers))
    }

    fun handleMouseReleased(col0: Int, row0: Int, buttonCode: Int, modifiers: Int) {
        if (!isMouseReportingActive()) return
        terminal.mouseReleased(col0, row0, JediMouseEvent(buttonCode, modifiers))
    }

    fun handleMouseDragged(col0: Int, row0: Int, buttonCode: Int, modifiers: Int) {
        if (mouseMode == MouseMode.MOUSE_REPORTING_BUTTON_MOTION || mouseMode == MouseMode.MOUSE_REPORTING_ALL_MOTION) {
            terminal.mouseDragged(col0, row0, JediMouseEvent(buttonCode, modifiers))
        }
    }

    fun handleMouseWheel(col0: Int, row0: Int, buttonCode: Int, modifiers: Int) {
        if (!isMouseReportingActive()) return
        terminal.mouseWheelMoved(col0, row0, JediMouseWheelEvent(buttonCode, modifiers))
    }

    private fun getLineByAbsRowLocked(absRow: Int): TerminalLine? {
        val hist = if (textBuffer.isUsingAlternateBuffer) 0 else textBuffer.historyLinesCount
        val jediIndex = absRow - hist
        if (jediIndex < -hist || jediIndex >= textBuffer.height) return null
        return textBuffer.getLine(jediIndex)
    }

    fun snapshotVisibleFrame(scrollOffset: Int): RenderFrame {
        textBuffer.lock()
        try {
            val w = textBuffer.width
            val h = textBuffer.height
            val usingAlt = textBuffer.isUsingAlternateBuffer
            val hist = if (usingAlt) 0 else textBuffer.historyLinesCount
            val clampedOffset = scrollOffset.coerceIn(0, hist)
            val topAbs = (hist - clampedOffset).coerceAtLeast(0)

            val renderedLines = ArrayList<List<RenderCell>>(h)
            for (r in 0 until h) {
                val line = getLineByAbsRowLocked(topAbs + r)
                val rowCells = ArrayList<RenderCell>(w)
                if (line == null || line.isNulOrEmpty) {
                    for (c in 0 until w) {
                        rowCells.add(RenderCell(' ', TextStyle.EMPTY, isDoubleWidth = false, isContinuation = false))
                    }
                } else {
                    var c = 0
                    while (c < w) {
                        val ch = line.charAt(c)
                        val st = line.getStyleAt(c) ?: TextStyle.EMPTY
                        if (ch == CharUtils.DWC) {
                            rowCells.add(RenderCell(' ', st, isDoubleWidth = false, isContinuation = true))
                            c++
                        } else {
                            val nextIsDwc = (c + 1 < w && line.charAt(c + 1) == CharUtils.DWC)
                            val displayChar = if (ch == CharUtils.NUL_CHAR || ch == '\u0000') ' ' else ch
                            rowCells.add(RenderCell(displayChar, st, isDoubleWidth = nextIsDwc, isContinuation = false))
                            c++
                        }
                    }
                }
                renderedLines.add(rowCells)
            }

            val curCol0 = (terminal.cursorX - 1).coerceIn(0, (w - 1).coerceAtLeast(0))
            val curRow0 = (terminal.cursorY - 1).coerceIn(0, (h - 1).coerceAtLeast(0))

            return RenderFrame(
                cols = w,
                rows = h,
                historyCount = hist,
                topAbsRow = topAbs,
                cursorCol0 = curCol0,
                cursorRow0 = curRow0,
                cursorVisible = cursorVisible,
                usingAltScreen = usingAlt,
                lines = renderedLines
            )
        } finally {
            textBuffer.unlock()
        }
    }

    fun getScreenPlainText(): String {
        textBuffer.lock()
        try {
            val sb = StringBuilder()
            for (r in 0 until textBuffer.height) {
                val line = textBuffer.getLine(r)
                sb.append(line.text.replace(CharUtils.DWC.toString(), "").trimEnd(' '))
                if (r < textBuffer.height - 1) sb.append('\n')
            }
            return sb.toString()
        } finally {
            textBuffer.unlock()
        }
    }

    fun extractText(start: GridPos, end: GridPos): String {
        textBuffer.lock()
        try {
            val (from, to) = if (start <= end) start to end else end to start
            val sb = StringBuilder()
            val w = textBuffer.width
            for (r in from.absRow..to.absRow) {
                val line = getLineByAbsRowLocked(r) ?: continue
                val cStart = if (r == from.absRow) from.col.coerceIn(0, w) else 0
                val cEnd = if (r == to.absRow) (to.col + 1).coerceIn(0, w) else w
                val rowSb = StringBuilder()
                for (c in cStart until cEnd) {
                    val ch = line.charAt(c)
                    if (ch == CharUtils.DWC) continue
                    rowSb.append(if (ch == CharUtils.NUL_CHAR || ch == '\u0000') ' ' else ch)
                }
                sb.append(rowSb.toString().trimEnd(' '))
                if (r < to.absRow && !line.isWrapped) {
                    sb.append('\n')
                }
            }
            return sb.toString()
        } finally {
            textBuffer.unlock()
        }
    }

    fun findWordBounds(absRow: Int, col: Int): Pair<GridPos, GridPos>? {
        textBuffer.lock()
        try {
            val line = getLineByAbsRowLocked(absRow) ?: return null
            val w = textBuffer.width
            if (col !in 0 until w) return null
            fun isWordChar(ch: Char): Boolean {
                if (ch <= ' ' || ch == CharUtils.NUL_CHAR) return false
                if (ch == CharUtils.DWC) return true
                return ch.isLetterOrDigit() || ch == '_' || ch == '-' || ch == '.' || ch == '/' || ch == ':' || ch.code > 0x7F
            }
            val target = isWordChar(line.charAt(col))
            var left = col
            while (left > 0 && isWordChar(line.charAt(left - 1)) == target) left--
            var right = col
            while (right < w - 1 && isWordChar(line.charAt(right + 1)) == target) right++
            return GridPos(absRow, left) to GridPos(absRow, right)
        } finally {
            textBuffer.unlock()
        }
    }

    fun search(query: String, ignoreCase: Boolean = true): List<SearchMatch> {
        if (query.isEmpty()) return emptyList()
        textBuffer.lock()
        try {
            val matches = mutableListOf<SearchMatch>()
            val hist = if (textBuffer.isUsingAlternateBuffer) 0 else textBuffer.historyLinesCount
            val total = hist + textBuffer.height
            val w = textBuffer.width
            for (absRow in 0 until total) {
                val line = getLineByAbsRowLocked(absRow) ?: continue
                val sb = StringBuilder(w)
                val charToCol = IntArray(w)
                var charIdx = 0
                for (c in 0 until w) {
                    val ch = line.charAt(c)
                    if (ch == CharUtils.DWC) continue
                    charToCol[charIdx] = c
                    sb.append(if (ch == CharUtils.NUL_CHAR || ch == '\u0000') ' ' else ch)
                    charIdx++
                }
                val text = sb.toString()
                var pos = 0
                while (true) {
                    val found = text.indexOf(query, pos, ignoreCase = ignoreCase)
                    if (found < 0) break
                    val startCol = charToCol[found]
                    val endIdx = (found + query.length - 1).coerceAtMost(charIdx - 1)
                    val endCol = charToCol[endIdx]
                    val width = if (endCol + 1 < w && line.charAt(endCol + 1) == CharUtils.DWC) 2 else 1
                    matches.add(SearchMatch(absRow, startCol, (endCol + width).coerceAtMost(w)))
                    pos = found + query.length
                }
            }
            return matches
        } finally {
            textBuffer.unlock()
        }
    }

    fun close() {
        if (stopped.compareAndSet(false, true)) {
            dataStream.close()
            emulatorThread.interrupt()
        }
    }
}
