use crate::session::{Transport, TransportEvent};
use crate::storage::sessions::SessionSpec;
use anyhow::{Context, Result};
use parking_lot::Mutex;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const IAC: u8 = 255;
const DONT: u8 = 254;
const DO: u8 = 253;
const WONT: u8 = 252;
const WILL: u8 = 251;
const SB: u8 = 250;
const SE: u8 = 240;

const OPT_ECHO: u8 = 1;
const OPT_SGA: u8 = 3;
const OPT_TTYPE: u8 = 24;
const OPT_NAWS: u8 = 31;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParserState {
    Data,
    Iac,
    Cmd(u8),
    SubNeg,
    SubNegIac,
}

pub struct TelnetParser {
    state: ParserState,
    subneg_buf: Vec<u8>,
    cols: u16,
    rows: u16,
}

impl TelnetParser {
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            state: ParserState::Data,
            subneg_buf: Vec::new(),
            cols,
            rows,
        }
    }

    pub fn set_size(&mut self, cols: u16, rows: u16) {
        self.cols = cols;
        self.rows = rows;
    }

    /// Processes raw bytes from the Telnet socket.
    /// Returns (display_bytes, reply_bytes_to_server).
    pub fn process(&mut self, input: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let mut out = Vec::with_capacity(input.len());
        let mut replies = Vec::new();

        for &b in input {
            match self.state {
                ParserState::Data => {
                    if b == IAC {
                        self.state = ParserState::Iac;
                    } else {
                        out.push(b);
                    }
                }
                ParserState::Iac => match b {
                    IAC => {
                        out.push(IAC);
                        self.state = ParserState::Data;
                    }
                    DO | DONT | WILL | WONT => {
                        self.state = ParserState::Cmd(b);
                    }
                    SB => {
                        self.subneg_buf.clear();
                        self.state = ParserState::SubNeg;
                    }
                    _ => {
                        self.state = ParserState::Data;
                    }
                },
                ParserState::Cmd(cmd) => {
                    match cmd {
                        DO => match b {
                            OPT_NAWS => {
                                replies.extend_from_slice(&[IAC, WILL, OPT_NAWS]);
                                replies.extend_from_slice(&encode_naws(self.cols, self.rows));
                            }
                            OPT_TTYPE | OPT_SGA => {
                                replies.extend_from_slice(&[IAC, WILL, b]);
                            }
                            _ => {
                                replies.extend_from_slice(&[IAC, WONT, b]);
                            }
                        },
                        WILL => match b {
                            OPT_ECHO | OPT_SGA => {
                                replies.extend_from_slice(&[IAC, DO, b]);
                            }
                            _ => {
                                replies.extend_from_slice(&[IAC, DONT, b]);
                            }
                        },
                        DONT => {
                            replies.extend_from_slice(&[IAC, WONT, b]);
                        }
                        WONT => {
                            replies.extend_from_slice(&[IAC, DONT, b]);
                        }
                        _ => {}
                    }
                    self.state = ParserState::Data;
                }
                ParserState::SubNeg => {
                    if b == IAC {
                        self.state = ParserState::SubNegIac;
                    } else {
                        self.subneg_buf.push(b);
                    }
                }
                ParserState::SubNegIac => {
                    if b == SE {
                        if self.subneg_buf.len() >= 2
                            && self.subneg_buf[0] == OPT_TTYPE
                            && self.subneg_buf[1] == 1
                        {
                            replies.extend_from_slice(&[IAC, SB, OPT_TTYPE, 0]);
                            replies.extend_from_slice(b"xterm-256color");
                            replies.extend_from_slice(&[IAC, SE]);
                        }
                        self.subneg_buf.clear();
                        self.state = ParserState::Data;
                    } else if b == IAC {
                        self.subneg_buf.push(IAC);
                        self.state = ParserState::SubNeg;
                    } else {
                        self.state = ParserState::SubNeg;
                    }
                }
            }
        }
        (out, replies)
    }
}

pub fn encode_naws(cols: u16, rows: u16) -> Vec<u8> {
    let mut pkt = vec![IAC, SB, OPT_NAWS];
    for byte in [
        (cols >> 8) as u8,
        (cols & 0xff) as u8,
        (rows >> 8) as u8,
        (rows & 0xff) as u8,
    ] {
        pkt.push(byte);
        if byte == IAC {
            pkt.push(IAC);
        }
    }
    pkt.extend_from_slice(&[IAC, SE]);
    pkt
}

