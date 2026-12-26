package com.linuxacme.voiletxterm.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isAltPressed
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isMetaPressed
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.key.utf16CodePoint
import androidx.compose.ui.input.pointer.PointerButton
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.isCtrlPressed as pointerCtrlPressed
import androidx.compose.ui.input.pointer.onPointerEvent
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.linuxacme.voiletxterm.term.GridPos
import com.linuxacme.voiletxterm.term.KeyEncoder
import com.linuxacme.voiletxterm.term.SpecialKey
import com.linuxacme.voiletxterm.term.TermPalette
import com.linuxacme.voiletxterm.term.TerminalController
import java.awt.Toolkit
import java.awt.datatransfer.DataFlavor
import java.awt.datatransfer.StringSelection
import kotlin.math.max

object SystemClipboard {
    fun copy(text: String) {
        if (text.isEmpty()) return
        try {
            Toolkit.getDefaultToolkit().systemClipboard.setContents(StringSelection(text), null)
        } catch (_: Exception) {
        }
    }

    fun paste(): String? {
        return try {
            val cb = Toolkit.getDefaultToolkit().systemClipboard
            if (cb.isDataFlavorAvailable(DataFlavor.stringFlavor)) {
                cb.getData(DataFlavor.stringFlavor) as? String
            } else {
                null
            }
        } catch (_: Exception) {
            null
        }
    }
}

