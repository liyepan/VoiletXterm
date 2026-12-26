package com.linuxacme.voiletxterm.session

import com.linuxacme.voiletxterm.model.SessionProfile
import java.io.ByteArrayOutputStream
import java.net.InetSocketAddress
import java.net.Socket
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Pure RFC 854 Telnet IAC + NAWS (RFC 1073) state machine, separated for unit testing.
 */
class TelnetProtocol(
    private var cols: Int = 80,
    private var rows: Int = 24
) {
    private enum class State {
        DATA, IAC, WILL, WONT, DO, DONT, SB, SB_IAC
    }

    private var state = State.DATA
    private val sbBuf = ByteArrayOutputStream()
    private var nawsEnabled = false

    data class ParseResult(val displayData: ByteArray, val replies: ByteArray)

    fun processIncoming(bytes: ByteArray, length: Int = bytes.size): ParseResult {
        val dataOut = ByteArrayOutputStream(length)
        val replyOut = ByteArrayOutputStream()

        for (i in 0 until length) {
            val b = bytes[i].toInt() and 0xFF
            when (state) {
                State.DATA -> {
                    if (b == IAC) state = State.IAC else dataOut.write(b)
                }
                State.IAC -> {
                    when (b) {
                        IAC -> {
                            dataOut.write(IAC)
                            state = State.DATA
                        }
                        WILL -> state = State.WILL
                        WONT -> state = State.WONT
                        DO -> state = State.DO
                        DONT -> state = State.DONT
                        SB -> {
                            sbBuf.reset()
                            state = State.SB
                        }
                        else -> state = State.DATA
                    }
                }
                State.WILL -> {
                    when (b) {
                        OPT_ECHO, OPT_SGA -> {
                            replyOut.write(byteArrayOf(IAC.toByte(), DO.toByte(), b.toByte()))
                        }
                        else -> {
                            replyOut.write(byteArrayOf(IAC.toByte(), DONT.toByte(), b.toByte()))
                        }
                    }
                    state = State.DATA
                }
                State.WONT -> {
                    replyOut.write(byteArrayOf(IAC.toByte(), DONT.toByte(), b.toByte()))
                    state = State.DATA
                }
                State.DO -> {
                    when (b) {
                        OPT_SGA -> {
                            replyOut.write(byteArrayOf(IAC.toByte(), WILL.toByte(), b.toByte()))
                        }
                        OPT_NAWS -> {
                            nawsEnabled = true
                            replyOut.write(byteArrayOf(IAC.toByte(), WILL.toByte(), OPT_NAWS.toByte()))
                            replyOut.write(buildNawsSubnegotiation(cols, rows))
                        }
                        OPT_TTYPE -> {
                            replyOut.write(byteArrayOf(IAC.toByte(), WILL.toByte(), OPT_TTYPE.toByte()))
                        }
                        else -> {
                            replyOut.write(byteArrayOf(IAC.toByte(), WONT.toByte(), b.toByte()))
                        }
                    }
                    state = State.DATA
                }
                State.DONT -> {
                    if (b == OPT_NAWS) nawsEnabled = false
                    replyOut.write(byteArrayOf(IAC.toByte(), WONT.toByte(), b.toByte()))
                    state = State.DATA
                }
                State.SB -> {
                    if (b == IAC) state = State.SB_IAC else sbBuf.write(b)
                }
                State.SB_IAC -> {
                    if (b == SE) {
                        val sb = sbBuf.toByteArray()
                        if (sb.size >= 2 && (sb[0].toInt() and 0xFF) == OPT_TTYPE && (sb[1].toInt() and 0xFF) == 1) {
                            // TTYPE SEND -> IS xterm-256color
                            replyOut.write(IAC)
                            replyOut.write(SB)
                            replyOut.write(OPT_TTYPE)
                            replyOut.write(0) // IS
                            replyOut.write("xterm-256color".toByteArray(Charsets.US_ASCII))
                            replyOut.write(IAC)
                            replyOut.write(SE)
                        }
                        state = State.DATA
                    } else if (b == IAC) {
                        sbBuf.write(IAC)
                        state = State.SB
                    } else {
                        state = State.DATA
                    }
                }
            }
        }
        return ParseResult(dataOut.toByteArray(), replyOut.toByteArray())
    }

    fun updateWindowSize(newCols: Int, newRows: Int): ByteArray? {
        cols = newCols
        rows = newRows
        return if (nawsEnabled) buildNawsSubnegotiation(cols, rows) else null
    }

    fun escapeOutgoing(bytes: ByteArray): ByteArray {
        val out = ByteArrayOutputStream(bytes.size)
        for (b in bytes) {
            out.write(b.toInt() and 0xFF)
            if ((b.toInt() and 0xFF) == IAC) {
                out.write(IAC)
            }
        }
        return out.toByteArray()
    }

    companion object {
        const val IAC = 255
        const val DONT = 254
        const val DO = 253
        const val WONT = 252
        const val WILL = 251
        const val SB = 250
        const val SE = 240

        const val OPT_ECHO = 1
        const val OPT_SGA = 3
        const val OPT_TTYPE = 24
        const val OPT_NAWS = 31

        fun buildNawsSubnegotiation(cols: Int, rows: Int): ByteArray {
            val out = ByteArrayOutputStream(9)
            out.write(IAC)
            out.write(SB)
            out.write(OPT_NAWS)
            fun writeEscaped(v: Int) {
                val b = v and 0xFF
                out.write(b)
                if (b == IAC) out.write(IAC)
            }
            writeEscaped(cols shr 8)
            writeEscaped(cols)
            writeEscaped(rows shr 8)
            writeEscaped(rows)
            out.write(IAC)
            out.write(SE)
            return out.toByteArray()
        }
    }
}

