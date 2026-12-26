package com.linuxacme.voiletxterm.session

import com.fazecast.jSerialComm.SerialPort
import com.linuxacme.voiletxterm.model.SerialFlowControl
import com.linuxacme.voiletxterm.model.SerialParity
import com.linuxacme.voiletxterm.model.SessionProfile
import java.util.concurrent.atomic.AtomicBoolean

data class SerialPortInfo(
    val systemPortPath: String,
    val descriptiveName: String
)

class SerialTransport(
    private val profile: SessionProfile
) : SessionTransport {

    private var serialPort: SerialPort? = null
    private val closed = AtomicBoolean(false)
    private val writeLock = Any()

    override fun start(
        cols: Int,
        rows: Int,
        onData: (ByteArray) -> Unit,
        onConnected: () -> Unit,
        onDisconnected: (String) -> Unit
    ) {
        val thread = Thread({
            try {
                val port = SerialPort.getCommPort(profile.serialPort.trim())
                val parity = when (profile.parity) {
                    SerialParity.NONE -> SerialPort.NO_PARITY
                    SerialParity.EVEN -> SerialPort.EVEN_PARITY
                    SerialParity.ODD -> SerialPort.ODD_PARITY
                }
                val stopBits = when (profile.stopBits) {
                    2 -> SerialPort.TWO_STOP_BITS
                    else -> SerialPort.ONE_STOP_BIT
                }
                port.setComPortParameters(profile.baudRate, profile.dataBits, stopBits, parity)
                val flow = when (profile.flowControl) {
                    SerialFlowControl.NONE -> SerialPort.FLOW_CONTROL_DISABLED
                    SerialFlowControl.RTS_CTS -> SerialPort.FLOW_CONTROL_RTS_ENABLED or SerialPort.FLOW_CONTROL_CTS_ENABLED
                    SerialFlowControl.XON_XOFF -> SerialPort.FLOW_CONTROL_XONXOFF_IN_ENABLED or SerialPort.FLOW_CONTROL_XONXOFF_OUT_ENABLED
                }
                port.setFlowControl(flow)
                port.setComPortTimeouts(SerialPort.TIMEOUT_READ_SEMI_BLOCKING, 150, 0)

                if (!port.openPort()) {
                    onDisconnected("无法打开串口 ${profile.serialPort}（请检查设备是否存在或权限是否足够）")
                    return@Thread
                }
                serialPort = port
                onConnected()

                val buf = ByteArray(4096)
                while (!closed.get() && port.isOpen) {
                    val n = port.readBytes(buf, buf.size)
                    if (n > 0) {
                        onData(buf.copyOf(n))
                    } else if (n < 0) {
                        break
                    }
                }
                if (!closed.get()) {
                    onDisconnected("串口已断开")
                }
            } catch (e: Exception) {
                if (!closed.get()) {
                    onDisconnected("串口异常: ${e.message ?: e.javaClass.simpleName}")
                }
            } finally {
                try {
                    serialPort?.closePort()
                } catch (_: Exception) {
                }
            }
        }, "voiletxterm-serial-${profile.id.take(8)}")
        thread.isDaemon = true
        thread.start()
    }

    override fun write(bytes: ByteArray) {
        synchronized(writeLock) {
            try {
                serialPort?.writeBytes(bytes, bytes.size)
            } catch (_: Exception) {
            }
        }
    }

    override fun resize(cols: Int, rows: Int) {
        // Serial ports have no out-of-band window size negotiation
    }

    override fun close() {
        if (!closed.compareAndSet(false, true)) return
        try {
            serialPort?.closePort()
        } catch (_: Exception) {
        }
    }

    companion object {
        fun listAvailablePorts(): List<SerialPortInfo> {
            return try {
                SerialPort.getCommPorts().map {
                    SerialPortInfo(
                        systemPortPath = it.systemPortPath.ifBlank { it.systemPortName },
                        descriptiveName = it.descriptivePortName.ifBlank { it.systemPortName }
                    )
                }.sortedBy { it.systemPortPath }
            } catch (_: Exception) {
                emptyList()
            }
        }
    }
}
