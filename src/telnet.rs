//! RFC 854 Telnet option negotiation + NAWS (RFC 1073) + TTYPE.
#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Data,
    Iac,
    Will,
    Wont,
    Do,
    Dont,
    Sb,
    SbIac,
}

pub const IAC: u8 = 255;
pub const DONT: u8 = 254;
pub const DO: u8 = 253;
pub const WONT: u8 = 252;
pub const WILL: u8 = 251;
pub const SB: u8 = 250;
pub const SE: u8 = 240;
pub const OPT_ECHO: u8 = 1;
pub const OPT_SGA: u8 = 3;
pub const OPT_TTYPE: u8 = 24;
pub const OPT_NAWS: u8 = 31;

pub struct TelnetProtocol {
    cols: u16,
    rows: u16,
    state: State,
    sb_buf: Vec<u8>,
    naws_enabled: bool,
}

pub struct ParseResult {
    pub display: Vec<u8>,
    pub replies: Vec<u8>,
}

impl TelnetProtocol {
    pub fn new(cols: u16, rows: u16) -> Self {
        Self { cols, rows, state: State::Data, sb_buf: Vec::new(), naws_enabled: false }
    }

    pub fn process_incoming(&mut self, bytes: &[u8]) -> ParseResult {
        let mut display = Vec::with_capacity(bytes.len());
        let mut replies = Vec::new();
        for &b in bytes {
            match self.state {
                State::Data => {
                    if b == IAC {
                        self.state = State::Iac;
                    } else {
                        display.push(b);
                    }
                }
                State::Iac => match b {
                    IAC => {
                        display.push(IAC);
                        self.state = State::Data;
                    }
                    WILL => self.state = State::Will,
                    WONT => self.state = State::Wont,
                    DO => self.state = State::Do,
                    DONT => self.state = State::Dont,
                    SB => {
                        self.sb_buf.clear();
                        self.state = State::Sb;
                    }
                    _ => self.state = State::Data,
                },
                State::Will => {
                    if b == OPT_ECHO || b == OPT_SGA {
                        replies.extend([IAC, DO, b]);
                    } else {
                        replies.extend([IAC, DONT, b]);
                    }
                    self.state = State::Data;
                }
                State::Wont => {
                    replies.extend([IAC, DONT, b]);
                    self.state = State::Data;
                }
                State::Do => {
                    match b {
                        OPT_SGA => replies.extend([IAC, WILL, b]),
                        OPT_NAWS => {
                            self.naws_enabled = true;
                            replies.extend([IAC, WILL, OPT_NAWS]);
                            replies.extend(build_naws(self.cols, self.rows));
                        }
                        OPT_TTYPE => replies.extend([IAC, WILL, OPT_TTYPE]),
                        _ => replies.extend([IAC, WONT, b]),
                    }
                    self.state = State::Data;
                }
                State::Dont => {
                    if b == OPT_NAWS {
                        self.naws_enabled = false;
                    }
                    replies.extend([IAC, WONT, b]);
                    self.state = State::Data;
                }
                State::Sb => {
                    if b == IAC {
                        self.state = State::SbIac;
                    } else {
                        self.sb_buf.push(b);
                    }
                }
                State::SbIac => {
                    if b == SE {
                        if self.sb_buf.len() >= 2 && self.sb_buf[0] == OPT_TTYPE && self.sb_buf[1] == 1 {
                            replies.extend([IAC, SB, OPT_TTYPE, 0]);
                            replies.extend(b"xterm-256color");
                            replies.extend([IAC, SE]);
                        }
                        self.state = State::Data;
                    } else if b == IAC {
                        self.sb_buf.push(IAC);
                        self.state = State::Sb;
                    } else {
                        self.state = State::Data;
                    }
                }
            }
        }
        ParseResult { display, replies }
    }

    pub fn update_window_size(&mut self, cols: u16, rows: u16) -> Option<Vec<u8>> {
        self.cols = cols;
        self.rows = rows;
        self.naws_enabled.then(|| build_naws(cols, rows))
    }

    pub fn escape_outgoing(bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(bytes.len());
        for &b in bytes {
            out.push(b);
            if b == IAC {
                out.push(IAC);
            }
        }
        out
    }
}

pub fn build_naws(cols: u16, rows: u16) -> Vec<u8> {
    let mut out = vec![IAC, SB, OPT_NAWS];
    for v in [(cols >> 8) as u8, cols as u8, (rows >> 8) as u8, rows as u8] {
        out.push(v);
        if v == IAC {
            out.push(IAC);
        }
    }
    out.extend([IAC, SE]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negotiates_and_strips_iac() {
        let mut p = TelnetProtocol::new(80, 24);
        let r = p.process_incoming(&[b'h', IAC, DO, OPT_NAWS, b'i', IAC, IAC]);
        assert_eq!(r.display, vec![b'h', b'i', IAC]);
        let mut expect = vec![IAC, WILL, OPT_NAWS];
        expect.extend(build_naws(80, 24));
        assert_eq!(r.replies, expect);
        assert!(p.update_window_size(100, 30).is_some());
        let r = p.process_incoming(&[IAC, WILL, OPT_ECHO, IAC, WILL, 99]);
        assert_eq!(r.replies, vec![IAC, DO, OPT_ECHO, IAC, DONT, 99]);
        let r = p.process_incoming(&[IAC, SB, OPT_TTYPE, 1, IAC, SE]);
        let mut e = vec![IAC, SB, OPT_TTYPE, 0];
        e.extend(b"xterm-256color");
        e.extend([IAC, SE]);
        assert_eq!(r.replies, e);
        assert_eq!(TelnetProtocol::escape_outgoing(&[1, IAC]), vec![1, IAC, IAC]);
    }

    #[test]
    fn split_sequences_across_chunks() {
        let mut p = TelnetProtocol::new(80, 24);
        assert_eq!(p.process_incoming(&[b'a', IAC]).display, b"a");
        let r = p.process_incoming(&[WILL, OPT_SGA, b'b']);
        assert_eq!(r.display, b"b");
        assert_eq!(r.replies, vec![IAC, DO, OPT_SGA]);
    }
}
