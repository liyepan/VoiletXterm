package com.linuxacme.voiletxterm.term

import com.jediterm.terminal.TerminalColor

data class GridPos(val absRow: Int, val col: Int) : Comparable<GridPos> {
    override fun compareTo(other: GridPos): Int {
        val r = absRow.compareTo(other.absRow)
        return if (r != 0) r else col.compareTo(other.col)
    }
}

data class SearchMatch(val absRow: Int, val startCol: Int, val endColExclusive: Int)

object TermPalette {
    const val DEFAULT_BG: Int = 0xFF141218.toInt()
    const val DEFAULT_FG: Int = 0xFFE6E1E5.toInt()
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

    fun resolveArgb(color: TerminalColor?, isForeground: Boolean, bold: Boolean = false): Int {
        if (color == null) {
            return if (isForeground) DEFAULT_FG else DEFAULT_BG
        }
        if (color.isIndexed) {
            val idx = color.colorIndex.coerceIn(0, 255)
            return if (idx < 16) {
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
        val rgb = color.toColor()
        return (0xFF shl 24) or ((rgb.red and 0xFF) shl 16) or ((rgb.green and 0xFF) shl 8) or (rgb.blue and 0xFF)
    }
}