class TelnetTransport(
    private val profile: SessionProfile
) : SessionTransport {
    private var socket: Socket? = null
    private var protocol = TelnetProtocol()
    private val closed = AtomicBoolean(false)
    private val writeLock = Any()

    override fun start(
        cols: Int,
        rows: Int,
        onData: (ByteArray) -> Unit,
        onConnected: () -> Unit,
        onDisconnected: (String) -> Unit
    ) {
        protocol = TelnetProtocol(cols, rows)
        val thread = Thread({
            try {
                val sock = Socket()
                sock.tcpNoDelay = true
                sock.connect(InetSocketAddress(profile.host.trim(), profile.port.takeIf { it > 0 } ?: 23), 10_000)
                socket = sock
                onConnected()

                val input = sock.getInputStream()
                val buf = ByteArray(4096)
                while (!closed.get()) {
                    val n = input.read(buf)
                    if (n < 0) break
                    if (n > 0) {
                        val res = protocol.processIncoming(buf, n)
                        if (res.replies.isNotEmpty()) {
                            writeRaw(res.replies)
                        }
                        if (res.displayData.isNotEmpty()) {
                            onData(res.displayData)
                        }
                    }
                }
                if (!closed.get()) {
                    onDisconnected("Telnet 远端关闭了连接")
                }
            } catch (e: Exception) {
                if (!closed.get()) {
                    onDisconnected("Telnet 连接失败: ${e.message ?: e.javaClass.simpleName}")
                }
            }
        }, "voiletxterm-telnet-${profile.id.take(8)}")
        thread.isDaemon = true
        thread.start()
    }

    private fun writeRaw(bytes: ByteArray) {
        synchronized(writeLock) {
            try {
                val out = socket?.getOutputStream() ?: return
                out.write(bytes)
                out.flush()
            } catch (_: Exception) {
            }
        }
    }

    override fun write(bytes: ByteArray) {
        writeRaw(protocol.escapeOutgoing(bytes))
    }

    override fun resize(cols: Int, rows: Int) {
        protocol.updateWindowSize(cols, rows)?.let { writeRaw(it) }
    }

    override fun close() {
        if (!closed.compareAndSet(false, true)) return
        try {
            socket?.close()
        } catch (_: Exception) {
        }
    }
}
