package com.linuxacme.voiletxterm.term

import com.linuxacme.voiletxterm.model.Protocol
import com.linuxacme.voiletxterm.model.SessionProfile
import com.linuxacme.voiletxterm.session.SerialTransport
import com.linuxacme.voiletxterm.session.SessionState
import com.linuxacme.voiletxterm.session.SessionTransport
import com.linuxacme.voiletxterm.session.SshTransport
import com.linuxacme.voiletxterm.session.TelnetTransport
import com.linuxacme.voiletxterm.storage.CredentialStore
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

data class TerminalSnapshot(
    val version: Long,
    val title: String,
    val state: SessionState,
    val statusMessage: String,
    val scrollOffset: Int,
    val scrollbackSize: Int,
    val selectionStart: GridPos?,
    val selectionEnd: GridPos?,
    val searchQuery: String,
    val searchMatches: List<SearchMatch>,
    val activeSearchIndex: Int
)

class TerminalController(
    val profile: SessionProfile,
    private val credentialStore: CredentialStore,
    scrollbackLines: Int = 5000
) {
    private val lock = Any()
    val buffer = TerminalBuffer(80, 24, maxScrollback = scrollbackLines)
    private var transport: SessionTransport? = null

    private var _version = 0L
    private var _scrollOffset = 0
    private var _selectionStart: GridPos? = null
    private var _selectionEnd: GridPos? = null
    private var _searchQuery = ""
    private var _searchMatches: List<SearchMatch> = emptyList()
    private var _activeSearchIndex = -1
    private var _state: SessionState = SessionState.CONNECTING
    private var _statusMessage: String = "正在连接..."
    private var _title: String = profile.effectiveTitle()

    private val _snapshot = MutableStateFlow(buildSnapshot())
    val snapshot: StateFlow<TerminalSnapshot> = _snapshot.asStateFlow()

    private val parser = VtParser(
        buffer = buffer,
        onReply = { bytes -> sendBytes(bytes) },
        onTitleChanged = { newTitle ->
            if (newTitle.isNotBlank()) {
                _title = newTitle
            }
        }
    )

    private fun buildSnapshot(): TerminalSnapshot = TerminalSnapshot(
        version = _version,
        title = _title,
        state = _state,
        statusMessage = _statusMessage,
        scrollOffset = _scrollOffset,
        scrollbackSize = buffer.scrollbackSize,
        selectionStart = _selectionStart,
        selectionEnd = _selectionEnd,
        searchQuery = _searchQuery,
        searchMatches = _searchMatches,
        activeSearchIndex = _activeSearchIndex
    )

    private fun publish() {
        _version++
        _snapshot.value = buildSnapshot()
    }

    fun <T> withBuffer(block: (TerminalBuffer) -> T): T = synchronized(lock) { block(buffer) }

    fun connect() {
        synchronized(lock) {
            transport?.close()
            _state = SessionState.CONNECTING
            _statusMessage = "正在连接 " + profile.subtitle() + " ..."
            publish()
        }

        val nextTransport: SessionTransport = when (profile.protocol) {
            Protocol.SSH -> SshTransport(profile, credentialStore)
            Protocol.TELNET -> TelnetTransport(profile)
            Protocol.SERIAL -> SerialTransport(profile)
        }
        synchronized(lock) {
            transport = nextTransport
        }

        nextTransport.start(
            cols = synchronized(lock) { buffer.cols },
            rows = synchronized(lock) { buffer.rows },
            onData = { data ->
                synchronized(lock) {
                    val wasAtBottom = _scrollOffset == 0
                    val prevSb = buffer.scrollbackSize
                    parser.feed(data)
                    if (!wasAtBottom) {
                        val delta = buffer.scrollbackSize - prevSb
                        _scrollOffset = (_scrollOffset + delta).coerceIn(0, buffer.scrollbackSize)
                    }
                    if (_searchQuery.isNotEmpty()) {
                        recomputeSearchLocked(keepActive = true)
                    }
                    publish()
                }
            },
            onConnected = {
                synchronized(lock) {
                    _state = SessionState.CONNECTED
                    _statusMessage = "已连接"
                    publish()
                }
            },
            onDisconnected = { reason ->
                synchronized(lock) {
                    _state = SessionState.DISCONNECTED
                    _statusMessage = reason.ifBlank { "连接已断开" }
                    parser.feedText("\r\n\u001B[90m[VoiletXterm] $_statusMessage — 按 r 或点击重连\u001B[0m\r\n")
                    publish()
                }
            }
        )
    }

    fun reconnect() {
        synchronized(lock) {
            parser.feedText("\r\n\u001B[36m[VoiletXterm] 正在重新连接...\u001B[0m\r\n")
            _scrollOffset = 0
            publish()
        }
        connect()
    }

    fun resize(cols: Int, rows: Int) {
        val c = cols.coerceIn(10, 400)
        val r = rows.coerceIn(4, 200)
        var changed = false
        synchronized(lock) {
            if (buffer.cols != c || buffer.rows != r) {
                buffer.resize(c, r)
                _scrollOffset = _scrollOffset.coerceIn(0, buffer.scrollbackSize)
                changed = true
                publish()
            }
        }
        if (changed) {
            transport?.resize(c, r)
        }
    }

    fun sendBytes(bytes: ByteArray) {
        if (bytes.isEmpty()) return
        val isDisconnected = synchronized(lock) { _state == SessionState.DISCONNECTED }
        if (isDisconnected) {
            if (bytes.size == 1 && (bytes[0] == 'r'.code.toByte() || bytes[0] == 'R'.code.toByte())) {
                reconnect()
            }
            return
        }
        synchronized(lock) {
            if (_scrollOffset != 0) {
                _scrollOffset = 0
                publish()
            }
            if (profile.protocol == Protocol.SERIAL && profile.localEcho) {
                parser.feed(bytes)
                publish()
            }
        }
        transport?.write(bytes)
    }

    fun pasteText(text: String) {
        if (text.isEmpty()) return
        val bracketed = synchronized(lock) { buffer.bracketedPasteMode }
        sendBytes(KeyEncoder.encodePaste(text, bracketed))
    }

    fun scrollBy(deltaLines: Int) {
        synchronized(lock) {
            val next = (_scrollOffset + deltaLines).coerceIn(0, buffer.scrollbackSize)
            if (next != _scrollOffset) {
                _scrollOffset = next
                publish()
            }
        }
    }

    fun setSelection(start: GridPos?, end: GridPos?) {
        synchronized(lock) {
            _selectionStart = start
            _selectionEnd = end
            publish()
        }
    }

    fun clearSelection() {
        setSelection(null, null)
    }

    fun getSelectedText(): String? = synchronized(lock) {
        val s = _selectionStart ?: return null
        val e = _selectionEnd ?: return null
        buffer.extractText(s, e).takeIf { it.isNotEmpty() }
    }

    fun selectWordAt(absRow: Int, col: Int): String? = synchronized(lock) {
        val bounds = buffer.findWordBounds(absRow, col) ?: return null
        _selectionStart = bounds.first
        _selectionEnd = bounds.second
        publish()
        buffer.extractText(bounds.first, bounds.second)
    }

    fun selectLineAt(absRow: Int): String? = synchronized(lock) {
        val line = buffer.getAbsoluteLine(absRow) ?: return null
        val start = GridPos(absRow, 0)
        val end = GridPos(absRow, (line.cells.size - 1).coerceAtLeast(0))
        _selectionStart = start
        _selectionEnd = end
        publish()
        buffer.extractText(start, end)
    }

    fun updateSearch(query: String) {
        synchronized(lock) {
            _searchQuery = query
            recomputeSearchLocked(keepActive = false)
            scrollToActiveMatchLocked()
            publish()
        }
    }

    fun nextSearchMatch() {
        synchronized(lock) {
            if (_searchMatches.isEmpty()) return
            _activeSearchIndex = (_activeSearchIndex + 1) % _searchMatches.size
            scrollToActiveMatchLocked()
            publish()
        }
    }

    fun prevSearchMatch() {
        synchronized(lock) {
            if (_searchMatches.isEmpty()) return
            _activeSearchIndex = if (_activeSearchIndex <= 0) _searchMatches.size - 1 else _activeSearchIndex - 1
            scrollToActiveMatchLocked()
            publish()
        }
    }

    private fun recomputeSearchLocked(keepActive: Boolean) {
        if (_searchQuery.isEmpty()) {
            _searchMatches = emptyList()
            _activeSearchIndex = -1
            return
        }
        _searchMatches = buffer.search(_searchQuery, ignoreCase = true)
        _activeSearchIndex = when {
            _searchMatches.isEmpty() -> -1
            keepActive && _activeSearchIndex in _searchMatches.indices -> _activeSearchIndex
            else -> _searchMatches.lastIndex
        }
    }

    private fun scrollToActiveMatchLocked() {
        val match = _searchMatches.getOrNull(_activeSearchIndex) ?: return
        val topOfScreenAbs = buffer.scrollbackSize - _scrollOffset
        val bottomOfScreenAbs = topOfScreenAbs + buffer.rows - 1
        if (match.absRow !in topOfScreenAbs..bottomOfScreenAbs) {
            val targetTop = (match.absRow - buffer.rows / 2).coerceIn(0, buffer.scrollbackSize)
            _scrollOffset = (buffer.scrollbackSize - targetTop).coerceIn(0, buffer.scrollbackSize)
        }
    }

    fun close() {
        synchronized(lock) {
            transport?.close()
            transport = null
            _state = SessionState.DISCONNECTED
        }
    }
}
