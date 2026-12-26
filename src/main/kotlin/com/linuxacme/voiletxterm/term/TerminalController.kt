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
    scrollbackLines: Int = 5000,
    private val transportFactory: ((SessionProfile) -> SessionTransport)? = null
) {
    private val stateLock = Any()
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

    val engine: JediTerminalEngine = JediTerminalEngine(
        initialCols = 80,
        initialRows = 24,
        maxScrollback = scrollbackLines,
        onReply = { bytes -> sendRawToTransport(bytes) },
        onTitleChanged = { newTitle ->
            if (newTitle.isNotBlank()) {
                synchronized(stateLock) {
                    _title = newTitle
                    publishLocked()
                }
            }
        },
        onBufferChanged = {
            synchronized(stateLock) {
                val maxSb = engine.historyCount
                if (_scrollOffset > maxSb) _scrollOffset = maxSb
                if (_searchQuery.isNotEmpty()) {
                    recomputeSearchLocked(keepActive = true)
                }
                publishLocked()
            }
        }
    )

    private val _snapshot = MutableStateFlow(buildSnapshotLocked())
    init { synchronized(stateLock) { publishLocked() } }
    val snapshot: StateFlow<TerminalSnapshot> = _snapshot.asStateFlow()

    private fun buildSnapshotLocked(): TerminalSnapshot = TerminalSnapshot(
        version = _version,
        title = _title,
        state = _state,
        statusMessage = _statusMessage,
        scrollOffset = _scrollOffset,
        scrollbackSize = engine.historyCount,
        selectionStart = _selectionStart,
        selectionEnd = _selectionEnd,
        searchQuery = _searchQuery,
        searchMatches = _searchMatches,
        activeSearchIndex = _activeSearchIndex
    )

    private fun publishLocked() {
        _version++
        _snapshot.value = buildSnapshotLocked()
    }

    private fun sendRawToTransport(bytes: ByteArray) {
        if (bytes.isEmpty()) return
        transport?.write(bytes)
    }

    fun connect() {
        synchronized(stateLock) {
            transport?.close()
            _state = SessionState.CONNECTING
            _statusMessage = "正在连接 " + profile.subtitle() + " ..."
            publishLocked()
        }

        val nextTransport: SessionTransport = transportFactory?.invoke(profile) ?: when (profile.protocol) {
            Protocol.SSH -> SshTransport(profile, credentialStore)
            Protocol.TELNET -> TelnetTransport(profile)
            Protocol.SERIAL -> SerialTransport(profile)
        }
        synchronized(stateLock) {
            transport = nextTransport
        }

        nextTransport.start(
            cols = engine.cols,
            rows = engine.rows,
            onData = { data ->
                val prevSb = engine.historyCount
                val wasAtBottom = synchronized(stateLock) { _scrollOffset == 0 }
                engine.feedBytes(data)
                if (!wasAtBottom) {
                    synchronized(stateLock) {
                        val delta = engine.historyCount - prevSb
                        _scrollOffset = (_scrollOffset + delta).coerceIn(0, engine.historyCount)
                        publishLocked()
                    }
                }
            },
            onConnected = {
                synchronized(stateLock) {
                    _state = SessionState.CONNECTED
                    _statusMessage = "已连接"
                    publishLocked()
                }
            },
            onDisconnected = { reason ->
                synchronized(stateLock) {
                    _state = SessionState.DISCONNECTED
                    _statusMessage = reason.ifBlank { "连接已断开" }
                    engine.feedText("\r\n\u001B[90m[VoiletXterm] $_statusMessage — 按 r 或点击重连\u001B[0m\r\n")
                    publishLocked()
                }
            }
        )
    }

    fun reconnect() {
        synchronized(stateLock) {
            engine.feedText("\r\n\u001B[36m[VoiletXterm] 正在重新连接...\u001B[0m\r\n")
            _scrollOffset = 0
            publishLocked()
        }
        connect()
    }

    fun resize(cols: Int, rows: Int) {
        val c = cols.coerceIn(10, 400)
        val r = rows.coerceIn(4, 200)
        val changed = (engine.cols != c || engine.rows != r)
        if (changed) {
            engine.resize(c, r)
            synchronized(stateLock) {
                _scrollOffset = _scrollOffset.coerceIn(0, engine.historyCount)
                publishLocked()
            }
        }
        transport?.resize(c, r)
    }

    fun sendBytes(bytes: ByteArray) {
        if (bytes.isEmpty()) return
        val isDisconnected = synchronized(stateLock) { _state == SessionState.DISCONNECTED }
        if (isDisconnected) {
            if (bytes.size == 1 && (bytes[0] == 'r'.code.toByte() || bytes[0] == 'R'.code.toByte())) {
                reconnect()
            }
            return
        }
        synchronized(stateLock) {
            if (_scrollOffset != 0) {
                _scrollOffset = 0
                publishLocked()
            }
        }
        if (profile.protocol == Protocol.SERIAL && profile.localEcho) {
            engine.feedBytes(bytes)
        }
        transport?.write(bytes)
    }

    fun encodeAndSendAwtKey(keyCode: Int, keyChar: Char, shift: Boolean, alt: Boolean, ctrl: Boolean): Boolean {
        val bytes = KeyEncoder.encodeAwtKeyPressed(
            keyCode = keyCode,
            keyChar = keyChar,
            shift = shift,
            alt = alt,
            ctrl = ctrl,
            jediTerminal = engine.terminal
        ) ?: return false
        clearSelection()
        sendBytes(bytes)
        return true
    }

    fun pasteText(text: String) {
        if (text.isEmpty()) return
        sendBytes(KeyEncoder.encodePaste(text, engine.bracketedPasteMode))
    }

    fun scrollBy(deltaLines: Int) {
        synchronized(stateLock) {
            val next = (_scrollOffset + deltaLines).coerceIn(0, engine.historyCount)
            if (next != _scrollOffset) {
                _scrollOffset = next
                publishLocked()
            }
        }
    }

    fun setSelection(start: GridPos?, end: GridPos?) {
        synchronized(stateLock) {
            _selectionStart = start
            _selectionEnd = end
            publishLocked()
        }
    }

    fun clearSelection() {
        setSelection(null, null)
    }

    fun getSelectedText(): String? = synchronized(stateLock) {
        val s = _selectionStart ?: return null
        val e = _selectionEnd ?: return null
        engine.extractText(s, e).takeIf { it.isNotEmpty() }
    }

    fun selectWordAt(absRow: Int, col: Int): String? = synchronized(stateLock) {
        val bounds = engine.findWordBounds(absRow, col) ?: return null
        _selectionStart = bounds.first
        _selectionEnd = bounds.second
        publishLocked()
        engine.extractText(bounds.first, bounds.second)
    }

    fun selectLineAt(absRow: Int): String? = synchronized(stateLock) {
        val start = GridPos(absRow, 0)
        val end = GridPos(absRow, (engine.cols - 1).coerceAtLeast(0))
        _selectionStart = start
        _selectionEnd = end
        publishLocked()
        engine.extractText(start, end)
    }

    fun updateSearch(query: String) {
        synchronized(stateLock) {
            _searchQuery = query
            recomputeSearchLocked(keepActive = false)
            scrollToActiveMatchLocked()
            publishLocked()
        }
    }

    fun nextSearchMatch() {
        synchronized(stateLock) {
            if (_searchMatches.isEmpty()) return
            _activeSearchIndex = (_activeSearchIndex + 1) % _searchMatches.size
            scrollToActiveMatchLocked()
            publishLocked()
        }
    }

    fun prevSearchMatch() {
        synchronized(stateLock) {
            if (_searchMatches.isEmpty()) return
            _activeSearchIndex = if (_activeSearchIndex <= 0) _searchMatches.size - 1 else _activeSearchIndex - 1
            scrollToActiveMatchLocked()
            publishLocked()
        }
    }

    private fun recomputeSearchLocked(keepActive: Boolean) {
        if (_searchQuery.isEmpty()) {
            _searchMatches = emptyList()
            _activeSearchIndex = -1
            return
        }
        _searchMatches = engine.search(_searchQuery, ignoreCase = true)
        _activeSearchIndex = when {
            _searchMatches.isEmpty() -> -1
            keepActive && _activeSearchIndex in _searchMatches.indices -> _activeSearchIndex
            else -> _searchMatches.lastIndex
        }
    }

    private fun scrollToActiveMatchLocked() {
        val match = _searchMatches.getOrNull(_activeSearchIndex) ?: return
        val hist = engine.historyCount
        val topOfScreenAbs = hist - _scrollOffset
        val bottomOfScreenAbs = topOfScreenAbs + engine.rows - 1
        if (match.absRow !in topOfScreenAbs..bottomOfScreenAbs) {
            val targetTop = (match.absRow - engine.rows / 2).coerceIn(0, hist)
            _scrollOffset = (hist - targetTop).coerceIn(0, hist)
        }
    }

    fun close() {
        synchronized(stateLock) {
            transport?.close()
            transport = null
            _state = SessionState.DISCONNECTED
        }
        engine.close()
    }
}
