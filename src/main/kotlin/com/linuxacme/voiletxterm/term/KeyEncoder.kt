package com.linuxacme.voiletxterm.term

import java.nio.charset.StandardCharsets

enum class SpecialKey {
    UP, DOWN, LEFT, RIGHT,
    HOME, END, INSERT, DELETE, PAGE_UP, PAGE_DOWN,
    ENTER, BACKSPACE, TAB, ESCAPE,
    F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12
}

object KeyEncoder {
    private fun xtermModifier(shift: Boolean, alt: Boolean, ctrl: Boolean): Int {
        var m = 1
        if (shift) m += 1
        if (alt) m += 2
        if (ctrl) m += 4
        return m
    }

    fun encodeSpecial(
        key: SpecialKey,
        shift: Boolean = false,
        alt: Boolean = false,
        ctrl: Boolean = false,
        applicationCursor: Boolean = false
    ): ByteArray {
        val mod = xtermModifier(shift, alt, ctrl)
        val str = when (key) {
            SpecialKey.ENTER -> if (alt) "\u001B\r" else "\r"
            SpecialKey.BACKSPACE -> when {
                ctrl && alt -> "\u001B\u0008"
                ctrl -> "\u0008"
                alt -> "\u001B\u007F"
                else -> "\u007F"
            }
            SpecialKey.TAB -> if (shift) "\u001B[Z" else "\t"
            SpecialKey.ESCAPE -> "\u001B"

            SpecialKey.UP -> encodeArrow('A', mod, applicationCursor)
            SpecialKey.DOWN -> encodeArrow('B', mod, applicationCursor)
            SpecialKey.RIGHT -> encodeArrow('C', mod, applicationCursor)
            SpecialKey.LEFT -> encodeArrow('D', mod, applicationCursor)
            SpecialKey.HOME -> encodeArrow('H', mod, applicationCursor)
            SpecialKey.END -> encodeArrow('F', mod, applicationCursor)

            SpecialKey.INSERT -> encodeTilde(2, mod)
            SpecialKey.DELETE -> encodeTilde(3, mod)
            SpecialKey.PAGE_UP -> encodeTilde(5, mod)
            SpecialKey.PAGE_DOWN -> encodeTilde(6, mod)

            SpecialKey.F1 -> encodeF1To4('P', mod)
            SpecialKey.F2 -> encodeF1To4('Q', mod)
            SpecialKey.F3 -> encodeF1To4('R', mod)
            SpecialKey.F4 -> encodeF1To4('S', mod)
            SpecialKey.F5 -> encodeTilde(15, mod)
            SpecialKey.F6 -> encodeTilde(17, mod)
            SpecialKey.F7 -> encodeTilde(18, mod)
            SpecialKey.F8 -> encodeTilde(19, mod)
            SpecialKey.F9 -> encodeTilde(20, mod)
            SpecialKey.F10 -> encodeTilde(21, mod)
            SpecialKey.F11 -> encodeTilde(23, mod)
            SpecialKey.F12 -> encodeTilde(24, mod)
        }
        return str.toByteArray(StandardCharsets.UTF_8)
    }

    private fun encodeArrow(code: Char, mod: Int, appCursor: Boolean): String {
        if (mod > 1) return "\u001B[1;$mod$code"
        return if (appCursor) "\u001BO$code" else "\u001B[$code"
    }

    private fun encodeF1To4(code: Char, mod: Int): String {
        return if (mod > 1) "\u001B[1;$mod$code" else "\u001BO$code"
    }

    private fun encodeTilde(num: Int, mod: Int): String {
        return if (mod > 1) "\u001B[$num;$mod~" else "\u001B[$num~"
    }

    fun encodeCtrlChar(ch: Char, alt: Boolean = false): ByteArray? {
        val upper = ch.uppercaseChar()
        val ctrlByte: Int = when (upper) {
            in 'A'..'Z' -> upper.code - 'A'.code + 1
            '@', ' ' -> 0
            '[' -> 27
            '\\' -> 28
            ']' -> 29
            '^', '6' -> 30
            '_', '-' -> 31
            else -> return null
        }
        return if (alt) byteArrayOf(0x1B, ctrlByte.toByte()) else byteArrayOf(ctrlByte.toByte())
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
