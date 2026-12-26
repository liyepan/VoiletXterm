package com.linuxacme.voiletxterm.term

import com.jediterm.terminal.model.JediTerminal
import java.awt.event.InputEvent
import java.awt.event.KeyEvent as AwtKeyEvent
import java.nio.charset.StandardCharsets

object KeyEncoder {

    fun encodeAwtKeyPressed(
        keyCode: Int,
        keyChar: Char,
        shift: Boolean,
        alt: Boolean,
        ctrl: Boolean,
        jediTerminal: JediTerminal? = null
    ): ByteArray? {
        val awtMods = buildAwtModifiers(shift, alt, ctrl)

        if (keyCode == AwtKeyEvent.VK_TAB && shift && !ctrl && !alt) {
            return "\u001B[Z".toByteArray(StandardCharsets.UTF_8)
        }
        if (keyCode == AwtKeyEvent.VK_TAB && !ctrl && !alt) {
            return "\t".toByteArray(StandardCharsets.UTF_8)
        }

        if (keyCode == AwtKeyEvent.VK_ESCAPE) {
            return byteArrayOf(0x1B)
        }

        if (keyCode == AwtKeyEvent.VK_ENTER) {
            return if (alt) "\u001B\r".toByteArray(StandardCharsets.UTF_8) else "\r".toByteArray(StandardCharsets.UTF_8)
        }

        if (keyCode == AwtKeyEvent.VK_BACK_SPACE) {
            return when {
                ctrl && alt -> byteArrayOf(0x1B, 0x08)
                ctrl -> byteArrayOf(0x08)
                alt -> byteArrayOf(0x1B, 0x7F)
                else -> byteArrayOf(0x7F)
            }
        }

        if (isSpecialNavOrFunctionKey(keyCode)) {
            val jediBytes = jediTerminal?.getCodeForKey(keyCode, awtMods)
            if (jediBytes != null && jediBytes.isNotEmpty()) {
                return jediBytes
            }
            return fallbackSpecialKey(keyCode, shift, alt, ctrl, appCursor = false)
        }

        if (ctrl) {
            val ctrlByte: Int? = when (keyCode) {
                in AwtKeyEvent.VK_A..AwtKeyEvent.VK_Z -> (keyCode - AwtKeyEvent.VK_A) + 1
                AwtKeyEvent.VK_SPACE, AwtKeyEvent.VK_2 -> 0
                AwtKeyEvent.VK_OPEN_BRACKET -> 27
                AwtKeyEvent.VK_BACK_SLASH -> 28
                AwtKeyEvent.VK_CLOSE_BRACKET -> 29
                AwtKeyEvent.VK_6 -> 30
                AwtKeyEvent.VK_MINUS -> 31
                AwtKeyEvent.VK_SLASH -> 31
                else -> {
                    when (keyChar) {
                        in '\u0001'..'\u001A' -> keyChar.code
                        '@' -> 0
                        '[' -> 27
                        '\\' -> 28
                        ']' -> 29
                        '^' -> 30
                        '_' -> 31
                        else -> null
                    }
                }
            }
            if (ctrlByte != null) {
                return if (alt) byteArrayOf(0x1B, ctrlByte.toByte()) else byteArrayOf(ctrlByte.toByte())
            }
        }

        if (alt && !ctrl) {
            val ch = resolveAltChar(keyCode, keyChar, shift)
            if (ch != null) {
                return encodeText(ch.toString(), alt = true)
            }
        }

        return null
    }

    private fun buildAwtModifiers(shift: Boolean, alt: Boolean, ctrl: Boolean): Int {
        var m = 0
        if (shift) m = m or InputEvent.SHIFT_DOWN_MASK
        if (alt) m = m or InputEvent.ALT_DOWN_MASK
        if (ctrl) m = m or InputEvent.CTRL_DOWN_MASK
        return m
    }

    private fun isSpecialNavOrFunctionKey(keyCode: Int): Boolean = when (keyCode) {
        AwtKeyEvent.VK_UP, AwtKeyEvent.VK_KP_UP,
        AwtKeyEvent.VK_DOWN, AwtKeyEvent.VK_KP_DOWN,
        AwtKeyEvent.VK_LEFT, AwtKeyEvent.VK_KP_LEFT,
        AwtKeyEvent.VK_RIGHT, AwtKeyEvent.VK_KP_RIGHT,
        AwtKeyEvent.VK_HOME, AwtKeyEvent.VK_END,
        AwtKeyEvent.VK_INSERT, AwtKeyEvent.VK_DELETE,
        AwtKeyEvent.VK_PAGE_UP, AwtKeyEvent.VK_PAGE_DOWN,
        AwtKeyEvent.VK_F1, AwtKeyEvent.VK_F2, AwtKeyEvent.VK_F3, AwtKeyEvent.VK_F4,
        AwtKeyEvent.VK_F5, AwtKeyEvent.VK_F6, AwtKeyEvent.VK_F7, AwtKeyEvent.VK_F8,
        AwtKeyEvent.VK_F9, AwtKeyEvent.VK_F10, AwtKeyEvent.VK_F11, AwtKeyEvent.VK_F12 -> true
        else -> false
    }

