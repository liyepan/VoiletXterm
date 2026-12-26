package com.linuxacme.voiletxterm.term

import kotlin.math.max
import kotlin.math.min

sealed class TermColor {
    data object DefaultFg : TermColor()
    data object DefaultBg : TermColor()
    data class Indexed(val index: Int) : TermColor()
    data class Rgb(val r: Int, val g: Int, val b: Int) : TermColor()
}

object TermPalette {
    // Modern dark Material-harmonized terminal palette (ARGB)
    const val DEFAULT_BG: Int = 0xFF141218.toInt()
    const val DEFAULT_FG: Int = 0xFFE6E1E5.toInt()
    const val CURSOR_BG: Int = 0xFFD0BCFF.toInt()
    const val SELECTION_BG: Int = 0x666750A4
    const val SEARCH_MATCH_BG: Int = 0x66E6B800
    const val SEARCH_ACTIVE_BG: Int = 0xCCF59E0B.toInt()

    private val ansi16 = intArrayOf(
        0xFF1E1C24.toInt(), // 0 Black
        0xFFF28B82.toInt(), // 1 Red
        0xFF81C995.toInt(), // 2 Green
        0xFFFDD663.toInt(), // 3 Yellow
        0xFF8AB4F8.toInt(), // 4 Blue
        0xFFC58AF9.toInt(), // 5 Magenta
        0xFF78D9EC.toInt(), // 6 Cyan
        0xFFE6E1E5.toInt(), // 7 White
        0xFF5F5B6B.toInt(), // 8 Bright Black
        0xFFF6AEA9.toInt(), // 9 Bright Red
        0xFFA8DAB5.toInt(), // 10 Bright Green
        0xFFFDE293.toInt(), // 11 Bright Yellow
        0xFFAECBFA.toInt(), // 12 Bright Blue
        0xFFD7AEFB.toInt(), // 13 Bright Magenta
        0xFFA1E4F2.toInt(), // 14 Bright Cyan
        0xFFFFFFFF.toInt()  // 15 Bright White
    )

    fun resolveArgb(color: TermColor, isForeground: Boolean, bold: Boolean = false): Int {
        return when (color) {
            TermColor.DefaultFg -> DEFAULT_FG
            TermColor.DefaultBg -> DEFAULT_BG
            is TermColor.Rgb -> (0xFF shl 24) or ((color.r and 0xFF) shl 16) or ((color.g and 0xFF) shl 8) or (color.b and 0xFF)
            is TermColor.Indexed -> {
                val idx = color.index.coerceIn(0, 255)
                if (idx < 16) {
                    val effective = if (isForeground && bold && idx < 8) idx + 8 else idx
                    ansi16[effective]
                } else if (idx < 232) {
                    val c = idx - 16
                    val rIdx = c / 36
                    val gIdx = (c / 6) % 6
                    val bIdx = c % 6
                    val r = if (rIdx == 0) 0 else 55 + rIdx * 40
                    val g = if (gIdx == 0) 0 else 55 + gIdx * 40
                    val b = if (bIdx == 0) 0 else 55 + bIdx * 40
                    (0xFF shl 24) or (r shl 16) or (g shl 8) or b
                } else {
                    val gray = 8 + (idx - 232) * 10
                    (0xFF shl 24) or (gray shl 16) or (gray shl 8) or gray
                }
            }
        }
    }
}

data class CellStyle(
    val fg: TermColor = TermColor.DefaultFg,
    val bg: TermColor = TermColor.DefaultBg,
    val bold: Boolean = false,
    val dim: Boolean = false,
    val italic: Boolean = false,
    val underline: Boolean = false,
    val inverse: Boolean = false,
    val strikethrough: Boolean = false
) {
    companion object {
        val DEFAULT = CellStyle()
    }
}

data class Cell(
    val codePoint: Int = ' '.code,
    val style: CellStyle = CellStyle.DEFAULT,
    val width: Int = 1,
    val isContinuation: Boolean = false
) {
    companion object {
        val BLANK = Cell()
    }
}

