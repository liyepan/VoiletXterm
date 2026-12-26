package com.linuxacme.voiletxterm.session

enum class SessionState {
    CONNECTING,
    CONNECTED,
    DISCONNECTED
}

interface SessionTransport {
    fun start(
        cols: Int,
        rows: Int,
        onData: (ByteArray) -> Unit,
        onConnected: () -> Unit,
        onDisconnected: (String) -> Unit
    )

    fun write(bytes: ByteArray)
    fun resize(cols: Int, rows: Int)
    fun close()
}