    private fun resolveAltChar(keyCode: Int, keyChar: Char, shift: Boolean): Char? {
        if (keyChar != AwtKeyEvent.CHAR_UNDEFINED && keyChar.code in 0x20..0x7E) {
            return keyChar
        }
        return when (keyCode) {
            in AwtKeyEvent.VK_A..AwtKeyEvent.VK_Z -> {
                val base = ('a'.code + (keyCode - AwtKeyEvent.VK_A)).toChar()
                if (shift) base.uppercaseChar() else base
            }
            in AwtKeyEvent.VK_0..AwtKeyEvent.VK_9 -> ('0'.code + (keyCode - AwtKeyEvent.VK_0)).toChar()
            AwtKeyEvent.VK_SLASH -> if (shift) '?' else '/'
            AwtKeyEvent.VK_PERIOD -> if (shift) '>' else '.'
            AwtKeyEvent.VK_COMMA -> if (shift) '<' else ','
            AwtKeyEvent.VK_SEMICOLON -> if (shift) ':' else ';'
            AwtKeyEvent.VK_MINUS -> if (shift) '_' else '-'
            AwtKeyEvent.VK_EQUALS -> if (shift) '+' else '='
            AwtKeyEvent.VK_OPEN_BRACKET -> if (shift) '{' else '['
            AwtKeyEvent.VK_CLOSE_BRACKET -> if (shift) '}' else ']'
            AwtKeyEvent.VK_BACK_SLASH -> if (shift) '|' else '\\'
            AwtKeyEvent.VK_QUOTE -> if (shift) '"' else '\''
            AwtKeyEvent.VK_BACK_QUOTE -> if (shift) '~' else '\u0060'
            AwtKeyEvent.VK_SPACE -> ' '
            else -> null
        }
    }

    private fun fallbackSpecialKey(
        keyCode: Int,
        shift: Boolean,
        alt: Boolean,
        ctrl: Boolean,
        appCursor: Boolean
    ): ByteArray {
        var mod = 1
        if (shift) mod += 1
        if (alt) mod += 2
        if (ctrl) mod += 4
        fun arrow(c: Char) = if (mod > 1) "\u001B[1;$mod$c" else if (appCursor) "\u001BO$c" else "\u001B[$c"
        fun tilde(n: Int) = if (mod > 1) "\u001B[$n;$mod~" else "\u001B[$n~"
        fun f14(c: Char) = if (mod > 1) "\u001B[1;$mod$c" else "\u001BO$c"
        val s = when (keyCode) {
            AwtKeyEvent.VK_UP, AwtKeyEvent.VK_KP_UP -> arrow('A')
            AwtKeyEvent.VK_DOWN, AwtKeyEvent.VK_KP_DOWN -> arrow('B')
            AwtKeyEvent.VK_RIGHT, AwtKeyEvent.VK_KP_RIGHT -> arrow('C')
            AwtKeyEvent.VK_LEFT, AwtKeyEvent.VK_KP_LEFT -> arrow('D')
            AwtKeyEvent.VK_HOME -> arrow('H')
            AwtKeyEvent.VK_END -> arrow('F')
            AwtKeyEvent.VK_INSERT -> tilde(2)
            AwtKeyEvent.VK_DELETE -> tilde(3)
            AwtKeyEvent.VK_PAGE_UP -> tilde(5)
            AwtKeyEvent.VK_PAGE_DOWN -> tilde(6)
            AwtKeyEvent.VK_F1 -> f14('P')
            AwtKeyEvent.VK_F2 -> f14('Q')
            AwtKeyEvent.VK_F3 -> f14('R')
            AwtKeyEvent.VK_F4 -> f14('S')
            AwtKeyEvent.VK_F5 -> tilde(15)
            AwtKeyEvent.VK_F6 -> tilde(17)
            AwtKeyEvent.VK_F7 -> tilde(18)
            AwtKeyEvent.VK_F8 -> tilde(19)
            AwtKeyEvent.VK_F9 -> tilde(20)
            AwtKeyEvent.VK_F10 -> tilde(21)
            AwtKeyEvent.VK_F11 -> tilde(23)
            AwtKeyEvent.VK_F12 -> tilde(24)
            else -> ""
        }
        return s.toByteArray(StandardCharsets.UTF_8)
    }

    fun encodeText(text: String, alt: Boolean = false): ByteArray {
        val raw = text.toByteArray(StandardCharsets.UTF_8)
        if (!alt) return raw
        val out = ByteArray(raw.size + 1)
        out[0] = 0x1B
        System.arraycopy(raw, 0, out, 1, raw.size)
        return out
    }

    fun encodePaste(text: String, bracketed: Boolean): ByteArray {
        val normalized = text.replace("\r\n", "\r").replace("\n", "\r")
        val payload = if (bracketed) "\u001B[200~$normalized\u001B[201~" else normalized
        return payload.toByteArray(StandardCharsets.UTF_8)
    }
}