class TermLine(cols: Int) {
    var cells: Array<Cell> = Array(cols) { Cell.BLANK }
    var wrapped: Boolean = false

    fun resize(newCols: Int) {
        if (cells.size == newCols) return
        val next = Array(newCols) { i -> if (i < cells.size) cells[i] else Cell.BLANK }
        cells = next
    }

    fun clear(style: CellStyle = CellStyle.DEFAULT) {
        val blank = if (style == CellStyle.DEFAULT) Cell.BLANK else Cell(' '.code, style)
        cells.fill(blank)
        wrapped = false
    }

    fun clearRange(from: Int, toExclusive: Int, style: CellStyle = CellStyle.DEFAULT) {
        val blank = if (style == CellStyle.DEFAULT) Cell.BLANK else Cell(' '.code, style)
        val start = from.coerceIn(0, cells.size)
        val end = toExclusive.coerceIn(start, cells.size)
        for (i in start until end) cells[i] = blank
    }

    fun toPlainString(): String {
        val sb = StringBuilder(cells.size)
        var lastNonSpace = -1
        for (i in cells.indices) {
            val cell = cells[i]
            if (cell.isContinuation) continue
            if (cell.codePoint != ' '.code && cell.codePoint != 0) {
                lastNonSpace = sb.length
            }
            sb.appendCodePoint(if (cell.codePoint == 0) ' '.code else cell.codePoint)
        }
        return if (lastNonSpace < 0) "" else sb.substring(0, lastNonSpace + 1)
    }

    fun copy(): TermLine {
        val dup = TermLine(cells.size)
        dup.cells = cells.copyOf()
        dup.wrapped = wrapped
        return dup
    }
}

data class GridPos(val absRow: Int, val col: Int) : Comparable<GridPos> {
    override fun compareTo(other: GridPos): Int {
        val r = absRow.compareTo(other.absRow)
        return if (r != 0) r else col.compareTo(other.col)
    }
}

data class SearchMatch(val absRow: Int, val startCol: Int, val endColExclusive: Int)

data class SavedCursor(
    val row: Int = 0,
    val col: Int = 0,
    val style: CellStyle = CellStyle.DEFAULT,
    val originMode: Boolean = false,
    val autoWrap: Boolean = true,
    val pendingWrap: Boolean = false
)