@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun TerminalCanvas(
    controller: TerminalController,
    fontFamily: FontFamily,
    fontSizeSp: Float,
    autoCopyOnSelect: Boolean,
    isActivePane: Boolean,
    onRequestFocusPane: () -> Unit,
    onZoomDelta: (Float) -> Unit,
    onZoomReset: () -> Unit,
    onToggleSearch: () -> Unit,
    onToggleSplit: () -> Unit,
    modifier: Modifier = Modifier
) {
    val snap by controller.snapshot.collectAsState()
    val textMeasurer = rememberTextMeasurer()
    val density = LocalDensity.current
    val focusRequester = remember { FocusRequester() }
    var isFocused by remember { mutableStateOf(false) }
    var canvasSize by remember { mutableStateOf(IntSize.Zero) }
    var imeField by remember { mutableStateOf(TextFieldValue("")) }

    // Click tracking for double/triple click
    var lastClickTime by remember { mutableStateOf(0L) }
    var clickCount by remember { mutableStateOf(0) }
    var lastClickPos by remember { mutableStateOf<GridPos?>(null) }
    var dragging by remember { mutableStateOf(false) }
    var dragAnchor by remember { mutableStateOf<GridPos?>(null) }

    val baseStyle = remember(fontFamily, fontSizeSp) {
        TextStyle(
            fontFamily = fontFamily,
            fontSize = fontSizeSp.sp,
            fontWeight = FontWeight.Normal
        )
    }

    val cellMetrics = remember(baseStyle, density) {
        val sample = textMeasurer.measure("M", style = baseStyle)
        val w = max(6f, sample.size.width.toFloat())
        val h = max(12f, sample.size.height.toFloat() * 1.12f)
        w to h
    }
    val cellW = cellMetrics.first
    val cellH = cellMetrics.second
    val padPx = with(density) { 8.dp.toPx() }

    LaunchedEffect(canvasSize, cellW, cellH) {
        if (canvasSize.width > 0 && canvasSize.height > 0) {
            val cols = ((canvasSize.width - padPx * 2f) / cellW).toInt().coerceAtLeast(10)
            val rows = ((canvasSize.height - padPx * 2f) / cellH).toInt().coerceAtLeast(4)
            controller.resize(cols, rows)
        }
    }

    LaunchedEffect(isActivePane) {
        if (isActivePane) {
            try {
                focusRequester.requestFocus()
            } catch (_: Exception) {
            }
        }
    }

    fun pixelToGrid(offset: Offset): GridPos {
        val col = ((offset.x - padPx) / cellW).toInt().coerceAtLeast(0)
        val screenRow = ((offset.y - padPx) / cellH).toInt().coerceAtLeast(0)
        return controller.withBuffer { buf ->
            val clampedCol = col.coerceIn(0, buf.cols - 1)
            val clampedRow = screenRow.coerceIn(0, buf.rows - 1)
            val topAbs = (buf.scrollbackSize - snap.scrollOffset).coerceAtLeast(0)
            GridPos(topAbs + clampedRow, clampedCol)
        }
    }

    fun handleKeyEvent(ev: KeyEvent): Boolean {
        if (ev.type != KeyEventType.KeyDown) return false
        val ctrl = ev.isCtrlPressed
        val shift = ev.isShiftPressed
        val alt = ev.isAltPressed
        val meta = ev.isMetaPressed

        // App shortcuts
        if (ctrl && shift && ev.key == Key.C) {
            controller.getSelectedText()?.let { SystemClipboard.copy(it) }
            return true
        }
        if (ctrl && shift && ev.key == Key.V) {
            SystemClipboard.paste()?.let { controller.pasteText(it) }
            return true
        }
        if (ctrl && shift && ev.key == Key.F) {
            onToggleSearch()
            return true
        }
        if (ctrl && shift && ev.key == Key.D) {
            onToggleSplit()
            return true
        }
        if (ctrl && !alt && (ev.key == Key.Equals || ev.key == Key.NumPadAdd)) {
            onZoomDelta(1f)
            return true
        }
        if (ctrl && !alt && (ev.key == Key.Minus || ev.key == Key.NumPadSubtract)) {
            onZoomDelta(-1f)
            return true
        }
        if (ctrl && !alt && ev.key == Key.Zero) {
            onZoomReset()
            return true
        }
        if (shift && ev.key == Key.PageUp) {
            controller.scrollBy(10)
            return true
        }
        if (shift && ev.key == Key.PageDown) {
            controller.scrollBy(-10)
            return true
        }

        val appCursor = controller.withBuffer { it.applicationCursorKeys }
        val special = when (ev.key) {
            Key.DirectionUp -> SpecialKey.UP
            Key.DirectionDown -> SpecialKey.DOWN
            Key.DirectionLeft -> SpecialKey.LEFT
            Key.DirectionRight -> SpecialKey.RIGHT
            Key.MoveHome -> SpecialKey.HOME
            Key.MoveEnd -> SpecialKey.END
            Key.Insert -> SpecialKey.INSERT
            Key.Delete -> SpecialKey.DELETE
            Key.PageUp -> SpecialKey.PAGE_UP
            Key.PageDown -> SpecialKey.PAGE_DOWN
            Key.Enter, Key.NumPadEnter -> SpecialKey.ENTER
            Key.Backspace -> SpecialKey.BACKSPACE
            Key.Tab -> SpecialKey.TAB
            Key.Escape -> SpecialKey.ESCAPE
            Key.F1 -> SpecialKey.F1
            Key.F2 -> SpecialKey.F2
            Key.F3 -> SpecialKey.F3
            Key.F4 -> SpecialKey.F4
            Key.F5 -> SpecialKey.F5
            Key.F6 -> SpecialKey.F6
            Key.F7 -> SpecialKey.F7
            Key.F8 -> SpecialKey.F8
            Key.F9 -> SpecialKey.F9
            Key.F10 -> SpecialKey.F10
            Key.F11 -> SpecialKey.F11
            Key.F12 -> SpecialKey.F12
            else -> null
        }
        if (special != null) {
            controller.clearSelection()
            controller.sendBytes(KeyEncoder.encodeSpecial(special, shift, alt, ctrl, appCursor))
            return true
        }

        // Ctrl + key combinations
        if (ctrl && !meta) {
            val cp = ev.utf16CodePoint
            val ch = when {
                cp in 32..126 -> cp.toChar()
                ev.key == Key.C -> 'c'
                ev.key == Key.D -> 'd'
                ev.key == Key.Z -> 'z'
                ev.key == Key.L -> 'l'
                ev.key == Key.A -> 'a'
                ev.key == Key.E -> 'e'
                ev.key == Key.U -> 'u'
                ev.key == Key.K -> 'k'
                ev.key == Key.W -> 'w'
                ev.key == Key.R -> 'r'
                ev.key == Key.LeftBracket -> '['
                ev.key == Key.RightBracket -> ']'
                ev.key == Key.Backslash -> '\\'
                else -> {
                    val keyName = ev.key.toString()
                    if (keyName.length == 1) keyName[0] else null
                }
            }
            if (ch != null) {
                val encoded = KeyEncoder.encodeCtrlChar(ch, alt)
                if (encoded != null) {
                    controller.clearSelection()
                    controller.sendBytes(encoded)
                    return true
                }
            }
        }

        // Alt + printable ASCII
        if (alt && !ctrl && !meta) {
            val cp = ev.utf16CodePoint
            if (cp in 32..126) {
                controller.clearSelection()
                controller.sendBytes(KeyEncoder.encodeText(cp.toChar().toString(), alt = true))
                return true
            }
        }

        return false
    }

    val borderColor = if (isActivePane) {
        MaterialTheme.colorScheme.primary.copy(alpha = 0.65f)
    } else {
        MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)
    }

    Box(
        modifier = modifier
            .background(Color(TermPalette.DEFAULT_BG))
            .border(width = if (isActivePane) 1.5.dp else 1.dp, color = borderColor)
            .onSizeChanged { canvasSize = it }
            .onPointerEvent(PointerEventType.Scroll) { event ->
                val deltaY = event.changes.firstOrNull()?.scrollDelta?.y ?: 0f
                if (event.keyboardModifiers.pointerCtrlPressed) {
                    if (deltaY < 0f) onZoomDelta(1f) else if (deltaY > 0f) onZoomDelta(-1f)
                } else {
                    val lines = (-deltaY * 3f).toInt()
                    if (lines != 0) controller.scrollBy(lines)
                }
            }
            .onPointerEvent(PointerEventType.Press) { event ->
                onRequestFocusPane()
                try {
                    focusRequester.requestFocus()
                } catch (_: Exception) {
                }
                val change = event.changes.firstOrNull() ?: return@onPointerEvent
                if (event.button == PointerButton.Tertiary) {
                    SystemClipboard.paste()?.let { controller.pasteText(it) }
                    return@onPointerEvent
                }
                if (event.button == PointerButton.Primary) {
                    val pos = pixelToGrid(change.position)
                    val now = System.currentTimeMillis()
                    if (now - lastClickTime < 380 && lastClickPos == pos) {
                        clickCount++
                    } else {
                        clickCount = 1
                    }
                    lastClickTime = now
                    lastClickPos = pos

                    when (clickCount) {
                        2 -> {
                            dragging = false
                            val text = controller.selectWordAt(pos.absRow, pos.col)
                            if (autoCopyOnSelect && !text.isNullOrEmpty()) SystemClipboard.copy(text)
                        }
                        3 -> {
                            dragging = false
                            val text = controller.selectLineAt(pos.absRow)
                            if (autoCopyOnSelect && !text.isNullOrEmpty()) SystemClipboard.copy(text)
                        }
                        else -> {
                            dragging = true
                            dragAnchor = pos
                            controller.clearSelection()
                        }
                    }
                }
            }
            .onPointerEvent(PointerEventType.Move) { event ->
                if (dragging) {
                    val change = event.changes.firstOrNull() ?: return@onPointerEvent
                    val anchor = dragAnchor ?: return@onPointerEvent
                    val pos = pixelToGrid(change.position)
                    if (pos != anchor) {
                        controller.setSelection(anchor, pos)
                    }
                }
            }
            .onPointerEvent(PointerEventType.Release) {
                if (dragging) {
                    dragging = false
                    if (autoCopyOnSelect) {
                        controller.getSelectedText()?.let { SystemClipboard.copy(it) }
                    }
                }
            }
    ) {
        // Hidden IME input bridge for native Chinese/CJK/Unicode text input without SwingPanel
        BasicTextField(
            value = imeField,
            onValueChange = { next ->
                val text = next.text
                if (text.isNotEmpty() && next.composition == null) {
                    controller.clearSelection()
                    controller.sendBytes(KeyEncoder.encodeText(text))
                    imeField = TextFieldValue("")
                } else {
                    imeField = next
                }
            },
            modifier = Modifier
                .size(1.dp)
                .alpha(0f)
                .focusRequester(focusRequester)
                .onFocusChanged { isFocused = it.isFocused }
                .onPreviewKeyEvent { handleKeyEvent(it) }
        )

        val primaryColor = MaterialTheme.colorScheme.primary

        Canvas(modifier = Modifier.fillMaxSize()) {
            // Observe snapshot version to trigger redraw
            val version = snap.version
            if (version < 0) return@Canvas

            val selFrom = snap.selectionStart?.let { s -> snap.selectionEnd?.let { e -> if (s <= e) s else e } }
            val selTo = snap.selectionStart?.let { s -> snap.selectionEnd?.let { e -> if (s <= e) e else s } }
            val matches = snap.searchMatches
            val activeMatchIdx = snap.activeSearchIndex

            controller.withBuffer { buf ->
                val topAbs = (buf.scrollbackSize - snap.scrollOffset).coerceAtLeast(0)
                val rows = buf.rows
                val cols = buf.cols

                for (r in 0 until rows) {
                    val absRow = topAbs + r
                    val line = buf.getAbsoluteLine(absRow) ?: continue
                    val y = padPx + r * cellH

                    // 1. Draw cell backgrounds
                    for (c in 0 until minOf(cols, line.cells.size)) {
                        val cell = line.cells[c]
                        if (cell.isContinuation) continue
                        val x = padPx + c * cellW
                        val widthPx = cellW * cell.width

                        val style = cell.style
                        val rawBg = if (style.inverse) {
                            TermPalette.resolveArgb(style.fg, isForeground = true, bold = style.bold)
                        } else {
                            TermPalette.resolveArgb(style.bg, isForeground = false)
                        }
                        if (rawBg != TermPalette.DEFAULT_BG) {
                            drawRect(
                                color = Color(rawBg),
                                topLeft = Offset(x, y),
                                size = Size(widthPx, cellH)
                            )
                        }

                        // Selection highlight
                        if (selFrom != null && selTo != null) {
                            val pos = GridPos(absRow, c)
                            if (pos >= selFrom && pos <= selTo) {
                                drawRect(
                                    color = Color(TermPalette.SELECTION_BG),
                                    topLeft = Offset(x, y),
                                    size = Size(widthPx, cellH)
                                )
                            }
                        }
                    }

                    // 2. Search match highlights on this row
                    if (matches.isNotEmpty()) {
                        for (idx in matches.indices) {
                            val m = matches[idx]
                            if (m.absRow == absRow) {
                                val mx = padPx + m.startCol * cellW
                                val mw = (m.endColExclusive - m.startCol) * cellW
                                drawRect(
                                    color = Color(if (idx == activeMatchIdx) TermPalette.SEARCH_ACTIVE_BG else TermPalette.SEARCH_MATCH_BG),
                                    topLeft = Offset(mx, y),
                                    size = Size(mw, cellH)
                                )
                            }
                        }
                    }

                    // 3. Draw glyphs
                    for (c in 0 until minOf(cols, line.cells.size)) {
                        val cell = line.cells[c]
                        if (cell.isContinuation) continue
                        val cp = cell.codePoint
                        if (cp == ' '.code || cp == 0) continue

                        val x = padPx + c * cellW
                        val style = cell.style
                        var fgArgb = if (style.inverse) {
                            TermPalette.resolveArgb(style.bg, isForeground = false)
                        } else {
                            TermPalette.resolveArgb(style.fg, isForeground = true, bold = style.bold)
                        }
                        var fgColor = Color(fgArgb)
                        if (style.dim) fgColor = fgColor.copy(alpha = 0.6f)

                        val decoration = when {
                            style.underline && style.strikethrough -> TextDecoration.combine(
                                listOf(TextDecoration.Underline, TextDecoration.LineThrough)
                            )
                            style.underline -> TextDecoration.Underline
                            style.strikethrough -> TextDecoration.LineThrough
                            else -> TextDecoration.None
                        }

                        val glyphStr = String(Character.toChars(cp))
                        val layout = textMeasurer.measure(
                            text = glyphStr,
                            style = baseStyle.copy(
                                color = fgColor,
                                fontWeight = if (style.bold) FontWeight.Bold else FontWeight.Normal,
                                fontStyle = if (style.italic) FontStyle.Italic else FontStyle.Normal,
                                textDecoration = decoration
                            )
                        )
                        drawText(
                            textLayoutResult = layout,
                            topLeft = Offset(x, y)
                        )
                    }
                }

                // 4. Cursor
                if (snap.scrollOffset == 0 && buf.cursorVisible) {
                    val cx = padPx + buf.cursorCol * cellW
                    val cy = padPx + buf.cursorRow * cellH
                    val cursorColor = primaryColor.copy(alpha = 0.85f)
                    if (isFocused) {
                        drawRect(
                            color = cursorColor,
                            topLeft = Offset(cx, cy),
                            size = Size(cellW, cellH)
                        )
                        // Re-draw character under cursor in inverse dark color
                        val under = buf.getScreenLine(buf.cursorRow).cells.getOrNull(buf.cursorCol)
                        if (under != null && !under.isContinuation && under.codePoint > ' '.code) {
                            val layout = textMeasurer.measure(
                                text = String(Character.toChars(under.codePoint)),
                                style = baseStyle.copy(color = Color(TermPalette.DEFAULT_BG), fontWeight = FontWeight.Bold)
                            )
                            drawText(layout, topLeft = Offset(cx, cy))
                        }
                    } else {
                        drawRect(
                            color = cursorColor,
                            topLeft = Offset(cx, cy),
                            size = Size(cellW, cellH),
                            style = Stroke(width = 1.5f)
                        )
                    }
                }

                // 5. Scrollbar indicator when scrollback exists
                if (buf.scrollbackSize > 0) {
                    val total = buf.totalLines.toFloat()
                    val visibleFrac = (buf.rows / total).coerceIn(0.05f, 1f)
                    val trackH = size.height - 8f
                    val thumbH = max(24f, trackH * visibleFrac)
                    val topFrac = ((buf.scrollbackSize - snap.scrollOffset) / total).coerceIn(0f, 1f)
                    val thumbY = 4f + (trackH - thumbH) * (topFrac / (1f - visibleFrac).coerceAtLeast(0.01f)).coerceIn(0f, 1f)
                    drawRect(
                        color = primaryColor.copy(alpha = if (snap.scrollOffset > 0) 0.55f else 0.22f),
                        topLeft = Offset(size.width - 6f, thumbY),
                        size = Size(4f, thumbH)
                    )
                }
            }
        }
    }
}
