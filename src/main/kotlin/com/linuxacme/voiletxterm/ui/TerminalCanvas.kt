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
import androidx.compose.ui.awt.awtEventOrNull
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
import androidx.compose.ui.input.pointer.PointerButton
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.isAltPressed as pointerAltPressed
import androidx.compose.ui.input.pointer.isCtrlPressed as pointerCtrlPressed
import androidx.compose.ui.input.pointer.isShiftPressed as pointerShiftPressed
import androidx.compose.ui.input.pointer.onPointerEvent
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle as ComposeTextStyle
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
import com.jediterm.terminal.emulator.mouse.MouseButtonCodes
import com.jediterm.terminal.TextStyle as JediTextStyle
import com.linuxacme.voiletxterm.term.GridPos
import com.linuxacme.voiletxterm.term.KeyEncoder
import com.linuxacme.voiletxterm.term.TermPalette
import com.linuxacme.voiletxterm.term.TerminalController
import java.awt.Toolkit
import java.awt.datatransfer.DataFlavor
import java.awt.datatransfer.StringSelection
import java.awt.event.InputEvent
import java.awt.event.KeyEvent as AwtKeyEvent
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
    focusRequestToken: Int = 0,
    modifier: Modifier = Modifier
) {
    val snap by controller.snapshot.collectAsState()
    val textMeasurer = rememberTextMeasurer()
    val density = LocalDensity.current
    val focusRequester = remember { FocusRequester() }
    var isFocused by remember { mutableStateOf(false) }
    var canvasSize by remember { mutableStateOf(IntSize.Zero) }
    var imeField by remember { mutableStateOf(TextFieldValue("")) }

    var lastClickTime by remember { mutableStateOf(0L) }
    var clickCount by remember { mutableStateOf(0) }
    var lastClickPos by remember { mutableStateOf<GridPos?>(null) }
    var dragging by remember { mutableStateOf(false) }
    var dragAnchor by remember { mutableStateOf<GridPos?>(null) }
    var mouseDownForTerminal by remember { mutableStateOf(false) }
    var activeMouseButton by remember { mutableStateOf(MouseButtonCodes.LEFT) }

    val baseStyle = remember(fontFamily, fontSizeSp) {
        ComposeTextStyle(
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

    LaunchedEffect(isActivePane, controller, focusRequestToken) {
        if (isActivePane) {
            try {
                focusRequester.requestFocus()
            } catch (_: Exception) {
            }
        }
    }

    fun pixelToScreenCell(offset: Offset): Pair<Int, Int> {
        val col = ((offset.x - padPx) / cellW).toInt().coerceIn(0, (controller.engine.cols - 1).coerceAtLeast(0))
        val row = ((offset.y - padPx) / cellH).toInt().coerceIn(0, (controller.engine.rows - 1).coerceAtLeast(0))
        return col to row
    }

    fun pixelToGrid(offset: Offset): GridPos {
        val (col, screenRow) = pixelToScreenCell(offset)
        val topAbs = (controller.engine.historyCount - snap.scrollOffset).coerceAtLeast(0)
        return GridPos(topAbs + screenRow, col)
    }

    fun awtMouseMods(shift: Boolean, alt: Boolean, ctrl: Boolean): Int {
        var m = 0
        if (shift) m = m or InputEvent.SHIFT_DOWN_MASK
        if (alt) m = m or InputEvent.ALT_DOWN_MASK
        if (ctrl) m = m or InputEvent.CTRL_DOWN_MASK
        return m
    }

    fun handleKeyEvent(ev: KeyEvent): Boolean {
        val awt = ev.awtEventOrNull as? AwtKeyEvent
        val ctrl = ev.isCtrlPressed || (awt?.isControlDown == true)
        val shift = ev.isShiftPressed || (awt?.isShiftDown == true)
        val alt = ev.isAltPressed || (awt?.isAltDown == true)
        val meta = ev.isMetaPressed || (awt?.isMetaDown == true)

        if (ev.type != KeyEventType.KeyDown) {
            if (awt != null && awt.id == AwtKeyEvent.KEY_TYPED && (ctrl || alt)) {
                return true
            }
            return false
        }

        if (awt != null && awt.keyCode in intArrayOf(
                AwtKeyEvent.VK_CONTROL,
                AwtKeyEvent.VK_SHIFT,
                AwtKeyEvent.VK_ALT,
                AwtKeyEvent.VK_ALT_GRAPH,
                AwtKeyEvent.VK_META,
                AwtKeyEvent.VK_CAPS_LOCK
            )
        ) {
            return false
        }

        if (ctrl && shift && !alt && (ev.key == Key.C || awt?.keyCode == AwtKeyEvent.VK_C)) {
            controller.getSelectedText()?.let { SystemClipboard.copy(it) }
            return true
        }
        if (ctrl && shift && !alt && (ev.key == Key.V || awt?.keyCode == AwtKeyEvent.VK_V)) {
            SystemClipboard.paste()?.let { controller.pasteText(it) }
            return true
        }
        if (ctrl && shift && !alt && (ev.key == Key.F || awt?.keyCode == AwtKeyEvent.VK_F)) {
            onToggleSearch()
            return true
        }
        if (ctrl && shift && !alt && (ev.key == Key.D || awt?.keyCode == AwtKeyEvent.VK_D)) {
            onToggleSplit()
            return true
        }
        if (ctrl && !alt && !shift && (ev.key == Key.Equals || ev.key == Key.NumPadAdd || awt?.keyCode == AwtKeyEvent.VK_EQUALS || awt?.keyCode == AwtKeyEvent.VK_ADD)) {
            onZoomDelta(1f)
            return true
        }
        if (ctrl && !alt && !shift && (ev.key == Key.Minus || ev.key == Key.NumPadSubtract || awt?.keyCode == AwtKeyEvent.VK_MINUS || awt?.keyCode == AwtKeyEvent.VK_SUBTRACT)) {
            onZoomDelta(-1f)
            return true
        }
        if (ctrl && !alt && !shift && (ev.key == Key.Zero || awt?.keyCode == AwtKeyEvent.VK_0)) {
            onZoomReset()
            return true
        }
        if (shift && !ctrl && !alt && (ev.key == Key.PageUp || awt?.keyCode == AwtKeyEvent.VK_PAGE_UP)) {
            controller.scrollBy(10)
            return true
        }
        if (shift && !ctrl && !alt && (ev.key == Key.PageDown || awt?.keyCode == AwtKeyEvent.VK_PAGE_DOWN)) {
            controller.scrollBy(-10)
            return true
        }

        if (awt != null && !meta) {
            if (controller.encodeAndSendAwtKey(awt.keyCode, awt.keyChar, shift, alt, ctrl)) {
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
                val change = event.changes.firstOrNull()
                val deltaY = change?.scrollDelta?.y ?: 0f
                val ctrl = event.keyboardModifiers.pointerCtrlPressed
                val shift = event.keyboardModifiers.pointerShiftPressed
                val alt = event.keyboardModifiers.pointerAltPressed

                if (ctrl) {
                    if (deltaY < 0f) onZoomDelta(1f) else if (deltaY > 0f) onZoomDelta(-1f)
                } else if (controller.engine.isMouseReportingActive() && !shift && change != null) {
                    val (c, r) = pixelToScreenCell(change.position)
                    val btn = if (deltaY < 0f) MouseButtonCodes.SCROLLUP else MouseButtonCodes.SCROLLDOWN
                    controller.engine.handleMouseWheel(c, r, btn, awtMouseMods(shift, alt, ctrl))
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
                val shift = event.keyboardModifiers.pointerShiftPressed
                val alt = event.keyboardModifiers.pointerAltPressed
                val ctrl = event.keyboardModifiers.pointerCtrlPressed

                if (controller.engine.isMouseReportingActive() && !shift) {
                    val (c, r) = pixelToScreenCell(change.position)
                    val btn = when (event.button) {
                        PointerButton.Primary -> MouseButtonCodes.LEFT
                        PointerButton.Tertiary -> MouseButtonCodes.MIDDLE
                        PointerButton.Secondary -> MouseButtonCodes.RIGHT
                        else -> MouseButtonCodes.LEFT
                    }
                    activeMouseButton = btn
                    mouseDownForTerminal = true
                    controller.engine.handleMousePressed(c, r, btn, awtMouseMods(shift, alt, ctrl))
                    return@onPointerEvent
                }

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
                val change = event.changes.firstOrNull() ?: return@onPointerEvent
                if (mouseDownForTerminal) {
                    val (c, r) = pixelToScreenCell(change.position)
                    val shift = event.keyboardModifiers.pointerShiftPressed
                    val alt = event.keyboardModifiers.pointerAltPressed
                    val ctrl = event.keyboardModifiers.pointerCtrlPressed
                    controller.engine.handleMouseDragged(c, r, activeMouseButton, awtMouseMods(shift, alt, ctrl))
                    return@onPointerEvent
                }
                if (dragging) {
                    val anchor = dragAnchor ?: return@onPointerEvent
                    val pos = pixelToGrid(change.position)
                    if (pos != anchor) {
                        controller.setSelection(anchor, pos)
                    }
                }
            }
            .onPointerEvent(PointerEventType.Release) { event ->
                if (mouseDownForTerminal) {
                    mouseDownForTerminal = false
                    val change = event.changes.firstOrNull()
                    if (change != null) {
                        val (c, r) = pixelToScreenCell(change.position)
                        val shift = event.keyboardModifiers.pointerShiftPressed
                        val alt = event.keyboardModifiers.pointerAltPressed
                        val ctrl = event.keyboardModifiers.pointerCtrlPressed
                        controller.engine.handleMouseReleased(c, r, activeMouseButton, awtMouseMods(shift, alt, ctrl))
                    }
                    return@onPointerEvent
                }
                if (dragging) {
                    dragging = false
                    if (autoCopyOnSelect) {
                        controller.getSelectedText()?.let { SystemClipboard.copy(it) }
                    }
                }
            }
    ) {
        BasicTextField(
            value = imeField,
            onValueChange = { next ->
                val text = next.text
                if (text.isNotEmpty() && next.composition == null) {
                    val printable = text.filter { it.code >= 0x20 && it.code != 0x7F }
                    if (printable.isNotEmpty()) {
                        controller.clearSelection()
                        controller.sendBytes(KeyEncoder.encodeText(printable))
                    }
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
            val version = snap.version
            if (version < 0) return@Canvas

            val frame = controller.engine.snapshotVisibleFrame(snap.scrollOffset)
            val selFrom = snap.selectionStart?.let { s -> snap.selectionEnd?.let { e -> if (s <= e) s else e } }
            val selTo = snap.selectionStart?.let { s -> snap.selectionEnd?.let { e -> if (s <= e) e else s } }
            val matches = snap.searchMatches
            val activeMatchIdx = snap.activeSearchIndex

            for (r in 0 until frame.rows) {
                val absRow = frame.topAbsRow + r
                val rowCells = frame.lines[r]
                val y = padPx + r * cellH

                for (c in 0 until frame.cols) {
                    val cell = rowCells[c]
                    if (cell.isContinuation) continue
                    val x = padPx + c * cellW
                    val widthPx = if (cell.isDoubleWidth) cellW * 2f else cellW

                    val st = cell.style
                    val isBold = st.hasOption(JediTextStyle.Option.BOLD)
                    val isInverse = st.hasOption(JediTextStyle.Option.INVERSE)
                    val rawBg = if (isInverse) {
                        TermPalette.resolveArgb(st.foreground, isForeground = true, bold = isBold)
                    } else {
                        TermPalette.resolveArgb(st.background, isForeground = false)
                    }
                    if (rawBg != TermPalette.DEFAULT_BG) {
                        drawRect(
                            color = Color(rawBg),
                            topLeft = Offset(x, y),
                            size = Size(widthPx, cellH)
                        )
                    }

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

                for (c in 0 until frame.cols) {
                    val cell = rowCells[c]
                    if (cell.isContinuation) continue
                    val ch = cell.char
                    if (ch == ' ' || ch == '\u0000') continue

                    val st = cell.style
                    if (st.hasOption(JediTextStyle.Option.HIDDEN)) continue

                    val x = padPx + c * cellW
                    val isBold = st.hasOption(JediTextStyle.Option.BOLD)
                    val isDim = st.hasOption(JediTextStyle.Option.DIM)
                    val isItalic = st.hasOption(JediTextStyle.Option.ITALIC)
                    val isUnderline = st.hasOption(JediTextStyle.Option.UNDERLINED)
                    val isInverse = st.hasOption(JediTextStyle.Option.INVERSE)

                    val fgArgb = if (isInverse) {
                        TermPalette.resolveArgb(st.background, isForeground = false)
                    } else {
                        TermPalette.resolveArgb(st.foreground, isForeground = true, bold = isBold)
                    }
                    var fgColor = Color(fgArgb)
                    if (isDim) fgColor = fgColor.copy(alpha = 0.6f)

                    val layout = textMeasurer.measure(
                        text = ch.toString(),
                        style = baseStyle.copy(
                            color = fgColor,
                            fontWeight = if (isBold) FontWeight.Bold else FontWeight.Normal,
                            fontStyle = if (isItalic) FontStyle.Italic else FontStyle.Normal,
                            textDecoration = if (isUnderline) TextDecoration.Underline else TextDecoration.None
                        )
                    )
                    drawText(
                        textLayoutResult = layout,
                        topLeft = Offset(x, y)
                    )
                }
            }

            if (snap.scrollOffset == 0 && frame.cursorVisible) {
                val cx = padPx + frame.cursorCol0 * cellW
                val cy = padPx + frame.cursorRow0 * cellH
                val cursorColor = primaryColor.copy(alpha = 0.85f)
                if (isFocused) {
                    drawRect(
                        color = cursorColor,
                        topLeft = Offset(cx, cy),
                        size = Size(cellW, cellH)
                    )
                    val under = frame.lines.getOrNull(frame.cursorRow0)?.getOrNull(frame.cursorCol0)
                    if (under != null && !under.isContinuation && under.char > ' ') {
                        val layout = textMeasurer.measure(
                            text = under.char.toString(),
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

            if (frame.historyCount > 0) {
                val total = (frame.historyCount + frame.rows).toFloat()
                val visibleFrac = (frame.rows / total).coerceIn(0.05f, 1f)
                val trackH = size.height - 8f
                val thumbH = max(24f, trackH * visibleFrac)
                val topFrac = ((frame.historyCount - snap.scrollOffset) / total).coerceIn(0f, 1f)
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