class TerminalBuffer(
    initialCols: Int = 80,
    initialRows: Int = 24,
    var maxScrollback: Int = 5000
) {
    var cols: Int = initialCols.coerceAtLeast(2)
        private set
    var rows: Int = initialRows.coerceAtLeast(2)
        private set

    private var primaryScreen: MutableList<TermLine> = MutableList(rows) { TermLine(cols) }
    private var altScreen: MutableList<TermLine> = MutableList(rows) { TermLine(cols) }
    private val scrollback: ArrayDeque<TermLine> = ArrayDeque()

    var usingAltScreen: Boolean = false
        private set

    private val activeScreen: MutableList<TermLine>
        get() = if (usingAltScreen) altScreen else primaryScreen

    var cursorRow: Int = 0
    var cursorCol: Int = 0
    var cursorVisible: Boolean = true
    var pendingWrap: Boolean = false
    var currentStyle: CellStyle = CellStyle.DEFAULT

    var scrollTop: Int = 0
    var scrollBottom: Int = rows - 1

    // Terminal modes
    var applicationCursorKeys: Boolean = false // DECCKM (?1)
    var autoWrapMode: Boolean = true           // DECAWM (?7)
    var originMode: Boolean = false            // DECOM (?6)
    var bracketedPasteMode: Boolean = false    // ?2004
    var mouseReportingMode: Int = 0            // 0=off, 1000/1002/1003
    var sgrMouseMode: Boolean = false          // ?1006
    var insertMode: Boolean = false            // IRM (4)
    var lineFeedNewLineMode: Boolean = false   // LNM (20)
    var decSpecialGraphics: Boolean = false    // G0 line drawing

    var title: String = ""

    private var savedPrimary = SavedCursor()
    private var savedAlt = SavedCursor()
    private var tabStops: BooleanArray = defaultTabStops(cols)

    private fun defaultTabStops(width: Int): BooleanArray {
        return BooleanArray(width) { i -> i > 0 && i % 8 == 0 }
    }

    val scrollbackSize: Int
        get() = if (usingAltScreen) 0 else scrollback.size

    val totalLines: Int
        get() = scrollbackSize + rows

    fun getAbsoluteLine(absRow: Int): TermLine? {
        if (absRow < 0) return null
        val sb = scrollbackSize
        if (absRow < sb) return scrollback[absRow]
        val screenIdx = absRow - sb
        return if (screenIdx in 0 until rows) activeScreen[screenIdx] else null
    }

    fun getScreenLine(row: Int): TermLine = activeScreen[row.coerceIn(0, rows - 1)]

    fun resize(newCols: Int, newRows: Int) {
        val c = newCols.coerceAtLeast(2)
        val r = newRows.coerceAtLeast(2)
        if (c == cols && r == rows) return

        // Resize primary screen
        for (line in primaryScreen) line.resize(c)
        while (primaryScreen.size < r) primaryScreen.add(TermLine(c))
        while (primaryScreen.size > r) {
            if (cursorRow < primaryScreen.size - 1) {
                primaryScreen.removeAt(primaryScreen.size - 1)
            } else {
                val top = primaryScreen.removeAt(0)
                pushScrollback(top)
                cursorRow = (cursorRow - 1).coerceAtLeast(0)
            }
        }

        // Resize alt screen
        for (line in altScreen) line.resize(c)
        while (altScreen.size < r) altScreen.add(TermLine(c))
        while (altScreen.size > r) altScreen.removeAt(altScreen.size - 1)

        cols = c
        rows = r
        scrollTop = 0
        scrollBottom = rows - 1
        cursorRow = cursorRow.coerceIn(0, rows - 1)
        cursorCol = cursorCol.coerceIn(0, cols - 1)
        pendingWrap = false
        tabStops = defaultTabStops(cols)
    }

    fun reset() {
        usingAltScreen = false
        primaryScreen = MutableList(rows) { TermLine(cols) }
        altScreen = MutableList(rows) { TermLine(cols) }
        scrollback.clear()
        cursorRow = 0
        cursorCol = 0
        cursorVisible = true
        pendingWrap = false
        currentStyle = CellStyle.DEFAULT
        scrollTop = 0
        scrollBottom = rows - 1
        applicationCursorKeys = false
        autoWrapMode = true
        originMode = false
        bracketedPasteMode = false
        mouseReportingMode = 0
        sgrMouseMode = false
        insertMode = false
        lineFeedNewLineMode = false
        decSpecialGraphics = false
        savedPrimary = SavedCursor()
        savedAlt = SavedCursor()
        tabStops = defaultTabStops(cols)
    }

    fun enterAltScreen(saveCursor: Boolean = true, clearAlt: Boolean = true) {
        if (saveCursor) saveCursor()
        if (!usingAltScreen) {
            usingAltScreen = true
            if (clearAlt) {
                altScreen = MutableList(rows) { TermLine(cols) }
            }
            scrollTop = 0
            scrollBottom = rows - 1
            cursorRow = 0
            cursorCol = 0
            pendingWrap = false
        }
    }

    fun exitAltScreen(restoreCursor: Boolean = true) {
        if (usingAltScreen) {
            usingAltScreen = false
            scrollTop = 0
            scrollBottom = rows - 1
            pendingWrap = false
            if (restoreCursor) restoreCursor()
        }
    }

    fun saveCursor() {
        val state = SavedCursor(cursorRow, cursorCol, currentStyle, originMode, autoWrapMode, pendingWrap)
        if (usingAltScreen) savedAlt = state else savedPrimary = state
    }

    fun restoreCursor() {
        val state = if (usingAltScreen) savedAlt else savedPrimary
        cursorRow = state.row.coerceIn(0, rows - 1)
        cursorCol = state.col.coerceIn(0, cols - 1)
        currentStyle = state.style
        originMode = state.originMode
        autoWrapMode = state.autoWrap
        pendingWrap = state.pendingWrap
    }

    fun putCodePoint(cp: Int, charWidth: Int) {
        val mappedCp = if (decSpecialGraphics && cp in 0x5F..0x7E) mapDecGraphics(cp) else cp
        val w = if (charWidth >= 2 && cols >= 2) 2 else 1

        if (pendingWrap) {
            if (autoWrapMode) {
                activeScreen[cursorRow].wrapped = true
                cursorCol = 0
                lineFeed()
            }
            pendingWrap = false
        }

        if (w == 2 && cursorCol == cols - 1) {
            if (autoWrapMode) {
                activeScreen[cursorRow].cells[cursorCol] = Cell(' '.code, currentStyle)
                activeScreen[cursorRow].wrapped = true
                cursorCol = 0
                lineFeed()
            } else {
                cursorCol = (cols - 2).coerceAtLeast(0)
            }
        }

        val line = activeScreen[cursorRow]
        if (insertMode) {
            insertCells(w)
        }

        // Clean broken wide char halves
        if (line.cells[cursorCol].isContinuation && cursorCol > 0) {
            line.cells[cursorCol - 1] = Cell.BLANK
        }
        if (line.cells[cursorCol].width == 2 && cursorCol + 1 < cols) {
            line.cells[cursorCol + 1] = Cell.BLANK
        }
        if (w == 2 && cursorCol + 1 < cols && line.cells[cursorCol + 1].width == 2 && cursorCol + 2 < cols) {
            line.cells[cursorCol + 2] = Cell.BLANK
        }

        line.cells[cursorCol] = Cell(mappedCp, currentStyle, width = w, isContinuation = false)
        if (w == 2 && cursorCol + 1 < cols) {
            line.cells[cursorCol + 1] = Cell(' '.code, currentStyle, width = 1, isContinuation = true)
        }

        if (cursorCol + w >= cols) {
            if (autoWrapMode) {
                pendingWrap = true
                cursorCol = cols - 1
            } else {
                cursorCol = cols - 1
            }
        } else {
            cursorCol += w
        }
    }

    fun carriageReturn() {
        cursorCol = 0
        pendingWrap = false
    }

    fun backspace() {
        pendingWrap = false
        if (cursorCol > 0) cursorCol--
    }

    fun tab() {
        pendingWrap = false
        var next = cursorCol + 1
        while (next < cols - 1 && !tabStops[next]) {
            next++
        }
        cursorCol = next.coerceAtMost(cols - 1)
    }

    fun setTabStop() {
        if (cursorCol in tabStops.indices) tabStops[cursorCol] = true
    }

    fun clearTabStop(mode: Int) {
        when (mode) {
            0 -> if (cursorCol in tabStops.indices) tabStops[cursorCol] = false
            3 -> tabStops.fill(false)
        }
    }

    fun lineFeed() {
        pendingWrap = false
        if (cursorRow == scrollBottom) {
            scrollUp(1)
        } else if (cursorRow < rows - 1) {
            cursorRow++
        }
    }

    fun reverseIndex() {
        pendingWrap = false
        if (cursorRow == scrollTop) {
            scrollDown(1)
        } else if (cursorRow > 0) {
            cursorRow--
        }
    }

    fun scrollUp(count: Int) {
        val n = count.coerceAtLeast(1)
        val top = scrollTop.coerceIn(0, rows - 1)
        val bottom = scrollBottom.coerceIn(top, rows - 1)
        val regionHeight = bottom - top + 1
        val actual = min(n, regionHeight)
        for (i in 0 until actual) {
            val removed = activeScreen.removeAt(top)
            if (!usingAltScreen && top == 0 && bottom == rows - 1) {
                pushScrollback(removed)
            }
            activeScreen.add(bottom, TermLine(cols).apply { clear(currentStyle) })
        }
    }

    fun scrollDown(count: Int) {
        val n = count.coerceAtLeast(1)
        val top = scrollTop.coerceIn(0, rows - 1)
        val bottom = scrollBottom.coerceIn(top, rows - 1)
        val regionHeight = bottom - top + 1
        val actual = min(n, regionHeight)
        for (i in 0 until actual) {
            activeScreen.removeAt(bottom)
            activeScreen.add(top, TermLine(cols).apply { clear(currentStyle) })
        }
    }

    private fun pushScrollback(line: TermLine) {
        if (maxScrollback <= 0) return
        scrollback.addLast(line)
        while (scrollback.size > maxScrollback) {
            scrollback.removeFirst()
        }
    }

    fun eraseInDisplay(mode: Int) {
        pendingWrap = false
        when (mode) {
            0 -> {
                activeScreen[cursorRow].clearRange(cursorCol, cols, currentStyle)
                for (r in (cursorRow + 1) until rows) activeScreen[r].clear(currentStyle)
            }
            1 -> {
                for (r in 0 until cursorRow) activeScreen[r].clear(currentStyle)
                activeScreen[cursorRow].clearRange(0, cursorCol + 1, currentStyle)
            }
            2 -> {
                for (r in 0 until rows) activeScreen[r].clear(currentStyle)
            }
            3 -> {
                scrollback.clear()
            }
        }
    }

    fun eraseInLine(mode: Int) {
        pendingWrap = false
        val line = activeScreen[cursorRow]
        when (mode) {
            0 -> line.clearRange(cursorCol, cols, currentStyle)
            1 -> line.clearRange(0, cursorCol + 1, currentStyle)
            2 -> line.clear(currentStyle)
        }
    }

    fun eraseCharacters(count: Int) {
        pendingWrap = false
        val n = count.coerceAtLeast(1)
        activeScreen[cursorRow].clearRange(cursorCol, (cursorCol + n).coerceAtMost(cols), currentStyle)
    }

    fun insertLines(count: Int) {
        if (cursorRow !in scrollTop..scrollBottom) return
        val n = count.coerceAtLeast(1).coerceAtMost(scrollBottom - cursorRow + 1)
        for (i in 0 until n) {
            activeScreen.removeAt(scrollBottom)
            activeScreen.add(cursorRow, TermLine(cols).apply { clear(currentStyle) })
        }
        cursorCol = 0
        pendingWrap = false
    }

    fun deleteLines(count: Int) {
        if (cursorRow !in scrollTop..scrollBottom) return
        val n = count.coerceAtLeast(1).coerceAtMost(scrollBottom - cursorRow + 1)
        for (i in 0 until n) {
            activeScreen.removeAt(cursorRow)
            activeScreen.add(scrollBottom, TermLine(cols).apply { clear(currentStyle) })
        }
        cursorCol = 0
        pendingWrap = false
    }

    fun insertCells(count: Int) {
        val n = count.coerceAtLeast(1).coerceAtMost(cols - cursorCol)
        val line = activeScreen[cursorRow]
        for (i in (cols - 1) downTo (cursorCol + n)) {
            line.cells[i] = line.cells[i - n]
        }
        line.clearRange(cursorCol, cursorCol + n, currentStyle)
    }

    fun deleteCells(count: Int) {
        val n = count.coerceAtLeast(1).coerceAtMost(cols - cursorCol)
        val line = activeScreen[cursorRow]
        for (i in cursorCol until (cols - n)) {
            line.cells[i] = line.cells[i + n]
        }
        line.clearRange(cols - n, cols, currentStyle)
    }

    fun setScrollRegion(top1Based: Int, bottom1Based: Int) {
        val top = (top1Based - 1).coerceIn(0, rows - 1)
        val bottom = (bottom1Based - 1).coerceIn(0, rows - 1)
        if (top < bottom) {
            scrollTop = top
            scrollBottom = bottom
        } else {
            scrollTop = 0
            scrollBottom = rows - 1
        }
        cursorRow = if (originMode) scrollTop else 0
        cursorCol = 0
        pendingWrap = false
    }

    fun moveCursorTo(row1Based: Int, col1Based: Int) {
        pendingWrap = false
        val baseRow = if (originMode) scrollTop else 0
        val maxRow = if (originMode) scrollBottom else (rows - 1)
        cursorRow = (baseRow + row1Based - 1).coerceIn(baseRow, maxRow)
        cursorCol = (col1Based - 1).coerceIn(0, cols - 1)
    }

    fun extractText(start: GridPos, end: GridPos): String {
        val (from, to) = if (start <= end) start to end else end to start
        val sb = StringBuilder()
        for (r in from.absRow..to.absRow) {
            val line = getAbsoluteLine(r) ?: continue
            val cStart = if (r == from.absRow) from.col.coerceIn(0, line.cells.size) else 0
            val cEnd = if (r == to.absRow) (to.col + 1).coerceIn(0, line.cells.size) else line.cells.size
            val rowSb = StringBuilder()
            for (c in cStart until cEnd) {
                val cell = line.cells[c]
                if (cell.isContinuation) continue
                rowSb.appendCodePoint(if (cell.codePoint == 0) ' '.code else cell.codePoint)
            }
            val text = if (r == to.absRow) rowSb.toString().trimEnd(' ') else rowSb.toString().trimEnd(' ')
            sb.append(text)
            if (r < to.absRow && !line.wrapped) {
                sb.append('\n')
            }
        }
        return sb.toString()
    }

    fun findWordBounds(absRow: Int, col: Int): Pair<GridPos, GridPos>? {
        val line = getAbsoluteLine(absRow) ?: return null
        if (col !in line.cells.indices) return null
        fun isWordChar(cp: Int): Boolean {
            if (cp <= 0x20) return false
            val ch = cp.toChar()
            return ch.isLetterOrDigit() || ch == '_' || ch == '-' || ch == '.' || ch == '/' || ch == ':' || cp > 0x7F
        }
        val target = isWordChar(line.cells[col].codePoint)
        var left = col
        while (left > 0 && isWordChar(line.cells[left - 1].codePoint) == target) left--
        var right = col
        while (right < line.cells.size - 1 && isWordChar(line.cells[right + 1].codePoint) == target) right++
        return GridPos(absRow, left) to GridPos(absRow, right)
    }

    fun search(query: String, ignoreCase: Boolean = true): List<SearchMatch> {
        if (query.isEmpty()) return emptyList()
        val matches = mutableListOf<SearchMatch>()
        val total = totalLines
        for (absRow in 0 until total) {
            val line = getAbsoluteLine(absRow) ?: continue
            // Map each character index in string back to column index
            val sb = StringBuilder(line.cells.size)
            val charToCol = IntArray(line.cells.size * 2)
            var charIdx = 0
            for (c in line.cells.indices) {
                val cell = line.cells[c]
                if (cell.isContinuation) continue
                val cp = if (cell.codePoint == 0) ' '.code else cell.codePoint
                val chars = Character.toChars(cp)
                for (ch in chars) {
                    if (charIdx < charToCol.size) charToCol[charIdx] = c
                    sb.append(ch)
                    charIdx++
                }
            }
            val text = sb.toString()
            var pos = 0
            while (true) {
                val found = text.indexOf(query, pos, ignoreCase = ignoreCase)
                if (found < 0) break
                val startCol = charToCol[found]
                val endCharIdx = (found + query.length - 1).coerceAtMost(charIdx - 1)
                val endCell = line.cells[charToCol[endCharIdx]]
                val endColExclusive = (charToCol[endCharIdx] + max(1, endCell.width)).coerceAtMost(line.cells.size)
                matches.add(SearchMatch(absRow, startCol, endColExclusive))
                pos = found + query.length
            }
        }
        return matches
    }

    private fun mapDecGraphics(cp: Int): Int = when (cp) {
        0x5F -> 0x00A0
        0x60 -> 0x25C6
        0x61 -> 0x2592
        0x6A -> 0x2518
        0x6B -> 0x2510
        0x6C -> 0x250C
        0x6D -> 0x2514
        0x6E -> 0x253C
        0x71 -> 0x2500
        0x74 -> 0x251C
        0x75 -> 0x2524
        0x76 -> 0x2534
        0x77 -> 0x252C
        0x78 -> 0x2502
        else -> cp
    }
}