pub fn escape_telnet_data(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    for &b in data {
        out.push(b);
        if b == IAC {
            out.push(IAC);
        }
    }
    out
}

pub struct TelnetTransport {
    stream: Arc<Mutex<TcpStream>>,
    closed: Arc<AtomicBool>,
    size: Arc<Mutex<(u16, u16)>>,
}

impl TelnetTransport {
    pub fn connect(
        spec: &SessionSpec,
        cols: u16,
        rows: u16,
        tx: smol::channel::Sender<TransportEvent>,
    ) -> Result<Self> {
        let addr = format!("{}:{}", spec.host.trim(), spec.port);
        let stream = TcpStream::connect(&addr)
            .with_context(|| format!("连接 Telnet {addr} 失败"))?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));

        let mut reader = stream.try_clone().context("克隆 Telnet socket 失败")?;
        let stream_arc = Arc::new(Mutex::new(stream));
        let write_arc = Arc::clone(&stream_arc);
        let closed = Arc::new(AtomicBool::new(false));
        let closed_bg = Arc::clone(&closed);
        let size = Arc::new(Mutex::new((cols, rows)));
        let size_bg = Arc::clone(&size);

        thread::Builder::new()
            .name("vx-telnet-reader".into())
            .spawn(move || {
                let mut parser = TelnetParser::new(cols, rows);
                let mut buf = [0u8; 4096];
                while !closed_bg.load(Ordering::Relaxed) {
                    let (c, r) = *size_bg.lock();
                    parser.set_size(c, r);
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            let (display, replies) = parser.process(&buf[..n]);
                            if !replies.is_empty() {
                                let _ = write_arc.lock().write_all(&replies);
                            }
                            if !display.is_empty()
                                && tx.send_blocking(TransportEvent::Data(display)).is_err()
                            {
                                break;
                            }
                        }
                        Err(e)
                            if e.kind() == std::io::ErrorKind::WouldBlock
                                || e.kind() == std::io::ErrorKind::TimedOut =>
                        {
                            continue;
                        }
                        Err(e) => {
                            let _ = tx.send_blocking(TransportEvent::Closed(format!(
                                "Telnet 连接中断 ({e})"
                            )));
                            return;
                        }
                    }
                }
                let _ = tx.send_blocking(TransportEvent::Closed("Telnet 连接已断开".into()));
            })
            .context("创建 Telnet 读取线程失败")?;

        Ok(Self {
            stream: stream_arc,
            closed,
            size,
        })
    }
}

impl Transport for TelnetTransport {
    fn write(&self, data: &[u8]) -> Result<()> {
        let escaped = escape_telnet_data(data);
        let mut s = self.stream.lock();
        s.write_all(&escaped)?;
        s.flush()?;
        Ok(())
    }

    fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        *self.size.lock() = (cols, rows);
        let naws = encode_naws(cols, rows);
        let mut s = self.stream.lock();
        let _ = s.write_all(&naws);
        let _ = s.flush();
        Ok(())
    }

    fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
        let _ = self.stream.lock().shutdown(Shutdown::Both);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telnet_negotiates_naws_and_ttype() {
        let mut parser = TelnetParser::new(120, 40);
        let input = [
            IAC, DO, OPT_NAWS,
            IAC, WILL, OPT_ECHO,
            IAC, SB, OPT_TTYPE, 1, IAC, SE,
            b'H', b'i',
        ];
        let (display, replies) = parser.process(&input);
        assert_eq!(display, b"Hi");
        assert!(replies.starts_with(&[IAC, WILL, OPT_NAWS, IAC, SB, OPT_NAWS, 0, 120, 0, 40, IAC, SE]));
        assert!(replies.windows(3).any(|w| w == [IAC, DO, OPT_ECHO]));
        assert!(replies.windows(14).any(|w| w == b"xterm-256color"));
    }

    #[test]
    fn telnet_escapes_iac() {
        assert_eq!(escape_telnet_data(&[1, IAC, 2]), vec![1, IAC, IAC, 2]);
    }
}
