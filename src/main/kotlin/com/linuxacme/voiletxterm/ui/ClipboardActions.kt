package com.linuxacme.voiletxterm.ui

import com.linuxacme.voiletxterm.term.TerminalController

/**
 * Toolbar copy / paste actions for the active terminal pane.
 * Clipboard access is injected so the logic can be unit-tested headlessly.
 */
object ClipboardActions {
    /** Copies the pane's current selection. Returns true if something was copied. Never clears the selection. */
    fun copySelection(controller: TerminalController, writeClipboard: (String) -> Unit = SystemClipboard::copy): Boolean {
        val text = controller.getSelectedText()
        if (text.isNullOrEmpty()) return false
        writeClipboard(text)
        return true
    }

    /** Pastes clipboard text through the same path as Ctrl+Shift+V (honors bracketed paste). */
    fun pasteClipboard(controller: TerminalController, readClipboard: () -> String? = SystemClipboard::paste): Boolean {
        val text = readClipboard()
        if (text.isNullOrEmpty()) return false
        controller.pasteText(text)
        return true
    }

    fun hasSelection(controller: TerminalController): Boolean = !controller.getSelectedText().isNullOrEmpty()
}
