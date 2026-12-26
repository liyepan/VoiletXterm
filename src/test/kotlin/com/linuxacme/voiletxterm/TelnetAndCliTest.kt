package com.linuxacme.voiletxterm

import com.linuxacme.voiletxterm.cli.CliAction
import com.linuxacme.voiletxterm.cli.CliParser
import com.linuxacme.voiletxterm.model.Protocol
import com.linuxacme.voiletxterm.model.ThemeMode
import com.linuxacme.voiletxterm.session.TelnetProtocol
import org.junit.jupiter.api.Assertions.assertArrayEquals
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class TelnetAndCliTest {

    @Test
    fun telnetIacNegotiationAndNawsWindowResize() {
        val proto = TelnetProtocol(cols = 120, rows = 40)
        val incoming = byteArrayOf(
            TelnetProtocol.IAC.toByte(), TelnetProtocol.WILL.toByte(), TelnetProtocol.OPT_ECHO.toByte(),
            TelnetProtocol.IAC.toByte(), TelnetProtocol.DO.toByte(), TelnetProtocol.OPT_NAWS.toByte(),
            'H'.code.toByte(), 'i'.code.toByte()
        )
        val res = proto.processIncoming(incoming)
        assertEquals("Hi", String(res.displayData))
        val expectedReply = byteArrayOf(
            TelnetProtocol.IAC.toByte(), TelnetProtocol.DO.toByte(), TelnetProtocol.OPT_ECHO.toByte(),
            TelnetProtocol.IAC.toByte(), TelnetProtocol.WILL.toByte(), TelnetProtocol.OPT_NAWS.toByte(),
            TelnetProtocol.IAC.toByte(), TelnetProtocol.SB.toByte(), TelnetProtocol.OPT_NAWS.toByte(),
            0, 120, 0, 40,
            TelnetProtocol.IAC.toByte(), TelnetProtocol.SE.toByte()
        )
        assertArrayEquals(expectedReply, res.replies)

        val resizePkt = proto.updateWindowSize(80, 24)!!
        assertEquals(9, resizePkt.size)
        assertEquals(80, resizePkt[4].toInt() and 0xFF)
        assertEquals(24, resizePkt[6].toInt() and 0xFF)
    }

    @Test
    fun cliParserHandlesUrisFlagsAndAskpass() {
        val ver = CliParser.parse(arrayOf("--version"))
        assertTrue(ver is CliAction.PrintAndExit && ver.text.contains("VoiletXterm"))

        assertEquals(CliAction.AskPass, CliParser.parse(arrayOf("--askpass")))

        val launch = CliParser.parse(
            arrayOf(
                "--theme", "dark",
                "alice@10.0.0.5:2222",
                "telnet://router.local:2323",
                "serial:/dev/ttyUSB0@115200"
            )
        ) as CliAction.LaunchUi

        assertEquals(ThemeMode.DARK, launch.themeOverride)
        assertEquals(3, launch.initialSessions.size)

        val ssh = launch.initialSessions[0]
        assertEquals(Protocol.SSH, ssh.protocol)
        assertEquals("alice", ssh.username)
        assertEquals("10.0.0.5", ssh.host)
        assertEquals(2222, ssh.port)

        val telnet = launch.initialSessions[1]
        assertEquals(Protocol.TELNET, telnet.protocol)
        assertEquals("router.local", telnet.host)
        assertEquals(2323, telnet.port)

        val serial = launch.initialSessions[2]
        assertEquals(Protocol.SERIAL, serial.protocol)
        assertEquals("/dev/ttyUSB0", serial.serialPort)
        assertEquals(115200, serial.baudRate)
    }
}
